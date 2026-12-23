import type { AudioBufferSnapshot } from '../types/studio';

export type PlaybackEventReason = 'tick' | 'seek' | 'state';

export interface PlaybackEvent {
  isPlaying: boolean;
  playheadSec: number;
  meterLeft: number;
  meterRight: number;
  reason: PlaybackEventReason;
}

type PlaybackListener = (ev: PlaybackEvent) => void;

const FADE_SEC = 0.004;
const MIN_LOOP_SPAN_SEC = 0.02;
const METER_FLOOR_DB = -54;
const METER_ATTACK = 0.62;
const METER_RELEASE = 0.84;

function getAudioContextCtor(): typeof AudioContext {
  const ctor =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!ctor) {
    throw new Error('当前环境不支持 WebAudio 音频播放接口。');
  }
  return ctor;
}

function clamp(v: number, lo: number, hi: number): number {
  if (!Number.isFinite(v)) return lo;
  return v < lo ? lo : v > hi ? hi : v;
}

function computeMeterLevel(analyser: AnalyserNode, scratch: Float32Array<ArrayBuffer>): number {
  analyser.getFloatTimeDomainData(scratch);
  let sumSq = 0;
  let peak = 0;
  for (let i = 0; i < scratch.length; i++) {
    const abs = Math.abs(scratch[i]);
    if (abs > peak) peak = abs;
    sumSq += abs * abs;
  }
  const rms = Math.sqrt(sumSq / scratch.length);
  const energy = peak * 0.55 + rms * 0.65;
  if (energy <= 1e-6) return 0;
  const db = 20 * Math.log10(energy);
  return clamp((db - METER_FLOOR_DB) / -METER_FLOOR_DB, 0, 1);
}

function concatFloat32Chunks(chunks: Float32Array[]): Float32Array {
  let total = 0;
  for (const chunk of chunks) total += chunk.length;
  const out = new Float32Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.length;
  }
  return out;
}

function formatMicError(err: unknown): Error {
  if (err && typeof err === 'object' && 'name' in err) {
    const name = String((err as { name: unknown }).name);
    if (name === 'NotAllowedError' || name === 'PermissionDeniedError' || name === 'SecurityError') {
      return new Error('麦克风权限被拒绝，请在系统或浏览器设置中允许 Shiroko Vox 访问麦克风。');
    }
    if (name === 'NotFoundError' || name === 'DevicesNotFoundError') {
      return new Error('未检测到可用的麦克风设备，请检查输入设备连接或改用 WAV 导入。');
    }
    if (name === 'NotReadableError' || name === 'TrackStartError') {
      return new Error('麦克风正被其他程序占用，请关闭占用应用后重试。');
    }
    if (name === 'AbortError') {
      return new Error('麦克风采集被意外中断，请重试。');
    }
  }
  const detail = err instanceof Error ? err.message : String(err);
  return new Error(`无法启动麦克风录音：${detail}`);
}

class StudioAudioPlayer {
  private ctx: AudioContext | null = null;
  private masterGain: GainNode | null = null;
  private analyserLeft: AnalyserNode | null = null;
  private analyserRight: AnalyserNode | null = null;
  private meterBufLeft = new Float32Array(new ArrayBuffer(1024 * 4));
  private meterBufRight = new Float32Array(new ArrayBuffer(1024 * 4));

  private buffer: AudioBuffer | null = null;
  private duration = 0;
  private source: AudioBufferSourceNode | null = null;
  private fadeGain: GainNode | null = null;

  private isPlaying = false;
  private startedAtCtxTime = 0;
  private startedOffsetSec = 0;
  private offsetSec = 0;
  private masterVolume = 0.9;

  private loopEnabled = false;
  private loopStartSec: number | null = null;
  private loopEndSec: number | null = null;

  private meterLeft = 0;
  private meterRight = 0;
  private rafId: number | null = null;
  private playToken = 0;
  private activeAuditionGain: GainNode | null = null;

  private readonly listeners = new Set<PlaybackListener>();

