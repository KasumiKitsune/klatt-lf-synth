import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { AudioBufferSnapshot } from '../../types/studio';
import { useStudioStore } from '../../store/useStudioStore';
import { audioPlayer } from '../../engine/audioPlayer';
import { SegmentedControl } from '../controls';
import '../../views/views.css';

export interface AcousticCanvasProps {
  audio: AudioBufferSnapshot | null;
  height?: number;
  compact?: boolean;
}

type CanvasMode = 'wave-curves' | 'spec-curves' | 'wave-only';

const CANVAS_MODE_OPTIONS: Array<{ value: CanvasMode; label: string }> = [
  { value: 'wave-curves', label: '波形+曲线' },
  { value: 'spec-curves', label: '语谱图+曲线' },
  { value: 'wave-only', label: '仅波形' },
];

/** 原地 radix-2 FFT（Float32 轻量实现，用于实时浅色纸面语谱图） */
function fftInPlace(re: Float32Array, im: Float32Array): void {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    while (j & bit) {
      j ^= bit;
      bit >>= 1;
    }
    j ^= bit;
    if (i < j) {
      const tr = re[i];
      re[i] = re[j];
      re[j] = tr;
      const ti = im[i];
      im[i] = im[j];
      im[j] = ti;
    }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const half = len >> 1;
    const ang = (-2 * Math.PI) / len;
    const wLenRe = Math.cos(ang);
    const wLenIm = Math.sin(ang);
    for (let i = 0; i < n; i += len) {
      let wRe = 1;
      let wIm = 0;
      for (let j = 0; j < half; j++) {
        const uRe = re[i + j];
        const uIm = im[i + j];
        const vRe = re[i + j + half] * wRe - im[i + j + half] * wIm;
        const vIm = re[i + j + half] * wIm + im[i + j + half] * wRe;
        re[i + j] = uRe + vRe;
        im[i + j] = uIm + vIm;
        re[i + j + half] = uRe - vRe;
        im[i + j + half] = uIm - vIm;
        const nextRe = wRe * wLenRe - wIm * wLenIm;
        wIm = wRe * wLenIm + wIm * wLenRe;
        wRe = nextRe;
      }
    }
  }
}

/** 和纸反色灰度-雾蓝 LUT（0 = 云白纸底, 255 = 深墨靛） */
const PAPER_SPEC_LUT: Uint8Array = (() => {
  const stops: Array<[number, number, number, number]> = [
    [0.0, 250, 249, 246],
    [0.24, 236, 240, 245],
    [0.48, 190, 207, 226],
    [0.74, 92, 130, 172],
    [1.0, 26, 52, 82],
  ];
  const lut = new Uint8Array(256 * 3);
  for (let i = 0; i < 256; i++) {
    const t = Math.pow(i / 255, 0.9);
    let s0 = stops[0];
    let s1 = stops[stops.length - 1];
    for (let k = 0; k < stops.length - 1; k++) {
      if (t >= stops[k][0] && t <= stops[k + 1][0]) {
        s0 = stops[k];
        s1 = stops[k + 1];
        break;
      }
    }
    const span = Math.max(1e-6, s1[0] - s0[0]);
    const f = (t - s0[0]) / span;
    lut[i * 3] = Math.round(s0[1] + (s1[1] - s0[1]) * f);
    lut[i * 3 + 1] = Math.round(s0[2] + (s1[2] - s0[2]) * f);
    lut[i * 3 + 2] = Math.round(s0[3] + (s1[3] - s0[3]) * f);
  }
  return lut;
})();

