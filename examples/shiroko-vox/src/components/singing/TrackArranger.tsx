import React, { useMemo, useState, useRef, useEffect } from 'react';
import type { PhoneticsVoice, SingingNote, SingingStyle } from 'klatt-lf-synth';
import { useStudioStore } from '../../store/useStudioStore';
import type { ChoirTrack } from '../../types/studio';
import { getTrackColor, SINGING_STYLES, VOICE_LABELS } from '../../utils/constants';
import {
  computePositionedNotes,
  midiToNoteName,
  noteNameToMidi,
  parseKeyTonicMidi,
  vocalScoreToDsl,
} from '../../utils/dsl';
import {
  IconChevronDown,
  IconChevronRight,
  IconDuplicate,
  IconEye,
  IconEyeOff,
  IconPlus,
  IconTrash,
} from '../icons/StudioIcons';
import { InlineConfirm, MiniLatch, PillFader, StudioSelect, TactileDial } from '../controls';

export interface TrackArrangerProps {
  totalBeats: number;
}

const VOICE_OPTIONS = (Object.keys(VOICE_LABELS) as PhoneticsVoice[]).map((id) => ({
  value: id,
  label: VOICE_LABELS[id].zh,
}));

const STYLE_OPTIONS = SINGING_STYLES.map((s) => ({
  value: s.value,
  label: s.label,
}));

function transposeNotes(notes: SingingNote[], semitones: number, keyBaseMidi: number): SingingNote[] {
  return notes.map((n) => {
    const midi = noteNameToMidi(n.pitch, keyBaseMidi);
    if (midi === null) return { ...n };
    const nextMidi = Math.max(36, Math.min(86, midi + semitones));
    const nextOrns = n.ornaments?.map((orn) =>
      orn.kind === 'graceNote'
        ? { ...orn, midi: Math.max(36, Math.min(86, orn.midi + semitones)) }
        : orn
    );
    return {
      ...n,
      pitch: midiToNoteName(nextMidi),
      ...(nextOrns ? { ornaments: nextOrns } : {}),
    };
  });
}

function parseBeatsPerBar(timeSig?: string): number {
  if (!timeSig) return 4;
  const m = timeSig.trim().match(/^(\d+)\s*\/\s*(\d+)$/);
  if (!m) return 4;
  const num = Number(m[1]);
  const den = Number(m[2]);
  if (!num || !den) return 4;
  return Math.max(1, (num * 4) / den);
}

const TrackContourMini: React.FC<{ track: ChoirTrack; totalBeats: number; color: string }> = ({
  track,
  totalBeats,
  color,
}) => {
  const { segments, pathD, barFractions } = useMemo(() => {
    const keyBase = parseKeyTonicMidi(track.key);
    const { items: positioned } = computePositionedNotes(track.score.notes, keyBase, track.score.bpm ?? 96);
    const pitched = positioned.filter((p) => p.midi !== null);
    const spanBeats = Math.max(4, totalBeats);
    const bpb = parseBeatsPerBar(track.score.timeSig);
    const bars: number[] = [];
    for (let b = bpb; b < spanBeats; b += bpb) {
      bars.push((b / spanBeats) * 180);
    }

    if (pitched.length === 0) {
      return { segments: [], pathD: '', barFractions: bars };
    }
    let minM = Infinity;
    let maxM = -Infinity;
    for (const p of pitched) {
      if (p.midi! < minM) minM = p.midi!;
      if (p.midi! > maxM) maxM = p.midi!;
    }
    const pad = Math.max(3, (maxM - minM) * 0.18);
    const lo = minM - pad;
    const hi = maxM + pad;
    const toY = (m: number) => 26 - ((m - lo) / Math.max(1, hi - lo)) * 22;

    const segs = pitched.map((p) => {
      const x1 = (p.startBeat / spanBeats) * 180;
      const x2 = Math.max(x1 + 2, ((p.startBeat + p.beats) / spanBeats) * 180);
      const y = toY(p.midi!);
      return { x1, x2, y, key: p.index };
    });

    const d = segs
      .map((s, idx) => `${idx === 0 ? 'M' : 'L'}${s.x1.toFixed(1)},${s.y.toFixed(1)} L${s.x2.toFixed(1)},${s.y.toFixed(1)}`)
      .join(' ');

    return { segments: segs, pathD: d, barFractions: bars };
  }, [track.key, track.score.bpm, track.score.notes, track.score.timeSig, totalBeats]);

  return (
    <div className="track-row-contour" aria-hidden="true">
      <svg width="100%" height="100%" viewBox="0 0 180 30" preserveAspectRatio="none">
        {barFractions.map((bx) => (
          <line key={bx} x1={bx} y1={0} x2={bx} y2={30} stroke="#E8E4DC" strokeWidth={0.8} vectorEffect="non-scaling-stroke" />
        ))}
        {pathD && (
          <path
            d={pathD}
            fill="none"
            stroke={color}
            strokeOpacity={0.34}
            strokeWidth={1.1}
            vectorEffect="non-scaling-stroke"
          />
        )}
        {segments.map((s) => (
          <line
            key={s.key}
            x1={s.x1}
            y1={s.y}
            x2={s.x2}
            y2={s.y}
            stroke={color}
            strokeWidth={3}
            strokeLinecap="round"
            vectorEffect="non-scaling-stroke"
          />
        ))}
      </svg>
    </div>
  );
};

