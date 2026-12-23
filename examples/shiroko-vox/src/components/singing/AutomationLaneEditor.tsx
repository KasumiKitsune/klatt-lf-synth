import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { AutomationInterp, AutomationPoint, VocalAutomation } from 'klatt-lf-synth';
import { audioPlayer } from '../../engine/audioPlayer';
import { useStudioStore } from '../../store/useStudioStore';
import { AUTOMATION_LANES, type AutomationLaneMeta } from '../../utils/constants';
import { secToBeat, vocalScoreToDsl } from '../../utils/dsl';
import type { ScrollSync } from '../../utils/scrollSync';
import { SegmentedControl } from '../controls';

export interface AutomationLaneEditorProps {
  scrollSync: ScrollSync;
  totalBeats: number;
}

const CANVAS_H = 105;
const PAD_Y = 9;

const INTERP_OPTIONS: Array<{ value: AutomationInterp; label: string }> = [
  { value: 'linear', label: '线性' },
  { value: 'cubic', label: '平滑' },
  { value: 'step', label: '阶梯' },
];

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function quantizeStep(v: number, step: number): number {
  if (step <= 0) return v;
  const inv = 1 / step;
  return Math.round(v * inv) / inv;
}

function formatLaneValue(meta: AutomationLaneMeta, value: number): string {
  const decimals = meta.step >= 1 ? 0 : meta.step >= 0.1 ? 1 : meta.step >= 0.01 ? 2 : 3;
  const sign = meta.bipolar && meta.defaultValue === 0 && value > 0 ? '+' : '';
  return `${sign}${value.toFixed(decimals)}${meta.unit}`;
}

function parseBeatsPerBar(timeSig?: string): number {
  if (!timeSig) return 4;
  const m = timeSig.trim().match(/^(\d+)\s*\/\s*(\d+)$/);
  if (!m) return 4;
  return Math.max(1, (Number(m[1]) * 4) / Math.max(1, Number(m[2])));
}

function valToY(meta: AutomationLaneMeta, v: number): number {
  const t = (clamp(v, meta.min, meta.max) - meta.min) / Math.max(1e-6, meta.max - meta.min);
  return CANVAS_H - PAD_Y - t * (CANVAS_H - PAD_Y * 2);
}

function yToVal(meta: AutomationLaneMeta, y: number): number {
  const t = (CANVAS_H - PAD_Y - y) / (CANVAS_H - PAD_Y * 2);
  const raw = clamp(meta.min + t * (meta.max - meta.min), meta.min, meta.max);
  return clamp(quantizeStep(raw, meta.step), meta.min, meta.max);
}

