import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { TempoCurve, TempoEvent } from 'klatt-lf-synth';
import { audioPlayer } from '../../engine/audioPlayer';
import { useStudioStore } from '../../store/useStudioStore';
import { secToBeat, vocalScoreToDsl } from '../../utils/dsl';
import type { ScrollSync } from '../../utils/scrollSync';

export interface TempoMapStripProps {
  scrollSync: ScrollSync;
  totalBeats: number;
}

const MIN_BPM = 40;
const MAX_BPM = 200;
const STRIP_H = 48;
const PAD_Y = 7;

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function bpmToY(bpm: number): number {
  const t = (clamp(bpm, MIN_BPM, MAX_BPM) - MIN_BPM) / (MAX_BPM - MIN_BPM);
  return STRIP_H - PAD_Y - t * (STRIP_H - PAD_Y * 2);
}

function yToBpm(y: number): number {
  const t = (STRIP_H - PAD_Y - y) / (STRIP_H - PAD_Y * 2);
  return Math.round(clamp(MIN_BPM + t * (MAX_BPM - MIN_BPM), MIN_BPM, MAX_BPM));
}

function snapBeat(beat: number, gridBeats: number): number {
  const step = Math.max(0.125, gridBeats);
  return Math.round(beat / step) * step;
}

function parseBeatsPerBar(timeSig?: string): number {
  if (!timeSig) return 4;
  const m = timeSig.trim().match(/^(\d+)\s*\/\s*(\d+)$/);
  if (!m) return 4;
  return Math.max(1, (Number(m[1]) * 4) / Math.max(1, Number(m[2])));
}

interface TempoNode {
  id: number; // -1 for implicit base beat=0, else index in sorted extra events
  beat: number;
  bpm: number;
  curve: TempoCurve; // outgoing segment curve toward the next TempoEvent (matches klatt-lf-synth v0.7.2)
  isBase: boolean;
}

