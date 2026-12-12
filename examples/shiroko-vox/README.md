# Shiroko Vox — Desktop GUI Demo (Windows x64 Portable)

**Shiroko Vox v0.1.1（晴岚和纸 · 播放跟随与视觉精修版）** is a portable Windows desktop GUI demo powered by `klatt-lf-synth`, featuring a multi-voice choir piano roll and interactive playback controls.

## Download / 下载

Prebuilt Windows x64 portable packages are hosted on GitHub Releases (binaries are not tracked in git):

- **Direct Download**: [`shiroko-vox-v0.1.1-win64-portable.zip`](https://github.com/KasumiKitsune/klatt-lf-synth/releases/download/v0.7.2/shiroko-vox-v0.1.1-win64-portable.zip)
- **Release Page**: [GitHub Releases (`v0.7.2`)](https://github.com/KasumiKitsune/klatt-lf-synth/releases/tag/v0.7.2)
- **SHA-256**: `69E21F765FFFECC62177C7C4CBC83A31A3FC888C3E6FF9766F725C722DA1634E`

## Quick Start / 快速运行

1. Extract the full archive (keeping `shiroko-vox.exe` and `WebView2Loader.dll` in the same folder).
2. Double-click `shiroko-vox.exe` to launch.
   - If Windows SmartScreen warns on first launch (unsigned binary), click **More info → Run anyway**（更多信息 → 仍要运行）.
3. Requires **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 11).

## Piano Roll Shortcuts / 钢琴卷帘快捷键

| Shortcut | Action / 说明 |
| :--- | :--- |
| `Space` | Play / Pause（播放 / 暂停） |
| `F` | Toggle auto-follow viewport during playback（开启/关闭播放视野自动翻页跟随；手动滚轮会临时暂停跟随，按 `F` 或点工具栏“跟随”即刻跳回播放指针） |
| `Shift + Scroll` | Horizontal timeline scroll（横向滚动时间轴） |
| `Ctrl + Scroll` | Horizontal zoom anchored at cursor（以鼠标光标为锚点水平缩放） |