function buildCurvePath(
  pts: Array<{ x: number; y: number; interp: AutomationInterp }>,
  canvasW: number,
  baselineY: number
): { lineD: string; areaD: string } {
  if (pts.length === 0) return { lineD: '', areaD: '' };
  const minY = PAD_Y;
  const maxY = CANVAS_H - PAD_Y;

  let d = `M 0 ${pts[0].y.toFixed(1)} L ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const mode = p1.interp;
    if (mode === 'step') {
      d += ` L ${p2.x.toFixed(1)} ${p1.y.toFixed(1)} L ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
    } else if (mode === 'cubic') {
      const p0 = pts[Math.max(0, i - 1)];
      const p3 = pts[Math.min(pts.length - 1, i + 2)];
      const dx1 = (p2.x - p0.x) / 6;
      const dy1 = (p2.y - p0.y) / 6;
      const dx2 = (p3.x - p1.x) / 6;
      const dy2 = (p3.y - p1.y) / 6;
      const cp1x = clamp(p1.x + dx1, p1.x, p2.x);
      const cp1y = clamp(p1.y + dy1, minY, maxY);
      const cp2x = clamp(p2.x - dx2, p1.x, p2.x);
      const cp2y = clamp(p2.y - dy2, minY, maxY);
      d += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
    } else {
      d += ` L ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
    }
  }
  const last = pts[pts.length - 1];
  d += ` L ${canvasW} ${last.y.toFixed(1)}`;
  const areaD = `${d} L ${canvasW} ${baselineY.toFixed(1)} L 0 ${baselineY.toFixed(1)} Z`;
  return { lineD: d, areaD };
}

export const AutomationLaneEditor: React.FC<AutomationLaneEditorProps> = ({ scrollSync, totalBeats }) => {
  const tracks = useStudioStore((s) => s.singing.tracks);
  const activeTrackId = useStudioStore((s) => s.singing.activeTrackId);
  const activeLaneKey = useStudioStore((s) => s.singing.activeAutomationLane);
  const pxPerBeat = useStudioStore((s) => s.singing.pxPerBeat);
  const gridBeats = useStudioStore((s) => s.singing.gridBeats);
  const audio = useStudioStore((s) => s.audio);
  const disclosure = useStudioStore((s) => s.disclosure);
  const showApi = disclosure !== 'friendly';

  const patchSinging = useStudioStore((s) => s.patchSinging);
  const updateTrack = useStudioStore((s) => s.updateTrack);
  const pushUndo = useStudioStore((s) => s.pushUndo);
  const openContextMenu = useStudioStore((s) => s.openContextMenu);

  const viewportRef = useRef<HTMLDivElement | null>(null);
  const trackElRef = useRef<HTMLDivElement | null>(null);
  const emptyHintTextRef = useRef<SVGTextElement | null>(null);
  const playheadLineRef = useRef<HTMLDivElement | null>(null);
  const [selectedIdx, setSelectedIdx] = useState<number | null>(null);
  const [defaultInterp, setDefaultInterp] = useState<AutomationInterp>('linear');
  const [dragTip, setDragTip] = useState<{ x: number; y: number; text: string } | null>(null);

  const track = tracks.find((t) => t.id === activeTrackId) ?? tracks[0];
  const meta = AUTOMATION_LANES.find((l) => l.key === activeLaneKey) ?? AUTOMATION_LANES[0];
  const bpm = track?.score.bpm ?? 96;
  const canvasW = Math.max(480, Math.ceil(totalBeats * pxPerBeat));

  const points = useMemo<Array<{ beat: number; value: number; interp: AutomationInterp }>>(() => {
    const raw = track?.score.automation?.[activeLaneKey]?.points ?? [];
    return raw
      .map((p) => ({
        beat: p.beat !== undefined ? p.beat : p.sec !== undefined ? secToBeat(p.sec, bpm, track?.score.tempoMap) : 0,
        value: clamp(p.value, meta.min, meta.max),
        interp: (p.interp ?? 'linear') as AutomationInterp,
      }))
      .sort((a, b) => a.beat - b.beat);
  }, [activeLaneKey, bpm, meta.max, meta.min, track?.score.automation, track?.score.tempoMap]);

  const bars = useMemo(() => {
    const bpb = parseBeatsPerBar(track?.score.timeSig);
    const list: number[] = [];
    for (let b = 0; b <= totalBeats; b += bpb) {
      list.push(b * pxPerBeat);
    }
    return list;
  }, [pxPerBeat, totalBeats, track?.score.timeSig]);

  const baselineY = meta.bipolar ? valToY(meta, meta.defaultValue) : CANVAS_H - PAD_Y;
  const svgPts = useMemo(
    () =>
      points.map((p) => ({
        x: p.beat * pxPerBeat,
        y: valToY(meta, p.value),
        interp: p.interp,
      })),
    [meta, points, pxPerBeat]
  );

  const { lineD, areaD } = useMemo(
    () => buildCurvePath(svgPts, canvasW, baselineY),
    [baselineY, canvasW, svgPts]
  );

  const hasTrack = Boolean(track);
  const isEmpty = points.length === 0;
  const playCtxRef = useRef({
    audio,
    bpm,
    tempoMap: track?.score.tempoMap,
    pxPerBeat,
  });
  playCtxRef.current = {
    audio,
    bpm,
    tempoMap: track?.score.tempoMap,
    pxPerBeat,
  };

  const syncPlayhead = useCallback((sec: number) => {
    const lineEl = playheadLineRef.current;
    if (!lineEl) return;
    const ctx = playCtxRef.current;
    const activeAudio = useStudioStore.getState().audio ?? ctx.audio;
    if (activeAudio?.sourceTab !== 'singing') {
      if (lineEl.style.display !== 'none') lineEl.style.display = 'none';
      return;
    }
    const x = secToBeat(sec, ctx.bpm, ctx.tempoMap) * ctx.pxPerBeat;
    if (lineEl.style.display !== '') lineEl.style.display = '';
    lineEl.style.transform = `translate3d(${x.toFixed(2)}px, 0, 0)`;
  }, []);

  useLayoutEffect(() => {
    if (!hasTrack) return;
    const apply = (left: number) => {
      if (trackElRef.current) {
        trackElRef.current.style.transform = `translate3d(${-left}px, 0, 0)`;
      }
      if (emptyHintTextRef.current) {
        emptyHintTextRef.current.setAttribute('x', String(left + 22));
      }
    };
    apply(scrollSync.getScrollLeft());
    return scrollSync.subscribe((left) => apply(left));
  }, [hasTrack, isEmpty, scrollSync]);

  useLayoutEffect(() => {
    if (!hasTrack) return;
    syncPlayhead(audioPlayer.getPlayheadSec());
  }, [hasTrack, audio, bpm, track?.score.tempoMap, pxPerBeat, syncPlayhead]);

  useEffect(() => {
    if (!hasTrack) return;
    return audioPlayer.subscribe((evt) => syncPlayhead(evt.playheadSec));
  }, [hasTrack, syncPlayhead]);

  if (!track) return null;

  const commitPoints = (
    nextPts: Array<{ beat: number; value: number; interp: AutomationInterp }>,
    recordUndo: boolean
  ) => {
    const cleaned: AutomationPoint[] = nextPts
      .slice()
      .sort((a, b) => a.beat - b.beat)
      .map((p) => ({
        beat: Number(clamp(p.beat, 0, totalBeats + 8).toFixed(3)),
        value: clamp(quantizeStep(p.value, meta.step), meta.min, meta.max),
        interp: p.interp,
      }));

    updateTrack(
      track.id,
      (t) => {
        const nextAuto: VocalAutomation = { ...(t.score.automation ?? {}) };
        if (cleaned.length > 0) {
          nextAuto[activeLaneKey] = { points: cleaned };
        } else {
          delete nextAuto[activeLaneKey];
        }
        const nextScore = { ...t.score };
        if (Object.keys(nextAuto).length > 0) {
          nextScore.automation = nextAuto;
        } else {
          delete nextScore.automation;
        }
        return {
          ...t,
          score: nextScore,
          dsl: vocalScoreToDsl(nextScore, { key: t.key }),
          parseError: null,
        };
      },
      recordUndo
    );
  };

  const snapB = (raw: number, free: boolean) => {
    if (free) return clamp(raw, 0, totalBeats);
    const step = Math.max(0.125, gridBeats / 2);
    return clamp(Math.round(raw / step) * step, 0, totalBeats);
  };

  const beginDragPoint = (
    initialPts: Array<{ beat: number; value: number; interp: AutomationInterp }>,
    idx: number
  ) => {
    const vp = viewportRef.current;
    if (!vp) return;
    const working = initialPts.map((p) => ({ ...p }));
    setSelectedIdx(idx);

    const onMove = (me: PointerEvent) => {
      const rect = vp.getBoundingClientRect();
      const lx = clamp(me.clientX - rect.left + scrollSync.getScrollLeft(), 0, canvasW);
      const ly = clamp(me.clientY - rect.top, 0, CANVAS_H);
      const nb = snapB(lx / pxPerBeat, me.altKey);
      const nv = yToVal(meta, ly);
      working[idx] = { ...working[idx], beat: nb, value: nv };
      commitPoints(working, false);
      setDragTip({
        x: nb * pxPerBeat,
        y: valToY(meta, nv) - 8,
        text: `${Number(nb.toFixed(2))}拍 · ${formatLaneValue(meta, nv)}`,
      });
    };

    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      setDragTip(null);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  const handleViewportPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const vp = viewportRef.current;
    if (!vp) return;
    const rect = vp.getBoundingClientRect();
    const lx = clamp(e.clientX - rect.left + scrollSync.getScrollLeft(), 0, canvasW);
    const ly = clamp(e.clientY - rect.top, 0, CANVAS_H);
    const nb = snapB(lx / pxPerBeat, e.altKey);
    const nv = yToVal(meta, ly);

    pushUndo();
    const next = [...points, { beat: nb, value: nv, interp: defaultInterp }];
    const newIdx = next.length - 1;
    commitPoints(next, false);
    setDragTip({
      x: nb * pxPerBeat,
      y: valToY(meta, nv) - 8,
      text: `${Number(nb.toFixed(2))}拍 · ${formatLaneValue(meta, nv)}`,
    });
    beginDragPoint(next, newIdx);
  };

  const handleInterpChange = (mode: AutomationInterp) => {
    setDefaultInterp(mode);
    if (selectedIdx !== null && points[selectedIdx]) {
      const next = points.map((p, i) => (i === selectedIdx ? { ...p, interp: mode } : p));
      commitPoints(next, true);
    }
  };

  const handlePointContextMenu = (e: React.MouseEvent, idx: number) => {
    e.preventDefault();
    e.stopPropagation();
    const pt = points[idx];
    if (!pt) return;
    setSelectedIdx(idx);
    openContextMenu(e.clientX, e.clientY, [
      {
        id: 'interp-linear',
        label: showApi ? '线性过渡 (linear)' : '线性过渡',
        checked: pt.interp === 'linear',
        onSelect: () => commitPoints(points.map((p, i) => (i === idx ? { ...p, interp: 'linear' } : p)), true),
      },
      {
        id: 'interp-cubic',
        label: showApi ? '平滑曲线 (cubic)' : '平滑曲线',
        checked: pt.interp === 'cubic',
        onSelect: () => commitPoints(points.map((p, i) => (i === idx ? { ...p, interp: 'cubic' } : p)), true),
      },
      {
        id: 'interp-step',
        label: showApi ? '阶梯保持 (step)' : '阶梯保持',
        checked: pt.interp === 'step',
        onSelect: () => commitPoints(points.map((p, i) => (i === idx ? { ...p, interp: 'step' } : p)), true),
      },
      {
        id: 'delete-point',
        label: '删除控制点',
        danger: true,
        dividerBefore: true,
        onSelect: () => {
          commitPoints(points.filter((_, i) => i !== idx), true);
          setSelectedIdx(null);
        },
      },
    ]);
  };

  const activeInterp: AutomationInterp =
    selectedIdx !== null && points[selectedIdx] ? points[selectedIdx].interp : defaultInterp;

  const midValue = meta.bipolar ? meta.defaultValue : (meta.min + meta.max) / 2;

  return (
    <div className="auto-editor">
      <div className="auto-toolbar">
        <div className="auto-lane-pills">
          {AUTOMATION_LANES.map((lane) => {
            const count = track.score.automation?.[lane.key]?.points?.length ?? 0;
            const isActive = lane.key === activeLaneKey;
            return (
              <button
                key={lane.key}
                type="button"
                className={`auto-lane-pill${isActive ? ' is-active' : ''}`}
                title={lane.desc}
                onClick={() => {
                  patchSinging({ activeAutomationLane: lane.key });
                  setSelectedIdx(null);
                }}
              >
                <span
                  className="auto-lane-dot"
                  style={{
                    backgroundColor: lane.color,
                    opacity: count > 0 || isActive ? 1 : 0.25,
                  }}
                />
                <span>{lane.label}</span>
              </button>
            );
          })}
        </div>

        <div className="auto-toolbar-right">
          {activeLaneKey === 'tension' && (
            <span className="auto-tension-warn">
              {showApi ? '> 0 发紧强混 · 与 rdBias 反向' : '> 0 发紧强混 · 与声门松紧反向'}
            </span>
          )}
          <SegmentedControl
            size="sm"
            value={activeInterp}
            options={INTERP_OPTIONS}
            onChange={(v) => handleInterpChange(v as AutomationInterp)}
          />
          <button
            type="button"
            className="sv-btn sv-btn-sm sv-btn-ghost"
            disabled={points.length === 0}
            onClick={() => {
              commitPoints([], true);
              setSelectedIdx(null);
            }}
          >
            清空
          </button>
        </div>
      </div>

      <div className="auto-body">
        <div className="auto-gutter mono">
          <div className="auto-gutter-row">
            <span className="auto-polarity-hi">{meta.bipolar ? (meta.highHint?.slice(0, 2) ?? '高') : ''}</span>
            <span>{formatLaneValue(meta, meta.max)}</span>
          </div>
          <div className="auto-gutter-row">
            <span />
            <span>{formatLaneValue(meta, midValue)}</span>
          </div>
          <div className="auto-gutter-row">
            <span className="auto-polarity-lo">{meta.bipolar ? (meta.lowHint?.slice(0, 2) ?? '低') : ''}</span>
            <span>{formatLaneValue(meta, meta.min)}</span>
          </div>
        </div>

        <div
          ref={viewportRef}
          className="auto-viewport"
          title={`${meta.label}：单击新增控制点，拖拽调整（按住 Alt 自由吸附），双击删除，右键切换插值`}
          onPointerDown={handleViewportPointerDown}
        >
          <div
            ref={trackElRef}
            className="auto-track"
            style={{ width: canvasW }}
          >
            <svg width={canvasW} height={CANVAS_H}>
              {bars.map((bx) => (
                <line key={bx} x1={bx} y1={0} x2={bx} y2={CANVAS_H} stroke="#ECE8E0" strokeWidth={1} />
              ))}
              <line x1={0} y1={PAD_Y} x2={canvasW} y2={PAD_Y} stroke="#F1EDE6" strokeWidth={1} />
              <line
                x1={0}
                y1={valToY(meta, midValue)}
                x2={canvasW}
                y2={valToY(meta, midValue)}
                stroke={meta.bipolar ? '#CFC9BD' : '#EFEBE3'}
                strokeWidth={1}
                strokeDasharray="3 3"
              />
              <line
                x1={0}
                y1={CANVAS_H - PAD_Y}
                x2={canvasW}
                y2={CANVAS_H - PAD_Y}
                stroke="#F1EDE6"
                strokeWidth={1}
              />

              {points.length === 0 ? (
                <>
                  <line
                    x1={0}
                    y1={valToY(meta, meta.defaultValue)}
                    x2={canvasW}
                    y2={valToY(meta, meta.defaultValue)}
                    stroke={meta.color}
                    strokeOpacity={0.35}
                    strokeWidth={1.3}
                    strokeDasharray="4 4"
                  />
                  <text
                    ref={emptyHintTextRef}
                    x={scrollSync.getScrollLeft() + 22}
                    y={valToY(meta, meta.defaultValue) - 7}
                    fontSize={11}
                    fill="var(--text-tertiary)"
                    style={{ pointerEvents: 'none' }}
                  >
                    单击空白处添加「{meta.label}」控制点 · 双击或右键删除
                  </text>
                </>
              ) : (
                <>
                  <path d={areaD} fill={meta.color} fillOpacity={0.12} />
                  <path d={lineD} fill="none" stroke={meta.color} strokeWidth={1.85} strokeLinejoin="round" />
                  {svgPts.map((pt, idx) => {
                    const isSel = idx === selectedIdx;
                    return (
                      <g
                        key={`${idx}-${pt.x.toFixed(1)}`}
                        style={{ cursor: 'move' }}
                        onPointerDown={(e) => {
                          if (e.button !== 0) return;
                          e.stopPropagation();
                          pushUndo();
                          beginDragPoint(points, idx);
                        }}
                        onDoubleClick={(e) => {
                          e.stopPropagation();
                          commitPoints(points.filter((_, i) => i !== idx), true);
                          setSelectedIdx(null);
                        }}
                        onContextMenu={(e) => handlePointContextMenu(e, idx)}
                      >
                        <circle cx={pt.x} cy={pt.y} r={9} fill="transparent" />
                        <circle
                          cx={pt.x}
                          cy={pt.y}
                          r={isSel ? 5 : 4}
                          fill={isSel ? meta.color : '#FFFFFF'}
                          stroke={meta.color}
                          strokeWidth={1.9}
                        />
                      </g>
                    );
                  })}
                </>
              )}
            </svg>

            <div ref={playheadLineRef} className="pr-playhead-line" style={{ left: 0, display: 'none' }} />

            {dragTip && (
              <div
                className="strip-float-tip mono"
                style={{ left: Math.max(46, dragTip.x), top: Math.max(22, dragTip.y) }}
              >
                {dragTip.text}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
