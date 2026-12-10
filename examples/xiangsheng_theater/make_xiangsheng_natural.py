#!/usr/bin/env python3
"""
《共振峰里说相声》 (自然精修剧场版 v3)
针对 v2 逐项挑刺并深度优化：
1. 音节级精准F0雕塑 (groundTruth.syllables)：
   - 捧哏：仅对开头叹词和句尾1-2个实词音节施加“贱兮兮”上扬挑逗/拉长/气泡音，长句中段保持字正腔圆不飘音。
   - 逗哏：全线接入自然口语F0雕塑器，告别平直播音腔；《报菜名》加入真实“越说越快”渐快(accelerando)与兴奋度爬升。
2. 真实相声气口与抢口节奏：
   - 拆句处理戏剧停顿（如“咱俩本来不就是……”停顿接“哎等等” / “去你的吧！”停顿接“那学呢？” / “好！真有那么点意思！”停顿转折）。
   - 斗嘴回合加入 0.02-0.06s 紧接茬儿甚至 -0.02s 微抢口，包袱后留足呼吸气口。
3. 去共振峰嗡声 + 舞台话筒温暖质感：
   - 削弱 Klatt 2.8-3.8 kHz 轻微共振峰刺耳感，补充 150-270 Hz 舞台近讲胸腔温暖度与 >5.8 kHz 空气感，加极轻茶馆空间底噪消除数字死寂感。
4. 真实乐器人性化演奏 (FluidSynth FluidR3_GM.sf2 纯干声 -R 0 -C 0)：
   - 三弦、快板、京胡全部加入微时值浮动(humanize)与强弱力度起伏；快板随《报菜名》同步加速；京胡加入 CC11 弓法呼吸与连奏滑音。
"""

import argparse
import os
import shutil
import struct
import subprocess
import wave
import numpy as np
from scipy.signal import butter, filtfilt, lfilter, fftconvolve
from scipy.ndimage import maximum_filter1d
import klatt_lf_synth as klatt

SR = 44100
SF2_PATH = os.environ.get("SF2_PATH", "/usr/share/sounds/sf2/FluidR3_GM.sf2")
BASE_DIR = os.path.dirname(os.path.abspath(__file__))
WORK_DIR = os.path.join(BASE_DIR, "work")
OUT_DIR = os.path.join(BASE_DIR, "output")
os.makedirs(WORK_DIR, exist_ok=True)
os.makedirs(OUT_DIR, exist_ok=True)


# ---------------------------------------------------------------------------
# Pure-Python SMF Type 0 MIDI Builder (with CC11 Expression & Pitch Bend)
# ---------------------------------------------------------------------------
def _vlq(val):
    val = int(max(0, val))
    out = [val & 0x7F]
    val >>= 7
    while val:
        out.append((val & 0x7F) | 0x80)
        val >>= 7
    return bytes(reversed(out))


class SimpleMidiTrack:
    def __init__(self, tpq=480, bpm=120.0):
        self.tpq = tpq
        self.bpm = bpm
        self.ticks_per_sec = tpq * (bpm / 60.0)
        self.events = []

    def _t(self, sec):
        return max(0, int(round(sec * self.ticks_per_sec)))

    def program(self, sec, ch, prog):
        t = self._t(sec)
        self.events.append((t, 0, bytes([0xC0 | (ch & 0x0F), prog & 0x7F])))
        self.events.append((t, 1, bytes([0xB0 | (ch & 0x0F), 91, 0])))   # Reverb = 0 (dry)
        self.events.append((t, 2, bytes([0xB0 | (ch & 0x0F), 93, 0])))   # Chorus = 0 (dry)
        self.events.append((t, 3, bytes([0xB0 | (ch & 0x0F), 7, 110])))
        self.events.append((t, 4, bytes([0xB0 | (ch & 0x0F), 11, 112]))) # Expression

    def pan(self, sec, ch, val_0_127):
        self.events.append((self._t(sec), 4, bytes([0xB0 | (ch & 0x0F), 10, int(np.clip(val_0_127, 0, 127))])))

    def expr(self, sec, ch, val_0_127):
        self.events.append((self._t(sec), 5, bytes([0xB0 | (ch & 0x0F), 11, int(np.clip(val_0_127, 0, 127))])))

    def pitch_bend(self, sec, ch, semitones, range_st=2.0):
        norm = float(np.clip(semitones / range_st, -1.0, 1.0))
        val = int(np.clip(round(8192 + norm * 8191), 0, 16383))
        self.events.append((self._t(sec), 6, bytes([0xE0 | (ch & 0x0F), val & 0x7F, (val >> 7) & 0x7F])))

    def note(self, start_sec, dur_sec, ch, midi_note, vel=80):
        t0 = self._t(start_sec)
        t1 = self._t(start_sec + max(0.02, dur_sec))
        self.events.append((t0, 10, bytes([0x90 | (ch & 0x0F), int(np.clip(midi_note, 0, 127)), int(np.clip(vel, 1, 127))])))
        self.events.append((t1, 9, bytes([0x80 | (ch & 0x0F), int(np.clip(midi_note, 0, 127)), 0])))

    def bowed_slide_note(self, start_sec, dur_sec, ch, midi_note, vel=70, bend_start_st=0.0, bend_end_st=0.0, steps=10):
        """Legato bowed-string note with soft CC11 bow swell + smooth pitch glide."""
        self.pitch_bend(start_sec, ch, bend_start_st)
        self.expr(start_sec, ch, 74)
        self.note(start_sec, dur_sec * 1.02, ch, midi_note, vel)
        for i in range(1, steps + 1):
            frac = i / steps
            t_cur = start_sec + dur_sec * frac
            # Smooth bow swell (soft attack -> full body -> gentle taper)
            env = np.sin(np.pi * np.clip(frac, 0.08, 0.96))
            self.expr(t_cur, ch, int(74 + 42 * env))
            if abs(bend_end_st - bend_start_st) > 1e-3:
                b = bend_start_st + (bend_end_st - bend_start_st) * min(1.0, frac / 0.72)
                self.pitch_bend(t_cur, ch, b)
        self.pitch_bend(start_sec + dur_sec + 0.008, ch, 0.0)

    def write(self, path):
        us_per_beat = int(round(60_000_000 / self.bpm))
        all_ev = [(0, -10, b"\xFF\x51\x03" + us_per_beat.to_bytes(3, "big"))] + self.events
        all_ev.sort(key=lambda x: (x[0], x[1]))
        body = bytearray()
        prev_t = 0
        for t, _, payload in all_ev:
            body.extend(_vlq(t - prev_t))
            body.extend(payload)
            prev_t = t
        body.extend(b"\x00\xFF\x2F\x00")
        header = b"MThd" + struct.pack(">IHHH", 6, 0, 1, self.tpq)
        trk = b"MTrk" + struct.pack(">I", len(body)) + bytes(body)
        with open(path, "wb") as f:
            f.write(header + trk)


