import React, { useEffect, useRef } from 'react';
import type { VoicePrint } from 'klatt-lf-synth';
import { useStudioStore } from '../../store/useStudioStore';
import '../../views/views.css';

export interface VoicePrintChartsProps {
  voicePrint: VoicePrint | null;
}

/** 轻量原地 radix-2 复数 FFT（要求 n 为 2 的幂） */
function fftRadix2(re: Float64Array, im: Float64Array): void {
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

function drawResidual(canvas: HTMLCanvasElement, vp: VoicePrint): void {
  const rect = canvas.getBoundingClientRect();
  const w = Math.max(1, Math.floor(rect.width));
  const h = Math.max(1, Math.floor(rect.height));
  const dpr = Math.min(window.devicePixelRatio || 1, 2.5);
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);

  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

  // 云白和纸底色
  ctx.fillStyle = '#FAF9F6';
  ctx.fillRect(0, 0, w, h);

  const padL = 44;
  const padR = 10;
  const padT = 12;
  const padB = 22;
  const plotW = Math.max(10, w - padL - padR);
  const plotH = Math.max(10, h - padT - padB);
  const midY = padT + plotH * 0.5;

  // 辅助网格
  ctx.strokeStyle = '#EAE6DE';
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (const frac of [0.25, 0.5, 0.75]) {
    const x = Math.round(padL + plotW * frac) + 0.5;
    ctx.moveTo(x, padT);
    ctx.lineTo(x, padT + plotH);
  }
  for (const frac of [0.15, 0.85]) {
    const y = Math.round(padT + plotH * frac) + 0.5;
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + plotW, y);
  }
  ctx.stroke();

  // GCI 参考相位置 (0.60)
  const gciX = padL + plotW * 0.6;
  ctx.save();
  ctx.strokeStyle = 'rgba(194, 97, 82, 0.45)';
  ctx.setLineDash([3, 3]);
  ctx.beginPath();
  ctx.moveTo(gciX, padT);
  ctx.lineTo(gciX, padT + plotH);
  ctx.stroke();
  ctx.restore();

  // 零轴
  ctx.strokeStyle = '#CFC9BE';
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(padL, Math.round(midY) + 0.5);
  ctx.lineTo(padL + plotW, Math.round(midY) + 0.5);
  ctx.stroke();

  const data = vp.glottalResidual256;
  const len = data?.length ?? 0;
  let peak = 0;
  for (let i = 0; i < len; i++) {
    const a = Math.abs(data[i]);
    if (a > peak) peak = a;
  }
  const scale = peak > 1e-6 ? peak : 1;
  const ampY = plotH * 0.42;

  if (len > 1) {
    ctx.beginPath();
    ctx.moveTo(padL, midY);
    for (let i = 0; i < len; i++) {
      const x = padL + (i / (len - 1)) * plotW;
      const y = midY - (data[i] / scale) * ampY;
      ctx.lineTo(x, y);
    }
    ctx.lineTo(padL + plotW, midY);
    ctx.closePath();
    ctx.fillStyle = 'rgba(37, 92, 153, 0.14)';
    ctx.fill();

    ctx.beginPath();
    for (let i = 0; i < len; i++) {
      const x = padL + (i / (len - 1)) * plotW;
      const y = midY - (data[i] / scale) * ampY;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = '#255C99';
    ctx.lineWidth = 1.6;
    ctx.lineJoin = 'round';
    ctx.stroke();
  }

  // 坐标刻度标注
  ctx.fillStyle = '#636973';
  ctx.font = '10px "IBM Plex Mono", ui-monospace, monospace';
  ctx.textAlign = 'right';
  ctx.textBaseline = 'middle';
  const peakTxt = peak >= 0.01 ? peak.toFixed(2) : peak.toExponential(0);
  ctx.fillText(`+${peakTxt}`, padL - 5, padT + plotH * 0.1);
  ctx.fillText('0', padL - 5, midY);
  ctx.fillText(`-${peakTxt}`, padL - 5, padT + plotH * 0.9);

  ctx.textBaseline = 'top';
  ctx.textAlign = 'left';
  ctx.fillText('0', padL, padT + plotH + 5);
  ctx.textAlign = 'center';
  ctx.fillStyle = '#A44736';
  ctx.fillText('GCI 0.6', gciX, padT + plotH + 5);
  ctx.fillStyle = '#636973';
  ctx.textAlign = 'right';
  ctx.fillText('256', padL + plotW, padT + plotH + 5);
}

