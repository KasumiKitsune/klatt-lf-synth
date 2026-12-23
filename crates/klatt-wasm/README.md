<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/KasumiKitsune/klatt-lf-synth/main/assets/logo-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/KasumiKitsune/klatt-lf-synth/main/assets/logo.svg" />
  <img alt="klatt-lf-synth logo" src="https://raw.githubusercontent.com/KasumiKitsune/klatt-lf-synth/main/assets/logo.svg" width="210" />
</picture>

# klatt-lf-synth

**Physical Vocal-Tract Speech & Singing Synthesizer**  
Pure-Rust core for Python (PyPI) and JavaScript/TypeScript (npm / WebAssembly)

<sub>基于物理声道模型的语音与歌唱合成器 —— 同一套 Rust 核心编译提供 Python 原生扩展与 JS/TS WebAssembly 包</sub>

<br />

[![Version](https://img.shields.io/badge/version-0.7.4-00d4ee?style=flat-square&labelColor=121a24)](https://github.com/KasumiKitsune/klatt-lf-synth/blob/main/Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-ff6b1a?style=flat-square&labelColor=121a24)](https://github.com/KasumiKitsune/klatt-lf-synth/blob/main/LICENSE)
[![Python: 3.11+ abi3](https://img.shields.io/badge/Python-3.11%2B%20abi3-3776AB?style=flat-square&labelColor=121a24&logo=python&logoColor=white)](https://github.com/KasumiKitsune/klatt-lf-synth/tree/main/crates/klatt-py)
[![WASM: ESM](https://img.shields.io/badge/WASM-Sync%20%26%20Streaming%20ESM-F7DF1E?style=flat-square&labelColor=121a24&logo=webassembly&logoColor=white)](https://github.com/KasumiKitsune/klatt-lf-synth/tree/main/crates/klatt-wasm)

<p>
  <a href="#overview">English</a> ·
  <a href="#概述">中文</a> ·
  <a href="#quick-start--快速上手">Quick Start</a> ·
  <a href="#singing-dsl-reference--歌唱乐谱-dsl-速查">Singing DSL</a> ·
  <a href="#workspace-layout--工作区模块">Architecture</a>
</p>

</div>

---

## Overview

`klatt-lf-synth` is a classical **parametric vocal-tract synthesizer** (Fant LF glottal source + 6-formant Klatt cascade/parallel filter) written in Rust. It compiles Mandarin, Japanese, English, and IPA text—or musical vocal scores—into explicit acoustic parameter tracks (`SynthesisPlan`) and exact phoneme/syllable timestamps (`GroundTruth`) *before* rendering audio.

Because it is a physical formant synthesizer rather than a neural TTS model, its voice sounds distinctly synthetic/parametric rather than photorealistically human. In return, you get:

- **No ML weights or runtime dependencies**: Published Python wheels (`Requires-Dist` empty) and npm packages ship self-contained binaries with no PyTorch, ONNX, FFmpeg, or eSpeak required. *(At the Cargo build level, crates use `serde`/`serde_json` and optional NLP dictionaries such as `jpreprocess`, `jieba-rs`, and `cmudict-fast`.)*
- **Deterministic output & exact alignment**: Every call can export `Float32` PCM together with `16/32-bit` `.wav`, Praat `.TextGrid`, and Audacity `.tsv` timestamps without post-hoc forced alignment.
- **Direct acoustic control**: Tune pitch contours, breathiness, pressed/belted tension, vocal growl, formant presets, or apply lightweight spectral/glottal coloring extracted from reference audio (`VoicePrint`).
- **Three targets from one codebase**:
  - **Python (`pip install klatt-lf-synth`)**: Prebuilt `abi3-py311` wheel, GIL released during synthesis, PEP 3118 `AudioSamples` buffer (`memoryview(res.pcm)` or zero-copy `np.asarray(res.pcm)`).
  - **JavaScript / TypeScript (`npm install klatt-lf-synth`)**: Ships both a synchronous Base64-inlined entry (`klatt-lf-synth`, no `await init()`) and a streaming external-`.wasm` entry (`klatt-lf-synth/wasm`, `klatt-lf-synth/browser-wasm`).
  - **Rust (`crates/klatt-core`)**: Embeddable workspace crates with compact built-in lexicons and optional full-NLP feature flags.

---

## 概述

`klatt-lf-synth` 是一个用 Rust 实现的**经典参数化物理声道合成器**（Fant LF 声门源 + 六共振峰 Klatt 级联/并联声道滤波器），支持中、日、英、通用 IPA 朗读以及多语种歌唱合成。它先将文本或乐谱确定性地编译为显式声学参数轨迹（`SynthesisPlan`）和精确的音素/音节时间戳（`GroundTruth`），再合成音频。

与神经网络 TTS 不同，物理共振峰合成的声音带有清晰的合成器/参数化质感，不追求以假乱真的真人拟真度，但在以下场景优势明显：

- **无需模型权重与外部运行时**：发布后的 Python Wheel（无 `Requires-Dist` 依赖）和 npm 包开箱即用，不依赖 PyTorch、ONNX、FFmpeg 或 eSpeak。（Rust 源码编译层依赖 `serde`/`serde_json`，并可选启用 `jpreprocess`/`jieba-rs`/`cmudict-fast` 等分词与读音库。）
- **确定性输出与原生对齐**：单次调用即可同步导出 `Float32` PCM、`16/32-bit` `.wav`、Praat `.TextGrid` 和 Audacity `.tsv` 时间轴，无需事后强制对齐。
- **直接控制物理发声参数**：可细粒度调节音高曲线、气声、声带紧张度、嘶吼感与唱法，或从参考音频提取轻量声学特征（`VoicePrint`，含基频中位数、声门残差与 64 阶频谱着色 FIR）来微调音色质感。
- **三端统一**：
  - **Python（`pip install klatt-lf-synth`）**：预编译 `abi3-py311` Wheel，合成期间释放 GIL 支持多线程并行，返回支持 PEP 3118 的 `AudioSamples` 缓冲（标准库 `memoryview` 与 `np.asarray` 均可零拷贝读取）。
  - **JS / TS（`npm install klatt-lf-synth`）**：同时提供单文件同步入口（`klatt-lf-synth`，无需 `await init()`）与独立 `.wasm` 流式入口（`klatt-lf-synth/wasm`、`klatt-lf-synth/browser-wasm`）。
  - **Rust（`crates/klatt-core`）**：默认内置精简词典 + 规则回退，亦可通过 Cargo features 启用完整 NLP 词库。

> 下方快速上手、歌唱 DSL 速查与参数注意事项为中英共用文档。

---

## Quick Start / 快速上手

### Python

```bash
pip install klatt-lf-synth
```

```python
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import klatt_lf_synth as klatt

# 1. Multilingual & code-switched speech -> Float32 AudioSamples buffer
res = klatt.speak(
    "今天测试一下 Rust 语音合成，Hello world，日本語も大丈夫です。",
    voice="female_warm",
    sample_rate=24000,
)
mv = memoryview(res.pcm)          # stdlib PEP 3118 float32 view (mv.format == "f")
# import numpy as np
# pcm = np.asarray(res.pcm)       # shares the same Rust buffer without copying

# 2. Export WAV + Praat .TextGrid + Audacity .tsv together
bundle = klatt.speak_to_wav(
    "Hello world, nice to meet you.",
    voice="male_bright",
    sample_rate=24000,
    bit_depth=16,
)
Path("hello.wav").write_bytes(bundle.wav)
Path("hello.TextGrid").write_text(bundle.text_grid, encoding="utf-8")
Path("hello.tsv").write_text(bundle.tsv, encoding="utf-8")

# 3. Singing synthesis with Jianpu notation
song = klatt.sing_to_wav(
    """
    @bpm 86 @lang zh @voice female @style ballad @tonemode ornamental @key D4
    3/1 好  3/0.5 一  5/0.5 朵  6/0.5 美  1'/0.5 丽  1'/0.5 的  6/0.5 -  |  5/1 茉  5/0.5 莉  6/0.5 -  5/2 花
    """,
    sample_rate=24000,
)
Path("molihua.wav").write_bytes(song.wav)

# 4. Extract lightweight VoicePrint (median F0, glottal residual, 64-tap spectral EQ)
vp = klatt.extract_voice_print(res.pcm, res.sample_rate, id="ref_speaker")
tinted = klatt.speak("应用提取的声学特征微调音色。", voice_print=vp, sample_rate=24000)

# 5. Parallel synthesis across threads (GIL is released inside Rust)
phrases = ["你好世界", "Physical vocal tract synthesis", "こんにちは世界", "/sɪk5 fɐn55/"]
with ThreadPoolExecutor(max_workers=4) as pool:
    outputs = list(pool.map(klatt.speak, phrases))
```

### JavaScript / TypeScript

```bash
npm install klatt-lf-synth
```

Choose the entry point that fits your runtime:

| Subpath | Size / Loading | Best For |
| :--- | :--- | :--- |
| `klatt-lf-synth` / `klatt-lf-synth/browser` | Base64-inlined (~3.6 MB JS), lazy `initSync()`, no `await init()` | Node.js, CLI scripts, quick prototyping, zero bundler config |
| `klatt-lf-synth/wasm` / `klatt-lf-synth/browser-wasm` | ~64 KB JS wrapper + standalone `klatt_lf_synth.wasm` via `await init()` | Production web apps (Vite, Webpack, Next.js, Workers) |

```ts
import { writeFileSync } from 'node:fs';
import {
  speak,
  synthesizeToWav,
  synthesizeIpaToWav,
  singToWav,
  extractVoicePrint,
  getSingingPresets,
} from 'klatt-lf-synth';

// 1. Synchronous speech -> Float32Array PCM
const res = speak('春江潮水连海平，Hello world，日本語のテスト。', {
  voice: 'female',
  sampleRate: 24000,
});
console.log(res.pcm instanceof Float32Array, res.duration, res.meta.syllableCount);

// 2. WAV (Uint8Array) + Praat .TextGrid + .tsv alignment
const { wav, textGrid, tsv } = synthesizeToWav(
  'Hello world, nice to meet you.',
  { voice: 'male_bright', sampleRate: 24000, bitDepth: 16 }
);
writeFileSync('utterance.wav', wav);
writeFileSync('utterance.TextGrid', textGrid, 'utf8');
writeFileSync('utterance.tsv', tsv, 'utf8');

// 3. Direct Tonal IPA (e.g. Cantonese with checked entering tones)
const yue = synthesizeIpaToWav('/sɪk5 fɐn55 | nei23 hou35/', {
  voice: 'male',
  sampleRate: 24000,
});
writeFileSync('cantonese.wav', yue.wav);

// 4. Singing synthesis (inline DSL or built-in public-domain presets)
const preset = getSingingPresets('zh')[0];
const song = singToWav(preset.dsl, { sampleRate: 24000 });
writeFileSync('song.wav', song.wav);

// 5. Lightweight VoicePrint timbre tinting
const vp = extractVoicePrint(res.pcm, res.sampleRate, { id: 'ref_voice' });
const tinted = speak('Synthesized with extracted glottal residual and cavity EQ.', {
  voicePrint: vp,
  sampleRate: 24000,
});
```

Streaming external `.wasm` in browsers / Vite (keeps Base64 out of JS bundles):

```ts
import { init, synthesizeAsync, playPcm } from 'klatt-lf-synth/browser-wasm';
// Or pass an explicit asset URL:
// import wasmUrl from 'klatt-lf-synth/klatt_lf_synth.wasm?url';
// await init(wasmUrl);

await init(); // auto-resolves ./klatt_lf_synth.wasm via import.meta.url
const res = await synthesizeAsync('Streaming WASM synthesis.', { voice: 'female' });
await playPcm(res.pcm, res.sampleRate);
```

---

## Singing DSL Reference / 歌唱乐谱 DSL 速查

| Directive / Syntax | Example | Meaning |
| :--- | :--- | :--- |
| `@bpm` / `@rit` / `@accel` | `@bpm 138`, `@rit 138->94 /4`, `@accel 90->130 /4` | Base BPM or linear tempo ramp over `/beats` (exact duration $\Delta t = 60\Delta b \ln(b_2/b_1)/(b_2-b_1)$). |
| `@lang` | `zh` \| `ja` \| `en` \| `ipa` \| `auto` | Default lyric language (override per note with `[lang=...]`). |
| `@voice` | `female` \| `female_warm` \| `female_bright` \| `male` \| `male_bright` \| `male_deep` | One of the 6 preset voice profiles. |
| `@style` | `pop` \| `ballad` \| `classical` \| `anime` \| `opera` \| `breathy_ballad` \| `rock_belt` \| `choir` | Vocal style (`opera` enables the Singer's Formant Cluster up to `A5`; `rock_belt` uses pressed chest-mix). |
| `@key` / `@tonemode` | `@key D4`, `@tonemode ornamental` | Jianpu tonic (`1 = Do`) and Mandarin tone behavior (`neutral` vs. `ornamental` *yī zì xíng qiāng*). |
| `@leadsilence` / `@tailsilence` | `@leadsilence 0 @tailsilence 0.15` | Trim leading/trailing silence (use `0` lead silence when syncing to a DAW or backing track). |
| `Pitch/Beats Lyric` | `G4/1.5 star`, `5,/1 红`, `1'/0.5 丽` | Scientific pitch or Jianpu degree (`'` octave up, `,` octave down) + beat length + lyric. |
| Pitch Ornaments | `(F4)G4/1 さ`, `E4-30c/1 く`, `G4/1[shakuri]`, `A4/1[kobushi,falloff]`, `C5/1[doit,bend=-25]` | Leading `(GracePitch)` grace note, `±NNc` cent bend, and bracket ornaments (`shakuri`, `scoop`, `kobushi`, `falloff`, `doit`, `bend=...`). |
| Per-Note Attributes `[...]` | `G4/1[dyn=0.92,lang=zh,register=belt,breathiness=0.15,tension=0.25,growl=0.22]` | Inline overrides inside `[...]`: `dyn`, `lang`, `register` (`chest`/`mix`/`head`/`falsetto`/`belt`), `breathiness`, `tension`, `growl`, `portamento`, `legato`/`staccato`, `sigh`. |
| Suffix Flags `~` / `^` | `G4/1~ 花`, `A4/1^ 叹`, `0/0.5^` | Trailing token/lyric suffixes (outside `[...]`): `~` enables portamento; `^` adds a sigh release on pitched notes or inhalation breath on rests. |
| `+` / `-` / `0/0.5 br` | `C4/1 Twinkle C4/1 +`, `5/1 莉 6/0.5 -`, `0/0.5 br` | `+` continues multi-syllable/multi-mora words (English & Japanese Kanji); `-` ties a sustained vowel (melisma); `0/0.5 br` inserts an audible breath. |

### Sign Convention Warning: `tension` vs. `rd_bias` / 关键符号约定

> **Do not flip these signs / 注意两者符号方向相反：** `tension` and `rd_bias` move vocal adduction in **opposite** directions.

| Parameter | Scope / Range | Pressed / Belted / Bright (发紧/强混/明亮) | Relaxed / Soft / Breathy (放松/轻柔/气声) | Practical Guidance |
| :--- | :--- | :--- | :--- | :--- |
| **`tension`** (`SingingNote`, `VocalAutomation`, `[tension=...]`) | `[-1.0, +1.0]` | **`> 0`** (e.g. `+0.16..+0.30` for `rock_belt`) | **`< 0`** (e.g. `-0.18` for `breathy_ballad`) | Pair with `growl` (`0.15..0.35`) for rock grit without harsh distortion. |
| **`rd_bias`** (`VocalScore`, `SingOptions`) | global LF `Rd` offset | **`< 0`** (e.g. `-0.02` bright belt) | **`> 0`** (e.g. `+0.04..+0.05` intimate ballad) | Stay within **`[-0.03, +0.05]`**; values `< -0.10` tend to sound squeezed/metallic. |

### Advanced Singing & Rust API Notes / 进阶歌唱与 Rust 要点

```python
from pathlib import Path
import klatt_lf_synth as klatt

# 1. Ornaments, @rit tempo ramp, and continuous VocalAutomation lanes
score = klatt.parse_singing_dsl("""
@bpm 138 @lang ja @voice female_bright @style rock_belt @key D4 @leadsilence 0
(F#4)G4/0.5[shakuri,tension=0.25,growl=0.22] 誰  A4/0.5 +  B4/1[kobushi] がため
@rit 138->94 /4
A4/2[falloff] 夜  G4/2 へ
""")
score["automation"] = {
    "dynamics": {"points": [
        {"beat": 0.0, "value": 0.55, "interp": "cubic"},
        {"beat": 2.0, "value": 1.00, "interp": "cubic"},
        {"beat": 4.0, "value": 0.62, "interp": "cubic"},
    ]},
    "tension": {"points": [{"beat": 0.0, "value": 0.25}]},   # >0 = pressed/belted
    "growl": {"points": [{"beat": 1.0, "value": 0.26}, {"beat": 2.0, "value": 0.0}]},
}

# 2. Stereo Auto-Double-Track (ADT) & multi-voice ensemble
adt = klatt.sing_auto_double_track(score, sample_rate=44100, copies=2, spread_pan=0.62, detune_cents=7.0)
stereo_wav = klatt.encode_wav_stereo(adt.pcm_left, adt.pcm_right, sample_rate=44100)

choir = klatt.sing_ensemble([
    {"score": score, "voice": "female_bright", "style": "choir", "pan": -0.55, "gainDb": -3.0},
    {"score": score, "voice": "male",          "style": "choir", "pan": +0.55, "gainDb": -4.0},
], sample_rate=44100)

# 3. MIDI vocal import & LRC/ASS karaoke export
midi_score = klatt.import_midi_vocal(Path("vocal.mid").read_bytes(), default_lang="ja", default_style="opera")
solo = klatt.sing(score, sample_rate=44100, clear_noise_floor=True)
lrc = klatt.singing_ground_truth_to_lrc(solo.ground_truth, title="Song", enhanced_word_tags=True)
ass = klatt.singing_ground_truth_to_ass(solo.ground_truth, title="Song")
```

```rust
// Useful Rust API notes (klatt-core / klatt-singing):
// 1) `parse_singing_dsl` takes 3 arguments:
//    parse_singing_dsl(&dsl, None, None)?
// 2) Inspect Japanese Kanji mora counts to see how many `+` continuation slots a word needs:
let preview = klatt_core::preview_japanese_singing_moras("愛しい 君 と 花 も 月 も");
//    -> preview[3] = 花 { moras_romaji: ["ha", "na"], slot_count: 2, plus_slots_needed: 1 }
// 3) Export quantized MIDI tempo events to stay tightly synced with `@rit`/`@accel` ramps:
let tm = klatt_core::TempoMapResolver::new(138.0, score.tempo_map.as_deref());
let midi_tempo_events: Vec<(f64, u32)> = tm.to_midi_tempo_events(total_beats, 4);
// 4) Optional NLP dictionaries for higher Kanji / Hanzi / English OOV accuracy in Rust builds:
//    cargo test -p klatt-core --features "ja-jpreprocess-embedded,zh-jieba,en-cmudict-full" --release
```

---

## Built-in Singing Presets & Examples / 内置公版歌唱预设与综合示例

`klatt-singing` ships **10 globally public-domain singing presets** across 4 groups (`singing_presets()` / `get_singing_presets(lang)`), covering all 6 voices and 7 singing styles (`ballad`, `breathy_ballad`, `rock_belt`, `classical`, `opera`, `anime`, `choir`) with P2 ornaments, `@rit` tempo ramps, and dynamic contours:

- **Mandarin (`zh`)**: `zh_molihua` (《茉莉花》), `zh_songbie` (《送别》), `zh_manjianghong` (《满江红·怒发冲冠》)
- **Japanese (`ja`)**: `ja_sakura` (《さくらさくら》), `ja_kojo_no_tsuki` (《荒城の月》), `ja_haru_no_ogawa` (《春の小川》)
- **English (`en`)**: `en_amazing_grace` (*Amazing Grace*), `en_scarborough_fair` (*Scarborough Fair*), `en_auld_lang_syne` (*Auld Lang Syne*)
- **Cantonese / Universal IPA (`yue` / `ipa`)**: `yue_jyut_gwong_gwong` (《月光光》)

### Desktop GUI Studio / 桌面端 GUI 工作站（Shiroko Vox）

See [`examples/shiroko-vox/`](https://github.com/KasumiKitsune/klatt-lf-synth/tree/main/examples/shiroko-vox/) for **Shiroko Vox** — the Tauri v2 + React + TypeScript desktop GUI for `klatt-lf-synth`, featuring multilingual speech synthesis, a multi-voice choir piano roll, IPA/X-SAMPA workshop, VoicePrint analysis, SynthesisPlan lab, and live Python/TypeScript code export. Build from source in `examples/shiroko-vox/` or download prebuilt desktop releases and the Windows x64 portable archive [`shiroko-vox-v0.1.2-win64-portable.zip`](https://github.com/KasumiKitsune/klatt-lf-synth/releases/download/shiroko-vox-v0.1.2/shiroko-vox-v0.1.2-win64-portable.zip) from [GitHub Releases (`shiroko-vox-v0.1.2`)](https://github.com/KasumiKitsune/klatt-lf-synth/releases/tag/shiroko-vox-v0.1.2) (requires Microsoft Edge WebView2 Runtime on Windows).

### Python Theater Showcase / 中文对口相声与戏腔示例

See [`examples/xiangsheng_theater/`](https://github.com/KasumiKitsune/klatt-lf-synth/tree/main/examples/xiangsheng_theater/) for 《共振峰里说相声》 — a full Python crosstalk & Peking-opera showcase demonstrating syllable-level `groundTruth.syllables` prosody sculpting, accelerating *guankou* (《报菜名》), multi-voice character switching, and optional FluidSynth acoustic backing (`python3 examples/xiangsheng_theater/make_xiangsheng_natural.py --voice-only`).

---

## Workspace Layout / 工作区模块

| Crate | Responsibility / 核心职责 |
| :--- | :--- |
| `crates/klatt-types` | Shared types (`SynthesisPlan`, `VoicePrint`, `GroundTruth`, `SingingGroundTruth`), 6 preset `VOICE_PROFILES`, deterministic `MulberryPrng`, and `.wav` / `.TextGrid` / `.tsv` writers. |
| `crates/klatt-dsp` | `4x`-oversampled Fant LF glottal source (`89 × 2048` LUT), GCI-locked $H_3\dots H_{28}$ mucosal residual, $1/f$ laryngeal micro-flutter, 6-formant normal-form Klatt cascade/parallel tract, 64-tap cavity FIR, 6 built-in `STUDIO_VOICE_PRINTS`, and LPC + cepstrum `extract_voice_print()`. |
| `crates/klatt-mandarin` | Built-in `8,500`-Hanzi & `3,060`-phrase polyphone lexicon (`381` neutral-tone words, `2,709` Trad→Simp pairs), T3 & *yi/bu* tone sandhi, Erhua coalescence, and PENTA pitch carryover. |
| `crates/klatt-japanese` | Kana/Romaji/Kanji parser, 4-way moraic nasal `ん` assimilation, geminate `っ`, alveolar tap `[ɾ]`, high-vowel devoicing (`[i̥, ɯ̥]`), and Fujisaki pitch-accent contours. |
| `crates/klatt-english` | `1,249`-word curated lexicon + embedded `24,500`-word compact CMUdict + morphological G2P fallback, ARPAbet/`/IPA/` pass-through, cross-word linking/flapping, and ToBI prosody. |
| `crates/klatt-ipa` | Tonal IPA & X-SAMPA frontend: `37` vowels, `111` consonants, 4-way stop VOT, Cantonese/Wu/Min checked codas (`[-p̚, -t̚, -k̚, -ʔ]`), Sinological extensions (`ɿ, ʅ, ʮ, ʯ`), and qTA 5-level tone contours. |
| `crates/klatt-singing` | Multilingual singing frontend (Slash-DSL, Jianpu, MML, JSON `VocalScore`, SMF MIDI import), 8 singing styles, `VocalAutomation`, stereo ADT/ensemble, `.lrc`/`.ass` export, and 10 globally public-domain presets (`zh` / `ja` / `en` / Cantonese `ipa`). |
| `crates/klatt-core` | Unified speech/IPA/singing API, automatic language detection (`zh`/`ja`/`en`/IPA), inline code-switching stitching, and `VoicePrint` application. |
| `crates/klatt-py` | PyO3 `abi3-py311` Python extension (`AudioSamples` PEP 3118 buffer, GIL-free synthesis, `.pyi` stubs; default build enables `ja-jpreprocess`, `zh-jieba`, `en-cmudict-full`). |
| `crates/klatt-wasm` | `wasm-bindgen` + `wasm-opt -Oz` npm package with both Base64-inlined sync ESM (`dist/index.js`) and streaming external-`.wasm` ESM (`dist/wasm.js`, `dist/browser-wasm.js`). |

---

## Reference Benchmarks & Limits / 参考基准与限制

*(Measured locally on native Rust `--release` builds; actual speed varies by CPU, and WASM runs slower than native.)*

| Metric | Reference Value | Notes |
| :--- | :--- | :--- |
| Native synthesis throughput | `~70x` real-time (`24 kHz`) | Includes `4x` LF glottal oversampling, 6-formant Klatt tract, and 64-tap cavity FIR. |
| Sustained synthetic vowel HNR | `38–42 dB` | Indicates low aliasing and low noise floor on steady-state parametric vowels (not a human naturalness score). |
| `extract_voice_print()` (5 s clip) | `~0.6 ms` | LPC inverse filtering + 1024-point FFT real-cepstrum extraction. |
| Oversampling scratch buffer | `< 130 KB` fixed | `4096`-sample overlap-save decimation; output PCM still scales linearly with duration (up to `MAX_SPEECH_DURATION_SEC = 600.0` / `MAX_SING_DURATION_SEC = 600.0`). |

---

## Building & Testing from Source / 源码构建与测试

```bash
# 1. Pure-Rust workspace tests
cargo test --workspace --exclude klatt-py --release

# 2. Build & test Python abi3 wheel (crates/klatt-py)
cd crates/klatt-py
maturin build --release --out ../../dist_pypi
pip install --force-reinstall ../../dist_pypi/klatt_lf_synth-*.whl
pytest tests/

# 3. Build & test WASM npm package (crates/klatt-wasm)
cd ../klatt-wasm
npm run build   # cargo wasm-release -> wasm-bindgen -> wasm-opt -Oz -> dist/ -> npm pack
npm test        # node --test ./test/*.test.mjs
```

## License

[MIT](https://github.com/KasumiKitsune/klatt-lf-synth/blob/main/LICENSE) © 2026 klatt-lf-synth contributors
