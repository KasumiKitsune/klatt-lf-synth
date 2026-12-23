import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { PitchOrnament, VocalScore } from 'klatt-lf-synth';
import { useStudioStore } from '../../store/useStudioStore';
import { getTrackColor, ORNAMENT_META } from '../../utils/constants';
import {
  beatToSec,
  computePositionedNotes,
  deleteNotesKeepingTime,
  insertNoteAtBeat,
  isDiatonicInMajorKey,
  mergeAdjacentNotes,
  midiToJianpu,
  midiToNoteName,
  noteNameToMidi,
  parseKeyTonicMidi,
  placeNoteAtBeat,
  secToBeat,
  splitNoteAtOffset,
  vocalScoreToDsl,
} from '../../utils/dsl';
import { audioPlayer, type PlaybackEvent } from '../../engine/audioPlayer';
import { isEditableElement, isMacPlatform } from '../../platform/desktop';
import type { ScrollSync } from '../../utils/scrollSync';

export interface PianoRollProps {
  scrollSync: ScrollSync;
  totalBeats: number;
  onFollowSuppressedChange?: (suppressed: boolean) => void;
  onZoomAtClientX?: (factor: number, clientX: number) => void;
}

const PITCH_AXIS_W = 78;
const MIN_MIDI = 36; // C2
const MAX_MIDI = 86; // D6
const MIDI_ROWS: number[] = Array.from(
  { length: MAX_MIDI - MIN_MIDI + 1 },
  (_, i) => MAX_MIDI - i
);
const BLACK_KEY_SET = new Set([1, 3, 6, 8, 10]);

const REGISTER_LABELS: Record<string, string> = {
  chest: '胸声',
  mix: '混声',
  belt: '强混',
  head: '头声',
  falsetto: '假声',
};

function formatOrnamentLabel(label: string, showApi: boolean): string {
  if (showApi) return label;
  return label.replace(/\s*\([A-Za-z0-9\s-]+\)\s*$/g, '').trim();
}

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function midiToRow(midi: number): number {
  return MAX_MIDI - clamp(Math.round(midi), MIN_MIDI, MAX_MIDI);
}

function yToMidi(y: number, rowHeight: number): number {
  return clamp(MAX_MIDI - Math.floor(y / rowHeight), MIN_MIDI, MAX_MIDI);
}

function snapBeat(beat: number, gridBeats: number, free: boolean): number {
  const step = free ? 0.125 : Math.max(0.125, gridBeats);
  return Math.max(0, Math.round(beat / step) * step);
}

function parseBeatsPerBar(timeSig?: string): number {
  if (!timeSig) return 4;
  const m = timeSig.trim().match(/^(\d+)\s*\/\s*(\d+)$/);
  if (!m) return 4;
  return Math.max(1, (Number(m[1]) * 4) / Math.max(1, Number(m[2])));
}

function defaultLyricForLang(lang?: string): string {
  if (lang === 'ja') return 'あ';
  if (lang === 'en') return 'la';
  if (lang === 'ipa') return 'a';
  return '啦';
}

function renderOrnamentPaths(
  ornaments: PitchOrnament[] | undefined,
  sigh: boolean | undefined,
  x: number,
  yCenter: number,
  w: number,
  rowHeight: number,
  midi: number,
  color: string,
  keyPrefix: string
): React.ReactNode[] {
  const nodes: React.ReactNode[] = [];
  const pxPerCent = rowHeight / 100;

  if (ornaments) {
    ornaments.forEach((orn, idx) => {
      const k = `${keyPrefix}-orn-${idx}`;
      if (orn.kind === 'shakuri' || orn.kind === 'scoop') {
        const depth = clamp((orn.depthCents ?? (orn.kind === 'shakuri' ? 180 : 120)) * pxPerCent * 0.44, 6, rowHeight * 1.45);
        const leadSpan = orn.kind === 'shakuri' ? 16 : 12;
        const sx = Math.max(1, x - leadSpan);
        const ex = x + 2.5;
        const ctrlX = sx + (ex - sx) * 0.55;
        const d = `M ${sx.toFixed(1)} ${(yCenter + depth).toFixed(1)} Q ${ctrlX.toFixed(1)} ${(yCenter + depth * 0.12).toFixed(1)}, ${ex.toFixed(1)} ${yCenter.toFixed(1)}`;
        nodes.push(
          <path
            key={k}
            d={d}
            fill="none"
            stroke={color}
            strokeOpacity={0.78}
            strokeWidth={1.65}
            strokeLinecap="round"
          />
        );
      } else if (orn.kind === 'kobushi') {
        const cycles = clamp(Math.round(orn.cycles ?? 2), 1, 6);
        const amp = clamp((orn.depthCents ?? 160) * pxPerCent * 0.28, 3, rowHeight * 0.45);
        const startX = x + Math.min(12, w * 0.2);
        const span = Math.max(12, Math.min(w * 0.58, 54));
        const steps = cycles * 8;
        const pts: string[] = [];
        for (let s = 0; s <= steps; s++) {
          const t = s / steps;
          const env = Math.sin(Math.PI * t);
          const px = startX + t * span;
          const py = yCenter - Math.sin(t * cycles * Math.PI * 2) * amp * env;
          pts.push(`${s === 0 ? 'M' : 'L'}${px.toFixed(1)},${py.toFixed(1)}`);
        }
        nodes.push(
          <path
            key={k}
            d={pts.join(' ')}
            fill="none"
            stroke={color}
            strokeWidth={1.75}
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        );
      } else if (orn.kind === 'fallOff') {
        const depth = clamp((orn.depthCents ?? 220) * pxPerCent * 0.44, 6, rowHeight * 1.45);
        const sx = x + w - 2.5;
        const ex = x + w + 14;
        const d = `M ${sx.toFixed(1)} ${yCenter.toFixed(1)} Q ${(sx + 7).toFixed(1)} ${(yCenter + depth * 0.14).toFixed(1)}, ${ex.toFixed(1)} ${(yCenter + depth).toFixed(1)}`;
        nodes.push(
          <path key={k} d={d} fill="none" stroke={color} strokeOpacity={0.78} strokeWidth={1.65} strokeLinecap="round" />
        );
      } else if (orn.kind === 'doit') {
        const depth = clamp((orn.depthCents ?? 200) * pxPerCent * 0.44, 6, rowHeight * 1.45);
        const sx = x + w - 2.5;
        const ex = x + w + 14;
        const d = `M ${sx.toFixed(1)} ${yCenter.toFixed(1)} Q ${(sx + 7).toFixed(1)} ${(yCenter - depth * 0.14).toFixed(1)}, ${ex.toFixed(1)} ${(yCenter - depth).toFixed(1)}`;
        nodes.push(
          <path key={k} d={d} fill="none" stroke={color} strokeOpacity={0.78} strokeWidth={1.65} strokeLinecap="round" />
        );
      } else if (orn.kind === 'graceNote') {
        const gy = (midiToRow(orn.midi) + 0.5) * rowHeight;
        const gx = Math.max(5, x - 13);
        const midX = (gx + x) / 2;
        const arcY = Math.min(gy, yCenter) - (orn.midi <= midi ? 4 : -4);
        nodes.push(
          <g key={k}>
            <path
              d={`M ${gx.toFixed(1)} ${gy.toFixed(1)} Q ${midX.toFixed(1)} ${arcY.toFixed(1)}, ${(x + 1).toFixed(1)} ${yCenter.toFixed(1)}`}
              fill="none"
              stroke={color}
              strokeWidth={1.5}
              strokeLinecap="round"
            />
            <circle cx={gx} cy={gy} r={3.6} fill={color} stroke="#FFFFFF" strokeWidth={1.1} />
          </g>
        );
      } else if (orn.kind === 'blueNoteBend') {
        const cents = orn.cents ?? -30;
        const rawOffset = -cents * pxPerCent * 0.55;
        const dir = cents > 0 ? -1 : 1;
        const offset =
          Math.abs(rawOffset) < 3.5
            ? dir * 3.5
            : clamp(rawOffset, -rowHeight * 0.48, rowHeight * 0.48);
        const sx = x + 3;
        const ex = Math.min(x + w - 3, x + Math.max(15, Math.min(w * 0.52, 34)));
        const sy = yCenter + offset;
        const ctrlX = sx + (ex - sx) * 0.48;
        const ctrlY = yCenter + offset * 0.82;
        nodes.push(
          <g key={k}>
            <path
              d={`M ${sx.toFixed(1)} ${sy.toFixed(1)} Q ${ctrlX.toFixed(1)} ${ctrlY.toFixed(1)}, ${ex.toFixed(1)} ${yCenter.toFixed(1)}`}
              fill="none"
              stroke={color}
              strokeOpacity={0.84}
              strokeWidth={1.65}
              strokeLinecap="round"
            />
            <circle cx={sx} cy={sy} r={2} fill={color} fillOpacity={0.9} />
          </g>
        );
      }
    });
  }

  if (sigh) {
    const sx = x + w - 2;
    const d = `M ${sx.toFixed(1)} ${yCenter.toFixed(1)} Q ${(sx + 7).toFixed(1)} ${(yCenter + 2).toFixed(1)}, ${(sx + 13).toFixed(1)} ${(yCenter + 11).toFixed(1)}`;
    nodes.push(
      <path
        key={`${keyPrefix}-sigh`}
        d={d}
        fill="none"
        stroke={color}
        strokeOpacity={0.65}
        strokeWidth={1.75}
        strokeLinecap="round"
        strokeDasharray="2.5 2"
      />
    );
  }

  return nodes;
}

