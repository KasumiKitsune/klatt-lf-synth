"""Comprehensive verification suite for `klatt_lf_synth` (`crates/klatt-py`).

Covers all 5 Wave 2B Track 8 acceptance gates:
1. Wheel artifact size, `cp311-abi3` tag, `.abi3.so` + `.pyi` inclusion, and zero `Requires-Dist` dependencies.
2. PEP 3118 zero-copy buffer protocol in pure Python stdlib (`memoryview`, `array('f')`, no `numpy`)
   and zero-copy shared memory address with `numpy.asarray(..., dtype=float32)`.
3. Multilingual speech synthesis (`speak` / `speak_to_wav` / `synthesize_ipa`): Mandarin Hanzi,
   English, Japanese, Cantonese/Shanghainese tonal IPA, X-SAMPA, and ZH-EN-JA code-switching.
4. Singing synthesis (`sing` / `sing_to_wav`): Jianpu/Slash-DSL, full 162-bar Senbonzakura JSON score
   dict synthesis (recording wall-clock time & real-time factor), and `ThreadPoolExecutor` GIL-free concurrency.
5. `extract_voice_print(res.pcm, res.sample_rate)` across all buffer/sequence types and closed-loop
   re-synthesis via `speak(..., voice_print=vp)`.
"""

from __future__ import annotations

from array import array
from concurrent.futures import ThreadPoolExecutor
import gc
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import time
import zipfile

import pytest

import klatt_lf_synth as klatt


REPO_ROOT = Path(__file__).resolve().parents[3]
DEFAULT_WHEEL_DIR = Path(os.environ.get("KLATT_WHEEL_DIR", str(REPO_ROOT / "dist_pypi")))
SENBON_FIXTURE = (
    Path(__file__).resolve().parents[2]
    / "klatt-singing"
    / "tests"
    / "fixtures"
    / "senbon_full_score.json"
)


# ============================================================================
# Gate 1: Wheel Metadata, Size, ABI3 Tag, Stub (.pyi), and Zero Dependencies
# ============================================================================


def test_gate1_wheel_abi3_pyi_and_zero_dependencies() -> None:
    assert isinstance(klatt.__version__, str) and len(klatt.__version__) >= 5

    wheels = sorted(DEFAULT_WHEEL_DIR.glob("klatt_lf_synth-*.whl"))
    assert wheels, f"No built wheel found in {DEFAULT_WHEEL_DIR}"
    whl_path = wheels[-1]

    size_bytes = whl_path.stat().st_size
    size_kb = size_bytes / 1024.0
    print(f"\n[Gate 1] Wheel: {whl_path.name} ({size_kb:.1f} KB / {size_bytes} bytes)")

    # ABI3 tag check on wheel filename
    assert "-abi3-" in whl_path.name, f"Expected abi3 wheel tag, got {whl_path.name}"
    max_wheel_bytes = (
        50 * 1024 * 1024
        if klatt.has_japanese_dict()
        else (10 * 1024 * 1024 if klatt.is_jpreprocess_enabled() else 5 * 1024 * 1024)
    )
    assert 50 * 1024 <= size_bytes <= max_wheel_bytes, (
        f"Unexpected wheel size: {size_bytes} B (cap={max_wheel_bytes} B)"
    )

    with zipfile.ZipFile(whl_path, "r") as zf:
        names = zf.namelist()
        has_abi3_so = any(n.endswith(".abi3.so") or n.endswith(".pyd") for n in names)
        has_pyi = any(n.endswith(".pyi") for n in names)
        assert has_abi3_so, f"Missing .abi3.so in wheel archive: {names}"
        assert has_pyi, f"Missing .pyi type stub in wheel archive: {names}"

        meta_files = [n for n in names if n.endswith(".dist-info/METADATA")]
        assert len(meta_files) == 1, f"Expected single METADATA file, got {meta_files}"
        metadata_text = zf.read(meta_files[0]).decode("utf-8")

    requires_dist = [
        line for line in metadata_text.splitlines() if line.startswith("Requires-Dist:")
    ]
    assert requires_dist == [], f"Expected ZERO Requires-Dist dependencies, found: {requires_dist}"


# ============================================================================
# Gate 2: PEP 3118 Buffer Protocol (Stdlib-Only + NumPy Zero-Copy Address)
# ============================================================================


def test_gate2_stdlib_buffer_protocol_without_numpy() -> None:
    # Run an isolated subprocess blocking `numpy` imports completely to prove 0-dependency operation
    code = """
import builtins
real_import = builtins.__import__
def guard_import(name, *args, **kwargs):
    if name == "numpy" or name.startswith("numpy."):
        raise ImportError("numpy intentionally blocked")
    return real_import(name, *args, **kwargs)
builtins.__import__ = guard_import

from array import array
import sys
import klatt_lf_synth as klatt

assert "numpy" not in sys.modules
res = klatt.speak("你好世界", sample_rate=24000)
mv = memoryview(res.pcm)
assert mv.format == "f", f"expected format 'f', got {mv.format!r}"
assert mv.itemsize == 4
assert mv.ndim == 1
assert mv.readonly is True
assert len(mv) == len(res.pcm)
assert mv.nbytes == len(res.pcm) * 4
assert mv.tobytes() == res.pcm.to_bytes()

arr_f = array("f", res.pcm)
assert len(arr_f) == len(res.pcm)
assert abs(arr_f[0] - res.pcm[0]) < 1e-7
assert "numpy" not in sys.modules
"""
    proc = subprocess.run(
        [sys.executable, "-c", code],
        check=True,
        capture_output=True,
        text=True,
    )
    assert proc.returncode == 0