export const TrackArranger: React.FC<TrackArrangerProps> = ({ totalBeats }) => {
  const tracks = useStudioStore((s) => s.singing.tracks);
  const activeTrackId = useStudioStore((s) => s.singing.activeTrackId);
  const arrangerExpanded = useStudioStore((s) => s.singing.arrangerExpanded);
  const adtEnabled = useStudioStore((s) => s.singing.adtEnabled);
  const disclosure = useStudioStore((s) => s.disclosure);
  const showApi = disclosure !== 'friendly';

  const patchSinging = useStudioStore((s) => s.patchSinging);
  const updateTrack = useStudioStore((s) => s.updateTrack);
  const addTrack = useStudioStore((s) => s.addTrack);
  const duplicateTrack = useStudioStore((s) => s.duplicateTrack);
  const removeTrack = useStudioStore((s) => s.removeTrack);
  const pushUndo = useStudioStore((s) => s.pushUndo);
  const openContextMenu = useStudioStore((s) => s.openContextMenu);

  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState('');
  const renameInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (renamingId && renameInputRef.current) {
      renameInputRef.current.focus();
      renameInputRef.current.select();
    }
  }, [renamingId]);

  const activeTrack = tracks.find((t) => t.id === activeTrackId) ?? tracks[0];

  const startRename = (track: ChoirTrack) => {
    setRenamingId(track.id);
    setRenameDraft(track.name);
  };

  const commitRename = () => {
    if (!renamingId) return;
    const trimmed = renameDraft.trim();
    if (trimmed) {
      updateTrack(renamingId, (t) => ({ ...t, name: trimmed }), true);
    }
    setRenamingId(null);
  };

  const handleVoiceChange = (track: ChoirTrack, voice: PhoneticsVoice) => {
    updateTrack(
      track.id,
      (t) => {
        const nextScore = { ...t.score, voice };
        return {
          ...t,
          voice,
          score: nextScore,
          dsl: vocalScoreToDsl(nextScore, { key: t.key }),
          parseError: null,
        };
      },
      true
    );
  };

  const handleStyleChange = (track: ChoirTrack, style: SingingStyle) => {
    updateTrack(
      track.id,
      (t) => {
        const nextScore = { ...t.score, style };
        return {
          ...t,
          style,
          score: nextScore,
          dsl: vocalScoreToDsl(nextScore, { key: t.key }),
          parseError: null,
        };
      },
      true
    );
  };

  const handleTrackContextMenu = (e: React.MouseEvent, track: ChoirTrack) => {
    e.preventDefault();
    e.stopPropagation();
    const keyBase = parseKeyTonicMidi(track.key);
    openContextMenu(e.clientX, e.clientY, [
      {
        id: 'rename',
        label: '重命名声部',
        onSelect: () => startRename(track),
      },
      {
        id: 'solo',
        label: track.solo ? '取消独奏' : '设为独奏',
        checked: track.solo,
        onSelect: () => updateTrack(track.id, (t) => ({ ...t, solo: !t.solo }), false),
      },
      {
        id: 'duplicate',
        label: '复制声部',
        onSelect: () => duplicateTrack(track.id),
      },
      {
        id: 'oct-up',
        label: '移高八度',
        shortcut: '+12',
        dividerBefore: true,
        onSelect: () =>
          updateTrack(
            track.id,
            (t) => {
              const nextScore = { ...t.score, notes: transposeNotes(t.score.notes, 12, keyBase) };
              return {
                ...t,
                score: nextScore,
                dsl: vocalScoreToDsl(nextScore, { key: t.key }),
                parseError: null,
              };
            },
            true
          ),
      },
      {
        id: 'oct-down',
        label: '移低八度',
        shortcut: '-12',
        onSelect: () =>
          updateTrack(
            track.id,
            (t) => {
              const nextScore = { ...t.score, notes: transposeNotes(t.score.notes, -12, keyBase) };
              return {
                ...t,
                score: nextScore,
                dsl: vocalScoreToDsl(nextScore, { key: t.key }),
                parseError: null,
              };
            },
            true
          ),
      },
      {
        id: 'clear-notes',
        label: '清空音符',
        dividerBefore: true,
        onSelect: () => {
          updateTrack(
            track.id,
            (t) => {
              const nextScore = { ...t.score, notes: [] };
              return {
                ...t,
                score: nextScore,
                dsl: vocalScoreToDsl(nextScore, { key: t.key }),
                parseError: null,
              };
            },
            true
          );
          if (activeTrackId === track.id) {
            patchSinging({ selectedNoteIndices: [] });
          }
        },
      },
      {
        id: 'delete-track',
        label: '删除声部',
        danger: true,
        disabled: tracks.length < 2,
        dividerBefore: true,
        onSelect: () => removeTrack(track.id),
      },
    ]);
  };

  if (!activeTrack) return null;

  const showCompact = tracks.length === 1 && !arrangerExpanded;

  if (showCompact) {
    const color = getTrackColor(activeTrack.colorIndex);
    const voiceLabel = VOICE_LABELS[activeTrack.voice]?.zh ?? activeTrack.voice;
    const styleLabel = SINGING_STYLES.find((s) => s.value === activeTrack.style)?.label ?? activeTrack.style;
    const pitchedCount = activeTrack.score.notes.filter((n) => n.pitch !== null && n.pitch !== undefined && n.pitch !== 0 && n.pitch !== '0' && !n.breath).length;

    return (
      <div className="track-arranger" onContextMenu={(e) => handleTrackContextMenu(e, activeTrack)}>
        <div className="track-arranger-compact">
          <div className="track-arranger-compact-left">
            <span className="track-color-pill" style={{ backgroundColor: color.main }} />
            {renamingId === activeTrack.id ? (
              <input
                ref={renameInputRef}
                type="text"
                className="track-row-rename-input"
                style={{ width: 140 }}
                value={renameDraft}
                onChange={(e) => setRenameDraft(e.target.value)}
                onBlur={commitRename}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && !e.nativeEvent.isComposing) commitRename();
                  if (e.key === 'Escape') {
                    e.preventDefault();
                    e.stopPropagation();
                    setRenamingId(null);
                  }
                }}
              />
            ) : (
              <span
                className="track-compact-name"
                title="双击重命名声部"
                onDoubleClick={() => startRename(activeTrack)}
              >
                {activeTrack.name}
              </span>
            )}
            <span className="track-compact-summary tabular">
              {voiceLabel} · {styleLabel} · 1={activeTrack.key} · {pitchedCount} 音符
            </span>
          </div>

          <div className="track-arranger-compact-right">
            <MiniLatch
              active={adtEnabled}
              onClick={() => patchSinging({ adtEnabled: !adtEnabled })}
              tone="accent"
              title="自动双轨加宽（Auto Double Track，单轨生效）"
            >
              ADT
            </MiniLatch>
            <button
              type="button"
              className="sv-btn sv-btn-sm"
              onClick={() => addTrack()}
              title="新增合唱声部"
            >
              <IconPlus size={13} />
              <span>添加声部</span>
            </button>
            <button
              type="button"
              className="sv-btn sv-btn-sm sv-btn-ghost"
              onClick={() => patchSinging({ arrangerExpanded: true })}
              title="展开轨道混音与轮廓条"
            >
              <IconChevronRight size={13} />
              <span>展开</span>
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="track-arranger">
      <div className="track-arranger-header">
        <span className="tabular">
          声部编排 · {tracks.length} 轨
          {tracks.length > 1 ? '（渲染时自动混音为立体声合唱）' : ''}
        </span>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          {tracks.length === 1 && (
            <MiniLatch
              active={adtEnabled}
              onClick={() => patchSinging({ adtEnabled: !adtEnabled })}
              tone="accent"
              title="自动双轨加宽（ADT）"
            >
              ADT
            </MiniLatch>
          )}
          <button type="button" className="sv-btn sv-btn-sm sv-btn-ghost" onClick={() => addTrack()}>
            <IconPlus size={12} />
            <span>添加声部</span>
          </button>
          {tracks.length === 1 && (
            <button
              type="button"
              className="sv-btn sv-btn-sm sv-btn-ghost"
              onClick={() => patchSinging({ arrangerExpanded: false })}
              title="折叠为紧凑单轨摘要"
            >
              <IconChevronDown size={12} />
              <span>收起</span>
            </button>
          )}
        </div>
      </div>

      <div className="track-arranger-list">
        {tracks.map((track) => {
          const color = getTrackColor(track.colorIndex);
          const isActive = track.id === activeTrackId;
          const noteCount = track.score.notes.filter((n) => n.pitch !== null && n.pitch !== undefined && n.pitch !== 0 && n.pitch !== '0' && !n.breath).length;

          return (
            <div
              key={track.id}
              className={`track-row${isActive ? ' is-active' : ''}${track.mute ? ' is-muted' : ''}`}
              onClick={() => {
                if (!isActive) {
                  patchSinging({ activeTrackId: track.id, selectedNoteIndices: [] });
                }
              }}
              onContextMenu={(e) => handleTrackContextMenu(e, track)}
            >
              <div className="track-row-bar" style={{ backgroundColor: color.main }} />

              <div className="track-row-name-wrap">
                {renamingId === track.id ? (
                  <input
                    ref={renameInputRef}
                    type="text"
                    className="track-row-rename-input"
                    value={renameDraft}
                    onClick={(e) => e.stopPropagation()}
                    onChange={(e) => setRenameDraft(e.target.value)}
                    onBlur={commitRename}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && !e.nativeEvent.isComposing) commitRename();
                      if (e.key === 'Escape') {
                        e.preventDefault();
                        e.stopPropagation();
                        setRenamingId(null);
                      }
                    }}
                  />
                ) : (
                  <div
                    className="track-row-name"
                    title={`${track.name}（双击重命名）`}
                    onDoubleClick={(e) => {
                      e.stopPropagation();
                      startRename(track);
                    }}
                  >
                    {track.name}
                  </div>
                )}
                <div className="track-row-sub tabular">
                  1={track.key} · {noteCount} 音
                </div>
              </div>

              <div className="track-row-select-voice" onClick={(e) => e.stopPropagation()}>
                <StudioSelect
                  size="sm"
                  value={track.voice}
                  options={VOICE_OPTIONS}
                  onChange={(v) => handleVoiceChange(track, v as PhoneticsVoice)}
                />
              </div>

              <div className="track-row-select-style" onClick={(e) => e.stopPropagation()}>
                <StudioSelect
                  size="sm"
                  value={track.style}
                  options={STYLE_OPTIONS}
                  onChange={(v) => handleStyleChange(track, v as SingingStyle)}
                />
              </div>

              <div className="track-row-toggles" onClick={(e) => e.stopPropagation()}>
                <MiniLatch
                  active={track.mute}
                  tone="warn"
                  title={showApi ? '静音声部 (Mute)' : '静音声部'}
                  onClick={() => updateTrack(track.id, (t) => ({ ...t, mute: !t.mute }), false)}
                >
                  M
                </MiniLatch>
                <MiniLatch
                  active={track.solo}
                  tone="accent"
                  title={showApi ? '独奏声部 (Solo)' : '独奏声部'}
                  onClick={() => updateTrack(track.id, (t) => ({ ...t, solo: !t.solo }), false)}
                >
                  S
                </MiniLatch>
                <button
                  type="button"
                  className={`track-ghost-btn${track.visibleGhost ? ' is-visible' : ''}`}
                  title={track.visibleGhost ? '隐藏此声部幽灵音' : '在卷帘中显示此声部幽灵音'}
                  onClick={() => updateTrack(track.id, (t) => ({ ...t, visibleGhost: !t.visibleGhost }), false)}
                >
                  {track.visibleGhost ? <IconEye size={13} /> : <IconEyeOff size={13} />}
                </button>
              </div>

              <div
                className="track-row-pan"
                onClick={(e) => e.stopPropagation()}
                onPointerDown={() => pushUndo()}
              >
                <TactileDial
                  size="sm"
                  compact
                  bipolar
                  label={showApi ? 'Pan' : '声像'}
                  min={-1}
                  max={1}
                  step={0.01}
                  defaultValue={0}
                  value={track.pan}
                  onChange={(val) => updateTrack(track.id, (t) => ({ ...t, pan: Number(val.toFixed(2)) }), false)}
                />
              </div>

              <div
                className="track-row-gain"
                onClick={(e) => e.stopPropagation()}
                onPointerDown={() => pushUndo()}
              >
                <PillFader
                  compact
                  min={-18}
                  max={6}
                  step={0.1}
                  defaultValue={0}
                  unit="dB"
                  value={track.gainDb}
                  onChange={(val) => updateTrack(track.id, (t) => ({ ...t, gainDb: Number(val.toFixed(1)) }), false)}
                />
              </div>

              <TrackContourMini track={track} totalBeats={totalBeats} color={color.main} />

              <div className="track-row-actions" onClick={(e) => e.stopPropagation()}>
                <button
                  type="button"
                  className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                  title="复制声部"
                  onClick={() => duplicateTrack(track.id)}
                >
                  <IconDuplicate size={13} />
                </button>
                {tracks.length >= 2 && (
                  <InlineConfirm
                    size="sm"
                    confirmLabel="确认"
                    title="删除该声部"
                    className="sv-btn-ghost"
                    onConfirm={() => removeTrack(track.id)}
                    icon={<IconTrash size={13} />}
                  />
                )}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};