function buildSpectrogramBitmap(
  pcm: Float32Array,
  sampleRate: number,
  maxFreqHz: number
): HTMLCanvasElement | null {
  if (!pcm || pcm.length === 0 || typeof document === 'undefined') return null;
  const fftSize = sampleRate >= 40000 ? 512 : 256;
  const cols = Math.max(24, Math.min(420, Math.ceil(pcm.length / (fftSize * 0.25))));
  const nyquist = sampleRate / 2;
  const maxBin = Math.max(
    4,
    Math.min(fftSize / 2, Math.ceil((maxFreqHz / Math.max(1, nyquist)) * (fftSize / 2)))
  );
  const rows = maxBin + 1;

  const hann = new Float32Array(fftSize);
  for (let i = 0; i < fftSize; i++) {
    hann[i] = 0.5 * (1 - Math.cos((2 * Math.PI * i) / (fftSize - 1)));
  }

  const re = new Float32Array(fftSize);
  const im = new Float32Array(fftSize);
  const dbGrid = new Float32Array(cols * rows);
  let maxDb = -120;

  const usable = Math.max(1, pcm.length - 1);
  for (let c = 0; c < cols; c++) {
    const center = Math.floor((c / Math.max(1, cols - 1)) * usable);
    const start = center - (fftSize >> 1);
    for (let i = 0; i < fftSize; i++) {
      const idx = start + i;
      const sample = idx >= 0 && idx < pcm.length ? pcm[idx] : 0;
      // 轻微预加重以便清晰辨认 F2/F3 共振峰带
      const prev = idx - 1 >= 0 && idx - 1 < pcm.length ? pcm[idx - 1] : 0;
      re[i] = (sample - 0.85 * prev) * hann[i];
      im[i] = 0;
    }
    fftInPlace(re, im);
    const offset = c * rows;
    for (let b = 0; b < rows; b++) {
      const mag = Math.hypot(re[b], im[b]) / fftSize;
      const db = 20 * Math.log10(Math.max(mag, 1e-6));
      dbGrid[offset + b] = db;
      if (db > maxDb) maxDb = db;
    }
  }

  const dynRange = 64;
  const floorDb = maxDb - dynRange;
  const off = document.createElement('canvas');
  off.width = cols;
  off.height = rows;
  const octx = off.getContext('2d');
  if (!octx) return null;
  const img = octx.createImageData(cols, rows);
  const px = img.data;

  for (let c = 0; c < cols; c++) {
    const offset = c * rows;
    for (let b = 0; b < rows; b++) {
      const norm = Math.max(0, Math.min(1, (dbGrid[offset + b] - floorDb) / dynRange));
      const lutIdx = Math.round(norm * 255) * 3;
      const y = rows - 1 - b;
      const pIdx = (y * cols + c) * 4;
      px[pIdx] = PAPER_SPEC_LUT[lutIdx];
      px[pIdx + 1] = PAPER_SPEC_LUT[lutIdx + 1];
      px[pIdx + 2] = PAPER_SPEC_LUT[lutIdx + 2];
      px[pIdx + 3] = 255;
    }
  }
  octx.putImageData(img, 0, 0);
  return off;
}