def test_gate2_memoryview_refcount_and_numpy_zero_copy() -> None:
    res = klatt.speak("Hello zero copy buffer protocol", sample_rate=24000)
    pcm = res.pcm
    assert len(pcm) > 1000
    assert pcm.itemsize == 4
    assert pcm.nbytes == len(pcm) * 4

    base_rc = sys.getrefcount(pcm)
    mv = memoryview(pcm)
    assert mv.format == "f"
    assert len(mv) == len(pcm)
    assert mv.shape == (len(pcm),)
    assert mv.strides == (4,)
    assert sys.getrefcount(pcm) == base_rc + 1

    # Verify read-only protection
    with pytest.raises(TypeError):
        mv[0] = 0.25  # type: ignore[index]

    # Verify indexing, negative indexing, list conversion, and bytes equivalence
    py_list = pcm.to_list()
    assert len(py_list) == len(pcm)
    assert pcm[0] == pytest.approx(py_list[0], abs=1e-7)
    assert pcm[-1] == pytest.approx(py_list[-1], abs=1e-7)
    raw_bytes = pcm.to_bytes()
    assert len(raw_bytes) == len(pcm) * 4
    first_unpacked = struct.unpack_from("<f", raw_bytes, 0)[0]
    assert first_unpacked == pytest.approx(pcm[0], abs=1e-7)

    mv.release()
    del mv
    gc.collect()
    assert sys.getrefcount(pcm) == base_rc

    np = pytest.importorskip("numpy")
    arr = np.asarray(pcm)
    assert arr.dtype == np.float32
    assert arr.shape == (len(pcm),)
    assert arr.flags.writeable is False
    # Exact zero-copy pointer identity check!
    assert arr.__array_interface__["data"][0] == pcm.data_ptr()
    assert np.shares_memory(arr, memoryview(pcm))
    assert float(arr[len(arr) // 2]) == pytest.approx(pcm[len(pcm) // 2], abs=1e-7)

    del arr
    gc.collect()
    assert sys.getrefcount(pcm) == base_rc


# ============================================================================
# Gate 3: Multilingual Speech, Tonal Dialects (Cantonese/Shanghainese IPA) & Code-Switching
# ============================================================================


@pytest.mark.parametrize(
    ("label", "text", "kwargs"),
    [
        ("mandarin_hanzi", "春江潮水连海平，海上明月共潮生。", {"lang": "zh", "voice": "female"}),
        ("english_text", "Physical vocal tract synthesis runs with zero dependencies.", {"lang": "en", "voice": "male"}),
        ("japanese_kana", "さくらさくら、やよいのそらは。", {"lang": "ja", "voice": "female_bright"}),
        ("cantonese_ipa", "/lei˩˧ hou˧˥ | kʷɔːŋ˧˥ tʊŋ˥˥ wɐː˧˥/", {"lang": "ipa", "voice": "male_bright"}),
        ("shanghainese_ipa", "/nʊŋ˩˧ hɔ˧˦ | zɑ̃˨˨ he˥˥ ɦo˩˧/", {"lang": "ipa", "voice": "female_warm"}),
        (
            "code_switched_zh_en_ja",
            "今天测试 Klatt 物理声道引擎，こんにちは world，发音 /tɕʰi˥˥/ 非常清晰！",
            {"voice": "female"},
        ),
    ],
)
def test_gate3_multilingual_speak_and_wav(label: str, text: str, kwargs: dict) -> None:
    res = klatt.speak(text, sample_rate=24000, **kwargs)
    assert isinstance(res, klatt.SynthResult)
    assert res.sample_rate == 24000
    assert res.duration > 0.25
    assert len(res.pcm) == round(res.duration * res.sample_rate)
    assert isinstance(res.ground_truth, dict) and "phones" in res.ground_truth
    assert isinstance(res.curves, dict) and len(res.curves["f0"]) == len(res.curves["times"])
    assert isinstance(res.meta, dict) and "voice" in res.meta
    assert isinstance(res.plan, dict) and "knots" in res.plan

    # Check peak energy is non-silent and finite
    samples = res.pcm.to_list()
    peak = max(abs(x) for x in samples)
    assert 0.01 < peak <= 1.05, f"{label}: unexpected peak amplitude {peak}"

    wav_res = klatt.speak_to_wav(text, sample_rate=24000, bit_depth=16, dither=True, **kwargs)
    assert isinstance(wav_res, klatt.SynthWavResult)
    assert wav_res.wav[:4] == b"RIFF" and wav_res.wav[8:12] == b"WAVE"
    assert len(wav_res.wav) == 44 + len(wav_res.pcm) * 2
    assert 'Object class = "TextGrid"' in wav_res.text_grid
    assert len(wav_res.tsv.strip().splitlines()) >= 1


def test_gate3_ipa_xsampa_and_helper_utilities() -> None:
    # Synonym functions & direct IPA/X-SAMPA entrypoints
    r1 = klatt.synthesize("你好", voice="female", sample_rate=24000)
    r2 = klatt.synthesize_to_wav("你好", voice="female", sample_rate=24000, bit_depth=32)
    assert len(r1.pcm) == len(r2.pcm)
    assert len(r2.wav) == 44 + len(r2.pcm) * 4

    ipa_str = klatt.xsampa_to_ipa("p_h a_55")
    assert "pʰ" in ipa_str
    ipa_res = klatt.synthesize_ipa("tɕʰi˥˥ pʰa˥˩", voice="female_warm", sample_rate=24000)
    assert ipa_res.duration > 0.2
    ipa_wav = klatt.synthesize_ipa_to_wav("p_h a_T_T", format="xsampa", sample_rate=24000)
    assert ipa_wav.wav[:4] == b"RIFF"

    assert klatt.detect_language("你好世界") == "zh"
    assert klatt.detect_language("こんにちは") == "ja"
    assert klatt.detect_language("Hello world") == "en"
    assert klatt.detect_language("/tɕʰi˥˥/") == "ipa"

    py = klatt.hanzi_to_pinyin("银行行长")
    assert "yin2" in py and "hang2" in py and "zhang3" in py

    voices = klatt.supported_voices()
    assert set(voices) == {
        "female",
        "female_warm",
        "female_bright",
        "male",
        "male_bright",
        "male_deep",
    }

    studio_vps = klatt.studio_voice_prints()
    assert set(studio_vps.keys()) == set(voices)

    default_presets = klatt.presets()
    assert default_presets["lang"] == "zh" and len(default_presets["presets"]) >= 1
    all_presets = klatt.presets("all")
    assert set(all_presets.keys()) == {"zh", "ja", "en", "ko", "ipa"}
    star_presets = klatt.presets("*")
    assert set(star_presets.keys()) == {"zh", "ja", "en", "ko", "ipa"}
    zh_presets = klatt.presets("zh")
    assert zh_presets["lang"] == "zh" and len(zh_presets["presets"]) >= 1

    s_presets = klatt.singing_presets()
    assert isinstance(s_presets, list) and len(s_presets) >= 3
    zh_s_presets = klatt.singing_presets("zh")
    assert all(item["lang"] == "zh" for item in zh_s_presets)


# ============================================================================
# Gate 4: Singing DSL, Full 162-Bar Senbonzakura Score Dict & Multi-Thread Concurrency
# ============================================================================


def test_gate4_singing_jianpu_dsl_and_wav() -> None:
    dsl = (
        "@bpm 92 @lang zh @voice female @style ballad @tonemode ornamental @key C4\n"
        "3/1 好  3/0.5 一  5/0.5 朵  6/0.5 美  1'/0.5 丽  1'/0.5 的  6/0.5 -  |  5/2 茉  5/1 莉  5/1 花"
    )
    res = klatt.sing(dsl, sample_rate=24000)
    assert isinstance(res, klatt.SingResult)
    assert res.sample_rate == 24000
    assert res.duration > 2.0
    assert len(res.pcm) > 48000
    assert "syllables" in res.ground_truth
    assert "f0" in res.curves
    assert res.meta["lang"] == "zh"

    wav_res = klatt.sing_to_wav(dsl, voice="female_warm", transpose_semitones=2.0, sample_rate=24000)
    assert isinstance(wav_res, klatt.SingWavResult)
    assert wav_res.wav[:4] == b"RIFF"
    assert 'Object class = "TextGrid"' in wav_res.text_grid
    assert len(wav_res.tsv.strip()) > 0


def test_gate4_senbonzakura_162_bars_and_multithreaded_gil_release() -> None:
    assert SENBON_FIXTURE.is_file(), f"Missing Senbonzakura score fixture at {SENBON_FIXTURE}"
    score_dict = json.loads(SENBON_FIXTURE.read_text(encoding="utf-8"))
    assert isinstance(score_dict, dict) and len(score_dict["notes"]) > 500

    t0 = time.perf_counter()
    senbon_res = klatt.sing(score_dict, sample_rate=24000)
    elapsed_s = time.perf_counter() - t0
    rtf = senbon_res.duration / max(elapsed_s, 1e-9)
    print(
        f"\n[Gate 4] Senbonzakura full score: audio={senbon_res.duration:.2f}s, "
        f"samples={len(senbon_res.pcm)}, wall={elapsed_s * 1000:.1f}ms, RTF={rtf:.1f}x realtime"
    )

    assert senbon_res.sample_rate == 24000
    assert senbon_res.duration > 200.0
    assert len(senbon_res.pcm) > int(200 * 24000)
    mv = memoryview(senbon_res.pcm)
    assert mv.format == "f" and len(mv) == len(senbon_res.pcm)

    # Multi-threaded true concurrency check via ThreadPoolExecutor (GIL released inside Rust!)
    tasks = [
        ("春眠不觉晓，处处闻啼鸟。夜来风雨声，花落知多少。", "zh", "female"),
        ("The quick brown fox jumps over the lazy dog near the river bank.", "en", "male"),
        ("さくらさくら、のやまもさとも、みわたすかぎり。", "ja", "female_bright"),
        ("明月几时有，把酒问青天。不知天上宫阙，今夕是何年。", "zh", "male_bright"),
        ("Physical modeling synthesizes expressive speech and singing.", "en", "female_warm"),
        ("あめにもまけず、かぜにもまけず、ゆきにもなつのあつさにもまけぬ。", "ja", "male_deep"),
    ]

    t_seq0 = time.perf_counter()
    seq_lengths = [len(klatt.speak(txt, lang=lg, voice=vc, sample_rate=24000).pcm) for txt, lg, vc in tasks]
    t_seq = time.perf_counter() - t_seq0

    cpu_count = os.cpu_count() or 1
    workers = min(4, max(2, cpu_count))
    t_par0 = time.perf_counter()
    with ThreadPoolExecutor(max_workers=workers) as pool:
        futs = [
            pool.submit(klatt.speak, txt, lang=lg, voice=vc, sample_rate=24000)
            for txt, lg, vc in tasks
        ]
        par_results = [f.result() for f in futs]
    t_par = time.perf_counter() - t_par0

    par_lengths = [len(r.pcm) for r in par_results]
    assert par_lengths == seq_lengths
    speedup = t_seq / max(t_par, 1e-9)
    print(
        f"[Gate 4] ThreadPoolExecutor({workers}) 6 utterances: seq={t_seq * 1000:.1f}ms, "
        f"par={t_par * 1000:.1f}ms, speedup={speedup:.2f}x"
    )
    if cpu_count >= 2:
        assert speedup > 1.0, (
            f"Expected GIL-releasing parallel speedup > 1.0 on {cpu_count} CPUs, "
            f"got {speedup:.2f}x (seq={t_seq:.3f}s, par={t_par:.3f}s)"
        )


# ============================================================================
# Gate 5: VoicePrint Extraction & Closed-Loop Re-Synthesis Across Buffer Types
# ============================================================================


def test_gate5_voice_print_closed_loop_and_buffer_inputs() -> None:
    ref = klatt.speak("沧海月明珠有泪，蓝田日暖玉生烟。", voice="male_deep", sample_rate=24000)

    # 1. Extract directly from AudioSamples (PEP 3118)
    vp = klatt.extract_voice_print(ref.pcm, ref.sample_rate, id="cloned_baritone")
    assert isinstance(vp, dict)
    assert vp["id"] == "cloned_baritone"
    assert len(vp["glottalResidual256"]) == 256
    assert len(vp["cavityFir64"]) == 64
    assert 50.0 <= vp["f0MedianHz"] <= 450.0

    # 2. Extract from memoryview, bytes, array('f'), list[float], and numpy.ndarray
    vp_mv = klatt.extract_voice_print(memoryview(ref.pcm), ref.sample_rate)
    vp_bytes = klatt.extract_voice_print(ref.pcm.to_bytes(), ref.sample_rate)
    vp_arr = klatt.extract_voice_print(array("f", ref.pcm), ref.sample_rate)
    vp_list = klatt.extract_voice_print(ref.pcm.to_list(), ref.sample_rate)

    assert vp_mv["f0MedianHz"] == pytest.approx(vp["f0MedianHz"], abs=1e-6)
    assert vp_bytes["f0MedianHz"] == pytest.approx(vp["f0MedianHz"], abs=1e-6)
    assert vp_arr["f0MedianHz"] == pytest.approx(vp["f0MedianHz"], abs=1e-6)
    assert vp_list["f0MedianHz"] == pytest.approx(vp["f0MedianHz"], abs=1e-6)

    np = pytest.importorskip("numpy")
    np_view = np.asarray(ref.pcm)
    vp_np = klatt.extract_voice_print(np_view, ref.sample_rate)
    assert vp_np["f0MedianHz"] == pytest.approx(vp["f0MedianHz"], abs=1e-6)

    # 3. Closed-loop synthesis passing extracted VoicePrint back into `speak(..., voice_print=vp)`
    cloned = klatt.speak("这是通过声纹提取闭环合成的新句子。", voice_print=vp, sample_rate=24000)
    assert len(cloned.pcm) > 4800
    assert cloned.meta["voice"] in ("male", "male_deep")

    # 4. Also verify `encode_wav` + `decode_wav` round-trip with buffer protocol input
    wav_bytes = klatt.encode_wav(ref.pcm, sample_rate=ref.sample_rate, bit_depth=32)
    decoded_pcm, decoded_sr = klatt.decode_wav(wav_bytes)
    assert decoded_sr == ref.sample_rate
    assert len(decoded_pcm) == len(ref.pcm)
    assert decoded_pcm[100] == pytest.approx(ref.pcm[100], abs=1e-6)


# ============================================================================
# Gate 6: FFI Input Guards & Checked Export Arithmetic Regression Tests
# ============================================================================


def _sample_voice_print(**overrides: object) -> dict:
    vp: dict = {
        "id": "test_vp",
        "sampleRate": 24000,
        "f0MedianHz": 180.0,
        "glottalResidual256": [0.0] * 256,
        "cavityFir64": [1.0] + [0.0] * 63,
        "residualMix": 0.15,
        "cavityMix": 1.0,
        "flutterCents": 3.8,
    }
    vp.update(overrides)
    return vp


def test_ffi_py_to_json_cycle_and_depth_guards() -> None:
    # 1. Self-referential dict
    cyclic_dict: dict = {}
    cyclic_dict["self"] = cyclic_dict
    with pytest.raises(ValueError, match="Circular reference"):
        klatt.ground_truth_to_textgrid(cyclic_dict)

    # 2. Self-referential list inside dict
    cyclic_list: list = []
    cyclic_list.append(cyclic_list)
    with pytest.raises(ValueError, match="Circular reference"):
        klatt.ground_truth_to_textgrid({"syllables": cyclic_list})

    # 3. Mutual cycle through tuple
    mutual_list: list = []
    mutual_tuple = (mutual_list,)
    mutual_list.append(mutual_tuple)
    with pytest.raises(ValueError, match="Circular reference"):
        klatt.ground_truth_to_textgrid({"syllables": mutual_tuple})

    # 4. Self-referential custom iterable
    class SelfIterable:
        def __iter__(self):
            yield self

    with pytest.raises(ValueError, match="Circular reference"):
        klatt.ground_truth_to_textgrid({"syllables": SelfIterable()})

    # 5. Deeply nested structure (> 64 levels)
    deep: dict = {"leaf": 1}
    for _ in range(80):
        deep = {"nested": deep}
    with pytest.raises(ValueError, match="Maximum nesting depth"):
        klatt.ground_truth_to_textgrid(deep)

    # 6. Shared non-cyclic DAG references must still succeed
    shared_syllable = {"xmin": 0.0, "xmax": 0.5, "text": "a"}
    shared_gt = {
        "duration": 1.0,
        "syllables": [shared_syllable, shared_syllable],
        "phones": [],
        "events": [],
    }
    tg = klatt.ground_truth_to_textgrid(shared_gt)
    assert 'Object class = "TextGrid"' in tg


def test_ffi_extract_f32_pcm_forged_len_iterable() -> None:
    class ForgedLenIterable:
        def __len__(self) -> int:
            return sys.maxsize

        def __iter__(self):
            return iter([0.1, -0.2, 0.3])

    forged = ForgedLenIterable()
    samples = klatt.AudioSamples(forged)
    assert len(samples) == 3
    assert samples[0] == pytest.approx(0.1, abs=1e-6)
    assert samples[1] == pytest.approx(-0.2, abs=1e-6)
    assert samples[2] == pytest.approx(0.3, abs=1e-6)

    wav = klatt.encode_wav(forged, sample_rate=24000, bit_depth=16)
    assert wav[:4] == b"RIFF"
    assert len(wav) == 44 + 3 * 2


@pytest.mark.parametrize(
    "bad_sr",
    [0.0, 0.25, 0.49, -1.0, float("nan"), float("inf"), float("-inf"), float(2**32)],
)
def test_ffi_invalid_sample_rate_rejected(bad_sr: float) -> None:
    with pytest.raises(ValueError):
        klatt.speak("hi", voice_slice={"pcm": [0.0, 0.1, -0.1], "sample_rate": bad_sr})

    with pytest.raises(ValueError):
        klatt.speak("hi", voice_print=_sample_voice_print(sampleRate=bad_sr))


@pytest.mark.parametrize("field", ["residualMix", "cavityMix", "flutterCents"])
@pytest.mark.parametrize("bad_val", [float("nan"), float("inf"), float("-inf")])
def test_ffi_voice_print_non_finite_fields_rejected(field: str, bad_val: float) -> None:
    vp = _sample_voice_print(**{field: bad_val})
    with pytest.raises(ValueError, match="Non-finite"):
        klatt.speak("hi", voice_print=vp)


def test_ffi_encode_wav_sample_rate_overflow() -> None:
    with pytest.raises(ValueError, match="byteRate overflow"):
        klatt.encode_wav([0.0, 0.1], sample_rate=2**32 - 1, bit_depth=16)

    with pytest.raises(ValueError, match="byteRate overflow"):
        klatt.encode_wav([0.0, 0.1], sample_rate=(2**30) + 1, bit_depth=32)


def test_ffi_textgrid_extreme_xmin_no_panic() -> None:
    gt = {
        "duration": 1.0,
        "syllables": [{"xmin": 0.0, "xmax": 0.5, "text": "a"}],
        "phones": [{"xmin": 0.0, "xmax": 0.5, "text": "a", "role": "vowel"}],
        "events": [{"t": 0.25, "label": "burst"}],
    }
    tg = klatt.ground_truth_to_textgrid(gt, xmin=1e305, include_events_tier=True)
    assert 'Object class = "TextGrid"' in tg
    assert "inf" not in tg
    assert "NaN" not in tg


def test_ipa_format_auto_and_snake_case_voice_print_keys() -> None:
    # format="auto" across IPA synthesis and compile APIs
    ipa_auto = klatt.synthesize_ipa("/sɪk5 fɐn55/", format="auto", sample_rate=24000)
    assert ipa_auto.duration > 0.1
    assert len(ipa_auto.pcm) > 0

    ipa_wav_auto = klatt.synthesize_ipa_to_wav("/pʰa55/", format="auto", sample_rate=24000)
    assert ipa_wav_auto.wav[:4] == b"RIFF"

    compiled_auto = klatt.compile_ipa_utterance("/sɪk5 fɐn55/", format="auto")
    assert compiled_auto["meta"]["lang"] == "ipa"

    # snake_case VoicePrintDict keys (both compact and underscore-separated variants)
    ref = klatt.speak("你好世界", voice="female", sample_rate=24000)
    vp = klatt.extract_voice_print(ref.pcm, ref.sample_rate, id="snake_test")

    vp_snake_compact: klatt.VoicePrintDict = {
        "id": "snake_compact",
        "sample_rate": int(vp["sampleRate"]),
        "f0_median_hz": float(vp["f0MedianHz"]),
        "glottal_residual256": vp["glottalResidual256"],
        "cavity_fir64": vp["cavityFir64"],
        "residual_mix": float(vp["residualMix"]),
        "cavity_mix": float(vp["cavityMix"]),
        "flutter_cents": float(vp["flutterCents"]),
    }
    res_compact = klatt.speak("这是蛇形命名声纹测试。", voice_print=vp_snake_compact, sample_rate=24000)
    assert len(res_compact.pcm) > 2400

    vp_snake_full: klatt.VoicePrintDict = {
        "id": "snake_full",
        "sample_rate": int(vp["sampleRate"]),
        "f0_median_hz": float(vp["f0MedianHz"]),
        "glottal_residual_256": vp["glottalResidual256"],
        "cavity_fir_64": vp["cavityFir64"],
        "residual_mix": float(vp["residualMix"]),
        "cavity_mix": float(vp["cavityMix"]),
        "flutter_cents": float(vp["flutterCents"]),
    }
    res_full = klatt.speak("这是蛇形命名声纹测试。", voice_print=vp_snake_full, sample_rate=24000)
    assert len(res_full.pcm) == len(res_compact.pcm)


def test_v080_binding_defaults_parity() -> None:
    # 1. encode_wav defaults to 44100 Hz matching default speak(), while encode_wav_stereo stays 24000 Hz
    speech = klatt.speak("hello")
    assert speech.sample_rate == 44100
    wav_default = klatt.encode_wav(speech.pcm)
    decoded_pcm, decoded_sr = klatt.decode_wav(wav_default)
    assert decoded_sr == 44100
    assert len(decoded_pcm) == len(speech.pcm)

    wav_explicit_none = klatt.encode_wav(speech.pcm, sample_rate=None)
    _, decoded_sr_none = klatt.decode_wav(wav_explicit_none)
    assert decoded_sr_none == 44100

    wav_24k = klatt.encode_wav(speech.pcm, sample_rate=24000)
    _, decoded_sr_24k = klatt.decode_wav(wav_24k)
    assert decoded_sr_24k == 24000

    stereo_wav = klatt.encode_wav_stereo([0.0] * 128, [0.0] * 128)
    stereo_sr = int.from_bytes(stereo_wav[24:28], "little")
    assert stereo_sr == 24000

    # 2. Explicit None for noise_floor_db clears style/score noise floor; omitted preserves it;
    #    explicit clear_noise_floor=False takes precedence.
    score = {
        "bpm": 100.0,
        "lang": "en",
        "noiseFloorDb": -48.0,
        "notes": [{"pitch": "C4", "beats": 1.0, "lyric": "la"}],
    }

    # Omitted preserves score noiseFloorDb
    c_omitted = klatt.compile_singing(score)
    assert c_omitted["plan"].get("noiseFloorDb") == -48.0

    # Explicit noise_floor_db=None clears noiseFloorDb across compile_singing / compile_singing_score
    c_kw_none = klatt.compile_singing(score, noise_floor_db=None)
    assert c_kw_none["plan"].get("noiseFloorDb") is None

    c_alias_none = klatt.compile_singing_score(score, noise_floor_db=None)
    assert c_alias_none["plan"].get("noiseFloorDb") is None

    # options dict snake_case and camelCase
    c_opt_snake = klatt.compile_singing(score, options={"noise_floor_db": None})
    assert c_opt_snake["plan"].get("noiseFloorDb") is None

    c_opt_camel = klatt.compile_singing(score, options={"noiseFloorDb": None})
    assert c_opt_camel["plan"].get("noiseFloorDb") is None

    # **kwargs camelCase
    c_kwargs_camel = klatt.compile_singing(score, **{"noiseFloorDb": None})
    assert c_kwargs_camel["plan"].get("noiseFloorDb") is None

    # Precedence: clear_noise_floor=False overrides noise_floor_db=None
    c_keep_false = klatt.compile_singing(score, noise_floor_db=None, clear_noise_floor=False)
    assert c_keep_false["plan"].get("noiseFloorDb") == -48.0

    # Precedence: later non-None overrides earlier None in options
    c_override_val = klatt.compile_singing(
        score, options={"noise_floor_db": None}, noise_floor_db=-52.0
    )
    assert c_override_val["plan"].get("noiseFloorDb") == -52.0

    # sing() and sing_to_wav() also propagate explicit noise_floor_db=None
    s_cleared = klatt.sing(score, noise_floor_db=None, sample_rate=24000)
    assert s_cleared.plan.get("noiseFloorDb") is None

    sw_cleared = klatt.sing_to_wav(score, options={"noise_floor_db": None}, sample_rate=24000)
    assert sw_cleared.plan.get("noiseFloorDb") is None

    # sing_auto_double_track() with noise_floor_db=None and **{"noiseFloorDb": None}
    adt_cleared = klatt.sing_auto_double_track(
        score, noise_floor_db=None, sample_rate=24000, copies=1
    )
    assert len(adt_cleared.pcm_left) > 0

    adt_kwargs_cleared = klatt.sing_auto_double_track(
        score, sample_rate=24000, copies=1, **{"noiseFloorDb": None}
    )
    assert len(adt_kwargs_cleared.pcm_left) > 0

    # sing_ensemble() per-part options={"noise_floor_db": None}
    ens = klatt.sing_ensemble(
        [{"score": score, "options": {"noise_floor_db": None}}],
        sample_rate=24000,
        include_stems=True,
    )
    assert ens.stems is not None and len(ens.stems) == 1
    assert ens.stems[0].plan.get("noiseFloorDb") is None

    # 3. presets() / presets(None) returns default "zh" pack; "all" / "*" return 4-language map
    p_default = klatt.presets()
    p_none = klatt.presets(None)
    assert p_default["lang"] == "zh"
    assert p_none["lang"] == "zh"
    assert set(klatt.presets("all").keys()) == {"zh", "ja", "en", "ko", "ipa"}
    assert set(klatt.presets("*").keys()) == {"zh", "ja", "en", "ko", "ipa"}

    # 4. compile_ipa_utterance rejects empty and non-syllabic IPA with ValueError
    for bad_ipa in ("", "   ", "...", "//"):
        with pytest.raises(ValueError):
            klatt.compile_ipa_utterance(bad_ipa)


def test_shared_constants_and_helper_functions() -> None:
    # 1. Shared runtime constants match core/WASM values and use immutable tuples for sequences
    assert isinstance(klatt.SUPPORTED_VOICES, tuple)
    assert klatt.SUPPORTED_VOICES == (
        "female",
        "female_warm",
        "female_bright",
        "male",
        "male_bright",
        "male_deep",
    )
    assert list(klatt.SUPPORTED_VOICES) == klatt.supported_voices()

    assert isinstance(klatt.SUPPORTED_LANGUAGES, tuple)
    assert klatt.SUPPORTED_LANGUAGES == ("zh", "ja", "en", "ko")

    assert isinstance(klatt.ALL_PHONETICS_LANGUAGES, tuple)
    assert klatt.ALL_PHONETICS_LANGUAGES == ("zh", "ja", "en", "ko", "ipa")

    assert klatt.MAX_SPEECH_DURATION_SEC == 600.0
    assert klatt.MAX_SING_DURATION_SEC == 600.0
    assert klatt.MAX_SYNTH_DURATION_SEC == 25.0
    assert klatt.VOICE_PRINT_BASE_SR == 24000
    assert klatt.VOICE_PRINT_RESIDUAL_LEN == 256
    assert klatt.VOICE_PRINT_FIR_TAPS == 64
    assert klatt.VOICE_PRINT_GCI_PHASE == pytest.approx(0.6)

    # 2. normalize_language_code
    assert klatt.normalize_language_code("zh-CN") == "zh"
    assert klatt.normalize_language_code("Mandarin") == "zh"
    assert klatt.normalize_language_code("ja-JP") == "ja"
    assert klatt.normalize_language_code("en-US") == "en"
    assert klatt.normalize_language_code("x-sampa") == "ipa"
    assert klatt.normalize_language_code("unknown-lang") is None
    assert klatt.normalize_language_code(None) is None
    assert klatt.normalize_language_code() is None

    # 3. segment_code_switched_utterance
    spans = klatt.segment_code_switched_utterance("我今天用 Rust 写代码，こんにちは！")
    assert isinstance(spans, list) and len(spans) >= 3
    langs = [s["lang"] for s in spans]
    assert "zh" in langs and "en" in langs and "ja" in langs
    for span in spans:
        assert isinstance(span["text"], str) and span["text"].strip() != ""
        assert isinstance(span["pauseAfterSec"], float)

    # 4. is_universal_ipa_string
    assert klatt.is_universal_ipa_string("/sɪk5 fɐn55/") is True
    assert klatt.is_universal_ipa_string("Hello world") is False

    # 5. extract_preset_input & extract_preset_display_sub
    assert klatt.extract_preset_input("  hello world  ") == "hello world"
    assert klatt.extract_preset_input(None) == ""
    assert klatt.extract_preset_display_sub(None) == ""

    zh_preset = {"text": "你好", "pinyin": "ni3 hao3", "lang": "zh"}
    assert klatt.extract_preset_input(zh_preset) == "ni3 hao3"
    zh_sub = klatt.extract_preset_display_sub(zh_preset)
    assert "nǐ" in zh_sub and "hǎo" in zh_sub

    ja_preset = {"kana": "こんにちは", "romaji": "konnichiwa", "lang": "ja"}
    assert klatt.extract_preset_input(ja_preset, "ja") == "こんにちは"
    assert klatt.extract_preset_display_sub(ja_preset, "ja") == "konnichiwa"

    ipa_preset = {"ipa": "/sɪk5 fɐn55/", "lang": "ipa"}
    assert klatt.extract_preset_input(ipa_preset, "ipa") == "/sɪk5 fɐn55/"
    assert klatt.extract_preset_display_sub(ipa_preset, "ipa") != ""


def test_canonical_export_manifest_parity() -> None:
    manifest_path = REPO_ROOT / "canonical-exports.json"
    assert manifest_path.exists(), f"Missing canonical export manifest at {manifest_path}"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    missing_funcs = [
        entry["python"]
        for entry in manifest["functions"]
        if not callable(getattr(klatt, entry["python"], None))
    ]
    assert missing_funcs == [], f"klatt_lf_synth missing canonical functions: {missing_funcs}"

    for const_entry in manifest["constants"]:
        name = const_entry["name"]
        assert hasattr(klatt, name), f"klatt_lf_synth missing canonical constant: {name}"
        val = getattr(klatt, name)
        if const_entry["type"] == "sequence":
            assert isinstance(val, tuple), f"{name} must be an immutable tuple, got {type(val)}"
            assert val == tuple(const_entry["value"]), f"{name} mismatch: {val!r}"
        else:
            assert val == pytest.approx(const_entry["value"]), f"{name} mismatch: {val!r}"


# ============================================================================
# Gate 7: 100% PyO3 Export Coverage, 1-D Buffer Guard, LazyPyDict Isolation & Adversarial FFI
# ============================================================================


def _make_minimal_smf_bytes(midi_note: int = 60, lyric: bytes = b"la") -> bytes:
    """Build a minimal valid Standard MIDI File (Type 0, 120 BPM, 1 vocal note)."""
    track_body = bytearray()
    # Set tempo = 500,000 us/beat (120 BPM)
    track_body.extend(b"\x00\xFF\x51\x03\x07\xA1\x20")
    # Lyric meta event
    track_body.extend(b"\x00\xFF\x05" + bytes([len(lyric)]) + lyric)
    # Note On (ch 0, vel 100)
    track_body.extend(bytes([0x00, 0x90, midi_note & 0x7F, 100]))
    # Delta 480 ticks (VLQ 0x83 0x60), Note Off
    track_body.extend(bytes([0x83, 0x60, 0x80, midi_note & 0x7F, 0]))
    # End of track
    track_body.extend(b"\x00\xFF\x2F\x00")
    header = b"MThd" + struct.pack(">IHHH", 6, 0, 1, 480)
    track = b"MTrk" + struct.pack(">I", len(track_body)) + bytes(track_body)
    return header + track


def test_complete_pyo3_export_surface_coverage() -> None:
    """Exercise all remaining PyO3 exports so 100% of wrap_pyfunction! symbols are covered."""
    # 1. compile_multilingual_utterance + synthesize_from_plan
    compiled = klatt.compile_multilingual_utterance("Hello world", lang="en", voice="female")
    assert isinstance(compiled, dict) and "plan" in compiled and "groundTruth" in compiled
    plan_res = klatt.synthesize_from_plan(compiled["plan"], sample_rate=24000)
    assert isinstance(plan_res, klatt.PlanSynthResult)
    assert len(plan_res.pcm) > 1000 and plan_res.sample_rate == 24000
    assert isinstance(plan_res.curves, dict) and "f0" in plan_res.curves
    assert "pcm" in plan_res.to_dict() and "PlanSynthResult" in repr(plan_res)

    # 2. ground_truth_to_tsv
    tsv = klatt.ground_truth_to_tsv(compiled["groundTruth"], tier="units")
    assert len(tsv.strip().splitlines()) >= 1

    # 3. Singing pitch, DSL, compiler, language detection, MIDI import & karaoke exporters
    assert klatt.midi_to_hz(69.0) == pytest.approx(440.0, abs=1e-6)
    assert klatt.hz_to_midi(440.0) == pytest.approx(69.0, abs=1e-6)
    assert klatt.parse_pitch_str_to_midi("A4") == pytest.approx(69.0, abs=1e-6)
    assert klatt.parse_pitch_str_to_midi("C4") == pytest.approx(60.0, abs=1e-6)

    dsl = "@bpm 100 @lang en @voice female\nC4/1 hello G4/1 world"
    parsed_score = klatt.parse_singing_dsl(dsl)
    assert isinstance(parsed_score, dict) and len(parsed_score["notes"]) >= 2
    assert klatt.detect_singing_language(dsl) == "en"
    assert klatt.detect_singing_language(parsed_score) == "en"
    assert klatt.detect_singing_language(parsed_score["notes"]) == "en"

    smf = _make_minimal_smf_bytes(60, b"la")
    imported = klatt.import_midi_vocal(smf)
    assert isinstance(imported, dict) and len(imported["notes"]) >= 1

    sing_res = klatt.sing(dsl, sample_rate=24000)
    lrc = klatt.singing_ground_truth_to_lrc(sing_res.ground_truth, title="Test")
    ass = klatt.singing_ground_truth_to_ass(sing_res.ground_truth, title="Test")
    assert "[00:" in lrc
    assert "[Script Info]" in ass and "Dialogue:" in ass

    # 4. Voice profiles, studio voiceprints & singing preset queries
    profiles = klatt.get_voice_profiles()
    assert isinstance(profiles, list) and len(profiles) == 6
    resolved = klatt.resolve_voice_profile("female_warm")
    assert isinstance(resolved, dict) and "f0Scale" in resolved
    vp_female = klatt.get_studio_voice_print("female")
    assert isinstance(vp_female, dict) and vp_female["id"] == "female"

    groups = klatt.get_singing_preset_groups()
    assert isinstance(groups, list) and len(groups) >= 1
    all_sing_presets = klatt.singing_presets()
    first_id = all_sing_presets[0]["id"]
    found_preset = klatt.get_singing_preset_by_id(first_id)
    assert isinstance(found_preset, dict) and found_preset["id"] == first_id
    assert klatt.get_singing_preset_by_id("__nonexistent_preset_id__") is None

    # 5. Japanese lexicon & dictionary runtime management exports
    klatt.clear_japanese_lexicon()
    assert klatt.has_japanese_lexicon() is False
    try:
        klatt.register_japanese_lexicon({"東京": "とうきょう", "新語": {"kana": "しんご", "accent": 1}})
        assert klatt.has_japanese_lexicon() is True
        ja_res = klatt.speak("東京と新語", lang="ja", sample_rate=24000)
        assert len(ja_res.pcm) > 1000
    finally:
        klatt.clear_japanese_lexicon()
        assert klatt.has_japanese_lexicon() is False

    assert isinstance(klatt.is_jpreprocess_enabled(), bool)
    assert isinstance(klatt.has_japanese_dict(), bool)
    # Invalid dictionary bytes/dir must raise ValueError cleanly without corrupting state
    with pytest.raises(ValueError):
        klatt.load_japanese_dict_bytes(b"not-a-valid-dict")
    with pytest.raises(ValueError):
        klatt.load_japanese_dict_dir("/nonexistent/klatt/jpreprocess/dict/path")
    # clear_japanese_dict is safe whether or not a runtime dictionary was loaded
    klatt.clear_japanese_dict()


def test_extract_f32_pcm_rejects_multidimensional_buffers() -> None:
    """Regression test: extract_f32_pcm must validate ndim == 1 and reject 0-D / 2-D buffers."""
    # Pure stdlib 2-D memoryview (runs even without numpy)
    mv_2d_f32 = memoryview(array("f", [0.1, 0.2, 0.3, 0.4])).cast("B").cast("f", (2, 2))
    with pytest.raises(ValueError, match="1-D"):
        klatt.AudioSamples(mv_2d_f32)
    with pytest.raises(ValueError, match="1-D"):
        klatt.encode_wav(mv_2d_f32, sample_rate=24000)
    with pytest.raises(ValueError, match="1-D"):
        klatt.extract_voice_print(mv_2d_f32, 24000)

    # 0-D scalar memoryview
    mv_0d_f32 = memoryview(array("f", [0.25])).cast("B").cast("f", ())
    with pytest.raises((TypeError, ValueError)):
        klatt.AudioSamples(mv_0d_f32)

    # 2-D u8 memoryview
    mv_2d_u8 = memoryview(bytearray(16)).cast("B", (2, 8))
    with pytest.raises(ValueError, match="1-D"):
        klatt.AudioSamples(mv_2d_u8)

    # 2-D NumPy arrays across float32, float64, int16, uint8
    np = pytest.importorskip("numpy")
    for dtype in (np.float32, np.float64, np.int16, np.uint8):
        arr_2d = np.zeros((2, 16), dtype=dtype)
        with pytest.raises(ValueError, match="1-D"):
            klatt.AudioSamples(arr_2d)
        with pytest.raises(ValueError, match="1-D"):
            klatt.encode_wav(arr_2d, sample_rate=24000)
        with pytest.raises(ValueError, match="1-D"):
            klatt.extract_voice_print(arr_2d, 24000)

    # 1-D stereo-sliced NumPy views must continue to work cleanly
    stereo = np.zeros((2, 32), dtype=np.float32)
    mono = klatt.AudioSamples(stereo[0])
    assert len(mono) == 32


def test_lazy_py_dict_and_list_mutation_isolation() -> None:
    """Regression test: mutating dicts/lists returned by result getters must not leak across reads."""
    res = klatt.speak("你好世界", lang="zh", voice="female", sample_rate=24000)

    meta1 = res.meta
    orig_voice = meta1["voice"]
    meta1["voice"] = "__CORRUPTED__"
    meta1["injected"] = 123
    meta2 = res.meta
    assert meta2["voice"] == orig_voice
    assert "injected" not in meta2

    gt1 = res.ground_truth
    orig_phone_count = len(gt1["phones"])
    assert orig_phone_count > 0
    gt1["phones"].clear()
    gt1["corrupted"] = True
    gt2 = res.ground_truth
    assert len(gt2["phones"]) == orig_phone_count
    assert "corrupted" not in gt2

    plan1 = res.plan
    orig_knot_count = len(plan1["knots"])
    plan1["knots"].clear()
    assert len(res.plan["knots"]) == orig_knot_count

    tokens1 = res.tokens
    orig_tok_len = len(tokens1)
    tokens1.append("__CORRUPTED__")
    assert len(res.tokens) == orig_tok_len

    curves1 = res.curves
    orig_f0_len = len(curves1["f0"])
    curves1["f0"].clear()
    curves1["extra"] = [1.0]
    curves2 = res.curves
    assert len(curves2["f0"]) == orig_f0_len
    assert "extra" not in curves2

    sing_res = klatt.sing("@bpm 100 @lang en\nC4/1 hello G4/1 world", sample_rate=24000)
    score1 = sing_res.score
    orig_notes_len = len(score1["notes"])
    score1["notes"].clear()
    assert len(sing_res.score["notes"]) == orig_notes_len


def test_negative_and_adversarial_ffi_inputs() -> None:
    """Verify clear Python exceptions on malformed/adversarial FFI arguments."""
    # AudioSamples constructor & indexing
    with pytest.raises(TypeError):
        klatt.AudioSamples("not-pcm-string")  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        klatt.AudioSamples(12345)  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="multiple of 4"):
        klatt.AudioSamples(b"\x00\x01\x02")
    s = klatt.AudioSamples([0.1, -0.2])
    with pytest.raises(IndexError):
        _ = s[5]
    with pytest.raises(IndexError):
        _ = s[-3]

    # Invalid WAV / MIDI bytes
    with pytest.raises(ValueError):
        klatt.decode_wav(b"not-a-wav")
    with pytest.raises(ValueError):
        klatt.import_midi_vocal(b"not-a-midi")

    # Non-string option keys
    with pytest.raises(TypeError, match="strings"):
        klatt.speak("hello", options={123: "bad"})  # type: ignore[dict-item]
    with pytest.raises(TypeError, match="strings"):
        klatt.register_japanese_lexicon({123: "かな"})  # type: ignore[dict-item]

    # Invalid pitch string
    with pytest.raises(ValueError):
        klatt.parse_pitch_str_to_midi("NOT_A_PITCH_XYZ")

    # Invalid voice_slice type / missing pcm
    with pytest.raises(TypeError):
        klatt.speak("hello", voice_slice="bad")  # type: ignore[arg-type]
    with pytest.raises(ValueError):
        klatt.speak("hello", voice_slice={"sample_rate": 24000})

    # Invalid synthesize_from_plan input
    with pytest.raises((TypeError, ValueError)):
        klatt.synthesize_from_plan({"knots": "not-a-list"})

    # Invalid ground_truth input
    with pytest.raises((TypeError, ValueError)):
        klatt.ground_truth_to_tsv({"syllables": "not-a-list"})
    with pytest.raises((TypeError, ValueError)):
        klatt.singing_ground_truth_to_lrc({"syllables": "not-a-list"})
    with pytest.raises((TypeError, ValueError)):
        klatt.singing_ground_truth_to_ass({"syllables": "not-a-list"})

    # Invalid sing_ensemble parts
    with pytest.raises((TypeError, ValueError)):
        klatt.sing_ensemble([])