def render_midi_dry(midi_path, wav_path, gain=0.42):
    subprocess.run(
        [
            "fluidsynth", "-ni", "-g", str(gain), "-R", "0", "-C", "0",
            "-r", str(SR), "-F", wav_path, SF2_PATH, midi_path,
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    with wave.open(wav_path, "rb") as wf:
        nch = wf.getnchannels()
        frames = wf.readframes(wf.getnframes())
    arr = np.frombuffer(frames, dtype=np.int16).astype(np.float32) / 32768.0
    arr = arr.reshape(-1, nch)
    if nch == 1:
        arr = np.repeat(arr, 2, axis=1)
    peak = float(np.max(np.abs(arr))) if len(arr) else 0.0
    clipped = int(np.sum(np.abs(arr) >= 0.999))
    print(f"  Rendered {os.path.basename(wav_path)}: {len(arr)/SR:.2f}s, peak={peak:.3f}, clipped={clipped}", flush=True)
    return arr


# ---------------------------------------------------------------------------
# Syllable-Aware Plan Time-Warp & Prosody Sculptors (捧哏 + 逗哏)
# ---------------------------------------------------------------------------
def _apply_time_map(plan, map_fn):
    """Apply a monotonically increasing time warp map_fn(t) consistently to all plan events."""
    for k in plan["knots"]:
        k["t"] = float(map_fn(k["t"]))
    for c in plan.get("consonants", []):
        for key in ("tStart", "tEnd", "tPeak", "t"):
            if key in c and isinstance(c[key], (int, float)):
                c[key] = float(map_fn(c[key]))
    for sc in plan.get("stopClosures", []):
        for key in ("tStart", "tEnd", "t"):
            if key in sc and isinstance(sc[key], (int, float)):
                sc[key] = float(map_fn(sc[key]))
    if "landmarks" in plan and isinstance(plan["landmarks"], list):
        plan["landmarks"] = [float(map_fn(x)) for x in plan["landmarks"]]
    plan["duration"] = float(map_fn(plan["duration"]))


def _spoken_syllables(compiled):
    return [s for s in compiled.get("groundTruth", {}).get("syllables", []) if s.get("text", "").strip()]


def sculpt_penggen_plan(compiled, attitude="tease_up", base_f0_scale=0.97, span_mul=1.50):
    """
    Syllable-aware cheeky/sarcastic 捧哏 prosody sculptor:
    keeps middle syllables crisp and natural, concentrates attitude on opening interjection
    and final 1-2 spoken syllables.
    """
    p = compiled["plan"]
    p["noiseFloorDb"] = -120.0
    syls = _spoken_syllables(compiled)
    dur = float(p["duration"])
    f0_ref = float(p["f0Ref"]) * base_f0_scale
    p["f0Ref"] = f0_ref
    if dur <= 1e-4 or not p["knots"] or not syls:
        return p

    first_s = syls[0]
    last_s = syls[-1]
    prev_s = syls[-2] if len(syls) >= 2 else last_s

    # Gentle natural drawl on the final syllable ONLY (not the middle of long sentences!)
    if attitude in ("tease_up", "sassy_wave", "smug_dip", "punchline"):
        t_split = float(last_s["xmin"])
        stretch = 1.24 if attitude in ("tease_up", "sassy_wave") else 1.16
        _apply_time_map(p, lambda t: t if t <= t_split else t_split + (t - t_split) * stretch)
        dur = float(p["duration"])
        # Update syllable bounds after time warp
        last_xmin = t_split
        last_xmax = t_split + (float(last_s["xmax"]) - t_split) * stretch
    else:
        last_xmin, last_xmax = float(last_s["xmin"]), float(last_s["xmax"])

    first_xmin, first_xmax = float(first_s["xmin"]), float(first_s["xmax"])
    prev_xmin = float(prev_s["xmin"])
    log_ref = np.log2(max(f0_ref, 50.0))

    for k in p["knots"]:
        f0 = float(k.get("f0", 0.0))
        if f0 <= 20.0:
            continue
        t = float(k["t"])
        u = t / max(dur, 1e-6)
        st_dev = (np.log2(f0) - log_ref) * 12.0
        st_new = st_dev * span_mul

        # Opening interjection pop ("哎哟喂", "嚯", "哎呀", "好家伙")
        in_first = first_xmin <= t <= min(dur, first_xmax + 0.14)
        # Final 1-2 syllables window
        in_tail = t >= prev_xmin
        tail_u = np.clip((t - last_xmin) / max(last_xmax - last_xmin, 0.05), 0.0, 1.0)

        if attitude == "tease_up":
            if in_first:
                w = np.clip((t - first_xmin) / max(first_xmax - first_xmin, 0.05), 0.0, 1.0)
                st_new += 1.8 * np.sin(np.pi * w)
            if in_tail:
                # Dip slightly on penultimate syllable, then cheeky +4.8 st lift on final syllable
                if t < last_xmin:
                    st_new -= 1.2
                else:
                    st_new += -1.0 * np.sin(np.pi * tail_u) + 4.8 * (tail_u ** 1.45)
                    k["rd"] = max(0.58, float(k.get("rd", 1.0)) - 0.07 * tail_u)

        elif attitude == "sassy_wave":
            if in_first:
                w = np.clip((t - first_xmin) / max(first_xmax - first_xmin + 0.12, 0.08), 0.0, 1.0)
                st_new += 3.8 * np.sin(np.pi * w)
            # Subtle playful lilt without wrecking middle tones
            st_new += 1.1 * np.sin(2.0 * np.pi * u * 1.25)
            if t >= last_xmin:
                st_new += 3.6 * (tail_u ** 1.25)
                k["rd"] = max(0.58, float(k.get("rd", 1.0)) - 0.05)

        elif attitude == "smug_dip":
            # Dry deadpan descent with subtle vocal fry + tiny cheeky upward smirk on the very tip
            st_new += 1.4 * (1.0 - u) - 1.5 * u
            if 0.35 < u < 0.85:
                k["creak"] = max(float(k.get("creak", 0.0)), 0.13)
            if t >= last_xmin and tail_u > 0.45:
                st_new += 2.2 * ((tail_u - 0.45) / 0.55)

        elif attitude == "dismiss_sharp":
            # Punchy "去你的吧！": brisk mocking drop
            st_new += 3.2 * (1.0 - u) - 2.4 * u
            k["rd"] = max(0.58, float(k.get("rd", 1.0)) - 0.05)

        elif attitude == "surprised":
            # "哎等等，我怎么觉得胸口发震呢？": sudden startled jump at start + rising bewildered tail
            if u < 0.25:
                st_new += 3.4 * np.sin(np.pi * u / 0.25)
            if t >= last_xmin:
                st_new += 4.2 * (tail_u ** 1.3)

        elif attitude == "punchline":
            # Clean deadpan setup on first 70%, then smug rising-falling cadence on "鞠躬下台吧！"
            if 0.25 < u < 0.65:
                k["creak"] = max(float(k.get("creak", 0.0)), 0.08)
            if t >= prev_xmin:
                if t < last_xmin:
                    st_new += 2.0
                else:
                    st_new += 2.4 * np.sin(np.pi * tail_u) + 1.8 * tail_u

        # Natural gentle phrase-end relaxation on rd so voices don't buzz at cutoff
        if u > 0.92:
            k["rd"] = min(1.55, float(k.get("rd", 1.0)) + 0.14 * ((u - 0.92) / 0.08))

        k["f0"] = float(np.clip(f0_ref * (2.0 ** (st_new / 12.0)), 68.0, 260.0))

    return p


def sculpt_dougen_plan(compiled, style="lively", base_f0_scale=1.04, span_mul=1.30):
    """
    Natural conversational 逗哏 prosody sculptor:
    adds lively stage energy, natural declination, subtle breathy release,
    and smooth accelerando on 报菜名.
    """
    p = compiled["plan"]
    p["noiseFloorDb"] = -120.0
    syls = _spoken_syllables(compiled)
    dur = float(p["duration"])
    f0_ref = float(p["f0Ref"]) * base_f0_scale
    p["f0Ref"] = f0_ref
    if dur <= 1e-4 or not p["knots"]:
        return p

    # True smooth accelerando for 报菜名 (starts 1.06x slower, ends 0.85x faster!)
    if style == "guankou":
        def accel_map(t):
            u = np.clip(t / dur, 0.0, 1.0)
            # Integral of speed-inverse: 1.07*u - 0.11*u^2 (normalized to smooth acceleration)
            return dur * (1.07 * u - 0.115 * (u ** 2))
        _apply_time_map(p, accel_map)
        dur = float(p["duration"])

    log_ref = np.log2(max(f0_ref, 50.0))
    last_xmin = float(syls[-1]["xmin"]) if syls else dur * 0.85

    for k in p["knots"]:
        f0 = float(k.get("f0", 0.0))
        if f0 <= 20.0:
            continue
        t = float(k["t"])
        u = t / max(dur, 1e-6)
        st_dev = (np.log2(f0) - log_ref) * 12.0
        st_new = st_dev * span_mul

        if style == "lively":
            # Natural conversational arch: warm lift on entry, slight emphasis mid-sentence, relaxed landing
            st_new += 0.9 * np.sin(np.pi * u) - 0.6 * u
        elif style == "excited":
            # Brisk, proud boast ("那是！", "没录！", "必须的！")
            st_new += 1.6 * np.sin(np.pi * np.clip(u * 1.4, 0.0, 1.0)) + 0.5
            k["rd"] = max(0.60, float(k.get("rd", 1.0)) - 0.04)
        elif style == "question":
            # Conversational rhetorical lift at end ("像不像真人？", "能喘吗？", "观众怎么不答应？")
            if t >= last_xmin:
                w = np.clip((t - last_xmin) / max(dur - last_xmin, 0.05), 0.0, 1.0)
                st_new += 3.2 * (w ** 1.3)
        elif style == "guankou":
            # Gradually climbing excitement (+2.3 st by the end!)
            st_new += 2.3 * (u ** 1.2)
            k["rd"] = max(0.58, float(k.get("rd", 1.0)) - 0.05)

        if u > 0.92:
            k["rd"] = min(1.55, float(k.get("rd", 1.0)) + 0.15 * ((u - 0.92) / 0.08))

        k["f0"] = float(np.clip(f0_ref * (2.0 ** (st_new / 12.0)), 75.0, 290.0))

    return p


# ---------------------------------------------------------------------------
# Natural Stage-Mic Vocal Polishing (De-Buzz + Warmth + Air)
# ---------------------------------------------------------------------------
def trim_silence(pcm, thresh=0.004, pad_sec=0.022, sr=SR):
    abs_pcm = np.abs(pcm)
    idx = np.where(abs_pcm > thresh)[0]
    if len(idx) == 0:
        return pcm
    pad = int(pad_sec * sr)
    start = max(0, idx[0] - pad)
    end = min(len(pcm), idx[-1] + pad)
    out = pcm[start:end].copy()
    fade = min(int(0.009 * sr), len(out) // 4)
    if fade > 1:
        out[:fade] *= np.linspace(0.0, 1.0, fade)
        out[-fade:] *= np.linspace(1.0, 0.0, fade)
    return out


def rms_normalize(pcm, target_rms=0.148):
    rms = float(np.sqrt(np.mean(pcm.astype(np.float64) ** 2)))
    if rms < 1e-6:
        return pcm
    out = pcm * (target_rms / rms)
    peak = float(np.max(np.abs(out)))
    if peak > 0.88:
        out *= 0.88 / peak
    return out.astype(np.float32)


def polish_stage_voice(pcm, sr=SR, is_deep=False):
    """
    Natural stage condenser mic polish:
    - Clean sub-rumble HPF
    - Warm proximity chest resonance (150-270 Hz)
    - Gentle de-buzz notch (2.8-3.8 kHz) to remove synthetic formant harshness
    - Silky open air (>5.6 kHz)
    """
    x = pcm.astype(np.float64)
    hp_hz = 72.0 if is_deep else 86.0
    b_hp, a_hp = butter(2, hp_hz / (sr * 0.5), btype="high")
    x = filtfilt(b_hp, a_hp, x)

    # Proximity warmth (chest body)
    b_w, a_w = butter(2, [145.0 / (sr * 0.5), 280.0 / (sr * 0.5)], btype="band")
    warm = filtfilt(b_w, a_w, x)

    # Gentle de-buzz around 2.8-3.8 kHz (tames Klatt upper-mid metallic edge)
    b_bz, a_bz = butter(2, [2750.0 / (sr * 0.5), 3900.0 / (sr * 0.5)], btype="band")
    buzz = filtfilt(b_bz, a_bz, x)

    # Open airy sparkle > 5.6 kHz
    b_air, a_air = butter(2, 5600.0 / (sr * 0.5), btype="high")
    air = filtfilt(b_air, a_air, x)

    x = x + (0.18 if is_deep else 0.14) * warm - 0.15 * buzz + 0.13 * air
    return x.astype(np.float32)


def synth_soft_breath(dur=0.16, sr=SR, gain=0.022):
    """Subtle natural vocal inhalation breath before fast-talk 报菜名."""
    n = int(sr * dur)
    rng = np.random.default_rng(108)
    noise = rng.standard_normal(n)
    b, a = butter(2, [900.0 / (sr * 0.5), 3400.0 / (sr * 0.5)], btype="band")
    br = lfilter(b, a, noise)
    t = np.linspace(0.0, 1.0, n)
    env = np.sin(np.pi * t) ** 1.4
    br = br * env
    br /= max(np.max(np.abs(br)), 1e-9)
    return (br * gain).astype(np.float32)


def synth_room_tone(total_samples, sr=SR, level=0.0016):
    """Barely-audible warm wooden teahouse room tone (-55 dBFS) preventing dead digital silence."""
    rng = np.random.default_rng(999)
    l = rng.standard_normal(total_samples)
    r = rng.standard_normal(total_samples)
    b, a = butter(2, 900.0 / (sr * 0.5), btype="low")
    l = lfilter(b, a, l)
    r = lfilter(b, a, r)
    l /= max(np.std(l), 1e-9)
    r /= max(np.std(r), 1e-9)
    return np.stack([l * level, r * level], axis=1)


def build_theater_ir(sr=SR, rt60=0.44):
    length = int(sr * 0.58)
    ir_l = np.zeros(length, dtype=np.float64)
    ir_r = np.zeros(length, dtype=np.float64)
    ir_l[0] = 1.0
    ir_r[0] = 1.0
    taps = [
        (0.008, 0.13, 0.08),
        (0.014, 0.07, 0.12),
        (0.021, 0.09, 0.06),
        (0.030, 0.05, 0.08),
        (0.042, 0.04, 0.04),
    ]
    for sec, gl, gr in taps:
        idx = int(sec * sr)
        if idx < length:
            ir_l[idx] += gl
            ir_r[idx] += gr
    rng = np.random.default_rng(2026)
    t = np.arange(length, dtype=np.float64) / sr
    env = np.exp(-6.9078 * t / rt60)
    tail_l = rng.standard_normal(length) * env
    tail_r = rng.standard_normal(length) * env
    b, a = butter(2, 2900.0 / (sr * 0.5), btype="low")
    tail_l = lfilter(b, a, tail_l) * 0.026
    tail_r = lfilter(b, a, tail_r) * 0.026
    start_tail = int(0.019 * sr)
    ir_l[start_tail:] += tail_l[start_tail:]
    ir_r[start_tail:] += tail_r[start_tail:]
    return ir_l, ir_r


def lookahead_limiter(stereo, ceiling=0.90, lookahead_ms=5.0, rel_ms=115.0, sr=SR):
    la = max(1, int(sr * lookahead_ms / 1000.0))
    peak_env = np.max(np.abs(stereo), axis=1)
    win_max = maximum_filter1d(peak_env, size=la, origin=-(la // 2), mode="constant", cval=0.0)
    desired_gain = np.where(win_max > ceiling, ceiling / np.maximum(win_max, 1e-9), 1.0)
    hop = max(1, int(sr * 0.001))
    n = len(desired_gain)
    n_blk = (n + hop - 1) // hop
    blk_min = np.ones(n_blk, dtype=np.float64)
    for b_idx in range(n_blk):
        s0 = b_idx * hop
        blk_min[b_idx] = float(np.min(desired_gain[s0 : min(n, s0 + hop)]))
    rel_blk = float(np.exp(-hop / (sr * rel_ms / 1000.0)))
    g = 1.0
    blk_g = np.ones(n_blk, dtype=np.float64)
    for b_idx in range(n_blk):
        dg = blk_min[b_idx]
        if dg < g:
            g = dg
        else:
            g = rel_blk * g + (1.0 - rel_blk) * dg
        blk_g[b_idx] = g
    gain = np.interp(np.arange(n, dtype=np.float64), np.arange(n_blk, dtype=np.float64) * hop, blk_g)
    gain = np.minimum(gain, desired_gain)
    out = stereo * gain[:, None]
    min_gr_db = float(20.0 * np.log10(max(float(np.min(gain)), 1e-9)))
    return out, min_gr_db


def pan_mono_to_stereo(mono, pan):
    angle = (pan + 1.0) * np.pi / 4.0
    return np.stack([mono * np.cos(angle), mono * np.sin(angle)], axis=1)


# ---------------------------------------------------------------------------
# Script with Natural Pauses, Tight Latching & Micro-Overlaps
# (tag, role, mode, text, speed, f0_scale, vt_scale, rd_bias, gap_after, gain, prosody_style)
# ---------------------------------------------------------------------------
OPERA_DSL = """@bpm 92
@lang zh
@voice male_bright
@style opera
@key C4
@tonemode ornamental
@leadsilence 0
@tailsilence 0.14
(C4)D4/0.5~[dyn=0.78] 咱 E4/0.5~[dyn=0.82] 们 (A4)G4/0.5~[dyn=0.88] 今 A4/0.75~[shakuri,dyn=0.95] 天 G4/0.75~[dyn=0.90] - E4/0.5~[dyn=0.84] 唱 D4/0.5~[dyn=0.80] 一 E4/0.5~[dyn=0.84] 段 (G4)E4/1.0~[kobushi,dyn=0.92] 呀 D4/0.5[falloff,dyn=0.76] -
0/0.35 br
(D4)E4/0.5~[dyn=0.82] 声 G4/0.5~[dyn=0.88] 声 (B4)A4/0.75~[shakuri,kobushi,dyn=0.98] 句 G4/0.5~[dyn=0.92] - E4/0.5~[dyn=0.86] 句 G4/0.5~[dyn=0.88] 传 (A4)G4/0.5~[dyn=0.92] 四 E4/0.75~[dyn=0.86] - D4/0.75~[dyn=0.80] - C4/1.25^[kobushi,falloff,dyn=0.74,breathiness=0.16] 方"""

SCRIPT = [
    ("open_a", "A", "speak", "各位观众大伙儿好！今天站这儿，我心里特别高兴。", 1.20, 1.03, 1.00, 0.00, 0.08, 1.0, "lively"),
    ("open_b", "B", "speak", "哎，怎么这么高兴啊？", 1.14, 0.98, 1.02, 0.00, 0.08, 1.0, "tease_up"),
    ("v1_a", "A", "speak", "您听听咱俩今天这嗓子，像不像真人？", 1.22, 1.05, 1.00, 0.00, 0.05, 1.0, "question"),
    # Split double-take line for authentic comedic hesitation!
    ("v1_b1", "B", "speak", "废话，咱俩本来不就是……", 1.18, 0.97, 1.03, 0.00, 0.26, 1.0, "smug_dip"),
    ("v1_b2", "B", "speak", "哎等等，我怎么觉得胸口发震呢？", 1.16, 0.99, 1.02, 0.00, 0.06, 1.02, "surprised"),
    ("v2_a", "A", "speak", "那是！咱俩今天住进电脑里了，用的是最时髦的语音合成，叫克拉特共振峰合成器！", 1.25, 1.04, 1.00, -0.01, 0.08, 1.0, "excited"),
    ("v2_b", "B", "speak", "嚯，这名字挺洋气啊！那咱俩这声音是从哪儿录的？", 1.14, 0.98, 1.02, 0.00, 0.06, 1.0, "tease_up"),
    ("v3_a", "A", "speak", "没录！纯代码算出来的！一没有录音棚，二没有大模型，全靠物理公式模拟声带振动！", 1.26, 1.05, 1.00, -0.01, 0.10, 1.0, "excited"),
    ("v3_b_joke", "B", "speak", "好家伙，连个话筒钱都省了。", 1.08, 0.95, 1.04, 0.01, 0.48, 1.02, "smug_dip"),

    ("s1_a", "A", "speak", "别小看这套公式，相声讲究说、学、逗、唱，咱用参数全能变出来！", 1.22, 1.04, 1.00, 0.00, 0.07, 1.0, "lively"),
    ("s1_b", "B", "speak", "那您给大伙儿露一手？", 1.15, 0.99, 1.02, 0.00, 0.10, 1.0, "tease_up"),
    ("guankou_intro", "A", "speak", "先说这个说字。相声要有贯口，语速要快，嘴皮子要利索！您听我来一段报菜名！", 1.24, 1.05, 1.00, 0.00, 0.16, 1.0, "excited"),
    ("guankou", "A", "speak", "蒸羊羔、蒸熊掌、蒸鹿尾儿、烧花鸭、烧雏鸡、烧子鹅、卤猪、卤鸭、酱鸡、腊肉！", 1.44, 1.06, 0.99, -0.01, 0.03, 1.05, "guankou"),
    ("guankou_b", "B", "speak", "哎哟喂，真不喘气啊！", 1.18, 1.01, 1.02, 0.00, -0.02, 1.02, "sassy_wave"),
    ("guankou_a2", "A", "speak", "废话，代码里没写换气函数，能喘吗？", 1.25, 1.04, 1.00, 0.00, 0.04, 1.0, "question"),
    # Split "去你的吧！" + comedic beat + "那学呢？"
    ("dismiss_b1", "B", "speak", "去你的吧！", 1.22, 0.98, 1.02, -0.01, 0.24, 1.05, "dismiss_sharp"),
    ("dismiss_b2", "B", "speak", "那学呢？", 1.14, 1.00, 1.02, 0.00, 0.14, 1.02, "tease_up"),

    ("xue_a", "A", "speak", "我把声道大小和音高一改，男女老少随便切换！您听！", 1.24, 1.04, 1.00, 0.00, 0.16, 1.0, "lively"),
    ("girl", "A_girl", "speak", "这位客官，里边请，您点一壶茉莉花茶！", 1.18, 1.12, 0.93, 0.02, 0.10, 1.0, "lively"),
    ("girl_b", "B", "speak", "哎呀，这小姑娘嗓子挺脆！", 1.14, 1.00, 1.02, 0.00, 0.08, 1.0, "sassy_wave"),
    ("zf_intro", "A", "speak", "再把音高往低了一拉，您再听！", 1.22, 1.03, 1.00, 0.00, 0.16, 1.0, "lively"),
    ("zhangfei", "A_zhangfei", "speak", "呔！何方妖孽，报上名来！", 0.95, 0.80, 1.15, -0.03, 0.16, 1.08, None),
    ("zf_b", "B", "speak", "嚯，张飞再生啊这是！那您还能唱两句吗？", 1.15, 0.98, 1.02, 0.00, 0.08, 1.02, "sassy_wave"),
    ("opera_intro", "A", "speak", "必须的！自带歌唱引擎，给您来两句戏腔！", 1.22, 1.05, 1.00, 0.00, 0.62, 1.0, "excited"),
    ("opera_sing", "A_sing", "sing", OPERA_DSL, 1.0, 1.0, 1.0, 0.0, 0.58, 1.08, None),
    # Split 捧哏 applause & pivot question
    ("opera_b1", "B", "speak", "好！真有那么点意思！", 1.14, 1.00, 1.02, 0.00, 0.24, 1.03, "sassy_wave"),
    ("opera_b2", "B", "speak", "不过我想问一句，您说了半天，我这个捧哏在代码里算什么呀？", 1.14, 0.97, 1.03, 0.00, 0.12, 1.02, "tease_up"),

    ("end1_a", "A", "speak", "您可太重要了！您就是我的低频共振峰，专门给我托底的！", 1.22, 1.04, 1.00, 0.00, 0.28, 1.0, "excited"),
    ("end1_b1", "B", "speak", "听着还挺体面。", 1.08, 0.95, 1.03, 0.01, 0.22, 1.02, "smug_dip"),
    ("end1_b2", "B", "speak", "那万一哪天我累了，不想给您捧了呢？", 1.14, 0.98, 1.02, 0.00, 0.08, 1.02, "tease_up"),
    ("end2_a", "A", "speak", "没事儿，我把您那一行代码注释掉，再把我的音高降两度，我自己给自己捧！", 1.25, 1.04, 1.00, 0.00, 0.06, 1.0, "lively"),
    ("end2_b", "B", "speak", "嚯，您连搭档都要裁员啊？那观众不答应！", 1.16, 1.00, 1.02, -0.01, 0.05, 1.04, "sassy_wave"),
    ("end3_a", "A", "speak", "观众怎么不答应？", 1.24, 1.05, 1.00, 0.00, 0.14, 1.0, "question"),
    ("punch_b", "B", "speak", "观众说了，这俩人加一块儿还没占十兆内存，凑合着一块儿鞠躬下台吧！", 1.14, 0.98, 1.03, 0.00, 0.34, 1.05, "punchline"),
    ("bow_ab", "AB", "speak", "谢谢各位！", 1.08, 1.00, 1.00, 0.00, 0.35, 1.05, None),
]


def build_acoustic_stems(markers):
    """Build 3 humanized dry acoustic stems synced to exact voice markers."""
    rng = np.random.default_rng(42)

    def hum(t, ms=10.0):
        return max(0.0, t + rng.uniform(-ms, ms) / 1000.0)

    def hvel(v, dv=6):
        return int(np.clip(v + rng.integers(-dv, dv + 1), 15, 122))

    m_plucked = SimpleMidiTrack()
    m_plucked.program(0.0, 0, 106)  # 三弦 Shamisen
    m_plucked.pan(0.0, 0, 40)
    m_plucked.program(0.0, 1, 107)  # 古筝 Koto
    m_plucked.pan(0.0, 1, 88)

    m_opera = SimpleMidiTrack()
    m_opera.program(0.0, 0, 110)    # 京胡 Fiddle
    m_opera.pan(0.0, 0, 50)
    m_opera.program(0.0, 1, 73)     # 竹笛 Flute
    m_opera.pan(0.0, 1, 80)

    m_perc = SimpleMidiTrack()
    m_perc.program(0.0, 0, 115)     # 梆子/醒木 Woodblock
    m_perc.pan(0.0, 0, 64)
    m_perc.program(0.0, 1, 116)     # 堂鼓 Taiko
    m_perc.pan(0.0, 1, 58)
    m_perc.program(0.0, 9, 0)       # Acoustic Kit Ch 9
    m_perc.pan(0.0, 9, 70)

    # 1. 开场茶馆三弦过门 (humanized rubato feel + strong-weak phrasing)
    intro_notes = [
        (0.15, 0.16, 62, 82), (0.31, 0.15, 64, 70), (0.46, 0.17, 67, 84),
        (0.63, 0.25, 69, 88), (0.88, 0.16, 67, 72), (1.04, 0.15, 64, 68),
        (1.19, 0.17, 62, 82), (1.36, 0.16, 57, 74), (1.52, 0.15, 60, 72),
        (1.67, 0.16, 62, 84), (1.83, 0.21, 67, 86), (2.04, 0.34, 62, 92),
    ]
    for st, dur, mn, vel in intro_notes:
        m_plucked.note(hum(st, 9), dur, 0, mn, hvel(vel, 4))
    for bt, bv in [(0.15, 70), (0.63, 62), (1.19, 68), (1.67, 64), (2.04, 74)]:
        m_perc.note(hum(bt, 7), 0.08, 0, 76, hvel(bv, 4))

    # Opening 醒木
    xm_t = markers["open_a"][0] - 0.40
    m_perc.note(xm_t, 0.15, 0, 79, 102)
    m_perc.note(xm_t + 0.004, 0.12, 9, 75, 92)

    # 2. 包袱三弦俏皮点弦
    def shamisen_stinger(t, pattern="cheeky"):
        if pattern == "cheeky":
            m_plucked.note(hum(t, 6), 0.11, 0, 69, 74)
            m_plucked.note(hum(t + 0.11, 6), 0.11, 0, 67, 68)
            m_plucked.pitch_bend(t + 0.21, 0, -1.0)
            m_plucked.note(hum(t + 0.22, 5), 0.26, 0, 62, 82)
            for i in range(1, 7):
                m_plucked.pitch_bend(t + 0.22 + 0.03 * i, 0, -1.0 + i / 6.0)
            m_plucked.pitch_bend(t + 0.48, 0, 0.0)
        elif pattern == "snap":
            m_plucked.note(hum(t, 5), 0.10, 0, 67, 74)
            m_plucked.note(hum(t + 0.10, 5), 0.20, 0, 62, 82)
            m_perc.note(t + 0.10, 0.08, 0, 78, 64)

    shamisen_stinger(markers["v3_b_joke"][1] + 0.05, "cheeky")
    shamisen_stinger(markers["dismiss_b1"][1] + 0.02, "snap")
    shamisen_stinger(markers["end1_a"][1] + 0.03, "snap")

    # 3. 报菜名快板伴奏 — 随人声同步渐快(accelerando) + 结尾双响收板！
    gk_s, gk_e = markers["guankou"]
    gk_dur = max(0.5, gk_e - gk_s)
    t = gk_s
    step = 0
    while t < gk_e - 0.08:
        prog = (t - gk_s) / gk_dur
        dt = 0.195 - 0.048 * prog  # accelerates from 0.195s down to 0.147s!
        if step % 2 == 0:
            m_perc.note(hum(t, 6), 0.055, 0, 78, hvel(58 + int(10 * prog), 4))
            m_plucked.note(hum(t, 7), 0.09, 0, 62 if (step % 4 == 0) else 67, hvel(48 + int(8 * prog), 4))
        else:
            m_perc.note(hum(t, 6), 0.055, 9, 75, hvel(48 + int(8 * prog), 4))
        t += dt
        step += 1
    # Crisp double-tap "哒哒！" at the end of 报菜名
    m_perc.note(gk_e - 0.05, 0.06, 0, 79, 74)
    m_perc.note(gk_e + 0.02, 0.08, 9, 75, 78)

    # 4. 小姑娘模仿 — 轻盈古筝泛音点缀
    girl_s, _ = markers["girl"]
    m_plucked.note(girl_s - 0.15, 0.12, 1, 76, 58)
    m_plucked.note(girl_s - 0.05, 0.24, 1, 81, 64)

    # 5. 张飞模仿 — 堂鼓一锤定音 ("咚！")
    zf_s, _ = markers["zhangfei"]
    m_perc.note(zf_s - 0.06, 0.48, 1, 45, 96)
    m_perc.note(zf_s - 0.06, 0.12, 0, 68, 70)

    # 6. 戏腔伴奏：开锣 + 连奏弓法京胡(CC11呼吸+滑音) + 梆子板眼 + 竹笛气口呼应 + 收锣
    op_s, op_e = markers["opera_sing"]
    beat = 60.0 / 92.0

    # 开锣 ("仓才仓！")
    m_perc.note(op_s - 0.50, 0.35, 1, 50, 78)
    m_perc.note(op_s - 0.50, 0.35, 9, 55, 56)
    m_perc.note(op_s - 0.30, 0.10, 0, 79, 74)
    m_perc.note(op_s - 0.17, 0.25, 1, 50, 72)
    m_perc.note(op_s - 0.17, 0.28, 9, 55, 52)

    jinghu_p1 = [
        (0.00, 0.50, 62, -1.0, 0.0),
        (0.50, 0.50, 64, -0.6, 0.0),
        (1.00, 0.50, 67, +1.0, 0.0),
        (1.50, 0.75, 69, -1.3, 0.0),
        (2.25, 0.75, 67, +0.6, 0.0),
        (3.00, 0.50, 64, 0.0, 0.0),
        (3.50, 0.50, 62, 0.0, 0.0),
        (4.00, 0.50, 64, 0.0, 0.0),
        (4.50, 1.00, 64, +1.4, 0.0),
        (5.50, 0.50, 62, 0.0, -0.9),
    ]
    for b0, bd, mn, bs, be in jinghu_p1:
        m_opera.bowed_slide_note(op_s + b0 * beat, bd * beat, 0, mn + 12, 64, bs, be)

    # 竹笛气口轻盈呼应
    m_opera.note(op_s + 5.95 * beat, 0.20 * beat, 1, 79, 56)
    m_opera.note(op_s + 6.15 * beat, 0.22 * beat, 1, 76, 54)

    p2_off = 6.35
    jinghu_p2 = [
        (0.00, 0.50, 64, -1.0, 0.0),
        (0.50, 0.50, 67, -0.5, 0.0),
        (1.00, 0.75, 69, -1.2, +0.3),
        (1.75, 0.50, 67, 0.0, 0.0),
        (2.25, 0.50, 64, 0.0, 0.0),
        (2.75, 0.50, 67, 0.0, 0.0),
        (3.25, 0.50, 67, +1.0, 0.0),
        (3.75, 0.75, 64, 0.0, 0.0),
        (4.50, 0.75, 62, 0.0, 0.0),
        (5.25, 1.25, 60, +0.6, -0.5),
    ]
    for b0, bd, mn, bs, be in jinghu_p2:
        m_opera.bowed_slide_note(op_s + (p2_off + b0) * beat, bd * beat, 0, mn + 12, 64, bs, be)

    t_b = op_s
    bi = 0
    while t_b < op_e - 0.1:
        m_perc.note(hum(t_b, 6), 0.07, 0, 79 if (bi % 2 == 0) else 74, hvel(60 if (bi % 2 == 0) else 46, 3))
        t_b += beat
        bi += 1

    # 戏腔收锣 ("仓！")
    m_perc.note(op_e + 0.04, 0.35, 1, 50, 78)
    m_perc.note(op_e + 0.04, 0.40, 9, 55, 58)
    m_plucked.note(op_e + 0.04, 0.32, 0, 60, 76)

    # 7. 底包袱俏皮三弦 + 谢幕醒木 + 热闹三弦竹笛收尾
    shamisen_stinger(markers["punch_b"][1] + 0.04, "cheeky")

    bow_e = markers["bow_ab"][1]
    xm_end = bow_e + 0.16
    m_perc.note(xm_end, 0.15, 0, 79, 102)
    m_perc.note(xm_end + 0.004, 0.12, 9, 75, 92)

    outro_t = xm_end + 0.22
    outro_notes = [
        (0.00, 0.14, 62, 82), (0.14, 0.14, 64, 74), (0.28, 0.14, 67, 84),
        (0.42, 0.19, 69, 88), (0.61, 0.14, 67, 78), (0.75, 0.38, 62, 94),
    ]
    for st, dur, mn, vel in outro_notes:
        m_plucked.note(hum(outro_t + st, 8), dur, 0, mn, hvel(vel, 4))
    m_opera.note(outro_t + 0.75, 0.45, 1, 74, 66)
    m_perc.note(outro_t + 0.75, 0.32, 1, 48, 78)

    stems = {}
    for name, trk, g in [
        ("plucked", m_plucked, 0.42),
        ("opera", m_opera, 0.38),
        ("perc", m_perc, 0.45),
    ]:
        mp = os.path.join(WORK_DIR, f"stem_v3_{name}.mid")
        wp = os.path.join(WORK_DIR, f"stem_v3_{name}.wav")
        trk.write(mp)
        stems[name] = render_midi_dry(mp, wp, gain=g)

    return stems, outro_t + 1.50


def parse_args():
    parser = argparse.ArgumentParser(
        description="《共振峰里说相声》— klatt-lf-synth 中文对口相声与戏腔综合示例"
    )
    parser.add_argument(
        "--voice-only",
        action="store_true",
        help="仅渲染纯人声对口相声与戏腔（跳过 FluidSynth 声学乐器伴奏）",
    )
    parser.add_argument(
        "--no-mp3",
        action="store_true",
        help="仅输出无损 WAV，不调用 ffmpeg 转码 MP3",
    )
    return parser.parse_args()


def main():
    args = parse_args()
    has_fluidsynth = shutil.which("fluidsynth") is not None and os.path.isfile(SF2_PATH)
    use_instruments = (not args.voice_only) and has_fluidsynth

    print(f"klatt-lf-synth version: {klatt.__version__}", flush=True)
    if args.voice_only:
        print("Mode: --voice-only (skipping FluidSynth acoustic stems)", flush=True)
    elif not has_fluidsynth:
        print(
            f"Note: fluidsynth or SoundFont ({SF2_PATH}) not found; "
            "automatically falling back to --voice-only mode.",
            flush=True,
        )

    voice_events = []
    markers = {}
    cursor = 2.85 if use_instruments else 0.35

    for tag, role, mode, text, speed, f0_s, vt_s, rd_b, gap, gain, p_style in SCRIPT:
        start_t = cursor
        if tag == "guankou":
            # Add subtle natural inhalation breath right before launching into 报菜名!
            br = synth_soft_breath(0.15, SR, gain=0.024)
            voice_events.append((max(0.0, start_t - 0.14), pan_mono_to_stereo(br, -0.28)))

        if mode == "sing":
            score = klatt.parse_singing_dsl(text)
            res = klatt.sing(
                score, sample_rate=SR, clear_noise_floor=True,
                lead_silence_sec=0.0, rd_bias=-0.01, vt_scale=vt_s,
            )
            pcm = trim_silence(np.asarray(res.pcm, dtype=np.float32), thresh=0.003, pad_sec=0.04, sr=SR)
            pcm = rms_normalize(polish_stage_voice(pcm, SR, is_deep=False), target_rms=0.152) * gain
            voice_events.append((start_t, pan_mono_to_stereo(pcm, -0.24)))
            end_t = start_t + len(pcm) / SR

        elif role == "AB":
            r_a = klatt.speak(
                text, lang="zh", voice="male_bright", speed=speed, sample_rate=SR,
                options={"clearNoiseFloor": True, "leadSilenceSec": 0.0, "tailSilenceSec": 0.05, "f0Scale": 1.04},
            )
            r_b = klatt.speak(
                text, lang="zh", voice="male_deep", speed=speed * 0.98, sample_rate=SR,
                options={"clearNoiseFloor": True, "leadSilenceSec": 0.0, "tailSilenceSec": 0.05, "f0Scale": 0.96},
            )
            pa = rms_normalize(polish_stage_voice(trim_silence(np.asarray(r_a.pcm, dtype=np.float32)), SR, False), 0.125) * gain
            pb = rms_normalize(polish_stage_voice(trim_silence(np.asarray(r_b.pcm, dtype=np.float32)), SR, True), 0.125) * gain
            voice_events.append((start_t, pan_mono_to_stereo(pa, -0.28)))
            voice_events.append((start_t + 0.022, pan_mono_to_stereo(pb, +0.28)))
            end_t = start_t + max(len(pa), len(pb)) / SR

        elif role == "B":
            compiled = klatt.compile_multilingual_utterance(
                text, lang="zh", voice="male_deep", speed=speed,
                options={"vtScale": vt_s, "rdBias": rd_b},
            )
            plan = sculpt_penggen_plan(
                compiled, attitude=p_style or "tease_up",
                base_f0_scale=f0_s, span_mul=1.52,
            )
            res = klatt.synthesize_from_plan(plan, sample_rate=SR)
            pcm = trim_silence(np.asarray(res.pcm, dtype=np.float32), thresh=0.004, pad_sec=0.022, sr=SR)
            pcm = rms_normalize(polish_stage_voice(pcm, SR, is_deep=True), target_rms=0.148) * gain
            voice_events.append((start_t, pan_mono_to_stereo(pcm, +0.28)))
            end_t = start_t + len(pcm) / SR

        elif role == "A":
            compiled = klatt.compile_multilingual_utterance(
                text, lang="zh", voice="male_bright", speed=speed,
                options={"vtScale": vt_s, "rdBias": rd_b},
            )
            plan = sculpt_dougen_plan(
                compiled, style=p_style or "lively",
                base_f0_scale=f0_s, span_mul=1.30,
            )
            res = klatt.synthesize_from_plan(plan, sample_rate=SR)
            pcm = trim_silence(np.asarray(res.pcm, dtype=np.float32), thresh=0.004, pad_sec=0.022, sr=SR)
            pcm = rms_normalize(polish_stage_voice(pcm, SR, is_deep=False), target_rms=0.148) * gain
            voice_events.append((start_t, pan_mono_to_stereo(pcm, -0.28)))
            end_t = start_t + len(pcm) / SR

        else:
            voice = "female_bright" if role == "A_girl" else "male_deep"
            is_deep = (role == "A_zhangfei")
            res = klatt.speak(
                text, lang="zh", voice=voice, speed=speed, sample_rate=SR,
                options={
                    "clearNoiseFloor": True, "leadSilenceSec": 0.0, "tailSilenceSec": 0.04,
                    "f0Scale": f0_s, "vtScale": vt_s, "rdBias": rd_b,
                },
            )
            pcm = trim_silence(np.asarray(res.pcm, dtype=np.float32), thresh=0.004, pad_sec=0.022, sr=SR)
            pcm = rms_normalize(polish_stage_voice(pcm, SR, is_deep=is_deep), target_rms=0.148) * gain
            voice_events.append((start_t, pan_mono_to_stereo(pcm, -0.26)))
            end_t = start_t + len(pcm) / SR

        markers[tag] = (start_t, end_t)
        cursor = end_t + gap

    if use_instruments:
        print("\n--- Rendering Humanized Dry Acoustic Stems (FluidSynth) ---", flush=True)
        stems, final_sec = build_acoustic_stems(markers)
        total_samples = int(np.ceil(max(final_sec, cursor + 1.5) * SR))
    else:
        stems = {}
        total_samples = int(np.ceil((cursor + 1.0) * SR))

    voice_bus = np.zeros((total_samples, 2), dtype=np.float64)
    for start_sec, clip in voice_events:
        s0 = int(round(start_sec * SR))
        s1 = min(total_samples, s0 + len(clip))
        if s1 > s0:
            voice_bus[s0:s1] += clip[: s1 - s0]

    inst_bus = np.zeros((total_samples, 2), dtype=np.float64)
    stem_gains = {"plucked": 0.62, "opera": 0.44, "perc": 0.72}
    for name, arr in stems.items():
        n = min(total_samples, len(arr))
        inst_bus[:n] += arr[:n].astype(np.float64) * stem_gains[name]

    if use_instruments:
        b_hp, a_hp = butter(2, 65.0 / (SR * 0.5), btype="high")
        inst_bus[:, 0] = filtfilt(b_hp, a_hp, inst_bus[:, 0])
        inst_bus[:, 1] = filtfilt(b_hp, a_hp, inst_bus[:, 1])

    # Place voices upfront (9% wet) and acoustic band slightly behind (22% wet) in the same wooden teahouse
    ir_l, ir_r = build_theater_ir(SR, rt60=0.44)
    v_wet_l = fftconvolve(voice_bus[:, 0], ir_l, mode="full")[:total_samples]
    v_wet_r = fftconvolve(voice_bus[:, 1], ir_r, mode="full")[:total_samples]
    i_wet_l = fftconvolve(inst_bus[:, 0], ir_l, mode="full")[:total_samples]
    i_wet_r = fftconvolve(inst_bus[:, 1], ir_r, mode="full")[:total_samples]

    room_tone = synth_room_tone(total_samples, SR, level=0.0014)
    mix = np.zeros((total_samples, 2), dtype=np.float64)
    mix[:, 0] = 0.91 * voice_bus[:, 0] + 0.09 * v_wet_l + 0.78 * inst_bus[:, 0] + 0.22 * i_wet_l + room_tone[:, 0]
    mix[:, 1] = 0.91 * voice_bus[:, 1] + 0.09 * v_wet_r + 0.78 * inst_bus[:, 1] + 0.22 * i_wet_r + room_tone[:, 1]

    # Smooth fade-in/out on room tone at very start/end
    fade_n = int(0.12 * SR)
    mix[:fade_n] *= np.linspace(0.0, 1.0, fade_n)[:, None]
    mix[-fade_n:] *= np.linspace(1.0, 0.0, fade_n)[:, None]

    cur_rms = float(np.sqrt(np.mean(mix ** 2)))
    if cur_rms > 1e-6:
        mix *= 0.205 / cur_rms

    master, min_gr_db = lookahead_limiter(mix, ceiling=0.90, lookahead_ms=5.0, rel_ms=115.0, sr=SR)
    master = np.clip(master, -0.999, 0.999).astype(np.float32)

    peak = float(np.max(np.abs(master)))
    peak_dbfs = 20.0 * np.log10(max(peak, 1e-9))
    rms = float(np.sqrt(np.mean(master.astype(np.float64) ** 2)))
    rms_dbfs = 20.0 * np.log10(max(rms, 1e-9))
    clipped = int(np.sum(np.abs(master) >= 0.999))
    non_finite = int(np.sum(~np.isfinite(master)))
    corr = float(np.corrcoef(master[:, 0], master[:, 1])[0, 1])

    wav_path = os.path.join(OUT_DIR, "klatt_xiangsheng_natural.wav")
    mp3_path = os.path.join(OUT_DIR, "klatt_xiangsheng_natural.mp3")

    wav_bytes = klatt.encode_wav_stereo(master[:, 0], master[:, 1], sample_rate=SR, dither=False)
    with open(wav_path, "wb") as f:
        f.write(wav_bytes)

    wrote_mp3 = False
    if (not args.no_mp3) and shutil.which("ffmpeg") is not None:
        subprocess.run(
            ["ffmpeg", "-y", "-i", wav_path, "-b:a", "256k", "-ar", str(SR), mp3_path],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        wrote_mp3 = True
    elif not args.no_mp3:
        print("Note: ffmpeg not found; skipped MP3 export (WAV saved).", flush=True)

    print("\n--- Mastering Audit (v3 Natural) ---", flush=True)
    print(f"Duration:    {total_samples / SR:.2f} s", flush=True)
    print(f"Peak:        {peak_dbfs:.2f} dBFS ({peak:.4f})", flush=True)
    print(f"RMS:         {rms_dbfs:.2f} dBFS", flush=True)
    print(f"Limiter GR:  {min_gr_db:.2f} dB", flush=True)
    print(f"Stereo Corr: {corr:+.3f}", flush=True)
    print(f"Clipped:     {clipped}, Non-finite: {non_finite}", flush=True)
    print(f"Saved WAV:   {wav_path}", flush=True)
    if wrote_mp3:
        print(f"Saved MP3:   {mp3_path}", flush=True)


if __name__ == "__main__":
    main()
