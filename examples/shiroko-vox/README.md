# Shiroko Vox

Desktop GUI speech and multi-voice singing studio for [`klatt-lf-synth`](../../README.md), built with **Tauri v2 + React + TypeScript**. All audio synthesis, score parsing, tempo mapping, and code generation run locally via the `klatt-lf-synth` WebAssembly engine in a Web Worker; `src-tauri` serves strictly as a lightweight native desktop shell.

面向 [`klatt-lf-synth`](../../README.md) 的桌面端图形化人声与合唱工作站，基于 **Tauri v2 + React + TypeScript** 构建。合成、乐谱解析、时间映射与代码导出均在本地 Web Worker + WebAssembly 层完成，`src-tauri` 仅作为轻量桌面壳层。

## Features / 核心功能

- **Multilingual Speech Synthesis（人声朗读）**: Mandarin, Japanese, English, and Cantonese auto-detection with code-switched span highlighting, 6 preset voices, vocal-tract/formant/sandhi controls, inline acoustic curves, and one-click send to the SynthesisPlan Lab.
- **Multi-Voice Singing Studio（多人合唱）**: Multi-track interactive piano roll (piano-key & Jianpu pitch axes), note drawing/dragging/resizing/lyric editing, ghost-track overlays, auto-follow playback, 7 vocal ornaments, `@rit` / `@accel` tempo ramps, 8 continuous automation lanes, stereo ADT & multi-voice ensemble mixing, MIDI vocal import, and bidirectional **Visual / Split / Source (Slash-DSL & JSON)** editing.
- **IPA Workshop（音标工坊）**: Universal Tonal IPA / X-SAMPA / ARPABET synthesis and conversion, Hanzi-to-Pinyin preview, and an interactive IPA soft keyboard.
- **VoicePrint & Lexicon（声纹与词典）**: Visual comparison of the 6 built-in studio VoicePrints, custom VoicePrint extraction from WAV files or microphone input (with JSON import/export), custom Japanese lexicon table, and external `jpreprocess` binary dictionary loading.
- **SynthesisPlan Lab（声道实验室）**: Inspect and edit the 12 acoustic parameter tracks of any generated `SynthesisPlan` via curves, table view, or JSON, and re-synthesize directly.
- **Live Code & Asset Export（代码与文件导出）**: Generate runnable **Python (`klatt_lf_synth`)**, **TypeScript (ESM)**, **Browser WASM**, **JSON**, and **Slash-DSL** snippets (including `tension` / `rdBias` sign-convention reminders); export 16-bit/32-bit mono WAV, stereo mix WAV, per-track stems, Praat `TextGrid` / `TSV` / `LRC` / `ASS` alignments, and `.kvox` project files.
- **Progressive Disclosure（三档参数视图）**: Switch between **Friendly（直白友好）**, **Bilingual API（双语 API）**, and **Expert（专家全展）** views via the toolbar or `Ctrl/Cmd + /`.

## Prebuilt Download / 预编译安装包与便携版下载

Prebuilt cross-platform releases (Windows, macOS, Linux) and Windows x64 portable archives are hosted on GitHub Releases (binaries are not tracked in git):

- **Release Page**: [GitHub Releases (`shiroko-vox-v0.1.2`)](https://github.com/KasumiKitsune/klatt-lf-synth/releases/tag/shiroko-vox-v0.1.2)
- **Windows x64 Portable**: [`shiroko-vox-v0.1.2-win64-portable.zip`](https://github.com/KasumiKitsune/klatt-lf-synth/releases/download/shiroko-vox-v0.1.2/shiroko-vox-v0.1.2-win64-portable.zip)

**Quick Run (Windows x64 Portable)**:
1. Extract the archive and double-click `shiroko-vox.exe` to launch (if Windows SmartScreen prompts on first run for an unsigned binary, select **More info → Run anyway**).
2. Requires **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 11).

## Keyboard Shortcuts / 常用快捷键

| Shortcut | Action / 说明 |
| :--- | :--- |
| `Space` | Play / Pause（播放 / 暂停，非文本输入状态） |
| `Ctrl/Cmd + Enter` | Re-synthesize and audition current view（按当前参数重新合成并试听） |
| `Ctrl/Cmd + 1` ~ `5` | Switch workspace tabs（切换五个工作区模块） |
| `Ctrl/Cmd + E` | Toggle live code export drawer（展开 / 收起实时代码导出抽屉） |
| `Ctrl/Cmd + /` | Cycle disclosure level（切换直白 / 双语 / 专家视图） |
| `Ctrl/Cmd + Z` / `Shift + Z` | Undo / Redo（撤销 / 重做） |
| `Ctrl/Cmd + O` / `S` | Open / Save `.kvox` project（打开 / 保存工程文件） |
| `F` | Toggle piano-roll playback auto-follow（开启 / 关闭钢琴卷帘播放自动跟随） |
| `Shift + Scroll` | Horizontal piano-roll scroll（钢琴卷帘横向滚动） |
| `Ctrl + Scroll` | Horizontal piano-roll zoom at cursor（以光标为锚点水平缩放时间轴） |
| `Shift + Drag Waveform` | Select A-B loop range（在底部波形条框选 A-B 循环区间） |

## Development & Build / 本地开发与构建

Prerequisites: **Node.js 18+**. Building the native desktop shell (`tauri dev` / `tauri build`) additionally requires the **Rust toolchain** and platform [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/).

`examples/shiroko-vox` is intentionally isolated from the root Rust workspace (`src-tauri` declares its own `[workspace]`, and the root `Cargo.toml` excludes it), so the GUI and core engine can be built independently.

### 1. Standalone Development (npm package, default)

By default, `package.json` depends on the published `klatt-lf-synth` package from npm and does not require compiling the root Rust workspace:

```bash
cd examples/shiroko-vox
npm install

# Web/Vite frontend dev server (no Rust required)
npm run dev

# Type-check & production frontend build
npm run typecheck
npm run build

# Tauri v2 desktop dev window & release bundle
npm run tauri dev
npm run tauri build
```

### 2. Developing Against Local Workspace WASM (`crates/klatt-wasm`)

To test local Rust/WASM engine changes from this repository inside Shiroko Vox:

```bash
# 1. Build the local WASM package from the repo root
cd crates/klatt-wasm
npm run build

# 2. Point examples/shiroko-vox at the local package
cd ../../examples/shiroko-vox
npm install ../../crates/klatt-wasm
npm run dev
```

Restore the published npm dependency before committing changes to `package.json` / `package-lock.json` (`npm install klatt-lf-synth@^0.7.2`).