export const TempoMapStrip: React.FC<TempoMapStripProps> = ({ scrollSync, totalBeats }) => {
  const tracks = useStudioStore((s) => s.singing.tracks);
  const activeTrackId = useStudioStore((s) => s.singing.activeTrackId);
  const pxPerBeat = useStudioStore((s) => s.singing.pxPerBeat);
  const gridBeats = useStudioStore((s) => s.singing.gridBeats);
  const audio = useStudioStore((s) => s.audio);
  const disclosure = useStudioStore((s) => s.disclosure);
  const showApi = disclosure !== 'friendly';

  const updateTrack = useStudioStore((s) => s.updateTrack);
  const pushUndo = useStudioStore((s) => s.pushUndo);
  const openContextMenu = useStudioStore((s) => s.openContextMenu);

  const viewportRef = useRef<HTMLDivElement | null>(null);
  const trackElRef = useRef<HTMLDivElement | null>(null);
  const playheadLineRef = useRef<HTMLDivElement | null>(null);
  const [dragTip, setDragTip] = useState<{ x: number; y: number; text: string } | null>(null);

  const track = tracks.find((t) => t.id === activeTrackId) ?? tracks[0];
  const baseBpm = Math.round(track?.score.bpm ?? 96);
  const canvasW = Math.max(480, Math.ceil(totalBeats * pxPerBeat));

  const extraEvents = useMemo<TempoEvent[]>(() => {
    const raw = track?.score.tempoMap ?? [];
    return raw
      .filter((ev) => Number.isFinite(ev.beat) && Number.isFinite(ev.bpm) && ev.beat > 0.0001)
      .slice()
      .sort((a, b) => a.beat - b.beat);
  }, [track?.score.tempoMap]);

  const baseCurve = useMemo<TempoCurve>(() => {
    const zeroEv = (track?.score.tempoMap ?? []).find((ev) => Math.abs(ev.beat) <= 0.0001);
    return zeroEv?.curve ?? 'linear';
  }, [track?.score.tempoMap]);

  const nodes = useMemo<TempoNode[]>(() => {
    const list: TempoNode[] = [{ id: -1, beat: 0, bpm: baseBpm, curve: baseCurve, isBase: true }];
    extraEvents.forEach((ev, idx) => {
      list.push({ id: idx, beat: ev.beat, bpm: Math.round(ev.bpm), curve: ev.curve, isBase: false });
    });
    return list;
  }, [baseBpm, baseCurve, extraEvents]);

  const { lineD, areaD, bars } = useMemo(() => {
    const bpb = parseBeatsPerBar(track?.score.timeSig);
    const barXs: number[] = [];
    for (let b = 0; b <= totalBeats; b += bpb) {
      barXs.push(b * pxPerBeat);
    }

    const first = nodes[0];
    let d = `M 0 ${bpmToY(first.bpm).toFixed(1)}`;
    for (let i = 1; i < nodes.length; i++) {
      const prev = nodes[i - 1];
      const curr = nodes[i];
      const cx = curr.beat * pxPerBeat;
      const cy = bpmToY(curr.bpm);
      const py = bpmToY(prev.bpm);
      // Matches klatt-lf-synth parseSingingDsl: prev.curve controls transition from prev to curr
      if (prev.curve === 'linear') {
        d += ` L ${cx.toFixed(1)} ${cy.toFixed(1)}`;
      } else {
        d += ` L ${cx.toFixed(1)} ${py.toFixed(1)} L ${cx.toFixed(1)} ${cy.toFixed(1)}`;
      }
    }
    const last = nodes[nodes.length - 1];
    d += ` L ${canvasW} ${bpmToY(last.bpm).toFixed(1)}`;
    const area = `${d} L ${canvasW} ${STRIP_H} L 0 ${STRIP_H} Z`;
    return { lineD: d, areaD: area, bars: barXs };
  }, [canvasW, nodes, pxPerBeat, totalBeats, track?.score.timeSig]);

  const hasTrack = Boolean(track);
  const playCtxRef = useRef({
    audio,
    baseBpm,
    tempoMap: track?.score.tempoMap,
    pxPerBeat,
  });
  playCtxRef.current = {
    audio,
    baseBpm,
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
    const x = secToBeat(sec, ctx.baseBpm, ctx.tempoMap) * ctx.pxPerBeat;
    if (lineEl.style.display !== '') lineEl.style.display = '';
    lineEl.style.transform = `translate3d(${x.toFixed(2)}px, 0, 0)`;
  }, []);

  useLayoutEffect(() => {
    const el = trackElRef.current;
    if (!hasTrack || !el) return;
    const apply = (left: number) => {
      el.style.transform = `translate3d(${-left}px, 0, 0)`;
    };
    apply(scrollSync.getScrollLeft());
    return scrollSync.subscribe((left) => apply(left));
  }, [hasTrack, scrollSync]);

  useLayoutEffect(() => {
    if (!hasTrack) return;
    syncPlayhead(audioPlayer.getPlayheadSec());
  }, [hasTrack, audio, baseBpm, track?.score.tempoMap, pxPerBeat, syncPlayhead]);

  useEffect(() => {
    if (!hasTrack) return;
    return audioPlayer.subscribe((evt) => syncPlayhead(evt.playheadSec));
  }, [hasTrack, syncPlayhead]);

  if (!track) return null;

  const commitTempo = (nextBaseBpm: number, nextExtra: TempoEvent[], nextBaseCurve: TempoCurve, recordUndo: boolean) => {
    const sorted = nextExtra
      .filter((ev) => ev.beat > 0.0001)
      .slice()
      .sort((a, b) => a.beat - b.beat)
      .map((ev) => ({
        beat: Number(ev.beat.toFixed(3)),
        bpm: Math.round(clamp(ev.bpm, MIN_BPM, MAX_BPM)),
        curve: ev.curve,
      }));
    const fullMap: TempoEvent[] | undefined =
      sorted.length > 0
        ? [{ beat: 0, bpm: Math.round(clamp(nextBaseBpm, MIN_BPM, MAX_BPM)), curve: nextBaseCurve }, ...sorted]
        : undefined;

    updateTrack(
      track.id,
      (t) => {
        const nextScore = {
          ...t.score,
          bpm: Math.round(clamp(nextBaseBpm, MIN_BPM, MAX_BPM)),
        };
        if (fullMap) {
          nextScore.tempoMap = fullMap;
        } else {
          delete nextScore.tempoMap;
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

  const startDragNode = (e: React.PointerEvent, nodeId: number, initialExtra: TempoEvent[], initialBase: number) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    const vp = viewportRef.current;
    if (!vp) return;
    pushUndo();

    const targetIsBase = nodeId === -1;
    let workingExtra = initialExtra.map((ev) => ({ ...ev }));
    let workingBase = initialBase;

    const updateFromClient = (clientX: number, clientY: number) => {
      const rect = vp.getBoundingClientRect();
      const localX = clamp(clientX - rect.left + scrollSync.getScrollLeft(), 0, canvasW);
      const localY = clamp(clientY - rect.top, 0, STRIP_H);
      const nextBpm = yToBpm(localY);

      if (targetIsBase) {
        workingBase = nextBpm;
        commitTempo(workingBase, workingExtra, baseCurve, false);
        setDragTip({ x: 36, y: bpmToY(nextBpm) - 6, text: `基准 ${nextBpm} BPM` });
      } else {
        const minStep = Math.max(0.125, gridBeats);
        const nextBeat = clamp(snapBeat(localX / pxPerBeat, gridBeats), minStep, totalBeats);
        const cur = workingExtra[nodeId];
        if (!cur) return;
        const updated: TempoEvent = { ...cur, beat: nextBeat, bpm: nextBpm };
        const copy = workingExtra.slice();
        copy[nodeId] = updated;
        workingExtra = copy;
        commitTempo(workingBase, workingExtra, baseCurve, false);
        setDragTip({
          x: nextBeat * pxPerBeat,
          y: bpmToY(nextBpm) - 6,
          text: `${nextBpm} BPM · ${Number(nextBeat.toFixed(2))}拍 · ${updated.curve === 'linear' ? '线性' : '阶梯'}`,
        });
      }
    };

    const onMove = (me: PointerEvent) => updateFromClient(me.clientX, me.clientY);
    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      setDragTip(null);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  const handleCanvasPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const vp = viewportRef.current;
    if (!vp) return;
    const rect = vp.getBoundingClientRect();
    const localX = clamp(e.clientX - rect.left + scrollSync.getScrollLeft(), 0, canvasW);
    const localY = clamp(e.clientY - rect.top, 0, STRIP_H);
    const minStep = Math.max(0.125, gridBeats);
    const snapped = clamp(snapBeat(localX / pxPerBeat, gridBeats), minStep, totalBeats);
    const bpm = yToBpm(localY);

    const existingIdx = extraEvents.findIndex((ev) => Math.abs(ev.beat - snapped) < 0.05);
    if (existingIdx >= 0) {
      startDragNode(e, existingIdx, extraEvents, baseBpm);
      return;
    }

    const nextExtra = [...extraEvents, { beat: snapped, bpm, curve: 'step' as TempoCurve }];
    const newIdx = nextExtra.length - 1;
    pushUndo();
    commitTempo(baseBpm, nextExtra, extraEvents.length === 0 ? 'linear' : baseCurve, false);
    setDragTip({
      x: snapped * pxPerBeat,
      y: bpmToY(bpm) - 6,
      text: `${bpm} BPM · ${Number(snapped.toFixed(2))}拍`,
    });

    const onMove = (me: PointerEvent) => {
      const r = vp.getBoundingClientRect();
      const lx = clamp(me.clientX - r.left + scrollSync.getScrollLeft(), 0, canvasW);
      const ly = clamp(me.clientY - r.top, 0, STRIP_H);
      const nb = clamp(snapBeat(lx / pxPerBeat, gridBeats), minStep, totalBeats);
      const nbpm = yToBpm(ly);
      nextExtra[newIdx] = { beat: nb, bpm: nbpm, curve: 'step' };
      commitTempo(baseBpm, nextExtra, extraEvents.length === 0 ? 'linear' : baseCurve, false);
      setDragTip({
        x: nb * pxPerBeat,
        y: bpmToY(nbpm) - 6,
        text: `${nbpm} BPM · ${Number(nb.toFixed(2))}拍`,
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

  const handleNodeContextMenu = (e: React.MouseEvent, node: TempoNode) => {
    e.preventDefault();
    e.stopPropagation();
    if (node.isBase) {
      openContextMenu(e.clientX, e.clientY, [
        {
          id: 'base-linear',
          label: showApi ? '首段线性渐变速 (linear / @rit·@accel)' : '首段线性渐变速',
          checked: baseCurve === 'linear',
          onSelect: () => commitTempo(baseBpm, extraEvents, 'linear', true),
        },
        {
          id: 'base-step',
          label: showApi ? '首段阶梯保持 (step)' : '首段阶梯保持',
          checked: baseCurve === 'step',
          onSelect: () => commitTempo(baseBpm, extraEvents, 'step', true),
        },
        {
          id: 'reset-tempo-map',
          label: '清除所有速度变化点',
          disabled: extraEvents.length === 0,
          danger: true,
          dividerBefore: true,
          onSelect: () => commitTempo(baseBpm, [], 'linear', true),
        },
      ]);
      return;
    }
    openContextMenu(e.clientX, e.clientY, [
      {
        id: 'curve-linear',
        label: showApi ? '后段线性渐变速 (linear)' : '后段线性渐变速',
        checked: node.curve === 'linear',
        onSelect: () => {
          const next = extraEvents.map((ev, i) => (i === node.id ? { ...ev, curve: 'linear' as TempoCurve } : ev));
          commitTempo(baseBpm, next, baseCurve, true);
        },
      },
      {
        id: 'curve-step',
        label: showApi ? '后段阶梯保持 (step)' : '后段阶梯保持',
        checked: node.curve === 'step',
        onSelect: () => {
          const next = extraEvents.map((ev, i) => (i === node.id ? { ...ev, curve: 'step' as TempoCurve } : ev));
          commitTempo(baseBpm, next, baseCurve, true);
        },
      },
      {
        id: 'delete-tempo',
        label: '删除速度点',
        danger: true,
        dividerBefore: true,
        onSelect: () => {
          const next = extraEvents.filter((_, i) => i !== node.id);
          commitTempo(baseBpm, next, baseCurve, true);
        },
      },
    ]);
  };

  return (
    <div className="tempo-strip">
      <div className="tempo-strip-gutter">
        <span className="tempo-strip-title">速度 BPM</span>
        <div className="tempo-strip-range mono">
          <span>{baseBpm}</span>
          <span>40–200</span>
        </div>
      </div>

      <div
        ref={viewportRef}
        className="tempo-strip-viewport"
        title={
          showApi
            ? '单击添加速度点，拖拽圆点改 BPM / 拍位，右键切换 step / linear 或删除'
            : '单击添加速度点，拖拽圆点改速度 / 拍位，右键切换阶梯或渐变速、删除'
        }
        onPointerDown={handleCanvasPointerDown}
        onContextMenu={(e) => {
          e.preventDefault();
          if (extraEvents.length > 0) {
            openContextMenu(e.clientX, e.clientY, [
              {
                id: 'clear-all-tempo',
                label: '清空全部速度变化点',
                danger: true,
                onSelect: () => commitTempo(baseBpm, [], 'linear', true),
              },
            ]);
          }
        }}
      >
        <div
          ref={trackElRef}
          className="tempo-strip-track"
          style={{ width: canvasW }}
        >
          <svg width={canvasW} height={STRIP_H}>
            {[60, 100, 140, 180].map((g) => (
              <line
                key={g}
                x1={0}
                y1={bpmToY(g)}
                x2={canvasW}
                y2={bpmToY(g)}
                stroke="#ECE8E0"
                strokeWidth={1}
                strokeDasharray={g === 100 ? undefined : '2 3'}
              />
            ))}
            {bars.map((bx) => (
              <line key={bx} x1={bx} y1={0} x2={bx} y2={STRIP_H} stroke="#E2DDD3" strokeWidth={1} />
            ))}
            <path d={areaD} fill="rgba(37, 92, 153, 0.11)" />
            <path d={lineD} fill="none" stroke="#255C99" strokeWidth={1.75} strokeLinejoin="round" />

            {nodes.map((node) => {
              const cx = node.isBase ? 5 : node.beat * pxPerBeat;
              const cy = bpmToY(node.bpm);
              return (
                <g
                  key={node.isBase ? 'base' : `${node.id}-${node.beat}`}
                  style={{ cursor: node.isBase ? 'ns-resize' : 'move' }}
                  onPointerDown={(e) => startDragNode(e, node.id, extraEvents, baseBpm)}
                  onContextMenu={(e) => handleNodeContextMenu(e, node)}
                >
                  <circle cx={cx} cy={cy} r={8} fill="transparent" />
                  <circle
                    cx={cx}
                    cy={cy}
                    r={4}
                    fill={node.isBase ? '#255C99' : '#FFFFFF'}
                    stroke="#255C99"
                    strokeWidth={1.8}
                  />
                  <text
                    x={cx + 7}
                    y={cy < 17 ? cy + 11 : cy - 5}
                    fontSize={9.5}
                    fontFamily="var(--font-mono)"
                    fill="#3B4D63"
                    style={{ pointerEvents: 'none' }}
                  >
                    {node.bpm}
                  </text>
                </g>
              );
            })}
          </svg>

          <div ref={playheadLineRef} className="pr-playhead-line" style={{ left: 0, display: 'none' }} />

          {dragTip && (
            <div
              className="strip-float-tip mono"
              style={{ left: Math.max(44, dragTip.x), top: Math.max(20, dragTip.y) }}
            >
              {dragTip.text}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