function drawCavityResponse(canvas: HTMLCanvasElement, vp: VoicePrint): void {
  const rect = canvas.getBoundingClientRect();
  const w = Math.max(1, Math.floor(rect.width));
  const h = Math.max(1, Math.floor(rect.height));
  const dpr = Math.min(window.devicePixelRatio || 1, 2.5);
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);

  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

  ctx.fillStyle = '#FAF9F6';
  ctx.fillRect(0, 0, w, h);

  const padL = 44;
  const padR = 12;
  const padT = 12;
  const padB = 22;
  const plotW = Math.max(10, w - padL - padR);
  const plotH = Math.max(10, h - padT - padB);

  const fftSize = 512;
  const re = new Float64Array(fftSize);
  const im = new Float64Array(fftSize);
  const fir = vp.cavityFir64;
  const taps = Math.min(fir?.length ?? 0, fftSize);
  for (let i = 0; i < taps; i++) {
    re[i] = fir[i];
  }
  fftRadix2(re, im);

  const bins = fftSize / 2 + 1;
  const magsDb = new Float64Array(bins);
  let minObserved = Infinity;
  let maxObserved = -Infinity;
  for (let i = 0; i < bins; i++) {
    const mag = Math.hypot(re[i], im[i]);
    const db = 20 * Math.log10(Math.max(mag, 1e-4));
    magsDb[i] = db;
    if (db < minObserved) minObserved = db;
    if (db > maxObserved) maxObserved = db;
  }

  const dbMin = Math.min(-18, Math.floor(minObserved / 6) * 6);
  const dbMax = Math.max(12, Math.ceil(maxObserved / 6) * 6);
  const dbSpan = Math.max(12, dbMax - dbMin);
  const toY = (db: number) => {
    const clamped = Math.max(dbMin, Math.min(dbMax, db));
    return padT + ((dbMax - clamped) / dbSpan) * plotH;
  };

  const nyquistKhz = (vp.sampleRate || 24000) / 2000;
  const freqStep = nyquistKhz <= 8 ? 1 : nyquistKhz <= 14 ? 2 : 4;

  // 网格线
  ctx.strokeStyle = '#EAE6DE';
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let db = Math.ceil(dbMin / 6) * 6; db <= dbMax; db += 6) {
    if (db === 0) continue;
    const y = Math.round(toY(db)) + 0.5;
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + plotW, y);
  }
  for (let khz = freqStep; khz < nyquistKhz; khz += freqStep) {
    const x = Math.round(padL + (khz / nyquistKhz) * plotW) + 0.5;
    ctx.moveTo(x, padT);
    ctx.lineTo(x, padT + plotH);
  }
  ctx.stroke();

  // 0 dB 基准线
  const zeroY = toY(0);
  ctx.strokeStyle = '#CFC9BE';
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(padL, Math.round(zeroY) + 0.5);
  ctx.lineTo(padL + plotW, Math.round(zeroY) + 0.5);
  ctx.stroke();

  // 填充面积与曲线
  if (taps > 0) {
    ctx.beginPath();
    ctx.moveTo(padL, zeroY);
    for (let i = 0; i < bins; i++) {
      const x = padL + (i / (bins - 1)) * plotW;
      const y = toY(magsDb[i]);
      ctx.lineTo(x, y);
    }
    ctx.lineTo(padL + plotW, zeroY);
    ctx.closePath();
    ctx.fillStyle = 'rgba(66, 122, 93, 0.14)';
    ctx.fill();

    ctx.beginPath();
    for (let i = 0; i < bins; i++) {
      const x = padL + (i / (bins - 1)) * plotW;
      const y = toY(magsDb[i]);
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = '#427A5D';
    ctx.lineWidth = 1.65;
    ctx.lineJoin = 'round';
    ctx.stroke();
  }

  // dB 与 kHz 刻度标注
  ctx.fillStyle = '#636973';
  ctx.font = '10px "IBM Plex Mono", ui-monospace, monospace';
  ctx.textAlign = 'right';
  ctx.textBaseline = 'middle';
  ctx.fillText(`+${dbMax}`, padL - 5, padT + 4);
  ctx.fillText('0 dB', padL - 5, zeroY);
  ctx.fillText(`${dbMin}`, padL - 5, padT + plotH - 4);

  ctx.textBaseline = 'top';
  ctx.textAlign = 'left';
  ctx.fillText('0', padL, padT + plotH + 5);
  const nyqLabel = `${Number.isInteger(nyquistKhz) ? nyquistKhz : nyquistKhz.toFixed(1)} kHz`;
  const nyqReserve = ctx.measureText(nyqLabel).width + 14;
  ctx.textAlign = 'center';
  for (let khz = freqStep; khz < nyquistKhz - freqStep * 0.4; khz += freqStep) {
    const x = padL + (khz / nyquistKhz) * plotW;
    if (x < padL + 18 || padL + plotW - x < nyqReserve) continue;
    ctx.fillText(`${khz}k`, x, padT + plotH + 5);
  }
  ctx.textAlign = 'right';
  ctx.fillText(nyqLabel, padL + plotW, padT + plotH + 5);
}