function drawWaveformBand(
  ctx: CanvasRenderingContext2D,
  samples: Float32Array,
  x0: number,
  yCenter: number,
  width: number,
  halfHeight: number,
  fillStyle: string,
  strokeStyle: string
): void {
  const n = samples.length;
  if (n === 0 || width <= 1) return;

  let peak = 0;
  const stepScan = Math.max(1, Math.floor(n / 8000));
  for (let i = 0; i < n; i += stepScan) {
    const a = Math.abs(samples[i]);
    if (a > peak) peak = a;
  }
  const norm = peak > 1e-4 ? 1 / Math.max(peak, 0.25) : 1;

  const cols = Math.max(1, Math.floor(width));
  const mins = new Float32Array(cols);
  const maxs = new Float32Array(cols);
  const spp = n / cols;

  for (let c = 0; c < cols; c++) {
    const sStart = Math.floor(c * spp);
    const sEnd = Math.max(sStart + 1, Math.min(n, Math.floor((c + 1) * spp)));
    const stride = Math.max(1, Math.floor((sEnd - sStart) / 32));
    let mn = 1;
    let mx = -1;
    for (let i = sStart; i < sEnd; i += stride) {
      const v = samples[i];
      if (v < mn) mn = v;
      if (v > mx) mx = v;
    }
    mins[c] = mn;
    maxs[c] = mx;
  }

  ctx.strokeStyle = '#E6E1D8';
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(x0, Math.round(yCenter) + 0.5);
  ctx.lineTo(x0 + width, Math.round(yCenter) + 0.5);
  ctx.stroke();

  ctx.beginPath();
  for (let c = 0; c < cols; c++) {
    const x = x0 + c + 0.5;
    const y = yCenter - maxs[c] * norm * halfHeight;
    if (c === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  for (let c = cols - 1; c >= 0; c--) {
    const x = x0 + c + 0.5;
    const y = yCenter - mins[c] * norm * halfHeight;
    ctx.lineTo(x, y);
  }
  ctx.closePath();
  ctx.fillStyle = fillStyle;
  ctx.fill();

  ctx.strokeStyle = strokeStyle;
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let c = 0; c < cols; c++) {
    const x = x0 + c + 0.5;
    const yTop = yCenter - maxs[c] * norm * halfHeight;
    const yBot = yCenter - mins[c] * norm * halfHeight;
    ctx.moveTo(x, yTop);
    ctx.lineTo(x, Math.max(yTop + 0.6, yBot));
  }
  ctx.stroke();
}

function drawTrackLine(
  ctx: CanvasRenderingContext2D,
  times: number[],
  values: number[],
  duration: number,
  w: number,
  h: number,
  padT: number,
  padB: number,
  mapY: (v: number) => number,
  color: string,
  lineWidth: number,
  maxJumpRatio = 0.25
): void {
  const len = Math.min(times.length, values.length);
  if (len < 2 || duration <= 0) return;
  const usableH = h - padT - padB;
  ctx.save();
  ctx.strokeStyle = color;
  ctx.lineWidth = lineWidth;
  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';
  ctx.beginPath();
  let penDown = false;
  let prevY = 0;
  for (let i = 0; i < len; i++) {
    const v = values[i];
    if (!Number.isFinite(v) || v <= 0) {
      penDown = false;
      continue;
    }
    const x = (times[i] / duration) * w;
    const y = mapY(v);
    if (!penDown || Math.abs(y - prevY) > usableH * maxJumpRatio) {
      ctx.moveTo(x, y);
      penDown = true;
    } else {
      ctx.lineTo(x, y);
    }
    prevY = y;
  }
  ctx.stroke();
  ctx.restore();
}

export const AcousticCanvas: React.FC<AcousticCanvasProps> = ({
  audio,
  height = 176,
  compact = false,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const baseCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const dimsRef = useRef({ w: 0, h: 0, dpr: 1, dur: 0 });
  const lastDrawnSecRef = useRef(-1);

  const loopEnabled = useStudioStore((s) => s.loopEnabled);
  const loopStartSec = useStudioStore((s) => s.loopStartSec);
  const loopEndSec = useStudioStore((s) => s.loopEndSec);
  const setLoopRegion = useStudioStore((s) => s.setLoopRegion);
  const setLoopEnabled = useStudioStore((s) => s.setLoopEnabled);

  const [mode, setMode] = useState<CanvasMode>('wave-curves');
  const [showF0, setShowF0] = useState(true);
  const [showFormants, setShowFormants] = useState(true);
  const [resizeTick, setResizeTick] = useState(0);
  const [dragLoop, setDragLoop] = useState<{ startX: number; a: number; b: number; moved: boolean } | null>(null);

  const maxFreqHz = useMemo(() => {
    const nyq = (audio?.sampleRate ?? 24000) / 2;
    return Math.min(nyq, 5500);
  }, [audio?.sampleRate]);

  const specBitmap = useMemo(() => {
    if (!audio || mode !== 'spec-curves') return null;
    return buildSpectrogramBitmap(audio.pcmMono, audio.sampleRate, maxFreqHz);
  }, [audio, mode, maxFreqHz]);

  const hasAudio = Boolean(audio);

  const compositePlayhead = useCallback((sec: number, force = false) => {
    const canvas = canvasRef.current;
    const base = baseCanvasRef.current;
    const { w, h, dpr, dur } = dimsRef.current;
    if (!canvas || !base || w <= 0 || h <= 0 || dur <= 0) return;
    if (!force && sec === lastDrawnSecRef.current) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(base, 0, 0);

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const clampedHead = Math.max(0, Math.min(dur, sec));
    const headX = (clampedHead / dur) * w;
    ctx.strokeStyle = '#1F2328';
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(headX + 0.5, 0);
    ctx.lineTo(headX + 0.5, h);
    ctx.stroke();
    ctx.fillStyle = '#255C99';
    ctx.beginPath();
    ctx.moveTo(headX - 4.5, 0);
    ctx.lineTo(headX + 5.5, 0);
    ctx.lineTo(headX + 0.5, 6);
    ctx.closePath();
    ctx.fill();
    lastDrawnSecRef.current = sec;
  }, []);

  useEffect(() => {
    const el = wrapRef.current;
    if (!hasAudio || !el) return;
    const bump = () => setResizeTick((t) => t + 1);
    const ro = new ResizeObserver(bump);
    ro.observe(el);

    let mql: MediaQueryList | null = null;
    const watchDpr = () => {
      if (mql) mql.removeEventListener('change', handleDprChange);
      mql = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
      mql.addEventListener('change', handleDprChange);
    };
    const handleDprChange = () => {
      bump();
      watchDpr();
    };
    watchDpr();

    return () => {
      ro.disconnect();
      if (mql) mql.removeEventListener('change', handleDprChange);
    };
  }, [hasAudio]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !audio) {
      dimsRef.current = { w: 0, h: 0, dpr: 1, dur: 0 };
      lastDrawnSecRef.current = -1;
      return;
    }
    const rect = canvas.getBoundingClientRect();
    const w = Math.max(1, Math.floor(rect.width));
    const h = Math.max(1, Math.floor(rect.height));
    const dpr = Math.min(window.devicePixelRatio || 1, 2.5);
    const physW = Math.round(w * dpr);
    const physH = Math.round(h * dpr);
    if (canvas.width !== physW || canvas.height !== physH) {
      canvas.width = physW;
      canvas.height = physH;
    }
    let base = baseCanvasRef.current;
    if (!base) {
      base = document.createElement('canvas');
      baseCanvasRef.current = base;
    }
    if (base.width !== physW || base.height !== physH) {
      base.width = physW;
      base.height = physH;
    }

    const ctx = base.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const dur = Math.max(1e-4, audio.duration);
    const padT = 8;
    const padB = 8;
    const plotH = Math.max(16, h - padT - padB);

    // 底色
    ctx.fillStyle = '#FAF9F6';
    ctx.fillRect(0, 0, w, h);

    // 底层：语谱图 或 波形
    if (mode === 'spec-curves' && specBitmap) {
      ctx.imageSmoothingEnabled = true;
      ctx.drawImage(specBitmap, 0, padT, w, plotH);
      // 柔和频率参考横线
      ctx.strokeStyle = 'rgba(31, 35, 40, 0.08)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let hz = 1000; hz < maxFreqHz; hz += 1000) {
        const y = Math.round(padT + (1 - hz / maxFreqHz) * plotH) + 0.5;
        ctx.moveTo(0, y);
        ctx.lineTo(w, y);
      }
      ctx.stroke();
    } else {
      // 细时间网格
      const timeStep = dur <= 1.2 ? 0.2 : dur <= 3.5 ? 0.5 : dur <= 10 ? 1 : 2;
      ctx.strokeStyle = '#EFECE5';
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let t = timeStep; t < dur; t += timeStep) {
        const x = Math.round((t / dur) * w) + 0.5;
        ctx.moveTo(x, 0);
        ctx.lineTo(x, h);
      }
      ctx.stroke();

      const curveAlpha = mode === 'wave-curves' && audio.curves && (showF0 || showFormants) ? 0.55 : 1;
      if (audio.isStereo && audio.pcmLeft && audio.pcmRight) {
        const bandH = plotH * 0.5;
        drawWaveformBand(
          ctx,
          audio.pcmLeft,
          0,
          padT + bandH * 0.5,
          w,
          bandH * 0.42,
          `rgba(37, 92, 153, ${0.15 * curveAlpha})`,
          `rgba(37, 92, 153, ${0.56 * curveAlpha})`
        );
        ctx.strokeStyle = '#E4DFD6';
        ctx.beginPath();
        ctx.moveTo(0, Math.round(padT + bandH) + 0.5);
        ctx.lineTo(w, Math.round(padT + bandH) + 0.5);
        ctx.stroke();
        drawWaveformBand(
          ctx,
          audio.pcmRight,
          0,
          padT + bandH * 1.5,
          w,
          bandH * 0.42,
          `rgba(66, 122, 93, ${0.15 * curveAlpha})`,
          `rgba(66, 122, 93, ${0.56 * curveAlpha})`
        );
        ctx.fillStyle = '#5D626B';
        ctx.font = '600 10px "IBM Plex Mono", ui-monospace, monospace';
        ctx.fillText('L', 6, padT + 11);
        ctx.fillText('R', 6, padT + bandH + 11);
      } else {
        drawWaveformBand(
          ctx,
          audio.pcmMono,
          0,
          padT + plotH * 0.5,
          w,
          plotH * 0.43,
          `rgba(37, 92, 153, ${0.14 * curveAlpha})`,
          `rgba(37, 92, 153, ${0.48 * curveAlpha})`
        );
      }
    }

    // 音节竖向微界线
    const syllables = audio.groundTruth?.syllables ?? [];
    if (syllables.length > 0 && syllables.length <= 120) {
      ctx.strokeStyle = 'rgba(31, 35, 40, 0.08)';
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (const s of syllables) {
        if (s.xmin > 0 && s.xmin < dur) {
          const x = Math.round((s.xmin / dur) * w) + 0.5;
          ctx.moveTo(x, 0);
          ctx.lineTo(x, h);
        }
      }
      ctx.stroke();
    }

    // 叠加 F1–F3 与 F0
    const curves = audio.curves;
    if (mode !== 'wave-only' && curves && curves.times.length > 1) {
      if (showFormants) {
        const mapFreqY = (hz: number) => {
          const clamped = Math.max(0, Math.min(maxFreqHz, hz));
          return padT + (1 - clamped / maxFreqHz) * plotH;
        };
        drawTrackLine(ctx, curves.times, curves.f1, dur, w, h, padT, padB, mapFreqY, '#255C99', 1.25, 0.32);
        drawTrackLine(ctx, curves.times, curves.f2, dur, w, h, padT, padB, mapFreqY, '#427A5D', 1.25, 0.32);
        drawTrackLine(ctx, curves.times, curves.f3, dur, w, h, padT, padB, mapFreqY, '#6D5B97', 1.15, 0.32);
      }

      if (showF0) {
        let f0Min = Infinity;
        let f0Max = 0;
        for (const v of curves.f0) {
          if (Number.isFinite(v) && v > 30) {
            if (v < f0Min) f0Min = v;
            if (v > f0Max) f0Max = v;
          }
        }
        if (f0Max > 0 && f0Min < Infinity) {
          const lo = Math.max(45, f0Min * 0.8);
          const hi = Math.max(lo + 40, f0Max * 1.16);
          const logLo = Math.log2(lo);
          const logHi = Math.log2(hi);
          const mapF0Y = (hz: number) => {
            const norm = (Math.log2(Math.max(lo, Math.min(hi, hz))) - logLo) / (logHi - logLo);
            return padT + (1 - norm) * plotH;
          };
          drawTrackLine(ctx, curves.times, curves.f0, dur, w, h, padT, padB, mapF0Y, '#C26152', 1.9, 0.28);

          if (!compact) {
            ctx.fillStyle = 'rgba(194, 97, 82, 0.86)';
            ctx.font = '10px "IBM Plex Mono", ui-monospace, monospace';
            ctx.textAlign = 'right';
            ctx.textBaseline = 'top';
            ctx.fillText(`${Math.round(hi)} Hz`, w - 6, padT + 2);
            ctx.textBaseline = 'bottom';
            ctx.fillText(`${Math.round(lo)} Hz`, w - 6, h - padB - 2);
            ctx.textAlign = 'left';
          }
        }
      }

      if (mode === 'spec-curves' && !compact) {
        ctx.font = '600 10px "IBM Plex Mono", ui-monospace, monospace';
        ctx.textAlign = 'left';
        const drawFreqPill = (text: string, yTop: number) => {
          const tw = ctx.measureText(text).width;
          const px = 4;
          const pillW = tw + px * 2;
          const pillH = 14;
          const x = 5;
          ctx.fillStyle = 'rgba(250, 249, 246, 0.9)';
          ctx.strokeStyle = 'rgba(217, 211, 199, 0.85)';
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.roundRect(x, yTop, pillW, pillH, 3);
          ctx.fill();
          ctx.stroke();
          ctx.fillStyle = '#1F2328';
          ctx.textBaseline = 'middle';
          ctx.fillText(text, x + px, yTop + pillH / 2 + 0.5);
        };
        drawFreqPill(`${(maxFreqHz / 1000).toFixed(1)} kHz`, padT + 2);
        drawFreqPill('0 kHz', h - padB - 16);
      }
    }

    // A-B 循环区间遮罩
    const activeA = dragLoop?.moved ? Math.min(dragLoop.a, dragLoop.b) : loopEnabled ? loopStartSec : null;
    const activeB = dragLoop?.moved ? Math.max(dragLoop.a, dragLoop.b) : loopEnabled ? loopEndSec : null;
    if (activeA !== null && activeB !== null && activeB - activeA > 0.01) {
      const xa = (activeA / dur) * w;
      const xb = (activeB / dur) * w;
      ctx.fillStyle = 'rgba(37, 92, 153, 0.12)';
      ctx.fillRect(xa, 0, xb - xa, h);
      ctx.strokeStyle = 'rgba(37, 92, 153, 0.72)';
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(xa + 0.5, 0);
      ctx.lineTo(xa + 0.5, h);
      ctx.moveTo(xb - 0.5, 0);
      ctx.lineTo(xb - 0.5, h);
      ctx.stroke();
    }

    dimsRef.current = { w, h, dpr, dur };
    lastDrawnSecRef.current = -1;
    compositePlayhead(audioPlayer.getPlayheadSec(), true);
  }, [audio, mode, showF0, showFormants, specBitmap, maxFreqHz, loopEnabled, loopStartSec, loopEndSec, dragLoop, resizeTick, compact, compositePlayhead]);

  useEffect(() => {
    if (!hasAudio) return;
    return audioPlayer.subscribe((evt) => compositePlayhead(evt.playheadSec));
  }, [hasAudio, compositePlayhead]);

  const timeFromClientX = (clientX: number): number => {
    const el = wrapRef.current;
    if (!el || !audio || audio.duration <= 0) return 0;
    const rect = el.getBoundingClientRect();
    const frac = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    return frac * audio.duration;
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!audio || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const t = timeFromClientX(e.clientX);
    setDragLoop({ startX: e.clientX, a: t, b: t, moved: false });
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragLoop || !audio) return;
    const t = timeFromClientX(e.clientX);
    const moved = dragLoop.moved || Math.abs(e.clientX - dragLoop.startX) >= 5;
    setDragLoop({ ...dragLoop, b: t, moved });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragLoop || !audio) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    const a = Math.min(dragLoop.a, dragLoop.b);
    const b = Math.max(dragLoop.a, dragLoop.b);
    if (dragLoop.moved && b - a >= 0.03) {
      setLoopRegion(a, b);
      setLoopEnabled(true);
      audioPlayer.setLoop(true, a, b);
      audioPlayer.seek(a);
    } else {
      audioPlayer.seek(dragLoop.a);
    }
    setDragLoop(null);
  };

  const clearLoop = () => {
    setLoopRegion(null, null);
    setLoopEnabled(false);
    audioPlayer.setLoop(false, 0, 0);
  };

  const hasCurves = Boolean(audio?.curves && audio.curves.times.length > 1);
  const syllables = audio?.groundTruth?.syllables ?? [];
  const phones = audio?.groundTruth?.phones ?? [];
  const dur = Math.max(1e-4, audio?.duration ?? 1);

  return (
    <div className="ac-box">
      <div className="ac-toolbar">
        <div className="ac-toolbar__left">
          {audio ? (
            <span className="ac-meta tabular">
              {audio.duration.toFixed(2)}s · {(audio.sampleRate / 1000).toFixed(1).replace(/\.0$/, '')} kHz
              {audio.isStereo ? ' · 立体声' : ' · 单声道'}
              {!compact ? ` · ${Math.round(audio.synthMs)} ms` : ''}
            </span>
          ) : (
            <span className="ac-meta">声学监测画布</span>
          )}
          {loopEnabled && loopStartSec !== null && loopEndSec !== null && (
            <button type="button" className="sv-btn sv-btn-sm sv-btn-active" onClick={clearLoop} title="点击清除 A-B 循环区间">
              <span className="mono">
                A-B {loopStartSec.toFixed(2)}–{loopEndSec.toFixed(2)}s ×
              </span>
            </button>
          )}
        </div>

        <div className="ac-toolbar__right">
          {mode !== 'wave-only' && (
            <>
              <button
                type="button"
                className={`sv-btn sv-btn-sm ${showF0 ? 'sv-btn-active' : ''}`}
                disabled={!hasCurves}
                onClick={() => setShowF0((v) => !v)}
              >
                <span className="ac-legend-dot" style={{ background: 'var(--polarity-pressed)' }} />
                F0
              </button>
              <button
                type="button"
                className={`sv-btn sv-btn-sm ${showFormants ? 'sv-btn-active' : ''}`}
                disabled={!hasCurves}
                onClick={() => setShowFormants((v) => !v)}
                title="叠加 F1（靛蓝）/ F2（若草）/ F3（鸢尾）共振峰轨迹"
              >
                <span className="ac-legend-dot" style={{ background: 'var(--accent-primary)' }} />
                <span className="ac-legend-dot" style={{ background: 'var(--status-safe)' }} />
                <span className="ac-legend-dot" style={{ background: '#6D5B97' }} />
                F1–F3
              </button>
            </>
          )}

          <SegmentedControl
            size="sm"
            value={mode}
            options={CANVAS_MODE_OPTIONS}
            onChange={setMode}
          />
        </div>
      </div>

      {!audio ? (
        <div className="ac-empty" style={{ height }}>
          点击合成后即可在此查看波形、纸面语谱图、基频与共振峰轨迹
        </div>
      ) : (
        <>
          <div
            ref={wrapRef}
            className="ac-canvas-wrap"
            style={{ height }}
            onPointerDown={handlePointerDown}
            onPointerMove={handlePointerMove}
            onPointerUp={handlePointerUp}
            onDoubleClick={clearLoop}
            title="单击跳转播放头，横向拖拽设定 A-B 循环区间，双击清除循环"
          >
            <canvas ref={canvasRef} className="ac-canvas" />
          </div>

          {(syllables.length > 0 || phones.length > 0) && (
            <div className="ac-gt">
              {syllables.length > 0 && (
                <div className="ac-gt__row">
                  {syllables.map((s, idx) => {
                    const leftPct = (s.xmin / dur) * 100;
                    const widthPct = Math.max(0.2, ((s.xmax - s.xmin) / dur) * 100);
                    return (
                      <div
                        key={`syl-${idx}`}
                        className="ac-gt__cell"
                        style={{ left: `${leftPct}%`, width: `${widthPct}%` }}
                        title={`${s.text || '·'} (${s.xmin.toFixed(3)}–${s.xmax.toFixed(3)}s)`}
                      >
                        {widthPct >= 1.8 ? s.text || '·' : ''}
                      </div>
                    );
                  })}
                </div>
              )}
              {!compact && phones.length > 0 && (
                <div className="ac-gt__row ac-gt__row--phones">
                  {phones.map((p, idx) => {
                    const leftPct = (p.xmin / dur) * 100;
                    const widthPct = Math.max(0.15, ((p.xmax - p.xmin) / dur) * 100);
                    return (
                      <div
                        key={`ph-${idx}`}
                        className="ac-gt__cell"
                        style={{ left: `${leftPct}%`, width: `${widthPct}%` }}
                        title={`${p.text} [${p.role}] (${p.xmin.toFixed(3)}–${p.xmax.toFixed(3)}s)`}
                      >
                        {widthPct >= 1.4 ? p.text : ''}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
};

export default AcousticCanvas;
