import React, { useEffect, useMemo, useRef, useState } from 'react';
import type { GroundTruth, SingingGroundTruth } from 'klatt-lf-synth';
import { audioPlayer, type PlaybackEvent } from '../../engine/audioPlayer';
import { synthesizeActiveTab } from '../../engine/synthActions';
import { isMacPlatform } from '../../platform/desktop';
import { useStudioStore } from '../../store/useStudioStore';
import {
  IconDownload,
  IconExportCode,
  IconLoop,
  IconMute,
  IconPause,
  IconPlay,
  IconRefresh,
  IconStop,
  IconVolume,
} from '../icons/StudioIcons';
import './layout.css';

interface DisplayToken {
  label: string;
  startSec: number;
  endSec: number;
}

function formatTime(sec: number): string {
  const safe = Math.max(0, Number.isFinite(sec) ? sec : 0);
  const mins = Math.floor(safe / 60);
  const rem = safe - mins * 60;
  return `${String(mins).padStart(2, '0')}:${rem.toFixed(1).padStart(4, '0')}`;
}

function formatBarBeat(sec: number, bpm: number): string {
  const beatsTotal = Math.max(0, (sec * bpm) / 60);
  const bar = Math.floor(beatsTotal / 4) + 1;
  const beat = Math.floor(beatsTotal % 4) + 1;
  return `${bar}:${beat}`;
}

function extractTokens(
  gt: GroundTruth | SingingGroundTruth | undefined,
  isSinging: boolean | undefined
): DisplayToken[] {
  if (!gt) return [];
  if (isSinging) {
    const sgt = gt as SingingGroundTruth;
    const syllables = Array.isArray(sgt.syllables) ? sgt.syllables : [];
    return syllables
      .filter((n) => !n.isRest && typeof n.text === 'string' && n.text.trim() !== '')
      .map((n) => ({
        label: n.text === '-' || n.isMelisma ? '～' : n.text,
        startSec: n.xmin,
        endSec: n.xmax,
      }));
  }
  const tgt = gt as GroundTruth;
  const syllables = Array.isArray(tgt.syllables) ? tgt.syllables : [];
  return syllables
    .filter((s) => typeof s.text === 'string' && s.text.trim() !== '' && s.text !== 'sil' && s.text !== 'sp')
    .map((s) => ({
      label: s.text.trim(),
      startSec: s.xmin,
      endSec: s.xmax,
    }));
}

function findActiveTokenIdx(tokens: DisplayToken[], sec: number): number {
  if (tokens.length === 0) return -1;
  for (let i = 0; i < tokens.length; i++) {
    if (sec >= tokens[i].startSec && sec <= tokens[i].endSec + 0.04) {
      return i;
    }
  }
  return -1;
}

function applyMeterFill(el: HTMLDivElement | null, level: number, playing: boolean): void {
  if (!el) return;
  const pct = level > 0 ? Math.max(0.02, Math.min(1, Math.pow(level, 0.65))) : 0;
  el.style.transform = `scaleY(${(playing ? pct : 0).toFixed(4)})`;
  const nextClass =
    level >= 0.92 ? 'sv-ppm-fill is-hot' : level >= 0.72 ? 'sv-ppm-fill is-mid' : 'sv-ppm-fill';
  if (el.className !== nextClass) {
    el.className = nextClass;
  }
}

