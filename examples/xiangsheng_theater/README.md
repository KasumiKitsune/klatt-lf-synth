# 《共振峰里说相声》（自然精修剧场版）

纯 Python 驱动的中文对口相声与戏腔综合示例：使用 `klatt-lf-synth` 合成双人相声台词（含音节级 `groundTruth.syllables` 韵律雕塑、`报菜名` 渐快贯口、多声线角色模仿与戏腔演唱），并可选配合 `FluidSynth` (`FluidR3_GM.sf2`) 干声渲染传统声学伴奏（三弦、古筝、京胡、竹笛、梆子/醒木、堂鼓、小锣）与 Python 透明母带处理。

## 依赖安装

1. 安装 Python 依赖（必需）：
   ```bash
   pip install -r requirements.txt
   ```

2. 安装系统声学伴奏依赖（可选；未安装时脚本会自动降级为纯人声模式）：
   - **Linux / Ubuntu / Debian**：
     ```bash
     sudo apt-get install -y fluidsynth fluid-soundfont-gm ffmpeg
     ```
   - **macOS**：
     ```bash
     brew install fluid-synth ffmpeg
     SF2_PATH=/path/to/FluidR3_GM.sf2 python3 make_xiangsheng_natural.py
     ```

## 运行方式

```bash
# 完整剧场版（人声 + FluidSynth 传统乐器伴奏 + MP3 导出；缺少 FluidSynth 时自动降级纯人声）
python3 make_xiangsheng_natural.py

# 纯人声快速运行（零外部系统依赖，仅需 klatt-lf-synth / numpy / scipy）
python3 make_xiangsheng_natural.py --voice-only

# 仅输出无损 WAV，不转码 MP3
python3 make_xiangsheng_natural.py --voice-only --no-mp3
```

运行后将在同级目录下生成：
- `output/klatt_xiangsheng_natural.wav`（44.1 kHz 立体声无损母带）
- `output/klatt_xiangsheng_natural.mp3`（256 kbps 立体声成品，需安装 `ffmpeg`）
- `work/`（完整模式下生成的中间 MIDI 与乐器干声分轨）
