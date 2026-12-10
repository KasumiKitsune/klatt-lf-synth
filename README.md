<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/logo-dark.png" />
  <source media="(prefers-color-scheme: light)" srcset="./assets/logo.png" />
  <img alt="klatt-lf-synth logo" src="./assets/logo.png" width="210" />
</picture>

# klatt-lf-synth

**Zero-Dependency Physical Vocal-Tract Speech & Singing Synthesizer**  
Unified Pure-Rust Monorepo for Python (PyPI) & JavaScript/TypeScript (npm / WASM)

<sub>零第三方依赖物理声道语音与歌唱合成器 —— 纯 Rust 统一单仓驱动 Python 零拷贝原生扩展与 JS/TS 双轨交付 WebAssembly 包</sub>

<br />

[![Version](https://img.shields.io/badge/version-0.7.1-00d4ee?style=flat-square&labelColor=121a24)](./Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-ff6b1a?style=flat-square&labelColor=121a24)](./LICENSE)
[![Python: 3.11+ abi3](https://img.shields.io/badge/Python-3.11%2B%20abi3-3776AB?style=flat-square&labelColor=121a24&logo=python&logoColor=white)](./crates/klatt-py)
[![JavaScript: Single-File Sync ESM](https://img.shields.io/badge/WASM-Zero--Dep%20Sync%20ESM-F7DF1E?style=flat-square&labelColor=121a24&logo=webassembly&logoColor=white)](./crates/klatt-wasm)

<p>
  <a href="#english"><strong>English</strong></a>
  &nbsp;&nbsp;·&nbsp;&nbsp;
  <a href="#中文说明"><strong>中文说明</strong></a>
</p>

</div>

## English

`klatt-lf-synth` v0.7.1 unifies the entire physical vocal-tract speech and singing synthesis stack into a **single zero-third-party-dependency Rust workspace (`klatt-core`)**, simultaneously targeting:

1. **Python (`pip install klatt-lf-synth` — `crates/klatt-py`)**: Prebuilt `abi3-py311` native Wheel with **zero `Requires-Dist` runtime dependencies**, **GIL-free multi-threaded synthesis**, and a **PEP 3118 zero-copy `AudioSamples` buffer** (`memoryview(res.pcm)` in the standard library and zero-copy `np.asarray(res.pcm)` in NumPy sharing the exact same memory address).
2. **JavaScript / TypeScript (`npm install klatt-lf-synth` — `crates/klatt-wasm`)**: Dual-delivery zero-dependency ESM package offering BOTH:
   - **Zero-await synchronous single-file ESM (`klatt-lf-synth` & `klatt-lf-synth/browser`)**: Base64-inlined `wasm-opt -Oz` WebAssembly with lazy `initSync()`—no `await init()`, no bundler WASM plugins, works out-of-the-box in Node.js, Browsers, Vite, Next.js, Deno, and Bun.
   - **Zero-Base64 external-`.wasm` streaming ESM (`klatt-lf-synth/wasm`, `klatt-lf-synth/browser-wasm`, `klatt-lf-synth/klatt_lf_synth.wasm`)**: Loads the standalone `.wasm` binary via `await init()` / `WebAssembly.instantiateStreaming` (or `initSync({ module })`) so web bundles never inline Base64 payloads in JS.

Unlike black-box neural TTS/SVS models whose frame alignments must be estimated post-hoc, `klatt-lf-synth` compiles every spoken utterance or musical vocal score into explicit biomechanical control knots (`SynthesisPlan`) and **gapless millisecond-accurate `GroundTruth` timelines** (`0 .. duration`) before rendering audio through a `4x`-oversampled Fant LF glottal source, GCI-locked mucosal contact harmonics, 64-tap minimum-phase cavity FIR (`VoicePrint`), and normal-form complex-pole Klatt cascade/parallel vocal tract. Every synthesis call exports directly to **`Float32` PCM**, **16/32-bit RIFF `.wav`**, **Praat `.TextGrid`**, and **Audacity/alignment `.tsv`**.

### Unified Monorepo Architecture

```text
                       ┌────────────────────────────────────────────────────────┐
                       │                 crates/klatt-types                     │
                       │  SynthesisPlan · 6 VoiceProfiles · MulberryPrng        │
                       │  Gapless GroundTruth · RIFF WAV / TextGrid / TSV       │
                       └───────────┬────────────────────────────────┬───────────┘
                                   │                                │
         ┌─────────────────────────┴────────────────────────┐       │
         │         4 Zero-Dep Phonetics Frontends           │       │
         │  • klatt-mandarin (4,158 Hanzi · 558 Polyphones) │       │
         │  • klatt-japanese (Mora · Devoicing · Fujisaki)  │       │
         │  • klatt-english  (1,249 Lexicon · G2P · ToBI)   │       │
         │  • klatt-ipa      (Tonal IPA · X-SAMPA · qTA)    │       │
         └────────────┬─────────────────────────┬───────────┘       │
                      │                         │                   ▼
                      │                         │      ┌────────────────────────┐
                      │                         ├─────►│    crates/klatt-dsp    │
                      │                         │      │  4x Fant LF + GCI LUT  │
                      │                         ▼      │  Normal-Form Resonator │
                      │            ┌──────────────────┐│  64-Tap Cavity FIR     │
                      │            │  klatt-singing   ││  <1 ms VoicePrint LPC  │
                      │            │  Jianpu/Sci/MML  │└────────────┬───────────┘
                      │            │  Saitou 2nd-Ord  │             │
                      │            │  P-Center & SVS  │             │
                      │            └────────┬─────────┘             │
                      ▼                     ▼                       ▼
         ┌──────────────────────────────────────────────────────────────────────┐
         │                          crates/klatt-core                           │
         │   5-Tier Language Auto-Detection · Inline Code-Switching Stitcher    │
         │   speak / synthesize · speak_to_wav · synthesize_ipa · sing          │
         └──────────────────────┬───────────────────────────┬───────────────────┘
                                │                           │
                                ▼                           ▼
         ┌──────────────────────────────────┐ ┌─────────────────────────────────┐
         │         crates/klatt-py          │ │        crates/klatt-wasm        │
         │  PyO3 abi3-py311 Zero-Dep Wheel  │ │  wasm-bindgen + wasm-opt -Oz    │
         │  PEP 3118 Zero-Copy AudioSamples │ │  Base64 initSync Single-File JS │
         │  GIL-Free Multi-Thread Synthesis │ │  Float32Array + Strict .d.ts    │
         └──────────────────────────────────┘ └─────────────────────────────────┘
```

| Crate | Responsibility |
| :--- | :--- |
| `crates/klatt-types` | Shared data contracts (`SynthesisPlan`, `VoicePrint`, `GroundTruth`, `SingingGroundTruth`), 6 physiological `VOICE_PROFILES`, deterministic `MulberryPrng`, and 16/32-bit `.wav` / Praat `.TextGrid` / `.tsv` serializers. |
| `crates/klatt-dsp` | `4x`-oversampled Fant LF glottal source (`65 x 2048` LUT), GCI-locked $H_3\dots H_{28}$ mucosal residual, $C^\infty$ $1/f$ laryngeal micro-flutter, normal-form complex-pole Klatt cascade/parallel vocal tract, dipole consonant bursts, 64-tap minimum-phase cavity FIR, 6 frozen `STUDIO_VOICE_PRINTS`, and sub-millisecond LPC + real-cepstrum `extract_voice_print()`. |
| `crates/klatt-mandarin` | Zero-dependency 4,158-character Hanzi & 558-phrase polyphone lexicon, T3 & *yi/bu* tone sandhi, lexical neutral tone, Erhua coalescence, PENTA pitch carryover, and subglottal breath-group arches. |
| `crates/klatt-japanese` | Kana/Romaji/Tokyo-Kanji parser, 4-way moraic nasal `ん` assimilation, geminate `っ`, `~21 ms` alveolar tap `[ɾ]`, labiodental `[v]`, high-vowel devoicing (`[i̥, ɯ̥]`), and critically damped Fujisaki pitch-accent contours. |
| `crates/klatt-english` | 1,249-word American English lexicon + morphological G2P fallback, direct ARPAbet & `/IPA/` pass-through, cross-word C+V linking & alveolar flapping (`[ɾ]`), 4-way stop release/unreleased rules, and Pierrehumbert/ToBI prosody. |
| `crates/klatt-ipa` | Universal Tonal IPA & X-SAMPA direct frontend supporting 36 vowels, 74 consonants, 4-way laryngeal VOT (`[p, pʰ, b, bʱ]`), Cantonese/Wu/Min unreleased checked codas (`[-p̚, -t̚, -k̚, -ʔ]`), Sinological extensions (`ɿ, ʅ, ʮ, ʯ`), SSP+MOP syllabification, and causal 2nd-order qTA 5-level Chao tone contours. |
| `crates/klatt-singing` | Multilingual (`zh` / `ja` / `en` / `ipa`) physical Singing Voice Synthesis: Slash-DSL, Jianpu (`@key`), MML, JSON `VocalScore`, and SMF MIDI (`import_midi_vocal`) parsers; 8 vocal styles (`pop`, `ballad`, `classical`, `anime`, `opera`, `breathy_ballad`, `rock_belt`, `choir`); continuous `VocalAutomation` lanes & `TempoCurve::Linear` `@rit`/`@accel`; inline pitch ornaments (`[shakuri]`, `[kobushi]`, `[falloff]`, `[doit]`, `(F4)G4/1`, `E4-30c/1`); stereo `sing_ensemble` & `sing_auto_double_track`; enhanced `.lrc` & `.ass` karaoke export; 11 public-domain presets. |
| `crates/klatt-core` | Unified facade combining automatic language detection, cross-language + inline `/IPA/` code-switching trajectory stitching, speaker `VoicePrint` adaptation, and one-call speech/IPA/singing synthesis. |
| `crates/klatt-py` | PyO3 `abi3-py311` Python extension exposing `AudioSamples` (PEP 3118 zero-copy buffer), `speak`, `sing`, `extract_voice_print`, and complete `.pyi` type stubs with zero external Python dependencies. |
| `crates/klatt-wasm` | `wasm-bindgen` + Binaryen `wasm-opt -Oz` dual-delivery ESM npm package (`dist/index.js` single-file sync + `dist/wasm.js` / `dist/browser-wasm.js` + standalone `dist/klatt_lf_synth.wasm`). |

### Quick Start — Python (`klatt-lf-synth`)

```bash
pip install klatt-lf-synth
```

```python
from pathlib import Path
import klatt_lf_synth as klatt

# 1) Zero-dependency multilingual & inline code-switched speech synthesis
res = klatt.speak(
    "我今天用 Rust 写了一个超轻量的 TTS engine，日本語のテストも 100% pass しました！",
    voice="female_warm",
    sample_rate=24000,
)

# Works with Python stdlib memoryview (zero external packages required!)
mv = memoryview(res.pcm)
assert mv.format == "f" and len(mv) == len(res.pcm)

# Optional: Zero-copy NumPy float32 view sharing the exact Rust allocation
import numpy as np
pcm_f32 = np.asarray(res.pcm)  # dtype=float32, zero-copy!

# 2) One-call WAV + Praat .TextGrid + Audacity .tsv ground-truth export
bundle = klatt.speak_to_wav(
    "Hello world, nice to meet you.",
    voice="male_bright",
    sample_rate=24000,
    bit_depth=16,
)
Path("hello.wav").write_bytes(bundle.wav)
Path("hello.TextGrid").write_text(bundle.text_grid, encoding="utf-8")
Path("hello.tsv").write_text(bundle.tsv, encoding="utf-8")

# 3) Physical Singing Voice Synthesis (Jianpu DSL or structured score dict)
song = klatt.sing_to_wav(
    """
    @bpm 86 @lang zh @voice female @style ballad @tonemode ornamental @key D4
    3/1 好  3/0.5 一  5/0.5 朵  6/0.5 美  1'/0.5 丽  1'/0.5 的  6/0.5 -  |  5/1 茉  5/0.5 莉  6/0.5 -  5/2 花
    """,
    sample_rate=24000,
)
Path("molihua.wav").write_bytes(song.wav)

# 4) Sub-millisecond VoicePrint extraction & speaker timbre cloning
vp = klatt.extract_voice_print(res.pcm, res.sample_rate, id="custom_speaker")
cloned = klatt.speak("这是实时提取声学声纹后的合成语音。", voice_print=vp, sample_rate=24000)
```

### Quick Start — JavaScript / TypeScript (`klatt-lf-synth`)

```bash
npm install klatt-lf-synth
```

No `await init()`, no `vite-plugin-wasm`, and no external `.wasm` asset configuration needed—import and call synchronously in Node.js, Vite, Next.js, or the browser:

```ts
import { writeFileSync } from 'node:fs';
import {
  speak,
  synthesizeToWav,
  synthesizeIpaToWav,
  sing,
  singToWav,
  extractVoicePrint,
} from 'klatt-lf-synth';

// 1) Synchronous multilingual & code-switched speech -> native Float32Array PCM
const res = speak(
  '我今天用 Rust 写了一个超轻量的 TTS engine，日本語のテストも 100% pass しました！',
  { voice: 'female', sampleRate: 24000 }
);
console.log(res.pcm instanceof Float32Array, res.duration, res.meta);

// 2) One-call RIFF WAVE (Uint8Array) + Praat .TextGrid + .tsv alignment export
const { wav, textGrid, tsv, groundTruth } = synthesizeToWav(
  'Hello world, nice to meet you. Where are you going?',
  { voice: 'male_bright', sampleRate: 24000, bitDepth: 16 }
);
writeFileSync('utterance.wav', wav);
writeFileSync('utterance.TextGrid', textGrid, 'utf8');
writeFileSync('utterance.tsv', tsv, 'utf8');

// 3) Cantonese / Universal Tonal IPA with checked entering tones
const yue = synthesizeIpaToWav('/sɪk5 fɐn55 | nei23 hou35/', {
  voice: 'male',
  sampleRate: 24000,
});
writeFileSync('cantonese.wav', yue.wav);

// 4) Physical Singing Voice Synthesis (Jianpu / Scientific Pitch / VocalScore JSON)
const song = singToWav(
  `
  @bpm 96 @lang en @voice female @style pop
  C4/1 Twinkle  C4/1 +  G4/1 twinkle  G4/1 +  A4/1 little  A4/1 +  G4/2 star  0/0.5 br
  `,
  { sampleRate: 24000 }
);
writeFileSync('twinkle.wav', song.wav);

// 5) Realtime VoicePrint inversion & closed-loop timbre cloning
const vp = extractVoicePrint(res.pcm, res.sampleRate, { id: 'cloned_voice' });
const cloned = speak('Cloned speaker vocal tract and mucosal residual.', {
  voicePrint: vp,
  sampleRate: 24000,
});
```

#### Dual-Delivery External `.wasm` Subpath (Zero Base64 in JS Bundles)

For web apps (Vite, Webpack, Rollup, Cloudflare Workers) that prefer streaming `WebAssembly.instantiateStreaming` over an inlined Base64 bundle, import from `klatt-lf-synth/wasm` or `klatt-lf-synth/browser-wasm`:

```ts
import { init, speak } from 'klatt-lf-synth/wasm';
// Or with WebAudio playback & async schedulers (never pulls Base64 dist/index.js):
// import { init, synthesizeAsync, playPcm } from 'klatt-lf-synth/browser-wasm';

// Browser / Vite (auto-resolves ./klatt_lf_synth.wasm via import.meta.url):
await init();
// Or pass an explicit URL / Response / Uint8Array / WebAssembly.Module:
// import wasmUrl from 'klatt-lf-synth/klatt_lf_synth.wasm?url';
// await init(wasmUrl);

const res = speak('Streaming external WASM synthesis.', { voice: 'female', sampleRate: 24000 });
```

### Singing Score DSL Quick Reference & AI Cheat Sheet (v0.7.1)

| Directive / Token | Example | Description |
| :--- | :--- | :--- |
| `@bpm` / `@rit` / `@accel` | `@bpm 138`, `@rit 138->94 /4`, `@accel 90->130 /4` | Base tempo or analytic `TempoCurve::Linear` ramp over `/beats` (exact $\Delta t = 60\Delta b \ln(b_2/b_1)/(b_2-b_1)$). |
| `@lang` | `zh` \| `ja` \| `en` \| `ipa` \| `auto` | Lyric language (supports per-note `[lang=zh]` / `[lang=en]` code-switching). |
| `@voice` | `female` \| `female_warm` \| `female_bright` \| `male` \| `male_bright` \| `male_deep` | Select one of the 6 physiological vocal-tract & register profiles. |
| `@style` | `pop` \| `ballad` \| `classical` \| `anime` \| `opera` \| `breathy_ballad` \| `rock_belt` \| `choir` | All 8 singing styles (`opera` enables 3-formant Singer's Formant Cluster up to `A5`; `rock_belt` enables pressed chest-mix). |
| `@key` / `@tonemode` | `@key D4`, `@tonemode ornamental` | Jianpu tonic (`1 = Do`) and Mandarin melody mode (`neutral` vs. `ornamental` *yī zì xíng qiāng*). |
| `@leadsilence` / `@tailsilence` | `@leadsilence 0 @tailsilence 0.15` | Beat-locked rendering from sample 0 (`0.0` lead silence) for DAW/orchestra sync. |
| `Pitch/Beats Lyric` | `G4/1.5 star`, `5,/1 红`, `1'/0.5 丽` | Scientific pitch or Jianpu degree (`'` octave up, `,` octave down) + beat duration + lyric. |
| Inline Pitch Ornaments | `(F4)G4/1 さ`, `E4-30c/1 く`, `G4/1[shakuri]`, `A4/1[kobushi,falloff]`, `C5/1[doit,bend=-25]` | Leading `(GracePitch)` grace note, trailing `±NNc` blue-note bend, and bracketed `[shakuri]`, `[scoop]`, `[kobushi]`, `[falloff]`, `[doit]`, `[bend=-30]`. |
| Per-Note Expression Attrs | `G4/1[dyn=0.92,lang=zh,register=belt,breathiness=0.15,tension=0.25,growl=0.22]` | Inline per-note overrides: `dyn`, `lang`, `register` (`chest`/`mix`/`head`/`falsetto`/`belt`), `breathiness`, `tension`, `growl`, `portamento`/`~`, `legato`/`staccato`, `sigh`/`^`. |
| `+` / `-` / `0/0.5 br` | `C4/1 Twinkle C4/1 +`, `5/1 花 6/0.5 +`, `5/1 莉 6/0.5 -` | `+` multi-syllable/multi-mora continuation (English & Japanese Kanji); `-` melisma vowel tie; `0/0.5 br` inhalation breath. |

#### Critical Sign Convention: `tension` vs `rd_bias`

> **Do NOT flip these signs!** `tension` and `rd_bias` have **opposite** sign directions:

| Parameter | Range | Pressed / Belted / Bright | Relaxed / Soft / Breathy | Safe Production Guidance |
| :--- | :--- | :--- | :--- | :--- |
| **`tension`** (`SingingNote` / `VocalAutomation` / `[tension=...]`) | `[-1.0, +1.0]` | **`> 0`** (e.g. `+0.16..+0.30` for `rock_belt`) | **`< 0`** (e.g. `-0.18` for `breathy_ballad`) | Combine with `growl` (`0.15..0.35`) for musical rock grit without tearing. |
| **`rd_bias`** (`VocalScore` / `SingOptions`) | global LF `Rd` offset | **`< 0`** (e.g. `-0.02` bright belt) | **`> 0`** (e.g. `+0.04..+0.05` intimate ballad) | Keep within **`[-0.03, +0.05]`**; values `< -0.10` risk metallic squeezing. |

#### v0.7.1 Power Features Copy-Paste Cheat Sheet (Python & Rust)

```python
import klatt_lf_synth as klatt

# 1) Inline ornaments + @rit tempo ramp + per-note expression in DSL
score = klatt.parse_singing_dsl("""
@bpm 138 @lang ja @voice female_bright @style rock_belt @key D4 @leadsilence 0
(F#4)G4/0.5[shakuri,tension=0.25,growl=0.22] 誰  A4/0.5 +  B4/1[kobushi] がため
@rit 138->94 /4
A4/2[falloff] 夜  G4/2 へ
""")

# 2) Continuous VocalAutomation (Cubic Messa di voce, breathiness, tension, growl)
score["automation"] = {
    "dynamics": {"points": [
        {"beat": 0.0, "value": 0.55, "interp": "cubic"},
        {"beat": 2.0, "value": 1.00, "interp": "cubic"},
        {"beat": 4.0, "value": 0.62, "interp": "cubic"},
    ]},
    "tension": {"points": [{"beat": 0.0, "value": 0.25}]},   # >0 = pressed/belted!
    "growl": {"points": [{"beat": 1.0, "value": 0.26}, {"beat": 2.0, "value": 0.0}]},
}

# 3) Stereo Auto-Double-Track (ADT), Multi-Voice Ensemble, MIDI Import & LRC/ASS Karaoke
adt = klatt.sing_auto_double_track(score, sample_rate=44100, copies=2, spread_pan=0.62, detune_cents=7.0)
stereo_wav = klatt.encode_wav_stereo(adt.pcm_left, adt.pcm_right, sample_rate=44100)

choir = klatt.sing_ensemble([
    {"score": score, "voice": "female_bright", "style": "choir", "pan": -0.55, "gainDb": -3.0},
    {"score": score, "voice": "male",          "style": "choir", "pan": +0.55, "gainDb": -4.0},
], sample_rate=44100)

midi_score = klatt.import_midi_vocal(open("vocal.mid", "rb").read(), default_lang="ja", default_style="opera")
solo = klatt.sing(score, sample_rate=44100, noise_floor_db=None)
lrc = klatt.singing_ground_truth_to_lrc(solo.ground_truth, title="Song", enhanced_word_tags=True)
ass = klatt.singing_ground_truth_to_ass(solo.ground_truth, title="Song")
```

```rust
// Rust API reminders (klatt-core / klatt-singing):
// 1) `parse_singing_dsl` takes 3 args: `parse_singing_dsl(&dsl, None, None)?`
// 2) Inspect Japanese Kanji mora counts & particle resolution ahead of synthesis:
let preview = klatt_core::preview_japanese_singing_moras("愛しい 君 と 花 も 月 も");
//    -> preview[3] = 花 { moras_romaji: ["ha", "na"], slot_count: 2, plus_slots_needed: 1 }
// 3) Sync external MIDI/FluidSynth tracks to TempoCurve::Linear `@rit`/`@accel` with 0.0 ms drift:
let tm = klatt_core::TempoMapResolver::new(138.0, score.tempo_map.as_deref());
let midi_tempo_events: Vec<(f64, u32)> = tm.to_midi_tempo_events(total_beats, 4);
// 4) Optional NLP features for production Kanji / Hanzi / English accuracy:
//    cargo test -p klatt-core --features "ja-jpreprocess-embedded,zh-jieba,en-cmudict-full" --release
```

### Building & Testing from Source

```bash
# 1) Pure-Rust workspace unit & acoustic parity tests
cargo test --workspace --exclude klatt-py --release

# 2) Build zero-dependency Python abi3 Wheel (crates/klatt-py)
cd crates/klatt-py
maturin build --release --out ../../dist_pypi
pytest tests/

# 3) Build single-file synchronous WASM npm package & run Node ESM tests (crates/klatt-wasm)
cd ../klatt-wasm
npm run build   # runs cargo build (wasm-release) -> wasm-bindgen -> wasm-opt -Oz -> dist/index.js + .d.ts -> npm pack
npm test        # runs node --test ./test/*.test.mjs
```

### Verified Core Performance & Parity Highlights

- **Bit-Tight Frontend Parity**: Deterministic trajectory compilation matching the reference TypeScript specification within `< 1e-9` across Mandarin (`4,158` Hanzi, `558` polyphone phrases), Japanese (`Fujisaki` accent + moraic codas), English (`1,249` lexicon + G2P), and Universal Tonal IPA (`36` vowels, `74` consonants).
- **DSP Synthesis Speed & Voice Quality**: Native Rust release synthesis achieves **`70.5x–74.6x` real-time** throughput (`24 kHz`, `4x`-oversampled Fant LF glottal loop + 6-formant normal-form Klatt tract + 64-tap cavity FIR) with broadband modal vowel `HNR` of **`37.8–41.8 dB`**, while 5-second `extract_voice_print()` LPC + 1024-point FFT cepstral inversion completes in **`~0.57 ms`** natively.
- **Streaming Constant Scratch Memory**: Fixed `4096`-sample overlap-save glottal block decimation keeps `4x`-oversampled scratch memory under `130 KB` even on multi-minute full-length songs (`MAX_SPEECH_DURATION_SEC = 600.0`, `MAX_SING_DURATION_SEC = 600.0`).

## 中文说明

`klatt-lf-synth` v0.7.1 将完整的物理声道语音与歌唱合成技术栈统一重构为**单一零第三方依赖的纯 Rust 工作区（`klatt-core`）**，一套核心代码同时编译交付两大生态：

1. **Python 原生包（`pip install klatt-lf-synth` —— `crates/klatt-py`）**：基于 PyO3 `abi3-py311` 构建的**零外部依赖（零 `Requires-Dist`）**预编译 Wheel，内置 **PEP 3118 零拷贝 `AudioSamples` 缓冲协议**（标准库 `memoryview(res.pcm)` 即开即用，安装 NumPy 时 `np.asarray(res.pcm)` 直接零拷贝共享同一块 Rust 内存地址），并在合成期间完全释放 GIL 支持 Python 多线程真并发渲染。
2. **JavaScript / TypeScript 双轨包（`npm install klatt-lf-synth` —— `crates/klatt-wasm`）**：基于 `wasm-bindgen` + Binaryen `wasm-opt -Oz` 瘦身，同时提供两条零依赖 ESM 入口：
   - **单文件同步入口（`klatt-lf-synth` / `klatt-lf-synth/browser`）**：Base64 内联 + 懒加载 `initSync()`，在 Node.js、浏览器、Vite、Next.js、Deno 与 Bun 中**无需 `await init()`、无需打包器 WASM 插件**，开箱即用。
   - **独立 `.wasm` 流式入口（`klatt-lf-synth/wasm` / `klatt-lf-synth/browser-wasm` / `klatt-lf-synth/klatt_lf_synth.wasm`）**：JS 体积仅数 KB、零 Base64 内联，通过 `await init()` 走 `WebAssembly.instantiateStreaming` 按需流式加载独立 `.wasm`，适合极简前端首屏与生产构建。

与需要事后对齐的黑盒神经网络 TTS/SVS 不同，`klatt-lf-synth` 先将输入文本或乐谱确定性地编译为显式声学控制结（`SynthesisPlan`）与**零间隙毫秒级真值标注（`GroundTruth`）**，再经由 `4x` 过采样 Fant LF 声门源、GCI 相位锁定黏膜接触谐波、64 阶最小相位腔体微共振 FIR（`VoicePrint`）与正规形复极点 Klatt 级联/并联声道渲染出高保真波形，一键导出 **`Float32` PCM**、**16/32-bit `.wav`**、**Praat `.TextGrid`** 与 **`.tsv`**。

### 单仓工作区模块划分

| 子 Crate | 核心职责 |
| :--- | :--- |
| `crates/klatt-types` | 全局共享类型契约（`SynthesisPlan`、`VoicePrint`、`GroundTruth`、`SingingGroundTruth`）、6 组生理声线 `VOICE_PROFILES`、确定性 `MulberryPrng` 及 `.wav` / `.TextGrid` / `.tsv` 导出器。 |
| `crates/klatt-dsp` | `4x` 过采样 Fant LF 声门源（`65 x 2048` 查表）、GCI 锁定 $H_3\dots H_{28}$ 黏膜残差、$C^\infty$ $1/f$ 喉部生理微颤、正规形 Klatt 级联/并联共振峰滤波器、偶极辅音瞬态、64 阶最小相位腔体 FIR、6 组内置 `STUDIO_VOICE_PRINTS` 与亚毫秒级 `extract_voice_print()` 人声反演引擎。 |
| `crates/klatt-mandarin` | 零依赖 `4,158` 字汉字表与 `558` 条多音字/轻声词组上下文消歧、三声及“一/不”连读变调、儿化韵合并、PENTA 声调协同与换气群声门下压呼吸弧线。 |
| `crates/klatt-japanese` | 平片假名/罗马音/高频汉字音调解析、拨音 `ん` 四路逆向同化、促音 `っ`、`~21 ms` 齿龈闪音 `[ɾ]`、唇齿浊擦音 `[v]`、高元音无声化及二阶临界阻尼 Fujisaki 连续音调模型。 |
| `crates/klatt-english` | `1,249` 词美式英语发音词典 + 词缀形态学 G2P 回退、ARPAbet 与 `/IPA/` 直通、自然空格跨词连读与齿龈闪音、塞音辅音前失爆/句末微释气及 Pierrehumbert 呼吸语调。 |
| `crates/klatt-ipa` | 通用带声调 IPA 与 X-SAMPA 直驱前端：覆盖 `36` 元音、`74` 辅音、塞音四路 VOT（`[p, pʰ, b, bʱ]`）、粤闽吴入声唯闭促尾（`[-p̚, -t̚, -k̚, -ʔ]`）、汉学音标扩展（`ɿ, ʅ, ʮ, ʯ`）、最大声母分音节与因果二阶 qTA 任意五度声调曲线。 |
| `crates/klatt-singing` | 中/日/英/通用 IPA 物理歌唱合成引擎：支持斜杠谱、简谱（`@key`）、MML、JSON `VocalScore` 与 SMF MIDI（`import_midi_vocal`）；8 种唱法（`pop`/`ballad`/`classical`/`anime`/`opera`/`breathy_ballad`/`rock_belt`/`choir`）；连续自动化通道 `VocalAutomation` 与线性渐慢/渐快 `@rit`/`@accel`；行内装饰音（`[shakuri]`/`[kobushi]`/`[falloff]`/`[doit]`/`(F4)G4/1`/`E4-30c/1`）；立体声 `sing_ensemble` 与 `sing_auto_double_track`；增强 `.lrc`/`.ass` 卡拉 OK 字幕导出；内置 11 首公有领域三语曲谱预设。 |
| `crates/klatt-core` | 统一多语种门面：五级零回归语种检测、中英日+`/IPA/` 行内混排连续声道拼接、`VoicePrint` 自动声部适配，以及 `speak` / `synthesize_ipa` / `sing` 一站式入口。 |
| `crates/klatt-py` | PyO3 `abi3-py311` 零依赖 Python 扩展包（含 PEP 3118 零拷贝 `AudioSamples`、GIL 释放并发合成与完整 `.pyi` 类型提示）。 |
| `crates/klatt-wasm` | `wasm-bindgen` + `wasm-opt -Oz` 双轨 ESM 包（`dist/index.js` Base64 同步单文件 + `dist/wasm.js` / `dist/browser-wasm.js` + 独立 `dist/klatt_lf_synth.wasm`）。 |

### Python 快速上手（零外部依赖 + NumPy 零拷贝）

```python
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import klatt_lf_synth as klatt

# 1) 中英日与行内 /IPA/ 混排一行合成（无需安装 numpy 即可直接读取 float32 缓冲）
res = klatt.speak(
    "今天我们测试纯 Rust 统一物理声道引擎，English prosody と日本語のアクセントも自然です！",
    voice="female",
    sample_rate=24000,
)
mv = memoryview(res.pcm)  # 标准库 PEP 3118 float32 视图 (mv.format == 'f')

# 若环境装有 NumPy，np.asarray(res.pcm) 零拷贝映射同一块内存地址！
import numpy as np
arr = np.asarray(res.pcm)  # float32 ndarray, 零内存复制

# 2) 简谱 / 完整 JSON 乐谱物理歌唱合成并导出 WAV + Praat TextGrid + TSV
song = klatt.sing_to_wav(
    """
    @bpm 108 @lang zh @voice female_bright @style pop @tonemode ornamental @key F4
    5,/1 红  1/1.5 花儿  2/0.5 -  3/1 开  |  2/1 满  1/2.5 山  0/0.5 换气
    """,
    sample_rate=24000,
)
Path("huaer.wav").write_bytes(song.wav)
Path("huaer.TextGrid").write_text(song.text_grid, encoding="utf-8")

# 3) 实时提取真人/参考音频声纹 VoicePrint 并闭环克隆音色
vp = klatt.extract_voice_print(res.pcm, res.sample_rate)
cloned = klatt.speak("使用反演得到的声门残差与 64 阶腔体 FIR 合成。", voice_print=vp)

# 4) 释放 GIL：Python 多线程真并行合成
phrases = ["你好世界", "Physical vocal tract synthesis", "こんにちは世界", "/sɪk5 fɐn55/"]
with ThreadPoolExecutor(max_workers=4) as pool:
    outputs = list(pool.map(klatt.speak, phrases))
```

### JavaScript / TypeScript 快速上手（单文件同步 ESM，零 `await init()`）

```ts
import { writeFileSync } from 'node:fs';
import {
  speak,
  synthesizeToWav,
  synthesizeIpa,
  sing,
  extractVoicePrint,
  getSingingPresets,
} from 'klatt-lf-synth';

// 1) 直接同步调用（无需 await init()），返回原生 Float32Array
const speech = speak('春江潮水连海平，海上明月共潮生。', {
  voice: 'female_warm',
  sampleRate: 24000,
});
console.log(speech.pcm instanceof Float32Array, speech.duration, speech.meta.syllableCount);

// 2) 一键导出 16/32-bit WAV (Uint8Array) + Praat .TextGrid + .tsv
const wavBundle = synthesizeToWav('Check it out, hold on a moment!', {
  voice: 'male',
  sampleRate: 24000,
  bitDepth: 16,
});
writeFileSync('en.wav', wavBundle.wav);
writeFileSync('en.TextGrid', wavBundle.textGrid, 'utf8');

// 3) 粤语带调与入声唯闭韵尾 IPA 直驱合成
const yue = synthesizeIpa('/sɪk5 fɐn55 | maʔ5/', { voice: 'female_bright', sampleRate: 24000 });

// 4) 读取内置公有领域曲谱预设并合成演唱波形
const molihuaPreset = getSingingPresets('zh')[0];
const vocal = sing(molihuaPreset.dsl, { sampleRate: 24000 });

// 5) 实时声学反演 extractVoicePrint 闭环复刻音色
const vp = extractVoicePrint(speech.pcm, speech.sampleRate);
const cloned = speak('零拼接断层的同一物理声道音色迁移。', { voicePrint: vp });
```

若希望浏览器前端按需流式编译独立 `.wasm` 且绝不打包 Base64 JS，可直接改用 `klatt-lf-synth/wasm` 或 `klatt-lf-synth/browser-wasm`：

```ts
import { init, synthesizeAsync, playPcm } from 'klatt-lf-synth/browser-wasm';

await init(); // 默认解析同级 ./klatt_lf_synth.wasm，也可传入自定义 URL / Response / Uint8Array
const res = await synthesizeAsync('独立 WASM 流式加载，零 Base64 开销。', { voice: 'female' });
await playPcm(res.pcm, res.sampleRate);
```

### 源码构建与验证命令

```bash
# 1) 运行纯 Rust 全工作区 Release 单元测试
cargo test --workspace --exclude klatt-py --release

# 2) 构建零依赖 Python abi3 Wheel 并运行 pytest 验收测试
cd crates/klatt-py
maturin build --release --out ../../dist_pypi
pytest tests/

# 3) 构建单文件同步 WASM npm 包（.tgz）并运行 Node ESM 测试
cd ../klatt-wasm
npm run build
npm test
```

### 实测核心性能与声学指标

- **前端数值一致性**：普通话（`4,158` 字 + `558` 多音字词组）、日语（Fujisaki 音调 + 特殊拍）、美式英语（`1,249` 词典 + 形态学 G2P）与通用带调 IPA 四路轨迹编译器与原版参考实现逐节点误差 `< 1e-9`。
- **物理声道吞吐率与音质**：Rust 原生 Release 下 `24 kHz`（含 `4x` 过采样声门环路、正规形六共振峰声道与 64 阶腔体 FIR）合成速度达 **`70.5x–74.6x` 实时**，6 声线宽带元音谐噪比 `HNR` 达 **`37.8–41.8 dB`**；5 秒语音切片 `extract_voice_print()` 逆滤波与倒谱最小相位反演耗时仅 **`~0.57 ms`**。
- **长曲流式恒定低内存**：固定 `4096` 采样块流式过采样抽取，长篇朗读与整首歌曲（默认上限 `600 秒`）过采样工作缓冲恒定低于 `130 KB`。

### License

[MIT](./LICENSE) © 2026 klatt-lf-synth contributors