export const VoicePrintCharts: React.FC<VoicePrintChartsProps> = ({ voicePrint }) => {
  const disclosure = useStudioStore((s) => s.disclosure);
  const showApi = disclosure !== 'friendly';
  const residualRef = useRef<HTMLCanvasElement | null>(null);
  const cavityRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    if (!voicePrint) return;
    const render = () => {
      if (residualRef.current) drawResidual(residualRef.current, voicePrint);
      if (cavityRef.current) drawCavityResponse(cavityRef.current, voicePrint);
    };
    render();
    const ro = new ResizeObserver(render);
    if (residualRef.current) ro.observe(residualRef.current);
    if (cavityRef.current) ro.observe(cavityRef.current);

    let mql: MediaQueryList | null = null;
    const watchDpr = () => {
      if (mql) mql.removeEventListener('change', handleDprChange);
      mql = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
      mql.addEventListener('change', handleDprChange);
    };
    const handleDprChange = () => {
      render();
      watchDpr();
    };
    watchDpr();

    return () => {
      ro.disconnect();
      if (mql) mql.removeEventListener('change', handleDprChange);
    };
  }, [voicePrint]);

  if (!voicePrint) {
    return (
      <div className="vp-charts-grid">
        <div className="vp-chart-card">
          <div className="vp-chart-card__head">
            <span>声门残差波形</span>
            <span className="vp-chart-card__sub">{showApi ? 'glottalResidual256' : '256 采样点'}</span>
          </div>
          <div className="ac-empty" style={{ height: 148 }}>
            暂无声纹数据
          </div>
        </div>
        <div className="vp-chart-card">
          <div className="vp-chart-card__head">
            <span>腔体着色频响</span>
            <span className="vp-chart-card__sub">{showApi ? 'cavityFir64' : '64 阶滤波'}</span>
          </div>
          <div className="ac-empty" style={{ height: 148 }}>
            暂无声纹数据
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="vp-charts-grid">
      <div className="vp-chart-card">
        <div className="vp-chart-card__head">
          <span>声门残差波形</span>
          <span className="vp-chart-card__sub">
            {showApi ? 'glottalResidual256 · mix ' : '混合 '}
            {Math.round(voicePrint.residualMix * 100)}%
          </span>
        </div>
        <canvas ref={residualRef} className="vp-chart-canvas" />
      </div>
      <div className="vp-chart-card">
        <div className="vp-chart-card__head">
          <span>腔体着色滤波器</span>
          <span className="vp-chart-card__sub">
            {showApi ? 'cavityFir64 · mix ' : '混合 '}
            {Math.round(voicePrint.cavityMix * 100)}%
          </span>
        </div>
        <canvas ref={cavityRef} className="vp-chart-canvas" />
      </div>
    </div>
  );
};

export default VoicePrintCharts;