export const PianoRoll: React.FC<PianoRollProps> = ({
  scrollSync,
  totalBeats,
  onFollowSuppressedChange,
  onZoomAtClientX,
}) => {
  const tracks = useStudioStore((s) => s.singing.tracks);
  const activeTrackId = useStudioStore((s) => s.singing.activeTrackId);
  const selectedNoteIndices = useStudioStore((s) => s.singing.selectedNoteIndices);
  const pitchAxis = useStudioStore((s) => s.singing.pitchAxis);
  const tool = useStudioStore((s) => s.singing.tool);
  const gridBeats = useStudioStore((s) => s.singing.gridBeats);
  const pxPerBeat = useStudioStore((s) => s.singing.pxPerBeat);
  const rowHeight = useStudioStore((s) => s.singing.rowHeight);
  const showGhosts = useStudioStore((s) => s.singing.showGhosts);
  const followPlayhead = useStudioStore((s) => s.singing.followPlayhead);
  const noteClipboard = useStudioStore((s) => s.noteClipboard);
  const audio = useStudioStore((s) => s.audio);
  const isPlaying = useStudioStore((s) => s.isPlaying);
  const disclosure = useStudioStore((s) => s.disclosure);
  const showApi = disclosure !== 'friendly';

  const patchSinging = useStudioStore((s) => s.patchSinging);
  const updateTrack = useStudioStore((s) => s.updateTrack);
  const setNoteClipboard = useStudioStore((s) => s.setNoteClipboard);
  const pushUndo = useStudioStore((s) => s.pushUndo);
  const openContextMenu = useStudioStore((s) => s.openContextMenu);

  const scrollerRef = useRef<HTMLDivElement | null>(null);
  const gridRef = useRef<HTMLDivElement | null>(null);
  const playheadHeadRef = useRef<SVGSVGElement | null>(null);
  const playheadLineRef = useRef<HTMLDivElement | null>(null);
  const lyricInputRef = useRef<HTMLInputElement | null>(null);
  const didAutoScrollRef = useRef(false);
  const composingRef = useRef(false);
  const axisAuditionMidiRef = useRef<number | null>(null);
  const followSuppressedRef = useRef(false);
  const progScrollRef = useRef({ target: -1, until: 0 });
  const lastKnownScrollRef = useRef(0);
  const pendingZoomAnchorRef = useRef<{ beat: number; offsetX: number } | null>(null);
  const noteElMapRef = useRef<Map<number, HTMLElement>>(new Map());
  const activeNoteSetRef = useRef<Set<number>>(new Set());
  const onFollowSuppressedChangeRef = useRef(onFollowSuppressedChange);
  const onZoomAtClientXRef = useRef(onZoomAtClientX);
  onFollowSuppressedChangeRef.current = onFollowSuppressedChange;
  onZoomAtClientXRef.current = onZoomAtClientX;

  const [editingNoteIdx, setEditingNoteIdx] = useState<number | null>(null);
  const [lyricDraft, setLyricDraft] = useState('');
  const [marquee, setMarquee] = useState<{ x: number; y: number; w: number; h: number } | null>(null);
  const [ornDragState, setOrnDragState] = useState<{
    noteIndex: number;
    x: number;
    y: number;
    text: string;
  } | null>(null);

  const track = tracks.find((t) => t.id === activeTrackId) ?? tracks[0];
  const score = track?.score;
  const bpm = score?.bpm ?? 96;
  const keyBase = parseKeyTonicMidi(track?.key);
  const trackColor = getTrackColor(track?.colorIndex ?? 0);
  const beatsPerBar = parseBeatsPerBar(score?.timeSig);

  const gridWidth = Math.max(640, Math.ceil(totalBeats * pxPerBeat));
  const gridHeight = MIDI_ROWS.length * rowHeight;

  const positioned = useMemo(() => {
    if (!score) return [];
    return computePositionedNotes(score.notes, keyBase, bpm).items;
  }, [score, keyBase, bpm]);

  const ghostTracks = useMemo(() => {
    if (!showGhosts || !track) return [];
    return tracks
      .filter((t) => t.id !== track.id && t.visibleGhost && !t.mute)
      .map((t) => ({
        track: t,
        color: getTrackColor(t.colorIndex),
        items: computePositionedNotes(
          t.score.notes,
          parseKeyTonicMidi(t.key),
          t.score.bpm ?? bpm
        ).items.filter((p) => p.midi !== null),
      }));
  }, [showGhosts, track, tracks, bpm]);

  // Center vertical scroll on active track's average pitch on first mount
  useEffect(() => {
    if (didAutoScrollRef.current) return;
    const el = scrollerRef.current;
    if (!el) return;
    const pitched = positioned.filter((p) => p.midi !== null);
    const avgMidi =
      pitched.length > 0
        ? pitched.reduce((acc, p) => acc + (p.midi ?? 64), 0) / pitched.length
        : keyBase || 64;
    const targetY = (midiToRow(avgMidi) + 0.5) * rowHeight;
    requestAnimationFrame(() => {
      const vh = el.clientHeight || 420;
      el.scrollTop = Math.max(0, targetY - vh * 0.46);
      didAutoScrollRef.current = true;
    });
  }, [keyBase, positioned, rowHeight]);

  const hasTrack = Boolean(track && score);

  const noteIntervals = useMemo(() => {
    const list: Array<{
      index: number;
      startBeat: number;
      endBeat: number;
      startSec: number;
      endSec: number;
    }> = [];
    for (const p of positioned) {
      if (p.midi === null) continue;
      const startBeat = p.startBeat;
      const endBeat = p.startBeat + p.beats;
      list.push({
        index: p.index,
        startBeat,
        endBeat,
        startSec: beatToSec(startBeat, bpm, score?.tempoMap),
        endSec: beatToSec(endBeat, bpm, score?.tempoMap),
      });
    }
    list.sort((a, b) => a.startBeat - b.startBeat);
    return list;
  }, [positioned, bpm, score?.tempoMap]);

  const playCtxRef = useRef({
    audio,
    isPlaying,
    bpm,
    tempoMap: score?.tempoMap,
    pxPerBeat,
    followPlayhead,
    gridWidth,
    noteIntervals,
  });
  playCtxRef.current = {
    audio,
    isPlaying,
    bpm,
    tempoMap: score?.tempoMap,
    pxPerBeat,
    followPlayhead,
    gridWidth,
    noteIntervals,
  };

  const setSuppressed = useCallback((val: boolean) => {
    if (followSuppressedRef.current === val) return;
    followSuppressedRef.current = val;
    onFollowSuppressedChangeRef.current?.(val);
  }, []);

  const applyProgrammaticScroll = useCallback(
    (nextLeft: number) => {
      const el = scrollerRef.current;
      if (!el) return;
      const maxScroll = Math.max(0, el.scrollWidth - el.clientWidth);
      const clamped = clamp(nextLeft, 0, maxScroll);
      const rounded = Math.round(clamped);
      const viewW = Math.max(120, el.clientWidth - PITCH_AXIS_W);
      if (Math.abs(el.scrollLeft - rounded) < 1) {
        scrollSync.emitScroll(el.scrollLeft, viewW);
        return;
      }
      progScrollRef.current = { target: rounded, until: performance.now() + 180 };
      el.scrollLeft = rounded;
      const actual = el.scrollLeft;
      progScrollRef.current.target = actual;
      lastKnownScrollRef.current = actual;
      scrollSync.emitScroll(actual, viewW);
    },
    [scrollSync]
  );

  const jumpToPlayhead = useCallback(
    (resumeFollow = true) => {
      if (resumeFollow) setSuppressed(false);
      const el = scrollerRef.current;
      if (!el) return;
      const ctx = playCtxRef.current;
      const activeAudio = useStudioStore.getState().audio ?? ctx.audio;
      if (activeAudio?.sourceTab !== 'singing') return;
      const sec = audioPlayer.getPlayheadSec();
      const beat = secToBeat(sec, ctx.bpm, ctx.tempoMap);
      const playheadX = beat * ctx.pxPerBeat;
      const viewW = Math.max(120, el.clientWidth - PITCH_AXIS_W);
      applyProgrammaticScroll(playheadX - viewW * 0.2);
    },
    [applyProgrammaticScroll, setSuppressed]
  );

  const syncPlayheadVisuals = useCallback((evt: PlaybackEvent): number | null => {
    const ctx = playCtxRef.current;
    const activeAudio = useStudioStore.getState().audio ?? ctx.audio;
    const headEl = playheadHeadRef.current;
    const lineEl = playheadLineRef.current;
    const noteMap = noteElMapRef.current;
    const prevActive = activeNoteSetRef.current;

    if (activeAudio?.sourceTab !== 'singing') {
      if (headEl && headEl.style.display !== 'none') headEl.style.display = 'none';
      if (lineEl && lineEl.style.display !== 'none') lineEl.style.display = 'none';
      if (prevActive.size > 0) {
        for (const idx of prevActive) {
          noteMap.get(idx)?.classList.remove('is-playing-now');
        }
        prevActive.clear();
      }
      return null;
    }

    const beat = secToBeat(evt.playheadSec, ctx.bpm, ctx.tempoMap);
    const x = beat * ctx.pxPerBeat;
    const transform = `translate3d(${x.toFixed(2)}px, 0, 0)`;
    if (headEl) {
      if (headEl.style.display !== '') headEl.style.display = '';
      headEl.style.transform = transform;
    }
    if (lineEl) {
      if (lineEl.style.display !== '') lineEl.style.display = '';
      lineEl.style.transform = transform;
    }

    if (!evt.isPlaying) {
      if (prevActive.size > 0) {
        for (const idx of prevActive) {
          noteMap.get(idx)?.classList.remove('is-playing-now');
        }
        prevActive.clear();
      }
      return x;
    }

    const intervals = ctx.noteIntervals;
    const nextActive = new Set<number>();
    for (let i = 0; i < intervals.length; i++) {
      const iv = intervals[i];
      if (iv.startBeat > beat) break;
      if (beat >= iv.startBeat && beat < iv.endBeat) {
        nextActive.add(iv.index);
      }
    }
    for (const idx of prevActive) {
      if (!nextActive.has(idx)) {
        noteMap.get(idx)?.classList.remove('is-playing-now');
      }
    }
    for (const idx of nextActive) {
      if (!prevActive.has(idx)) {
        noteMap.get(idx)?.classList.add('is-playing-now');
      }
    }
    activeNoteSetRef.current = nextActive;
    return x;
  }, []);

  // Register programmatic scroll & playhead-jump delegation
  useEffect(() => {
    const el = scrollerRef.current;
    if (!hasTrack || !el) return;
    scrollSync.registerScroller(el, {
      scrollTo: applyProgrammaticScroll,
      jumpToPlayhead,
    });
    return () => {
      scrollSync.registerScroller(null);
    };
  }, [hasTrack, scrollSync, applyProgrammaticScroll, jumpToPlayhead]);

  // Emit initial scroll metrics and track viewport resize
  useEffect(() => {
    const el = scrollerRef.current;
    if (!hasTrack || !el) return;
    const report = () => {
      const viewW = Math.max(120, el.clientWidth - PITCH_AXIS_W);
      lastKnownScrollRef.current = el.scrollLeft;
      scrollSync.emitScroll(el.scrollLeft, viewW);
    };
    report();
    const ro = new ResizeObserver(report);
    ro.observe(el);
    return () => ro.disconnect();
  }, [hasTrack, scrollSync]);

  // Apply cursor-anchored Ctrl/Meta+Wheel horizontal zoom synchronously before paint
  useLayoutEffect(() => {
    const el = scrollerRef.current;
    if (!hasTrack || !el) return;
    const anchor = pendingZoomAnchorRef.current;
    if (anchor) {
      pendingZoomAnchorRef.current = null;
      applyProgrammaticScroll(anchor.beat * pxPerBeat - anchor.offsetX);
    } else {
      const viewW = Math.max(120, el.clientWidth - PITCH_AXIS_W);
      scrollSync.emitScroll(el.scrollLeft, viewW);
      lastKnownScrollRef.current = el.scrollLeft;
    }
  }, [hasTrack, pxPerBeat, gridWidth, applyProgrammaticScroll, scrollSync]);

  // Clear temporary suppression badge when follow is turned off
  useEffect(() => {
    if (!followPlayhead) setSuppressed(false);
  }, [followPlayhead, setSuppressed]);

  // Capture user scroll intent immediately (non-passive wheel for Shift+Wheel & Ctrl/Meta+Wheel)
  useEffect(() => {
    const el = scrollerRef.current;
    if (!hasTrack || !el) return;

    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey) {
        if (e.deltaY === 0) return;
        e.preventDefault();
        const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
        if (onZoomAtClientXRef.current) {
          onZoomAtClientXRef.current(factor, e.clientX);
          return;
        }
        const curPx = playCtxRef.current.pxPerBeat;
        const nextPx = Math.round(clamp(curPx * factor, 44, 260));
        if (nextPx === curPx) return;
        const rect = el.getBoundingClientRect();
        const offsetX = Math.max(0, e.clientX - rect.left - el.clientLeft - PITCH_AXIS_W);
        pendingZoomAnchorRef.current = {
          beat: (el.scrollLeft + offsetX) / curPx,
          offsetX,
        };
        patchSinging({ pxPerBeat: nextPx });
        return;
      }

      if (e.shiftKey && Math.abs(e.deltaX) < 0.5 && e.deltaY !== 0) {
        e.preventDefault();
        if (audioPlayer.getIsPlaying()) {
          setSuppressed(true);
        }
        progScrollRef.current.until = 0;
        const maxScroll = Math.max(0, el.scrollWidth - el.clientWidth);
        el.scrollLeft = clamp(el.scrollLeft + e.deltaY, 0, maxScroll);
        lastKnownScrollRef.current = el.scrollLeft;
        scrollSync.emitScroll(el.scrollLeft, Math.max(120, el.clientWidth - PITCH_AXIS_W));
        return;
      }

      if (audioPlayer.getIsPlaying() && (Math.abs(e.deltaX) > 0.5 || (e.shiftKey && Math.abs(e.deltaY) > 0.5))) {
        setSuppressed(true);
        progScrollRef.current.until = 0;
      }
    };

    const onTouchStart = () => {
      if (audioPlayer.getIsPlaying()) {
        setSuppressed(true);
        progScrollRef.current.until = 0;
      }
    };

    const onPointerDown = (e: PointerEvent) => {
      if (
        audioPlayer.getIsPlaying() &&
        e.target === el &&
        e.offsetY >= el.clientHeight - 18 &&
        e.offsetX < el.clientWidth
      ) {
        setSuppressed(true);
        progScrollRef.current.until = 0;
      }
    };

    el.addEventListener('wheel', onWheel, { passive: false });
    el.addEventListener('touchstart', onTouchStart, { passive: true });
    el.addEventListener('pointerdown', onPointerDown);
    return () => {
      el.removeEventListener('wheel', onWheel);
      el.removeEventListener('touchstart', onTouchStart);
      el.removeEventListener('pointerdown', onPointerDown);
    };
  }, [hasTrack, patchSinging, scrollSync, setSuppressed]);

  // Direct 60fps playhead positioning, active note highlight, and DAW page-turn auto-follow
  useEffect(() => {
    if (!hasTrack) return;
    const handleEvent = (evt: PlaybackEvent) => {
      const playheadX = syncPlayheadVisuals(evt);
      const el = scrollerRef.current;
      if (!el || playheadX === null) {
        if (evt.reason === 'state' && !evt.isPlaying) {
          setSuppressed(false);
        }
        return;
      }

      const viewW = Math.max(120, el.clientWidth - PITCH_AXIS_W);
      const followEnabled = useStudioStore.getState().singing.followPlayhead;

      if (evt.reason === 'state') {
        setSuppressed(false);
        if (evt.isPlaying && followEnabled) {
          const curLeft = el.scrollLeft;
          if (playheadX < curLeft + 12 || playheadX > curLeft + viewW * 0.86) {
            applyProgrammaticScroll(playheadX - viewW * 0.16);
          }
        }
        return;
      }

      if (evt.reason === 'seek') {
        if (followEnabled) {
          setSuppressed(false);
          const curLeft = el.scrollLeft;
          if (playheadX < curLeft || playheadX > curLeft + viewW) {
            applyProgrammaticScroll(playheadX - viewW * 0.2);
          }
        }
        return;
      }

      if (evt.reason === 'tick' && evt.isPlaying && followEnabled && !followSuppressedRef.current) {
        const curLeft = el.scrollLeft;
        const rightBound = curLeft + viewW * 0.84;
        const leftBound = curLeft;
        if (playheadX > rightBound || playheadX < leftBound) {
          applyProgrammaticScroll(playheadX - viewW * 0.16);
        }
      }
    };

    syncPlayheadVisuals(audioPlayer.getSnapshot('tick'));
    return audioPlayer.subscribe(handleEvent);
  }, [hasTrack, applyProgrammaticScroll, setSuppressed, syncPlayheadVisuals]);

  // Focus inline lyric input when opened
  useEffect(() => {
    if (editingNoteIdx !== null && lyricInputRef.current) {
      lyricInputRef.current.focus();
      lyricInputRef.current.select();
    }
  }, [editingNoteIdx]);

  // Close inline lyric editor on track switch
  useEffect(() => {
    setEditingNoteIdx(null);
  }, [track?.id]);

  const commitScore = useCallback(
    (updater: (prev: VocalScore) => VocalScore, recordUndo = true) => {
      if (!track) return;
      updateTrack(
        track.id,
        (t) => {
          const nextScore = updater(t.score);
          return {
            ...t,
            score: nextScore,
            dsl: vocalScoreToDsl(nextScore, { key: t.key }),
            parseError: null,
          };
        },
        recordUndo
      );
    },
    [track, updateTrack]
  );

  const openLyricEditor = useCallback(
    (noteIndex: number) => {
      const n = useStudioStore
        .getState()
        .singing.tracks.find((t) => t.id === activeTrackId)
        ?.score.notes[noteIndex];
      if (!n) return;
      setEditingNoteIdx(noteIndex);
      setLyricDraft(n.lyric ?? '');
    },
    [activeTrackId]
  );

  const commitLyricEdit = useCallback(
    (overrideValue?: string, jumpNext = false, insertBreathAfter = false) => {
      if (editingNoteIdx === null || !track) return;
      const idx = editingNoteIdx;
      const val = overrideValue !== undefined ? overrideValue : lyricDraft;
      commitScore((prev) => {
        const notes = prev.notes.map((n, i) => (i === idx ? { ...n, lyric: val } : n));
        if (insertBreathAfter) {
          notes.splice(idx + 1, 0, { pitch: null, beats: 0.5, breath: true, lyric: 'br' });
        }
        return { ...prev, notes };
      }, true);

      if (jumpNext) {
        const latestNotes = useStudioStore
          .getState()
          .singing.tracks.find((t) => t.id === track.id)?.score.notes;
        if (latestNotes) {
          const startFrom = insertBreathAfter ? idx + 2 : idx + 1;
          const nextIdx = latestNotes.findIndex(
            (n, i) => i >= startFrom && noteNameToMidi(n.pitch, keyBase) !== null && !n.breath
          );
          if (nextIdx >= 0) {
            patchSinging({ selectedNoteIndices: [nextIdx] });
            setEditingNoteIdx(nextIdx);
            setLyricDraft(latestNotes[nextIdx].lyric ?? '');
            return;
          }
        }
      }
      setEditingNoteIdx(null);
      scrollerRef.current?.focus();
    },
    [commitScore, editingNoteIdx, keyBase, lyricDraft, patchSinging, track]
  );

  // Ruler seek drag
  const handleRulerPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !score) return;
    const scroller = scrollerRef.current;
    if (!scroller) return;
    const seekFromClient = (clientX: number) => {
      const rect = scroller.getBoundingClientRect();
      const beat = Math.max(
        0,
        (clientX - rect.left - scroller.clientLeft - PITCH_AXIS_W + scroller.scrollLeft) / pxPerBeat
      );
      const sec = beatToSec(beat, bpm, score.tempoMap);
      audioPlayer.seek(sec);
    };
    seekFromClient(e.clientX);
    const onMove = (me: PointerEvent) => seekFromClient(me.clientX);
    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  // Dragging note body
  const handleNotePointerDown = (
    e: React.PointerEvent,
    noteIndex: number,
    startBeat: number,
    noteBeats: number,
    midi: number
  ) => {
    if (e.button !== 0 || !score) return;
    e.stopPropagation();
    scrollerRef.current?.focus();

    let nextSel = selectedNoteIndices;
    if (e.shiftKey) {
      nextSel = selectedNoteIndices.includes(noteIndex)
        ? selectedNoteIndices.filter((i) => i !== noteIndex)
        : [...selectedNoteIndices, noteIndex].sort((a, b) => a - b);
      patchSinging({ selectedNoteIndices: nextSel });
    } else if (!selectedNoteIndices.includes(noteIndex)) {
      nextSel = [noteIndex];
      patchSinging({ selectedNoteIndices: nextSel });
    }

    const startClientX = e.clientX;
    const startClientY = e.clientY;
    const baseNotes = structuredClone(score.notes);
    let moved = false;
    let lastAuditionedMidi = midi;
    const isMulti = nextSel.length > 1 && nextSel.includes(noteIndex);
    const selSet = new Set(nextSel);

    const onMove = (me: PointerEvent) => {
      const dx = me.clientX - startClientX;
      const dy = me.clientY - startClientY;
      if (!moved && Math.hypot(dx, dy) < 3) return;
      if (!moved) {
        pushUndo();
        moved = true;
      }
      const deltaSemis = Math.round(-dy / rowHeight);
      const targetMidi = clamp(midi + deltaSemis, MIN_MIDI, MAX_MIDI);

      if (targetMidi !== lastAuditionedMidi) {
        audioPlayer.auditionMidi(targetMidi, 110);
        lastAuditionedMidi = targetMidi;
      }

      if (isMulti) {
        const transposed = baseNotes.map((n, i) => {
          if (!selSet.has(i)) return n;
          const m = noteNameToMidi(n.pitch, keyBase);
          if (m === null) return n;
          const nm = clamp(m + deltaSemis, MIN_MIDI, MAX_MIDI);
          return { ...n, pitch: midiToNoteName(nm) };
        });
        commitScore((prev) => ({ ...prev, notes: transposed }), false);
      } else {
        const targetBeat = snapBeat(startBeat + dx / pxPerBeat, gridBeats, me.altKey);
        const { notes: nextNotes, newIndex } = placeNoteAtBeat(
          baseNotes,
          noteIndex,
          targetBeat,
          noteBeats,
          targetMidi,
          keyBase
        );
        commitScore((prev) => ({ ...prev, notes: nextNotes }), false);
        if (newIndex >= 0) {
          patchSinging({ selectedNoteIndices: [newIndex] });
        }
      }
    };

    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  // Dragging note right edge to resize duration
  const handleResizePointerDown = (
    e: React.PointerEvent,
    noteIndex: number,
    startBeat: number,
    noteBeats: number,
    midi: number | null
  ) => {
    if (e.button !== 0 || !score) return;
    e.stopPropagation();
    pushUndo();
    const startClientX = e.clientX;
    const baseNotes = structuredClone(score.notes);

    const onMove = (me: PointerEvent) => {
      const dx = me.clientX - startClientX;
      const step = me.altKey ? 0.125 : Math.max(0.125, gridBeats);
      const rawBeats = noteBeats + dx / pxPerBeat;
      const nextBeats = Math.max(0.125, Math.round(rawBeats / step) * step);
      if (midi === null) {
        const nextNotes = baseNotes.map((n, i) =>
          i === noteIndex ? { ...n, beats: Number(nextBeats.toFixed(3)) } : n
        );
        commitScore((prev) => ({ ...prev, notes: nextNotes }), false);
      } else {
        const { notes: nextNotes, newIndex } = placeNoteAtBeat(
          baseNotes,
          noteIndex,
          startBeat,
          nextBeats,
          midi,
          keyBase
        );
        commitScore((prev) => ({ ...prev, notes: nextNotes }), false);
        if (newIndex >= 0) {
          patchSinging({ selectedNoteIndices: [newIndex] });
        }
      }
    };

    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  // Direct ornament drag handles (left: shakuri, right: fallOff / doit)
  const handleOrnamentHandlePointerDown = (
    e: React.PointerEvent,
    noteIndex: number,
    side: 'left' | 'right',
    anchorX: number,
    anchorY: number
  ) => {
    if (e.button !== 0 || !score) return;
    e.stopPropagation();
    pushUndo();
    const startY = e.clientY;
    const baseNote = structuredClone(score.notes[noteIndex]);
    const existingOrns = baseNote?.ornaments ?? [];

    const initialSigned =
      side === 'left'
        ? existingOrns.find((o) => o.kind === 'shakuri')?.depthCents ?? 0
        : existingOrns.find((o) => o.kind === 'fallOff')
          ? existingOrns.find((o) => o.kind === 'fallOff')!.depthCents ?? 220
          : existingOrns.find((o) => o.kind === 'doit')
            ? -(existingOrns.find((o) => o.kind === 'doit')!.depthCents ?? 200)
            : 0;

    const onMove = (me: PointerEvent) => {
      const dy = me.clientY - startY;
      const signed = clamp(Math.round(initialSigned + dy * 4), side === 'left' ? 0 : -480, 480);

      let nextOrns: PitchOrnament[];
      let label: string;
      if (side === 'left') {
        const without = existingOrns.filter((o) => o.kind !== 'shakuri');
        if (signed >= 20) {
          const prevSh = existingOrns.find((o) => o.kind === 'shakuri');
          nextOrns = [
            ...without,
            { kind: 'shakuri', depthCents: signed, durMs: prevSh?.durMs ?? 85 },
          ];
          label = showApi ? `上滑 shakuri -${signed}c` : `上滑起音 -${signed} 音分`;
        } else {
          nextOrns = without;
          label = showApi ? '移除 shakuri' : '移除上滑起音';
        }
      } else {
        const without = existingOrns.filter((o) => o.kind !== 'fallOff' && o.kind !== 'doit');
        if (signed >= 20) {
          const prevF = existingOrns.find((o) => o.kind === 'fallOff');
          nextOrns = [
            ...without,
            { kind: 'fallOff', depthCents: signed, durMs: prevF?.durMs ?? 130 },
          ];
          label = showApi ? `坠尾 fallOff -${signed}c` : `尾音坠落 -${signed} 音分`;
        } else if (signed <= -20) {
          const prevD = existingOrns.find((o) => o.kind === 'doit');
          nextOrns = [
            ...without,
            { kind: 'doit', depthCents: Math.abs(signed), durMs: prevD?.durMs ?? 110 },
          ];
          label = showApi ? `上挑 doit +${Math.abs(signed)}c` : `尾音上挑 +${Math.abs(signed)} 音分`;
        } else {
          nextOrns = without;
          label = '移除尾音滑转';
        }
      }

      commitScore(
        (prev) => ({
          ...prev,
          notes: prev.notes.map((n, i) => {
            if (i !== noteIndex) return n;
            const copy = { ...n };
            if (nextOrns.length > 0) copy.ornaments = nextOrns;
            else delete copy.ornaments;
            return copy;
          }),
        }),
        false
      );
      setOrnDragState({ noteIndex, x: anchorX, y: anchorY - 10, text: label });
    };

    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      setOrnDragState(null);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  // Insert helper & return inserted index
  const insertNewNote = (beat: number, beats: number, midi: number, openEditor: boolean) => {
    if (!score) return -1;
    const lyric = defaultLyricForLang(typeof score.lang === 'string' ? score.lang : 'zh');
    const { notes: nextNotes, newIndex } = insertNoteAtBeat(
      structuredClone(score.notes),
      beat,
      beats,
      midi,
      lyric,
      keyBase
    );
    commitScore((prev) => ({ ...prev, notes: nextNotes }), true);
    audioPlayer.auditionMidi(midi, 200);
    const idx = newIndex >= 0 ? newIndex : nextNotes.length - 1;
    patchSinging({ selectedNoteIndices: [idx] });
    if (openEditor && idx >= 0) {
      requestAnimationFrame(() => openLyricEditor(idx));
    }
    return idx;
  };

  const insertBreathRestAt = (beat: number) => {
    if (!score) return;
    const baseNotes = structuredClone(score.notes);
    const curPos = computePositionedNotes(baseNotes, keyBase, bpm).items;
    let insertAt = baseNotes.length;
    for (const p of curPos) {
      if (p.startBeat >= beat - 0.01) {
        insertAt = p.index;
        break;
      }
    }
    baseNotes.splice(insertAt, 0, { pitch: null, beats: 0.5, breath: true, lyric: 'br' });
    commitScore((prev) => ({ ...prev, notes: baseNotes }), true);
    patchSinging({ selectedNoteIndices: [insertAt] });
  };

  // Grid pointerdown: pencil draw OR marquee select
  const handleGridPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !score) return;
    scrollerRef.current?.focus();
    const grid = gridRef.current;
    if (!grid) return;
    const rect = grid.getBoundingClientRect();
    const startX = clamp(e.clientX - rect.left, 0, gridWidth);
    const startY = clamp(e.clientY - rect.top, 0, gridHeight);

    if (tool === 'pencil') {
      const targetBeat = snapBeat(startX / pxPerBeat, gridBeats, e.altKey);
      const midi = yToMidi(startY, rowHeight);
      const initBeats = Math.max(0.125, gridBeats);
      const lyric = defaultLyricForLang(typeof score.lang === 'string' ? score.lang : 'zh');
      const baseNotes = structuredClone(score.notes);

      pushUndo();
      audioPlayer.auditionMidi(midi, 200);
      const firstRes = insertNoteAtBeat(baseNotes, targetBeat, initBeats, midi, lyric, keyBase);
      commitScore((prev) => ({ ...prev, notes: firstRes.notes }), false);
      if (firstRes.newIndex >= 0) patchSinging({ selectedNoteIndices: [firstRes.newIndex] });

      const onMove = (me: PointerEvent) => {
        const r = grid.getBoundingClientRect();
        const curX = clamp(me.clientX - r.left, 0, gridWidth);
        const step = me.altKey ? 0.125 : Math.max(0.125, gridBeats);
        const len = Math.max(step, Math.ceil((curX / pxPerBeat - targetBeat) / step) * step);
        const nextRes = insertNoteAtBeat(baseNotes, targetBeat, len, midi, lyric, keyBase);
        commitScore((prev) => ({ ...prev, notes: nextRes.notes }), false);
        if (nextRes.newIndex >= 0) patchSinging({ selectedNoteIndices: [nextRes.newIndex] });
      };
      const onUp = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', onUp);
      };
      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', onUp);
      return;
    }

    // Select mode: marquee box
    const initialSel = e.shiftKey ? [...selectedNoteIndices] : [];
    if (!e.shiftKey) {
      patchSinging({ selectedNoteIndices: [] });
    }

    const onMove = (me: PointerEvent) => {
      const r = grid.getBoundingClientRect();
      const cx = clamp(me.clientX - r.left, 0, gridWidth);
      const cy = clamp(me.clientY - r.top, 0, gridHeight);
      const x = Math.min(startX, cx);
      const y = Math.min(startY, cy);
      const w = Math.abs(cx - startX);
      const h = Math.abs(cy - startY);
      if (w < 4 && h < 4) return;
      setMarquee({ x, y, w, h });

      const hit = new Set<number>(initialSel);
      for (const p of positioned) {
        if (p.midi === null) continue;
        const nx1 = p.startBeat * pxPerBeat;
        const nx2 = (p.startBeat + p.beats) * pxPerBeat;
        const ny1 = midiToRow(p.midi) * rowHeight;
        const ny2 = ny1 + rowHeight;
        if (nx1 < x + w && nx2 > x && ny1 < y + h && ny2 > y) {
          hit.add(p.index);
        }
      }
      patchSinging({ selectedNoteIndices: Array.from(hit).sort((a, b) => a - b) });
    };

    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      setMarquee(null);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  const handleGridDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!score || tool !== 'select') return;
    const grid = gridRef.current;
    if (!grid) return;
    const rect = grid.getBoundingClientRect();
    const x = clamp(e.clientX - rect.left, 0, gridWidth);
    const y = clamp(e.clientY - rect.top, 0, gridHeight);
    const beat = snapBeat(x / pxPerBeat, gridBeats, e.altKey);
    const midi = yToMidi(y, rowHeight);
    const dur = gridBeats >= 0.5 ? gridBeats : 1;
    insertNewNote(beat, dur, midi, true);
  };

  // Copy / Paste helpers
  const copySelected = useCallback(
    (indices: number[]) => {
      if (!score || indices.length === 0) return;
      const sorted = indices.slice().sort((a, b) => a - b);
      const copied = sorted
        .map((i) => score.notes[i])
        .filter(Boolean)
        .map((n) => structuredClone(n));
      if (copied.length > 0) setNoteClipboard(copied);
    },
    [score, setNoteClipboard]
  );

  const pasteClipboard = useCallback(() => {
    if (!score || noteClipboard.length === 0) return;
    const afterIdx =
      selectedNoteIndices.length > 0
        ? Math.max(...selectedNoteIndices) + 1
        : score.notes.length;
    const clones = noteClipboard.map((n) => structuredClone(n));
    const nextNotes = score.notes.slice();
    nextNotes.splice(afterIdx, 0, ...clones);
    commitScore((prev) => ({ ...prev, notes: nextNotes }), true);
    patchSinging({
      selectedNoteIndices: clones.map((_, i) => afterIdx + i),
    });
  }, [commitScore, noteClipboard, patchSinging, score, selectedNoteIndices]);

  // Keyboard shortcuts (Delete/Backspace/V/B are lifted to SingingView window handler)
  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (!score || editingNoteIdx !== null || isEditableElement(e.target)) return;
    const mod = e.metaKey || e.ctrlKey;

    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      if (selectedNoteIndices.length === 0) return;
      e.preventDefault();
      const delta = (e.key === 'ArrowUp' ? 1 : -1) * (e.shiftKey ? 12 : 1);
      const set = new Set(selectedNoteIndices);
      let audition: number | null = null;
      const nextNotes = score.notes.map((n, i) => {
        if (!set.has(i)) return n;
        const m = noteNameToMidi(n.pitch, keyBase);
        if (m === null) return n;
        const nm = clamp(m + delta, MIN_MIDI, MAX_MIDI);
        if (selectedNoteIndices.length === 1) audition = nm;
        return { ...n, pitch: midiToNoteName(nm) };
      });
      commitScore((prev) => ({ ...prev, notes: nextNotes }), true);
      if (audition !== null) audioPlayer.auditionMidi(audition, 150);
      return;
    }

    if (e.key === 'Enter' && selectedNoteIndices.length >= 1) {
      e.preventDefault();
      openLyricEditor(selectedNoteIndices[0]);
      return;
    }

    if (mod && e.key.toLowerCase() === 'c') {
      if (selectedNoteIndices.length > 0) {
        e.preventDefault();
        copySelected(selectedNoteIndices);
      }
      return;
    }

    if (mod && e.key.toLowerCase() === 'v') {
      if (noteClipboard.length > 0) {
        e.preventDefault();
        pasteClipboard();
      }
      return;
    }

    if (mod && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      const all = positioned
        .filter((p) => p.midi !== null || p.note.breath)
        .map((p) => p.index);
      patchSinging({ selectedNoteIndices: all });
    }
  };

  // Context menu on a note
  const handleNoteContextMenu = (
    e: React.MouseEvent,
    noteIndex: number,
    noteBeats: number,
    midi: number | null
  ) => {
    if (!score) return;
    e.preventDefault();
    e.stopPropagation();
    const note = score.notes[noteIndex];
    if (!note) return;

    const activeSel = selectedNoteIndices.includes(noteIndex)
      ? selectedNoteIndices
      : [noteIndex];
    if (!selectedNoteIndices.includes(noteIndex)) {
      patchSinging({ selectedNoteIndices: activeSel });
    }
    const modLabel = isMacPlatform() ? '⌘' : 'Ctrl+';

    const toggleOrn = (kind: PitchOrnament['kind']) => {
      commitScore((prev) => ({
        ...prev,
        notes: prev.notes.map((n, i) => {
          if (i !== noteIndex) return n;
          const list = n.ornaments ?? [];
          if (list.some((o) => o.kind === kind)) {
            const rest = list.filter((o) => o.kind !== kind);
            const copy = { ...n };
            if (rest.length > 0) copy.ornaments = rest;
            else delete copy.ornaments;
            return copy;
          }
          const meta = ORNAMENT_META.find((m) => m.kind === kind)!;
          const item: PitchOrnament =
            meta.defaults.kind === 'graceNote'
              ? { kind: 'graceNote', midi: clamp((midi ?? 64) - 2, MIN_MIDI, MAX_MIDI), durMs: 55 }
              : { ...meta.defaults };
          return { ...n, ornaments: [...list, item] };
        }),
      }), true);
    };

    const transposeSel = (semis: number) => {
      const set = new Set(activeSel);
      commitScore((prev) => ({
        ...prev,
        notes: prev.notes.map((n, i) => {
          if (!set.has(i)) return n;
          const m = noteNameToMidi(n.pitch, keyBase);
          if (m === null) return n;
          return { ...n, pitch: midiToNoteName(clamp(m + semis, MIN_MIDI, MAX_MIDI)) };
        }),
      }), true);
    };

    openContextMenu(e.clientX, e.clientY, [
      {
        id: 'edit-lyric',
        label: '编辑歌词',
        shortcut: 'Enter',
        onSelect: () => openLyricEditor(noteIndex),
      },
      ...ORNAMENT_META.map((m, i) => ({
        id: `orn-${m.kind}`,
        label: formatOrnamentLabel(m.label, showApi),
        checked: (note.ornaments ?? []).some((o) => o.kind === m.kind),
        disabled: midi === null,
        dividerBefore: i === 0,
        onSelect: () => toggleOrn(m.kind),
      })),
      {
        id: 'toggle-porta',
        label: showApi ? '滑音连接 (portamento)' : '滑音连接',
        checked: !!note.portamento,
        disabled: midi === null,
        dividerBefore: true,
        onSelect: () =>
          commitScore((prev) => ({
            ...prev,
            notes: prev.notes.map((n, i) =>
              i === noteIndex ? { ...n, portamento: !n.portamento || undefined } : n
            ),
          }), true),
      },
      {
        id: 'toggle-sigh',
        label: showApi ? '气声叹息 (sigh)' : '气声叹息',
        checked: !!note.sigh,
        disabled: midi === null,
        onSelect: () =>
          commitScore((prev) => ({
            ...prev,
            notes: prev.notes.map((n, i) =>
              i === noteIndex ? { ...n, sigh: !n.sigh || undefined } : n
            ),
          }), true),
      },
      {
        id: 'split-note',
        label: '平分拆为两个音符',
        disabled: noteBeats < 0.25,
        dividerBefore: true,
        onSelect: () => {
          const nextNotes = splitNoteAtOffset(score.notes, noteIndex, Number((noteBeats / 2).toFixed(3)));
          commitScore((prev) => ({ ...prev, notes: nextNotes }), true);
          patchSinging({ selectedNoteIndices: [noteIndex, noteIndex + 1] });
        },
      },
      {
        id: 'merge-notes',
        label: `合并所选音符 (${activeSel.length})`,
        disabled: activeSel.length < 2,
        onSelect: () => {
          const nextNotes = mergeAdjacentNotes(score.notes, activeSel);
          commitScore((prev) => ({ ...prev, notes: nextNotes }), true);
          patchSinging({ selectedNoteIndices: [Math.min(...activeSel)] });
        },
      },
      {
        id: 'oct-up',
        label: '移高八度',
        shortcut: 'Shift+↑',
        disabled: midi === null,
        dividerBefore: true,
        onSelect: () => transposeSel(12),
      },
      {
        id: 'oct-down',
        label: '移低八度',
        shortcut: 'Shift+↓',
        disabled: midi === null,
        onSelect: () => transposeSel(-12),
      },
      {
        id: 'copy',
        label: '复制音符',
        shortcut: `${modLabel}C`,
        dividerBefore: true,
        onSelect: () => copySelected(activeSel),
      },
      {
        id: 'delete',
        label: '删除（保留拍位）',
        shortcut: 'Del',
        danger: true,
        onSelect: () => {
          const nextNotes = deleteNotesKeepingTime(score.notes, activeSel, bpm, keyBase);
          commitScore((prev) => ({ ...prev, notes: nextNotes }), true);
          patchSinging({ selectedNoteIndices: [] });
        },
      },
    ]);
  };

  // Context menu on blank grid
  const handleGridContextMenu = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!score) return;
    e.preventDefault();
    const grid = gridRef.current;
    if (!grid) return;
    const rect = grid.getBoundingClientRect();
    const beat = snapBeat(clamp(e.clientX - rect.left, 0, gridWidth) / pxPerBeat, gridBeats, e.altKey);
    const midi = yToMidi(clamp(e.clientY - rect.top, 0, gridHeight), rowHeight);
    const modLabel = isMacPlatform() ? '⌘' : 'Ctrl+';

    openContextMenu(e.clientX, e.clientY, [
      {
        id: 'insert-note',
        label: `在此插入音符 (${midiToNoteName(midi)})`,
        onSelect: () => insertNewNote(beat, gridBeats >= 0.5 ? gridBeats : 1, midi, true),
      },
      {
        id: 'insert-breath',
        label: '在此插入 0.5 拍换气休止 (0/0.5 br)',
        onSelect: () => insertBreathRestAt(beat),
      },
      {
        id: 'paste-notes',
        label: `粘贴音符${noteClipboard.length > 0 ? ` (${noteClipboard.length})` : ''}`,
        shortcut: `${modLabel}V`,
        disabled: noteClipboard.length === 0,
        dividerBefore: true,
        onSelect: () => pasteClipboard(),
      },
      {
        id: 'toggle-axis',
        label: pitchAxis === 'jianpu' ? '切换为钢琴键刻度 (C4)' : '切换为简谱刻度 (123)',
        dividerBefore: true,
        onSelect: () => patchSinging({ pitchAxis: pitchAxis === 'jianpu' ? 'piano' : 'jianpu' }),
      },
    ]);
  };

  // Precompute vertical bar/beat/sub lines
  const gridLines = useMemo(() => {
    const lines: Array<{ x: number; kind: 'bar' | 'beat' | 'sub' }> = [];
    const step = Math.max(0.125, gridBeats);
    const count = Math.ceil(totalBeats / step);
    for (let i = 0; i <= count; i++) {
      const b = Number((i * step).toFixed(4));
      if (b > totalBeats) break;
      const x = b * pxPerBeat;
      const isBar = Math.abs(b % beatsPerBar) < 0.002 || Math.abs((b % beatsPerBar) - beatsPerBar) < 0.002;
      const isBeat = Math.abs(b - Math.round(b)) < 0.002;
      lines.push({ x, kind: isBar ? 'bar' : isBeat ? 'beat' : 'sub' });
    }
    return lines;
  }, [beatsPerBar, gridBeats, pxPerBeat, totalBeats]);

  const rulerBars = useMemo(() => {
    const bars: Array<{ num: number; x: number; ticks: number[] }> = [];
    const totalBarCount = Math.ceil(totalBeats / beatsPerBar);
    for (let bar = 0; bar < totalBarCount; bar++) {
      const startB = bar * beatsPerBar;
      const ticks: number[] = [];
      for (let sub = 1; sub < beatsPerBar; sub++) {
        ticks.push((startB + sub) * pxPerBeat);
      }
      bars.push({ num: bar + 1, x: startB * pxPerBeat, ticks });
    }
    return bars;
  }, [beatsPerBar, pxPerBeat, totalBeats]);

  // Compute breath row anchor using last seen pitched note row
  const renderedItems = useMemo(() => {
    let lastMidi = keyBase || 64;
    let lastPitched: { endX: number; yCenter: number } | null = null;
    return positioned.map((p) => {
      const prevPitched = lastPitched;
      if (p.midi !== null) {
        lastMidi = p.midi;
        const yCenter = (midiToRow(p.midi) + 0.5) * rowHeight;
        const endX = (p.startBeat + p.beats) * pxPerBeat;
        lastPitched = { endX, yCenter };
        return { p, rowMidi: p.midi, prevPitched };
      }
      return { p, rowMidi: lastMidi, prevPitched };
    });
  }, [keyBase, positioned, pxPerBeat, rowHeight]);

  // Refresh pitched note DOM map and keep imperative playhead/highlight aligned after commits
  useLayoutEffect(() => {
    if (!hasTrack) return;
    for (const idx of activeNoteSetRef.current) {
      noteElMapRef.current.get(idx)?.classList.remove('is-playing-now');
    }
    activeNoteSetRef.current.clear();
    const map = new Map<number, HTMLElement>();
    const grid = gridRef.current;
    if (grid) {
      const nodes = grid.querySelectorAll<HTMLElement>('.pr-note[data-note-idx]');
      for (let i = 0; i < nodes.length; i++) {
        const node = nodes[i];
        const raw = node.dataset.noteIdx;
        if (raw !== undefined) {
          const idx = Number(raw);
          if (Number.isFinite(idx)) map.set(idx, node);
        }
      }
    }
    noteElMapRef.current = map;
    syncPlayheadVisuals(audioPlayer.getSnapshot('tick'));
  }, [hasTrack, renderedItems, track?.id, selectedNoteIndices, ornDragState, audio, bpm, score?.tempoMap, pxPerBeat, gridWidth, syncPlayheadVisuals]);

  if (!track || !score) return null;

  const selectedSet = new Set(selectedNoteIndices);

  const editingPos =
    editingNoteIdx !== null ? renderedItems.find((it) => it.p.index === editingNoteIdx) : null;

  return (
    <div
      ref={scrollerRef}
      className="piano-roll-scroller"
      tabIndex={0}
      onScroll={(e) => {
        const el = e.currentTarget;
        const next = el.scrollLeft;
        const viewW = Math.max(120, el.clientWidth - PITCH_AXIS_W);
        scrollSync.emitScroll(next, viewW);

        if (
          audioPlayer.getIsPlaying() &&
          useStudioStore.getState().singing.followPlayhead &&
          !followSuppressedRef.current
        ) {
          const prog = progScrollRef.current;
          const inProgWindow = performance.now() <= prog.until;
          if (inProgWindow && Math.abs(next - prog.target) <= 4) {
            // Own programmatic auto-follow scroll
          } else if (
            (inProgWindow && Math.abs(next - prog.target) > 6) ||
            (!inProgWindow && Math.abs(next - lastKnownScrollRef.current) > 1.5)
          ) {
            setSuppressed(true);
            prog.until = 0;
          }
        }
        lastKnownScrollRef.current = next;
      }}
      onKeyDown={handleKeyDown}
    >
      <div className="piano-roll-canvas" style={{ width: gridWidth + 78, height: gridHeight + 26 }}>
        {/* Top-left sticky corner */}
        <div
          className="piano-roll-corner mono"
          title="点击快速切换简谱 / 钢琴键刻度"
          style={{ cursor: 'pointer' }}
          onClick={() => patchSinging({ pitchAxis: pitchAxis === 'jianpu' ? 'piano' : 'jianpu' })}
        >
          {pitchAxis === 'jianpu' ? `1=${track.key}` : 'C2–D6'}
        </div>

        {/* Sticky bar ruler */}
        <div
          className="piano-roll-ruler"
          style={{ width: gridWidth }}
          onPointerDown={handleRulerPointerDown}
          title="单击或拖动标尺定位播放指针"
        >
          {rulerBars.map((bar) => (
            <React.Fragment key={bar.num}>
              <div className="piano-roll-ruler-bar tabular" style={{ left: bar.x }}>
                {bar.num}
              </div>
              {bar.ticks.map((tx) => (
                <div key={tx} className="piano-roll-ruler-tick" style={{ left: tx }} />
              ))}
            </React.Fragment>
          ))}
          <svg
            ref={playheadHeadRef}
            className="pr-playhead-head"
            style={{ left: 0, display: 'none' }}
            viewBox="0 0 10 11"
          >
            <polygon points="0,0 10,0 5,11" fill="var(--accent-primary)" />
          </svg>
        </div>

        <div className="piano-roll-body" style={{ height: gridHeight }}>
          {/* Sticky vertical pitch axis */}
          <div
            className="piano-roll-axis"
            style={{ height: gridHeight }}
            onPointerUp={() => {
              axisAuditionMidiRef.current = null;
            }}
            onPointerLeave={() => {
              axisAuditionMidiRef.current = null;
            }}
          >
            {MIDI_ROWS.map((midi) => {
              const name = midiToNoteName(midi);
              const isC = midi % 12 === 0;
              const isBlack = BLACK_KEY_SET.has(midi % 12);

              if (pitchAxis === 'piano') {
                return (
                  <div
                    key={midi}
                    className={`piano-key-row${isBlack ? ' is-black' : ''}${isC ? ' is-c' : ''} mono`}
                    style={{ height: rowHeight }}
                    onPointerDown={(e) => {
                      if (e.button !== 0) return;
                      axisAuditionMidiRef.current = midi;
                      audioPlayer.auditionMidi(midi, 260);
                    }}
                    onPointerEnter={(e) => {
                      if (e.buttons === 1 && axisAuditionMidiRef.current !== midi) {
                        axisAuditionMidiRef.current = midi;
                        audioPlayer.auditionMidi(midi, 190);
                      }
                    }}
                  >
                    {isC ? name : ''}
                  </div>
                );
              }

              const diatonic = isDiatonicInMajorKey(midi, keyBase);
              const isTonic = ((midi - keyBase) % 12 + 12) % 12 === 0;
              const rawGlyph = midiToJianpu(midi, keyBase);
              const glyph = {
                degree: rawGlyph.degree,
                accidental: rawGlyph.accidental.replace('#', '♯').replace('b', '♭'),
                octaveOffset: rawGlyph.octaveOffset,
              };
              const upDots = Math.max(0, Math.min(2, glyph.octaveOffset));
              const downDots = Math.max(0, Math.min(2, -glyph.octaveOffset));

              return (
                <div
                  key={midi}
                  className={`jianpu-key-row${diatonic ? '' : ' is-accidental'}${isTonic ? ' is-tonic' : ''}`}
                  style={{ height: rowHeight }}
                  title={`${name}`}
                  onPointerDown={(e) => {
                    if (e.button !== 0) return;
                    axisAuditionMidiRef.current = midi;
                    audioPlayer.auditionMidi(midi, 260);
                  }}
                  onPointerEnter={(e) => {
                    if (e.buttons === 1 && axisAuditionMidiRef.current !== midi) {
                      axisAuditionMidiRef.current = midi;
                      audioPlayer.auditionMidi(midi, 190);
                    }
                  }}
                >
                  <span className="jianpu-glyph tabular">
                    <span className="jianpu-acc" aria-hidden={!glyph.accidental || undefined}>{glyph.accidental}</span>
                    <span className="jianpu-num-stack">
                      {upDots > 0 && (
                        <span className="jianpu-dots jianpu-dots-above">
                          {Array.from({ length: upDots }).map((_, i) => (
                            <span key={i} className="jianpu-dot" />
                          ))}
                        </span>
                      )}
                      <span>{glyph.degree}</span>
                      {downDots > 0 && (
                        <span className="jianpu-dots jianpu-dots-below">
                          {Array.from({ length: downDots }).map((_, i) => (
                            <span key={i} className="jianpu-dot" />
                          ))}
                        </span>
                      )}
                    </span>
                  </span>
                  <span className="jianpu-note-hint mono">{isTonic || isC ? name : ''}</span>
                </div>
              );
            })}
          </div>

          {/* Main interactive note grid */}
          <div
            ref={gridRef}
            className={`piano-roll-grid${tool === 'pencil' ? ' tool-pencil' : ''}`}
            style={{ width: gridWidth, height: gridHeight }}
            onPointerDown={handleGridPointerDown}
            onDoubleClick={handleGridDoubleClick}
            onContextMenu={handleGridContextMenu}
          >
            {/* Background rows & bar/beat lines SVG */}
            <svg className="piano-roll-svg-layer" width={gridWidth} height={gridHeight}>
              {MIDI_ROWS.map((midi, rowIdx) => {
                const y = rowIdx * rowHeight;
                const isShaded =
                  pitchAxis === 'piano'
                    ? BLACK_KEY_SET.has(midi % 12)
                    : !isDiatonicInMajorKey(midi, keyBase);
                const isTonic =
                  pitchAxis === 'jianpu' && ((midi - keyBase) % 12 + 12) % 12 === 0;
                const rowClass = isTonic
                  ? 'pr-row-tonic'
                  : isShaded
                    ? 'pr-row-black'
                    : 'pr-row-white';
                const isDividerStrong =
                  pitchAxis === 'piano' ? midi % 12 === 0 : isTonic;
                return (
                  <React.Fragment key={midi}>
                    <rect
                      className={rowClass}
                      x={0}
                      y={y}
                      width={gridWidth}
                      height={rowHeight}
                    />
                    <line
                      className={isDividerStrong ? 'pr-line-row-strong' : 'pr-line-row'}
                      x1={0}
                      y1={y + rowHeight}
                      x2={gridWidth}
                      y2={y + rowHeight}
                      strokeWidth={1}
                    />
                  </React.Fragment>
                );
              })}

              {gridLines.map((gl, i) => (
                <line
                  key={i}
                  className={
                    gl.kind === 'bar'
                      ? 'pr-line-bar'
                      : gl.kind === 'beat'
                        ? 'pr-line-beat'
                        : 'pr-line-sub'
                  }
                  x1={gl.x}
                  y1={0}
                  x2={gl.x}
                  y2={gridHeight}
                  strokeWidth={1}
                  strokeDasharray={gl.kind === 'sub' ? '2 3' : undefined}
                />
              ))}
            </svg>

            {/* Ghost notes from other visible unmuted tracks */}
            {ghostTracks.map(({ track: gt, color, items }) =>
              items.map((gp) => {
                const x = gp.startBeat * pxPerBeat;
                const w = Math.max(8, gp.beats * pxPerBeat - 1.5);
                const y = midiToRow(gp.midi!) * rowHeight + 2;
                return (
                  <div
                    key={`${gt.id}-${gp.index}`}
                    className="pr-ghost-note"
                    title={`${gt.name}：${gp.note.lyric ?? ''}（双击切换至该声部）`}
                    style={{
                      left: x,
                      top: y,
                      width: w,
                      height: rowHeight - 4,
                      backgroundColor: color.ghost,
                      border: `1px solid ${color.rim}`,
                      color: color.main,
                    }}
                    onPointerDown={(e) => e.stopPropagation()}
                    onDoubleClick={(e) => {
                      e.stopPropagation();
                      patchSinging({ activeTrackId: gt.id, selectedNoteIndices: [] });
                    }}
                  >
                    <span style={{ opacity: 0.62, whiteSpace: 'nowrap', overflow: 'hidden' }}>
                      {gp.note.lyric ?? ''}
                    </span>
                  </div>
                );
              })
            )}

            {/* Active track slur / continuation / portamento SVG connectors */}
            <svg
              className="piano-roll-svg-layer"
              width={gridWidth}
              height={gridHeight}
              style={{ zIndex: 5 }}
            >
              {renderedItems.map(({ p, prevPitched }) => {
                if (p.midi === null || !prevPitched) return null;
                const x = p.startBeat * pxPerBeat;
                const yCenter = (midiToRow(p.midi) + 0.5) * rowHeight;
                const lyric = (p.note.lyric ?? '').trim();
                const elems: React.ReactNode[] = [];

                if (lyric === '-') {
                  const sx = prevPitched.endX - 1;
                  const ex = x + 1;
                  const sy = prevPitched.yCenter;
                  const ey = yCenter;
                  const handle = Math.max(10, Math.abs(ex - sx) * 0.48);
                  const sameRow = Math.abs(sy - ey) < 1;
                  const d = sameRow
                    ? `M ${(sx - 3).toFixed(1)} ${(sy - rowHeight * 0.32).toFixed(1)} Q ${((sx + ex) / 2).toFixed(1)} ${(sy - rowHeight * 0.58).toFixed(1)}, ${(ex + 3).toFixed(1)} ${(ey - rowHeight * 0.32).toFixed(1)}`
                    : `M ${sx.toFixed(1)} ${sy.toFixed(1)} C ${(sx + handle).toFixed(1)} ${sy.toFixed(1)}, ${(ex - handle).toFixed(1)} ${ey.toFixed(1)}, ${ex.toFixed(1)} ${ey.toFixed(1)}`;
                  elems.push(
                    <path
                      key={`slur-${p.index}`}
                      d={d}
                      fill="none"
                      stroke={trackColor.main}
                      strokeOpacity={0.46}
                      strokeWidth={1.45}
                      strokeLinecap="round"
                    />
                  );
                } else if (lyric === '+') {
                  elems.push(
                    <line
                      key={`cont-${p.index}`}
                      x1={prevPitched.endX - 2}
                      y1={prevPitched.yCenter}
                      x2={x + 2}
                      y2={yCenter}
                      stroke={trackColor.main}
                      strokeWidth={1.6}
                      strokeDasharray="3 2.5"
                    />
                  );
                }

                if (p.note.portamento) {
                  elems.push(
                    <line
                      key={`porta-${p.index}`}
                      x1={prevPitched.endX - 2}
                      y1={prevPitched.yCenter}
                      x2={x + 3}
                      y2={yCenter}
                      stroke={trackColor.main}
                      strokeOpacity={0.78}
                      strokeWidth={1.9}
                      strokeLinecap="round"
                    />
                  );
                }

                return elems.length > 0 ? <g key={`conn-${p.index}`}>{elems}</g> : null;
              })}
            </svg>

            {/* Active track pitched notes & breath rest blocks */}
            {renderedItems.map(({ p, rowMidi }) => {
              const x = p.startBeat * pxPerBeat;
              const w = Math.max(12, p.beats * pxPerBeat - 1.5);
              const y = midiToRow(rowMidi) * rowHeight + 1.5;
              const h = Math.max(14, rowHeight - 3);
              const isSel = selectedSet.has(p.index);

              if (p.midi === null) {
                if (!p.note.breath) return null;
                return (
                  <div
                    key={`br-${p.index}`}
                    className={`pr-breath-note mono${isSel ? ' is-selected' : ''}`}
                    style={{ left: x, top: y + 2, width: Math.max(22, w), height: Math.max(12, h - 4) }}
                    title={`换气休止 ${p.beats} 拍（单击选中，拖右缘改时长，Del 删除）`}
                    onPointerDown={(e) => {
                      if (e.button !== 0) return;
                      e.stopPropagation();
                      scrollerRef.current?.focus();
                      patchSinging({ selectedNoteIndices: [p.index] });
                    }}
                    onContextMenu={(e) => handleNoteContextMenu(e, p.index, p.beats, null)}
                  >
                    ^ br
                    <div
                      className="pr-note-resize"
                      onPointerDown={(e) => handleResizePointerDown(e, p.index, p.startBeat, p.beats, null)}
                    />
                  </div>
                );
              }

              const dynFrac = clamp((p.note.dynamics ?? 0.85) / 1.2, 0.08, 1);
              const blueBend = p.note.ornaments?.find((o) => o.kind === 'blueNoteBend');
              const bendCents =
                blueBend && blueBend.kind === 'blueNoteBend'
                  ? blueBend.cents
                  : p.note.pitchBendCents ?? 0;
              const isOrnDragging = ornDragState?.noteIndex === p.index;

              return (
                <div
                  key={`n-${p.index}`}
                  data-note-idx={p.index}
                  className={`pr-note${isSel ? ' is-selected' : ''}${isOrnDragging ? ' is-orn-dragging' : ''}`}
                  style={{
                    left: x,
                    top: y,
                    width: w,
                    height: h,
                    '--pr-note-fill': trackColor.fill,
                    '--pr-note-rim': trackColor.rim,
                    '--pr-note-main': trackColor.main,
                  } as React.CSSProperties}
                  onPointerDown={(e) => handleNotePointerDown(e, p.index, p.startBeat, p.beats, p.midi!)}
                  onDoubleClick={(e) => {
                    e.stopPropagation();
                    openLyricEditor(p.index);
                  }}
                  onContextMenu={(e) => handleNoteContextMenu(e, p.index, p.beats, p.midi)}
                >
                  <div className="pr-note-content">
                    <span className="pr-note-lyric">{p.note.lyric ?? ''}</span>
                    {w >= 54 && p.note.register && (
                      <span className={`pr-note-tag${showApi ? ' mono' : ''}`}>
                        {showApi
                          ? p.note.register
                          : (REGISTER_LABELS[p.note.register] ?? p.note.register)}
                      </span>
                    )}
                    {w >= 62 && bendCents !== 0 && (
                      <span className="pr-note-tag mono">
                        {bendCents > 0 ? `+${bendCents}c` : `${bendCents}c`}
                      </span>
                    )}
                  </div>

                  <div className="pr-note-dyn">
                    <div
                      className="pr-note-dyn-fill"
                      style={{ width: `${(dynFrac * 100).toFixed(1)}%`, backgroundColor: trackColor.main }}
                    />
                  </div>

                  {/* Right edge resize hotspot */}
                  <div
                    className="pr-note-resize"
                    title="拖动调节音符拍长"
                    onPointerDown={(e) => handleResizePointerDown(e, p.index, p.startBeat, p.beats, p.midi)}
                  />

                  {/* Direct ornament drag handles on selected note */}
                  {isSel && (
                    <>
                      <div
                        className="pr-note-orn-handle is-left"
                        style={{ borderColor: trackColor.main }}
                        title={
                          showApi
                            ? '上下拖动创建/调节上滑起音 (shakuri)'
                            : '上下拖动创建/调节上滑起音'
                        }
                        onPointerDown={(e) =>
                          handleOrnamentHandlePointerDown(e, p.index, 'left', x, y)
                        }
                      />
                      <div
                        className="pr-note-orn-handle is-right"
                        style={{ borderColor: trackColor.main }}
                        title={
                          showApi
                            ? '向下拖动创建/调节坠尾 (fallOff)，向上拖动创建/调节上挑 (doit)'
                            : '向下拖动创建/调节尾音坠落，向上拖动创建/调节尾音上挑'
                        }
                        onPointerDown={(e) =>
                          handleOrnamentHandlePointerDown(e, p.index, 'right', x + w, y)
                        }
                      />
                    </>
                  )}
                </div>
              );
            })}

            {/* SVG Ornament overlay layer above notes */}
            <svg
              className="piano-roll-svg-layer"
              width={gridWidth}
              height={gridHeight}
              style={{ zIndex: 11 }}
            >
              {renderedItems.map(({ p }) => {
                if (p.midi === null) return null;
                if ((!p.note.ornaments || p.note.ornaments.length === 0) && !p.note.sigh) return null;
                const x = p.startBeat * pxPerBeat;
                const w = Math.max(12, p.beats * pxPerBeat - 1.5);
                const yCenter = (midiToRow(p.midi) + 0.5) * rowHeight;
                return (
                  <g key={`orn-g-${p.index}`}>
                    {renderOrnamentPaths(
                      p.note.ornaments,
                      p.note.sigh,
                      x,
                      yCenter,
                      w,
                      rowHeight,
                      p.midi,
                      trackColor.main,
                      `p${p.index}`
                    )}
                  </g>
                );
              })}
            </svg>

            {/* Marquee selection rectangle */}
            {marquee && (
              <div
                className="pr-marquee"
                style={{ left: marquee.x, top: marquee.y, width: marquee.w, height: marquee.h }}
              />
            )}

            {/* Ornament live drag readout */}
            {ornDragState && (
              <div
                className="strip-float-tip mono"
                style={{ left: Math.max(54, ornDragState.x), top: Math.max(24, ornDragState.y), zIndex: 35 }}
              >
                {ornDragState.text}
              </div>
            )}

            {/* Inline floating lyric editor with full IME handling */}
            {editingPos && (
              <div
                className="pr-lyric-editor"
                style={{
                  left: clamp(editingPos.p.startBeat * pxPerBeat, 4, Math.max(4, gridWidth - 188)),
                  top: Math.max(4, midiToRow(editingPos.rowMidi) * rowHeight - 33),
                }}
                onPointerDown={(e) => e.stopPropagation()}
                onDoubleClick={(e) => e.stopPropagation()}
              >
                <input
                  ref={lyricInputRef}
                  type="text"
                  className="pr-lyric-input"
                  value={lyricDraft}
                  placeholder="歌词…"
                  onCompositionStart={() => {
                    composingRef.current = true;
                  }}
                  onCompositionEnd={() => {
                    composingRef.current = false;
                  }}
                  onChange={(e) => setLyricDraft(e.target.value)}
                  onBlur={() => {
                    if (!composingRef.current) commitLyricEdit();
                  }}
                  onKeyDown={(e) => {
                    if (composingRef.current || e.nativeEvent.isComposing || e.keyCode === 229) return;
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      commitLyricEdit(undefined, false);
                    } else if (e.key === 'Tab' || e.key === ' ') {
                      e.preventDefault();
                      commitLyricEdit(undefined, true);
                    } else if (e.key === 'Escape') {
                      e.preventDefault();
                      e.stopPropagation();
                      setEditingNoteIdx(null);
                      scrollerRef.current?.focus();
                    }
                  }}
                />
                <button
                  type="button"
                  className="pr-lyric-quick"
                  title="延续音节/拍（+）并跳到下一个音符"
                  onMouseDown={(e) => {
                    e.preventDefault();
                    commitLyricEdit('+', true);
                  }}
                >
                  +
                </button>
                <button
                  type="button"
                  className="pr-lyric-quick"
                  title="延音转韵（-）并跳到下一个音符"
                  onMouseDown={(e) => {
                    e.preventDefault();
                    commitLyricEdit('-', true);
                  }}
                >
                  -
                </button>
                <button
                  type="button"
                  className="pr-lyric-quick"
                  title="提交并在该音符后插入 0.5 拍换气休止"
                  onMouseDown={(e) => {
                    e.preventDefault();
                    commitLyricEdit(undefined, true, true);
                  }}
                >
                  br
                </button>
              </div>
            )}

            {/* Real-time playhead */}
            <div ref={playheadLineRef} className="pr-playhead-line" style={{ left: 0, display: 'none' }} />
          </div>
        </div>
      </div>
    </div>
  );
};