  private ensureContext(): AudioContext {
    if (this.ctx) return this.ctx;
    const Ctor = getAudioContextCtor();
    const ctx = new Ctor();
    const masterGain = ctx.createGain();
    masterGain.gain.value = this.masterVolume;
    masterGain.channelCount = 2;
    masterGain.channelCountMode = 'explicit';
    masterGain.channelInterpretation = 'speakers';

    const splitter = ctx.createChannelSplitter(2);
    const analyserLeft = ctx.createAnalyser();
    const analyserRight = ctx.createAnalyser();
    analyserLeft.fftSize = 1024;
    analyserRight.fftSize = 1024;
    analyserLeft.smoothingTimeConstant = 0.55;
    analyserRight.smoothingTimeConstant = 0.55;

    masterGain.connect(ctx.destination);
    masterGain.connect(splitter);
    splitter.connect(analyserLeft, 0);
    splitter.connect(analyserRight, 1);

    this.ctx = ctx;
    this.masterGain = masterGain;
    this.analyserLeft = analyserLeft;
    this.analyserRight = analyserRight;
    return ctx;
  }

  private getEffectiveLoop(): { active: boolean; start: number; end: number } {
    if (!this.loopEnabled || this.duration <= MIN_LOOP_SPAN_SEC) {
      return { active: false, start: 0, end: this.duration };
    }
    if (this.loopStartSec !== null && this.loopEndSec !== null) {
      const start = clamp(this.loopStartSec, 0, this.duration);
      const end = clamp(this.loopEndSec, 0, this.duration);
      if (end - start >= MIN_LOOP_SPAN_SEC) {
        return { active: true, start, end };
      }
    }
    return { active: true, start: 0, end: this.duration };
  }

  private computeCurrentPlayhead(): number {
    if (!this.isPlaying || !this.ctx || this.duration <= 0) {
      return clamp(this.offsetSec, 0, this.duration);
    }
    const elapsed = Math.max(0, this.ctx.currentTime - this.startedAtCtxTime);
    const loop = this.getEffectiveLoop();
    if (loop.active) {
      const raw = this.startedOffsetSec + elapsed;
      const span = loop.end - loop.start;
      if (span >= MIN_LOOP_SPAN_SEC && raw >= loop.end) {
        return loop.start + ((raw - loop.start) % span);
      }
      return clamp(raw, 0, this.duration);
    }
    return clamp(this.startedOffsetSec + elapsed, 0, this.duration);
  }

  private releaseActiveSource(): void {
    const src = this.source;
    const gain = this.fadeGain;
    this.source = null;
    this.fadeGain = null;
    if (!src) return;
    src.onended = null;

    if (this.ctx && gain) {
      const now = this.ctx.currentTime;
      try {
        gain.gain.cancelScheduledValues(now);
        gain.gain.setValueAtTime(Math.max(gain.gain.value, 0.0001), now);
        gain.gain.linearRampToValueAtTime(0, now + FADE_SEC);
        src.stop(now + FADE_SEC + 0.002);
      } catch {
        try {
          src.stop();
        } catch {
          // Ignore already stopped source
        }
      }
      window.setTimeout(() => {
        try {
          src.disconnect();
          gain.disconnect();
        } catch {
          // Ignore disconnect errors
        }
      }, 30);
    } else {
      try {
        src.stop();
        src.disconnect();
      } catch {
        // Ignore already stopped source
      }
    }
  }

  getPlayheadSec(): number {
    return this.computeCurrentPlayhead();
  }

  getIsPlaying(): boolean {
    return this.isPlaying;
  }

  getSnapshot(reason: PlaybackEventReason = 'state'): PlaybackEvent {
    return {
      isPlaying: this.isPlaying,
      playheadSec: this.computeCurrentPlayhead(),
      meterLeft: this.meterLeft,
      meterRight: this.meterRight,
      reason,
    };
  }

  private emit(reason: PlaybackEventReason): void {
    if (this.listeners.size === 0) return;
    const event = this.getSnapshot(reason);
    for (const listener of this.listeners) {
      listener(event);
    }
  }