export const TransportBar: React.FC = () => {
  const engineReady = useStudioStore((s) => s.engineReady);
  const isSynthesizing = useStudioStore((s) => s.isSynthesizing);
  const synthStatus = useStudioStore((s) => s.synthStatus);
  const audio = useStudioStore((s) => s.audio);
  const activeTab = useStudioStore((s) => s.activeTab);
  const disclosure = useStudioStore((s) => s.disclosure);
  const isPlaying = useStudioStore((s) => s.isPlaying);
  const loopEnabled = useStudioStore((s) => s.loopEnabled);
  const loopStartSec = useStudioStore((s) => s.loopStartSec);
  const loopEndSec = useStudioStore((s) => s.loopEndSec);
  const masterVolume = useStudioStore((s) => s.masterVolume);
  const exportPopoverOpen = useStudioStore((s) => s.exportPopoverOpen);
  const codeDrawerOpen = useStudioStore((s) => s.codeDrawerOpen);

  const setLoopEnabled = useStudioStore((s) => s.setLoopEnabled);
  const setLoopRegion = useStudioStore((s) => s.setLoopRegion);
  const setMasterVolume = useStudioStore((s) => s.setMasterVolume);
  const setExportPopoverOpen = useStudioStore((s) => s.setExportPopoverOpen);
  const setCodeDrawerOpen = useStudioStore((s) => s.setCodeDrawerOpen);
  const openContextMenu = useStudioStore((s) => s.openContextMenu);

  const canvasRef = useRef<HTMLCanvasElement>(null);
  const waveWrapRef = useRef<HTMLDivElement>(null);
  const gainTrackRef = useRef<HTMLDivElement>(null);
  const meterLeftRef = useRef<HTMLDivElement>(null);
  const meterRightRef = useRef<HTMLDivElement>(null);
  const timecodeCurRef = useRef<HTMLSpanElement>(null);
  const barBeatRef = useRef<HTMLSpanElement>(null);
  const waveSizeRef = useRef({ width: 0, height: 0, dpr: 1 });
  const lastDrawnSecRef = useRef(-1);
  const drawWaveRef = useRef<(sec: number, force?: boolean) => void>(() => {});
  const activeTokenIdxRef = useRef(-1);
  const prevVolRef = useRef(0.9);
  const dragModeRef = useRef<'none' | 'seek' | 'loop'>('none');
  const loopAnchorRef = useRef(0);
  const [activeTokenIdx, setActiveTokenIdx] = useState(-1);

  const modKey = isMacPlatform() ? '⌘' : 'Ctrl+';

  const peaks = useMemo(() => {
    if (!audio || audio.pcmMono.length === 0) return null;
    const bins = 220;
    const src = audio.pcmMono;
    const step = Math.max(1, Math.floor(src.length / bins));
    const arr = new Float32Array(bins);
    let maxVal = 0.001;
    for (let i = 0; i < bins; i++) {
      const start = i * step;
      const end = Math.min(src.length, start + step);
      let peak = 0;
      for (let j = start; j < end; j++) {
        const v = Math.abs(src[j]);
        if (v > peak) peak = v;
      }
      arr[i] = peak;
      if (peak > maxVal) maxVal = peak;
    }
    const norm = Math.max(maxVal, 0.25);
    for (let i = 0; i < bins; i++) {
      arr[i] = Math.min(1, arr[i] / norm);
    }
    return arr;
  }, [audio]);

  const tokens = useMemo(
    () => extractTokens(audio?.groundTruth, audio?.isSingingGt),
    [audio?.groundTruth, audio?.isSingingGt]
  );

  const metaCtxRef = useRef({ bpm: audio?.bpm, tokens });
  metaCtxRef.current = { bpm: audio?.bpm, tokens };

  const visibleTokens = useMemo(() => {
    if (tokens.length === 0) return [];
    const anchor = activeTokenIdx >= 0 ? activeTokenIdx : 0;
    const windowSize = 11;
    const start = Math.max(0, Math.min(tokens.length - windowSize, anchor - 5));
    return tokens.slice(start, start + windowSize).map((tok, offset) => ({
      ...tok,
      index: start + offset,
    }));
  }, [tokens, activeTokenIdx]);

  // Keep drawWave callback bound to latest waveform/loop props without recreating ResizeObserver
  useEffect(() => {
    drawWaveRef.current = (sec: number, force = false) => {
      if (!force && sec === lastDrawnSecRef.current) return;
      const canvas = canvasRef.current;
      const wrap = waveWrapRef.current;
      if (!canvas || !wrap) return;

      let { width, height, dpr } = waveSizeRef.current;
      const liveDpr = Math.min(2.5, window.devicePixelRatio || 1);
      if (width <= 0 || height <= 0 || dpr !== liveDpr) {
        const rect = wrap.getBoundingClientRect();
        width = Math.max(1, Math.floor(rect.width));
        height = Math.max(1, Math.floor(rect.height));
        dpr = liveDpr;
        waveSizeRef.current = { width, height, dpr };
      }

      const physW = Math.floor(width * dpr);
      const physH = Math.floor(height * dpr);
      if (canvas.width !== physW || canvas.height !== physH) {
        canvas.width = physW;
        canvas.height = physH;
      }
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, width, height);

      const cs = getComputedStyle(document.documentElement);
      const accentPrimary = cs.getPropertyValue('--accent-primary').trim() || '#255C99';
      const accentRim = cs.getPropertyValue('--accent-rim').trim() || '#173C66';
      const textTertiary = cs.getPropertyValue('--text-tertiary').trim() || '#636973';
      const borderSubtle = cs.getPropertyValue('--border-subtle').trim() || '#E8E3D9';
      const rimActive = cs.getPropertyValue('--rim-active').trim() || '#B2ABA0';

      const midY = height / 2;
      ctx.fillStyle = borderSubtle;
      ctx.fillRect(0, Math.round(midY), width, 1);

      lastDrawnSecRef.current = sec;
      if (!audio || !peaks || audio.duration <= 0) return;

      const dur = audio.duration;
      const progressX = Math.max(0, Math.min(width, (sec / dur) * width));

      // A-B 循环选区淡靛底色
      if (loopStartSec !== null && loopEndSec !== null && loopEndSec > loopStartSec) {
        const lx = (loopStartSec / dur) * width;
        const rx = (loopEndSec / dur) * width;
        ctx.fillStyle = loopEnabled ? 'rgba(37, 92, 153, 0.14)' : 'rgba(93, 98, 107, 0.09)';
        ctx.fillRect(lx, 0, Math.max(2, rx - lx), height);
        ctx.fillStyle = loopEnabled ? accentPrimary : textTertiary;
        ctx.fillRect(lx, 0, 1.5, height);
        ctx.fillRect(rx - 1.5, 0, 1.5, height);
      }

      // 柱状极简平面波形
      const count = peaks.length;
      const stride = width / count;
      const barW = Math.max(1.5, stride - 1.2);
      const maxAmp = height * 0.4;

      for (let i = 0; i < count; i++) {
        const x = i * stride;
        const h = Math.max(2, peaks[i] * maxAmp * 2);
        const y = midY - h / 2;
        ctx.fillStyle = x + barW <= progressX ? accentPrimary : rimActive;
        ctx.fillRect(x, y, barW, h);
      }

      // 播放头
      ctx.fillStyle = accentRim;
      ctx.fillRect(Math.max(0, Math.min(width - 2, progressX - 1)), 0, 2, height);
    };

    lastDrawnSecRef.current = -1;
    drawWaveRef.current(audioPlayer.getPlayheadSec(), true);
  }, [audio, peaks, loopEnabled, loopStartSec, loopEndSec]);

  // Mount ResizeObserver & DPR watcher once on the waveform container (independent of playback ticks)
  useEffect(() => {
    const wrap = waveWrapRef.current;
    if (!wrap) return;
    const measureAndDraw = () => {
      const rect = wrap.getBoundingClientRect();
      const width = Math.max(1, Math.floor(rect.width));
      const height = Math.max(1, Math.floor(rect.height));
      const dpr = Math.min(2.5, window.devicePixelRatio || 1);
      const prev = waveSizeRef.current;
      if (prev.width !== width || prev.height !== height || prev.dpr !== dpr) {
        waveSizeRef.current = { width, height, dpr };
        lastDrawnSecRef.current = -1;
      }
      drawWaveRef.current(audioPlayer.getPlayheadSec(), true);
    };
    measureAndDraw();
    const ro = new ResizeObserver(measureAndDraw);
    ro.observe(wrap);

    let mql: MediaQueryList | null = null;
    const watchDpr = () => {
      if (mql) mql.removeEventListener('change', handleDprChange);
      mql = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
      mql.addEventListener('change', handleDprChange);
    };
    const handleDprChange = () => {
      measureAndDraw();
      watchDpr();
    };
    watchDpr();

    return () => {
      ro.disconnect();
      if (mql) mql.removeEventListener('change', handleDprChange);
    };
  }, []);

  // Re-sync timecode / bar:beat / active karaoke token when loaded audio metadata changes
  useEffect(() => {
    const sec = audioPlayer.getPlayheadSec();
    const nextTime = formatTime(sec);
    if (timecodeCurRef.current && timecodeCurRef.current.textContent !== nextTime) {
      timecodeCurRef.current.textContent = nextTime;
    }
    if (barBeatRef.current && audio?.bpm) {
      const nextBarBeat = formatBarBeat(sec, audio.bpm);
      if (barBeatRef.current.textContent !== nextBarBeat) {
        barBeatRef.current.textContent = nextBarBeat;
      }
    }
    const nextIdx = findActiveTokenIdx(tokens, sec);
    if (nextIdx !== activeTokenIdxRef.current) {
      activeTokenIdxRef.current = nextIdx;
      setActiveTokenIdx(nextIdx);
    }
  }, [audio?.bpm, audio?.duration, tokens]);

  // Drive meters, timecode, bar:beat, karaoke active index (on change only), and mini waveform directly
  useEffect(() => {
    const applyEvent = (evt: PlaybackEvent) => {
      applyMeterFill(meterLeftRef.current, evt.meterLeft, evt.isPlaying);
      applyMeterFill(meterRightRef.current, evt.meterRight, evt.isPlaying);

      const timeEl = timecodeCurRef.current;
      if (timeEl) {
        const nextTime = formatTime(evt.playheadSec);
        if (timeEl.textContent !== nextTime) timeEl.textContent = nextTime;
      }

      const { bpm, tokens: curTokens } = metaCtxRef.current;
      const bbEl = barBeatRef.current;
      if (bbEl && bpm) {
        const nextBarBeat = formatBarBeat(evt.playheadSec, bpm);
        if (bbEl.textContent !== nextBarBeat) bbEl.textContent = nextBarBeat;
      }

      const nextIdx = findActiveTokenIdx(curTokens, evt.playheadSec);
      if (nextIdx !== activeTokenIdxRef.current) {
        activeTokenIdxRef.current = nextIdx;
        setActiveTokenIdx(nextIdx);
      }

      drawWaveRef.current(evt.playheadSec);
    };

    applyEvent(audioPlayer.getSnapshot('state'));
    return audioPlayer.subscribe(applyEvent);
  }, []);

  const clientXToSec = (clientX: number): number => {
    const wrap = waveWrapRef.current;
    if (!wrap || !audio || audio.duration <= 0) return 0;
    const rect = wrap.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    return ratio * audio.duration;
  };

  const handleWavePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !audio || audio.duration <= 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const sec = clientXToSec(e.clientX);
    if (e.shiftKey) {
      dragModeRef.current = 'loop';
      loopAnchorRef.current = sec;
      setLoopRegion(sec, sec);
    } else {
      dragModeRef.current = 'seek';
      audioPlayer.seek(sec);
    }
  };

  const handleWavePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (dragModeRef.current === 'none' || !audio) return;
    const sec = clientXToSec(e.clientX);
    if (dragModeRef.current === 'seek') {
      audioPlayer.seek(sec);
    } else if (dragModeRef.current === 'loop') {
      const a = Math.min(loopAnchorRef.current, sec);
      const b = Math.max(loopAnchorRef.current, sec);
      setLoopRegion(a, b);
    }
  };

  const handleWavePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (dragModeRef.current === 'none') return;
    if (dragModeRef.current === 'loop') {
      const st = useStudioStore.getState();
      if (st.loopStartSec !== null && st.loopEndSec !== null && st.loopEndSec - st.loopStartSec >= 0.08) {
        setLoopEnabled(true);
        audioPlayer.setLoop(true, st.loopStartSec, st.loopEndSec);
      } else {
        setLoopRegion(null, null);
        audioPlayer.setLoop(st.loopEnabled, null, null);
      }
    }
    dragModeRef.current = 'none';
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
  };

  const handleWaveContextMenu = (e: React.MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    if (!audio || audio.duration <= 0) return;
    const sec = clientXToSec(e.clientX);
    openContextMenu(e.clientX, e.clientY, [
      {
        id: 'wave-seek-zero',
        label: '回到开头',
        shortcut: '00:00',
        onSelect: () => audioPlayer.seek(0),
      },
      {
        id: 'wave-loop-a',
        label: `设为循环起点 A（${formatTime(sec)}）`,
        dividerBefore: true,
        onSelect: () => {
          const end = loopEndSec !== null && loopEndSec > sec ? loopEndSec : audio.duration;
          setLoopRegion(sec, end);
          setLoopEnabled(true);
          audioPlayer.setLoop(true, sec, end);
        },
      },
      {
        id: 'wave-loop-b',
        label: `设为循环终点 B（${formatTime(sec)}）`,
        onSelect: () => {
          const start = loopStartSec !== null && loopStartSec < sec ? loopStartSec : 0;
          setLoopRegion(start, sec);
          setLoopEnabled(true);
          audioPlayer.setLoop(true, start, sec);
        },
      },
      {
        id: 'wave-loop-clear',
        label: '清除 A-B 循环区间',
        disabled: loopStartSec === null && loopEndSec === null,
        onSelect: () => {
          setLoopRegion(null, null);
          audioPlayer.setLoop(loopEnabled, null, null);
        },
      },
    ]);
  };

  const updateGainFromPointer = (clientX: number) => {
    const el = gainTrackRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    const val = Math.round(ratio * 100) / 100;
    setMasterVolume(val);
    audioPlayer.setVolume(val);
  };

  const handlePlayToggle = async () => {
    if (!engineReady || isSynthesizing) return;
    if (isPlaying) {
      audioPlayer.pause();
      return;
    }
    const targetMatches = Boolean(audio && audio.sourceTab === activeTab);
    if (targetMatches && audio && audio.duration > 0) {
      if (audioPlayer.getPlayheadSec() >= audio.duration - 0.04) {
        audioPlayer.seek(0);
      }
      audioPlayer.play();
      return;
    }
    await synthesizeActiveTab(true);
  };

  const handleToggleLoop = () => {
    const next = !loopEnabled;
    setLoopEnabled(next);
    audioPlayer.setLoop(next, loopStartSec, loopEndSec);
  };

  const handleToggleMute = () => {
    if (masterVolume > 0.001) {
      prevVolRef.current = masterVolume;
      setMasterVolume(0);
      audioPlayer.setVolume(0);
    } else {
      const restore = prevVolRef.current > 0.05 ? prevVolRef.current : 0.9;
      setMasterVolume(restore);
      audioPlayer.setVolume(restore);
    }
  };

  const canSynthNow = engineReady && !isSynthesizing;
  const volPct = Math.round(masterVolume * 100);

  return (
    <footer className="sv-transport" aria-label="播放与音频导出控制栏">
      <div className="sv-transport-controls">
        <button
          type="button"
          className="sv-play-btn"
          disabled={!canSynthNow}
          title={isPlaying ? '暂停播放（Space）' : '合成并试听（Space）'}
          aria-label={isPlaying ? '暂停' : '播放'}
          onClick={() => void handlePlayToggle()}
        >
          {isSynthesizing ? (
            <IconRefresh size={20} color="var(--text-on-accent)" accent="var(--text-on-accent)" className="sv-spin" />
          ) : isPlaying ? (
            <IconPause size={20} color="var(--text-on-accent)" accent="var(--text-on-accent)" />
          ) : (
            <IconPlay size={20} color="var(--text-on-accent)" accent="var(--text-on-accent)" />
          )}
        </button>

        <div className="sv-transport-stack">
          <button
            type="button"
            className="sv-btn sv-btn-sm"
            disabled={!canSynthNow}
            title={`按当前参数重新合成（${modKey}Enter）`}
            onClick={() => void synthesizeActiveTab(true)}
          >
            <IconRefresh size={13} className={isSynthesizing ? 'sv-spin' : undefined} />
            <span>{isSynthesizing ? '合成中…' : '重新合成'}</span>
          </button>
          <div className="sv-transport-row">
            <button
              type="button"
              className="sv-btn sv-btn-sm"
              style={{ flex: 1 }}
              disabled={!audio}
              title="停止并归零"
              aria-label="停止"
              onClick={() => audioPlayer.stop()}
            >
              <IconStop size={13} />
            </button>
            <button
              type="button"
              className={`sv-btn sv-btn-sm${loopEnabled ? ' sv-btn-active' : ''}`}
              style={{ flex: 1 }}
              title="循环播放（按住 Shift 拖选波形可设 A-B 区间）"
              aria-label="循环播放"
              aria-pressed={loopEnabled}
              onClick={handleToggleLoop}
            >
              <IconLoop size={13} />
            </button>
          </div>
        </div>

        <div className="sv-gain-meter">
          <button
            type="button"
            className="sv-btn sv-btn-ghost sv-btn-sm sv-btn-icon"
            title={masterVolume > 0 ? '静音' : '恢复音量'}
            aria-label={masterVolume > 0 ? '静音' : '恢复音量'}
            onClick={handleToggleMute}
          >
            {masterVolume > 0 ? <IconVolume size={15} /> : <IconMute size={15} />}
          </button>
          <div className="sv-gain-slider-wrap">
            <div className="sv-gain-head">
              <span>监听</span>
              <span className="tabular">{volPct}%</span>
            </div>
            <div
              ref={gainTrackRef}
              className="sv-gain-track"
              role="slider"
              aria-label="主监听音量"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={volPct}
              tabIndex={0}
              onPointerDown={(e) => {
                e.currentTarget.setPointerCapture(e.pointerId);
                updateGainFromPointer(e.clientX);
              }}
              onPointerMove={(e) => {
                if (e.buttons === 1) updateGainFromPointer(e.clientX);
              }}
              onDoubleClick={() => {
                setMasterVolume(0.9);
                audioPlayer.setVolume(0.9);
              }}
            >
              <div className="sv-gain-rail">
                <div className="sv-gain-fill" style={{ width: `${volPct}%` }} />
              </div>
              <div className="sv-gain-thumb" style={{ left: `${volPct}%` }} />
            </div>
          </div>
          <div className="sv-ppm-pair" title="立体声 L/R 实时峰值电平">
            <div className="sv-ppm-bar">
              <div ref={meterLeftRef} className="sv-ppm-fill" />
              <div className="sv-ppm-ticks" aria-hidden="true" />
            </div>
            <div className="sv-ppm-bar">
              <div ref={meterRightRef} className="sv-ppm-fill" />
              <div className="sv-ppm-ticks" aria-hidden="true" />
            </div>
          </div>
        </div>
      </div>

      <div className="sv-transport-center">
        <div className="sv-transport-meta">
          <div className="sv-time-cluster">
            <span className="sv-timecode mono">
              <span ref={timecodeCurRef}>{formatTime(audioPlayer.getPlayheadSec())}</span>
              <span className="sv-timecode-dim"> / {formatTime(audio?.duration ?? 0)}</span>
            </span>
            {audio?.bpm && (
              <span className="sv-meta-tag is-accent mono">
                <span ref={barBeatRef}>{formatBarBeat(audioPlayer.getPlayheadSec(), audio.bpm)}</span> · {Math.round(audio.bpm)} BPM
              </span>
            )}
          </div>

          <div className="sv-karaoke-strip" aria-live="off">
            {visibleTokens.length > 0 ? (
              visibleTokens.map((tok) => {
                const cls =
                  tok.index === activeTokenIdx
                    ? 'sv-karaoke-token is-now'
                    : activeTokenIdx >= 0 && tok.index < activeTokenIdx
                      ? 'sv-karaoke-token is-past'
                      : 'sv-karaoke-token';
                return (
                  <span key={`${tok.index}-${tok.startSec}`} className={cls}>
                    {tok.label}
                  </span>
                );
              })
            ) : (
              <span className="sv-status-text">{isSynthesizing ? synthStatus : audio?.title ?? synthStatus}</span>
            )}
          </div>

          <div className="sv-time-cluster">
            {audio ? (
              <>
                <span className="sv-meta-tag">{audio.isStereo ? '立体声' : '单声道'}</span>
                <span className="sv-meta-tag mono">{(audio.sampleRate / 1000).toFixed(audio.sampleRate % 1000 === 0 ? 0 : 1)}kHz</span>
                <span className="sv-meta-tag mono">{Math.round(audio.synthMs)}ms</span>
              </>
            ) : (
              <span className="sv-meta-tag">
                {engineReady ? (disclosure === 'friendly' ? '引擎就绪' : 'WASM 就绪') : '加载引擎'}
              </span>
            )}
          </div>
        </div>

        <div
          ref={waveWrapRef}
          className="sv-wave-well"
          title={audio ? '单击拖动定位 · Shift+拖动设 A-B 循环 · 右键打开循环菜单' : '点击左侧播放按钮或按 Ctrl+Enter 生成音频'}
          onPointerDown={handleWavePointerDown}
          onPointerMove={handleWavePointerMove}
          onPointerUp={handleWavePointerUp}
          onContextMenu={handleWaveContextMenu}
        >
          <canvas ref={canvasRef} className="sv-wave-canvas" />
          {!audio && (
            <div className="sv-wave-empty">
              <span>点击左侧播放或按</span>
              <span className="sv-kbd-chip">{modKey}Enter</span>
              <span>实时合成并试听当前页面</span>
            </div>
          )}
        </div>
      </div>

      <div className="sv-transport-actions">
        <button
          type="button"
          className={`sv-btn${exportPopoverOpen ? ' sv-btn-active' : ''}`}
          disabled={!audio}
          aria-expanded={exportPopoverOpen}
          title="导出 WAV 音频、分轨及 LRC / ASS / TextGrid / TSV 标注"
          onClick={() => {
            const next = !exportPopoverOpen;
            if (next) setCodeDrawerOpen(false);
            setExportPopoverOpen(next);
          }}
        >
          <IconDownload size={15} />
          <span>导出音频</span>
        </button>
        <button
          type="button"
          className={`sv-btn${codeDrawerOpen ? ' sv-btn-primary' : ' sv-btn-active'}`}
          aria-expanded={codeDrawerOpen}
          title={`查看并导出 Python / TypeScript / Browser WASM / JSON / DSL 代码（${modKey}E）`}
          onClick={() => setCodeDrawerOpen(!codeDrawerOpen)}
        >
          <IconExportCode
            size={15}
            color={codeDrawerOpen ? 'var(--text-on-accent)' : 'var(--accent-primary)'}
            accent={codeDrawerOpen ? 'var(--text-on-accent)' : 'var(--accent-primary)'}
          />
          <span>导出代码</span>
        </button>
      </div>
    </footer>
  );
};