  private cancelScheduledTick(): void {
    if (this.rafId !== null) {
      window.cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
  }

  private scheduleTick(): void {
    if (this.rafId !== null) return;
    if (!this.isPlaying && this.meterLeft <= 0 && this.meterRight <= 0) return;
    const tick = () => {
      this.rafId = null;
      const hadMeters = this.meterLeft > 0 || this.meterRight > 0;
      let targetL = 0;
      let targetR = 0;
      if (this.isPlaying && this.analyserLeft && this.analyserRight) {
        targetL = computeMeterLevel(this.analyserLeft, this.meterBufLeft);
        targetR = computeMeterLevel(this.analyserRight, this.meterBufRight);
      }
      this.meterLeft =
        targetL >= this.meterLeft
          ? this.meterLeft + (targetL - this.meterLeft) * METER_ATTACK
          : this.meterLeft * METER_RELEASE;
      this.meterRight =
        targetR >= this.meterRight
          ? this.meterRight + (targetR - this.meterRight) * METER_ATTACK
          : this.meterRight * METER_RELEASE;

      if (this.meterLeft < 0.002) this.meterLeft = 0;
      if (this.meterRight < 0.002) this.meterRight = 0;

      if (this.isPlaying || hadMeters || this.meterLeft > 0 || this.meterRight > 0) {
        this.emit('tick');
      }

      if (this.isPlaying || this.meterLeft > 0 || this.meterRight > 0) {
        this.rafId = window.requestAnimationFrame(tick);
      }
    };
    this.rafId = window.requestAnimationFrame(tick);
  }

  load(snapshot: AudioBufferSnapshot): void {
    this.playToken++;
    this.cancelScheduledTick();
    this.releaseActiveSource();
    this.isPlaying = false;
    this.offsetSec = 0;
    this.startedOffsetSec = 0;
    this.meterLeft = 0;
    this.meterRight = 0;

    const sampleRate = Math.max(8000, Math.round(snapshot.sampleRate || 24000));
    const isStereo = Boolean(snapshot.isStereo && snapshot.pcmLeft && snapshot.pcmRight);
    const frameCount = isStereo
      ? Math.max(snapshot.pcmLeft!.length, snapshot.pcmRight!.length)
      : snapshot.pcmMono.length;

    if (frameCount === 0) {
      this.buffer = null;
      this.duration = 0;
      this.emit('state');
      return;
    }

    const ctx = this.ensureContext();
    const audioBuffer = ctx.createBuffer(isStereo ? 2 : 1, frameCount, sampleRate);
    if (isStereo) {
      audioBuffer.getChannelData(0).set(snapshot.pcmLeft!);
      audioBuffer.getChannelData(1).set(snapshot.pcmRight!);
    } else {
      audioBuffer.getChannelData(0).set(snapshot.pcmMono);
    }

    this.buffer = audioBuffer;
    this.duration = snapshot.duration > 0 ? snapshot.duration : frameCount / sampleRate;
    this.emit('state');
  }

  async play(startSec?: number): Promise<void> {
    return this.startPlayback(startSec, 'state');
  }

  private async startPlayback(startSec: number | undefined, reason: PlaybackEventReason): Promise<void> {
    if (!this.buffer || this.duration <= 0) return;
    const token = ++this.playToken;
    const ctx = this.ensureContext();
    if (ctx.state === 'suspended') {
      await ctx.resume();
    }
    if (token !== this.playToken || !this.buffer || !this.masterGain) return;

    this.releaseActiveSource();

    const loop = this.getEffectiveLoop();
    let pos = startSec !== undefined ? clamp(startSec, 0, this.duration) : this.offsetSec;
    if (startSec === undefined) {
      if (pos >= this.duration - 0.005) {
        pos = loop.active ? loop.start : 0;
      } else if (loop.active && (pos < loop.start || pos >= loop.end - 0.005)) {
        pos = loop.start;
      }
    } else if (loop.active && pos >= loop.end) {
      pos = loop.start;
    }

    const src = ctx.createBufferSource();
    src.buffer = this.buffer;
    if (loop.active) {
      src.loop = true;
      src.loopStart = loop.start;
      src.loopEnd = loop.end;
    }

    const fadeGain = ctx.createGain();
    const now = ctx.currentTime;
    fadeGain.gain.setValueAtTime(0.0001, now);
    fadeGain.gain.linearRampToValueAtTime(1, now + FADE_SEC);

    src.connect(fadeGain);
    fadeGain.connect(this.masterGain);

    this.source = src;
    this.fadeGain = fadeGain;
    this.startedAtCtxTime = now;
    this.startedOffsetSec = pos;
    this.offsetSec = pos;
    this.isPlaying = true;

    src.onended = () => {
      if (this.source !== src) return;
      this.source = null;
      this.fadeGain = null;
      this.isPlaying = false;
      this.offsetSec = 0;
      this.startedOffsetSec = 0;
      try {
        src.disconnect();
        fadeGain.disconnect();
      } catch {
        // Ignore disconnect errors
      }
      this.emit('state');
      this.scheduleTick();
    };

    src.start(now, pos);
    this.emit(reason);
    this.scheduleTick();
  }

  pause(): void {
    if (!this.isPlaying) return;
    this.playToken++;
    this.offsetSec = this.computeCurrentPlayhead();
    this.startedOffsetSec = this.offsetSec;
    this.releaseActiveSource();
    this.isPlaying = false;
    this.emit('state');
    this.scheduleTick();
  }

  stop(): void {
    this.playToken++;
    this.releaseActiveSource();
    this.isPlaying = false;
    this.offsetSec = 0;
    this.startedOffsetSec = 0;
    if (this.meterLeft <= 0 && this.meterRight <= 0) {
      this.cancelScheduledTick();
    }
    this.emit('state');
    this.scheduleTick();
  }

  seek(sec: number): void {
    const target = clamp(sec, 0, this.duration);
    const wasPlaying = this.isPlaying;
    this.offsetSec = target;
    if (wasPlaying) {
      void this.startPlayback(target, 'seek');
    } else {
      this.startedOffsetSec = target;
      this.emit('seek');
    }
  }

  setVolume(vol: number): void {
    this.masterVolume = clamp(vol, 0, 1.5);
    if (this.ctx && this.masterGain) {
      this.masterGain.gain.setTargetAtTime(this.masterVolume, this.ctx.currentTime, 0.008);
    }
  }

  setLoop(enabled: boolean, startSec: number | null, endSec: number | null): void {
    this.loopEnabled = enabled;
    if (startSec !== null && endSec !== null && startSec > endSec) {
      this.loopStartSec = endSec;
      this.loopEndSec = startSec;
    } else {
      this.loopStartSec = startSec;
      this.loopEndSec = endSec;
    }

    if (this.isPlaying && this.source && this.ctx) {
      const currentPos = this.computeCurrentPlayhead();
      const loop = this.getEffectiveLoop();
      this.source.loop = loop.active;
      if (loop.active) {
        this.source.loopStart = loop.start;
        this.source.loopEnd = loop.end;
        this.startedAtCtxTime = this.ctx.currentTime;
        this.startedOffsetSec = currentPos;
        if (currentPos >= loop.end) {
          void this.startPlayback(loop.start, 'tick');
        }
      } else {
        this.startedAtCtxTime = this.ctx.currentTime;
        this.startedOffsetSec = currentPos;
      }
    }
  }

  auditionMidi(midi: number, durationMs = 150): void {
    if (this.masterVolume <= 0) return;
    try {
      const ctx = this.ensureContext();
      if (ctx.state === 'suspended') {
        void ctx.resume();
      }
      const now = ctx.currentTime;
      const dur = clamp(durationMs, 45, 900) / 1000;
      const freq = 440 * Math.pow(2, (clamp(midi, 24, 108) - 69) / 12);

      // Softly silence any prior drag preview so adjacent notes stay airy and crisp.
      if (this.activeAuditionGain) {
        try {
          this.activeAuditionGain.gain.cancelScheduledValues(now);
          this.activeAuditionGain.gain.setValueAtTime(
            Math.max(this.activeAuditionGain.gain.value, 0.0001),
            now
          );
          this.activeAuditionGain.gain.linearRampToValueAtTime(0, now + 0.012);
        } catch {
          // Ignore ramp failure
        }
      }

      const tri = ctx.createOscillator();
      const sine = ctx.createOscillator();
      tri.type = 'triangle';
      sine.type = 'sine';
      tri.frequency.setValueAtTime(freq, now);
      sine.frequency.setValueAtTime(freq, now);

      const triGain = ctx.createGain();
      const sineGain = ctx.createGain();
      triGain.gain.value = 0.45;
      sineGain.gain.value = 0.55;

      const filter = ctx.createBiquadFilter();
      filter.type = 'lowpass';
      filter.frequency.setValueAtTime(Math.min(2800, freq * 4.2), now);
      filter.Q.value = 0.6;

      const env = ctx.createGain();
      const peak = 0.11;
      env.gain.setValueAtTime(0.0001, now);
      env.gain.linearRampToValueAtTime(peak, now + 0.006);
      env.gain.exponentialRampToValueAtTime(Math.max(peak * 0.55, 0.0001), now + dur * 0.45);
      env.gain.linearRampToValueAtTime(0.0001, now + dur);

      tri.connect(triGain);
      sine.connect(sineGain);
      triGain.connect(filter);
      sineGain.connect(filter);
      filter.connect(env);
      env.connect(this.masterGain ?? ctx.destination);

      this.activeAuditionGain = env;
      tri.start(now);
      sine.start(now);
      const stopAt = now + dur + 0.015;
      tri.stop(stopAt);
      sine.stop(stopAt);
      sine.onended = () => {
        if (this.activeAuditionGain === env) {
          this.activeAuditionGain = null;
        }
        try {
          tri.disconnect();
          sine.disconnect();
          triGain.disconnect();
          sineGain.disconnect();
          filter.disconnect();
          env.disconnect();
        } catch {
          // Ignore cleanup errors
        }
      };
    } catch {
      // Audition hint is strictly non-critical
    }
  }

  async startMicCapture(): Promise<() => Promise<{ pcm: Float32Array; sampleRate: number }>> {
    if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia) {
      throw new Error('当前运行环境不支持麦克风录音，请改用导入 WAV 参考音频。');
    }

    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          channelCount: 1,
          echoCancellation: false,
          noiseSuppression: false,
          autoGainControl: false,
        },
      });
    } catch (err) {
      if (err && typeof err === 'object' && (err as { name?: string }).name === 'OverconstrainedError') {
        try {
          stream = await navigator.mediaDevices.getUserMedia({ audio: true });
        } catch (fallbackErr) {
          throw formatMicError(fallbackErr);
        }
      } else {
        throw formatMicError(err);
      }
    }

    let recordCtx: AudioContext | null = null;
    let source: MediaStreamAudioSourceNode;
    let processor: ScriptProcessorNode;
    let silentSink: GainNode;
    const chunks: Float32Array[] = [];
    let active = true;

    try {
      const Ctor = getAudioContextCtor();
      recordCtx = new Ctor();
      if (recordCtx.state === 'suspended') {
        await recordCtx.resume();
      }

      source = recordCtx.createMediaStreamSource(stream);
      processor = recordCtx.createScriptProcessor(4096, 1, 1);
      silentSink = recordCtx.createGain();
      silentSink.gain.value = 0;

      processor.onaudioprocess = (ev: AudioProcessingEvent) => {
        if (!active) return;
        const input = ev.inputBuffer.getChannelData(0);
        chunks.push(input.slice());
      };

      source.connect(processor);
      processor.connect(silentSink);
      silentSink.connect(recordCtx.destination);
    } catch (err) {
      active = false;
      for (const track of stream.getTracks()) {
        track.stop();
      }
      if (recordCtx) {
        void recordCtx.close().catch(() => {});
      }
      throw formatMicError(err);
    }

    const activeRecordCtx = recordCtx;
    let stopPromise: Promise<{ pcm: Float32Array; sampleRate: number }> | null = null;
    const sampleRate = activeRecordCtx.sampleRate;

    return () => {
      if (stopPromise) return stopPromise;
      stopPromise = (async () => {
        active = false;
        processor.onaudioprocess = null;
        try {
          source.disconnect();
          processor.disconnect();
          silentSink.disconnect();
        } catch {
          // Ignore disconnect errors
        }
        for (const track of stream.getTracks()) {
          track.stop();
        }
        try {
          await activeRecordCtx.close();
        } catch {
          // Ignore close errors
        }
        const pcm = concatFloat32Chunks(chunks);
        if (pcm.length === 0) {
          throw new Error('未采集到有效语音信号，请确认麦克风工作正常后重试。');
        }
        return { pcm, sampleRate };
      })();
      return stopPromise;
    };
  }

  subscribe(listener: PlaybackListener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }
}

export const audioPlayer = new StudioAudioPlayer();
