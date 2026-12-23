import React, { useEffect, useMemo, useRef, useState } from 'react';
import type {
  ExternalPitchCurve,
  HumanizeConfig,
  MandarinSingingToneMode,
  PhoneticsVoice,
  PitchOrnament,
  PitchOverrideMode,
  SingingLanguage,
  SingingNote,
  SingingStyle,
  VibratoConfig,
  VibratoOverride,
  VocalScore,
} from 'klatt-lf-synth';
import { useStudioStore } from '../../store/useStudioStore';
import {
  KEY_OPTIONS,
  ORNAMENT_META,
  REGISTERS,
  SINGING_STYLES,
  VOICE_LABELS,
} from '../../utils/constants';
import {
  deleteNotesKeepingTime,
  mergeAdjacentNotes,
  midiToNoteName,
  noteNameToMidi,
  parseKeyTonicMidi,
  vocalScoreToDsl,
} from '../../utils/dsl';
import { audioPlayer } from '../../engine/audioPlayer';
import { openTextFile } from '../../platform/desktop';
import {
  IconMerge,
  IconRefresh,
  IconSparkle,
  IconTrash,
  IconWarning,
} from '../icons/StudioIcons';
import {
  FlipToggle,
  NumberStepper,
  ParamLabel,
  PillFader,
  SegmentedControl,
  StudioSelect,
  TriStateToggle,
} from '../controls';

const DEFAULT_VIBRATO: VibratoConfig = {
  enabled: true,
  rateHz: 5.5,
  depthCents: 26,
  delaySec: 0.18,
  fadeInSec: 0.14,
  fadeOutSec: 0.08,
};

const TIME_SIG_OPTIONS = [
  { value: '4/4', label: '4/4' },
  { value: '3/4', label: '3/4' },
  { value: '2/4', label: '2/4' },
  { value: '6/8', label: '6/8' },
  { value: '5/4', label: '5/4' },
  { value: '12/8', label: '12/8' },
];

const VOICE_OPTIONS = (Object.keys(VOICE_LABELS) as PhoneticsVoice[]).map((id) => ({
  value: id,
  label: `${VOICE_LABELS[id].zh} (${VOICE_LABELS[id].timbre})`,
}));

const STYLE_OPTIONS = SINGING_STYLES.map((s) => ({
  value: s.value,
  label: s.label,
}));

const KEY_SELECT_OPTIONS = KEY_OPTIONS.map((k) => ({
  value: k,
  label: `1 = ${k}`,
}));

const TONE_MODE_OPTIONS = [
  { value: 'ornamental', label: '依字行腔' },
  { value: 'neutral', label: '弱化声调' },
];

const SWING_GRID_OPTIONS = [
  { value: '0.25', label: '1/4 拍（十六分）' },
  { value: '0.5', label: '1/2 拍（八分）' },
  { value: '1', label: '1 拍（四分）' },
];

function formatOrnamentLabel(label: string, showApi: boolean): string {
  if (showApi) return label;
  return label.replace(/\s*\([A-Za-z0-9\s-]+\)\s*$/g, '').trim();
}

function resolveVibratoConfig(v?: VibratoOverride): VibratoConfig {
  if (v === undefined) return { ...DEFAULT_VIBRATO };
  if (typeof v === 'boolean') return { ...DEFAULT_VIBRATO, enabled: v };
  return { ...DEFAULT_VIBRATO, ...v, enabled: v.enabled ?? true };
}

function parseExternalPitchText(name: string, content: string): ExternalPitchCurve {
  const trimmed = content.trim();
  if (name.toLowerCase().endsWith('.json') || trimmed.startsWith('{')) {
    const obj = JSON.parse(trimmed);
    if (!obj || typeof obj !== 'object' || !Array.isArray(obj.f0Hz) || obj.f0Hz.length === 0) {
      throw new Error('JSON 需包含非空 f0Hz 数组。');
    }
    const dtSec = Number(obj.dtSec);
    if (!Number.isFinite(dtSec) || dtSec <= 0) {
      throw new Error('JSON 需包含大于 0 的 dtSec（采样步长秒数）。');
    }
    const mixMode: PitchOverrideMode = obj.mixMode === 'residualCents' ? 'residualCents' : 'replace';
    return {
      dtSec,
      startSec: Number.isFinite(Number(obj.startSec)) ? Number(obj.startSec) : 0,
      f0Hz: obj.f0Hz.map((v: unknown) => (Number.isFinite(Number(v)) ? Number(v) : 0)),
      mixMode,
    };
  }
  // CSV: time,f0
  const lines = trimmed.split(/\r?\n/).filter((l) => l.trim().length > 0);
  const times: number[] = [];
  const f0s: number[] = [];
  for (const line of lines) {
    const parts = line.split(/[,\t;\s]+/).filter(Boolean);
    if (parts.length < 2) continue;
    const t = Number(parts[0]);
    const f = Number(parts[1]);
    if (Number.isFinite(t) && Number.isFinite(f)) {
      times.push(t);
      f0s.push(f);
    }
  }
  if (f0s.length < 2) {
    throw new Error('CSV 至少需要 2 行合法的 time,f0 数值记录。');
  }
  const dtSec = Math.max(0.001, (times[times.length - 1] - times[0]) / (times.length - 1));
  return {
    dtSec: Number(dtSec.toFixed(5)),
    startSec: Number(times[0].toFixed(5)),
    f0Hz: f0s,
    mixMode: 'replace',
  };
}

export const SingingInspector: React.FC = () => {
  const tracks = useStudioStore((s) => s.singing.tracks);
  const activeTrackId = useStudioStore((s) => s.singing.activeTrackId);
  const selectedNoteIndices = useStudioStore((s) => s.singing.selectedNoteIndices);
  const inspectorTab = useStudioStore((s) => s.singing.inspectorTab);
  const adtEnabled = useStudioStore((s) => s.singing.adtEnabled);
  const adt = useStudioStore((s) => s.singing.adt);
  const ensemble = useStudioStore((s) => s.singing.ensemble);
  const customVoicePrints = useStudioStore((s) => s.customVoicePrints);
  const audio = useStudioStore((s) => s.audio);
  const disclosure = useStudioStore((s) => s.disclosure);
  const showApi = disclosure !== 'friendly';

  const patchSinging = useStudioStore((s) => s.patchSinging);
  const patchAdt = useStudioStore((s) => s.patchAdt);
  const patchEnsemble = useStudioStore((s) => s.patchEnsemble);
  const updateTrack = useStudioStore((s) => s.updateTrack);
  const pushUndo = useStudioStore((s) => s.pushUndo);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [batchDyn, setBatchDyn] = useState(0.88);
  const [pitchDraft, setPitchDraft] = useState('');
  const [durSecDraft, setDurSecDraft] = useState('');
  const dragUndoOpenRef = useRef(false);
  const lyricUndoOpenRef = useRef(false);

  const beginContinuousEdit = () => {
    if (!dragUndoOpenRef.current) {
      pushUndo();
      dragUndoOpenRef.current = true;
    }
  };

  const endContinuousEdit = () => {
    dragUndoOpenRef.current = false;
  };

  const scoreLangOptions = useMemo(
    () => [
      { value: 'auto', label: showApi ? '自动识别 auto' : '自动识别' },
      { value: 'zh', label: showApi ? '中文 zh' : '中文' },
      { value: 'ja', label: showApi ? '日语 ja' : '日语' },
      { value: 'en', label: showApi ? '英语 en' : '英语' },
      { value: 'ipa', label: showApi ? '国际音标 ipa' : '国际音标' },
    ],
    [showApi]
  );

  const noteLangOptions = useMemo(
    () => [
      { value: '', label: '跟随乐曲默认' },
      { value: 'zh', label: showApi ? '中文 zh' : '中文' },
      { value: 'ja', label: showApi ? '日语 ja' : '日语' },
      { value: 'en', label: showApi ? '英语 en' : '英语' },
      { value: 'ipa', label: showApi ? '国际音标 ipa' : '国际音标' },
    ],
    [showApi]
  );

  const registerOptions = useMemo(
    () =>
      REGISTERS.map((r) => ({
        value: r.value,
        label: showApi ? r.label : r.label.replace(/\s+[a-z]+$/i, ''),
      })),
    [showApi]
  );

  const pitchOverrideModes = useMemo(
    () => [
      { value: 'replace', label: showApi ? '直接替换 replace' : '直接替换' },
      { value: 'residualCents', label: showApi ? '音分残差 residual' : '音分残差' },
    ],
    [showApi]
  );

  const track = tracks.find((t) => t.id === activeTrackId) ?? tracks[0];
  const activeSingleIdx = selectedNoteIndices.length === 1 ? selectedNoteIndices[0] : null;
  const activeSelectedNote =
    track && activeSingleIdx !== null && activeSingleIdx >= 0 && activeSingleIdx < track.score.notes.length
      ? track.score.notes[activeSingleIdx]
      : null;

  useEffect(() => {
    if (!activeSelectedNote) {
      setPitchDraft('');
      setDurSecDraft('');
      return;
    }
    setPitchDraft(
      activeSelectedNote.pitch === null || activeSelectedNote.pitch === undefined
        ? '0'
        : String(activeSelectedNote.pitch)
    );
    setDurSecDraft(
      typeof activeSelectedNote.durationSec === 'number' && Number.isFinite(activeSelectedNote.durationSec)
        ? String(Number(activeSelectedNote.durationSec.toFixed(3)))
        : ''
    );
    lyricUndoOpenRef.current = false;
  }, [track?.id, activeSingleIdx, activeSelectedNote?.pitch, activeSelectedNote?.durationSec]);

  const voicePrintOptions = useMemo(() => {
    const base = [
      { value: 'studio', label: '默认棚录声纹' },
      { value: 'none', label: '禁用基底声纹（纯物理）' },
      ...(Object.keys(VOICE_LABELS) as PhoneticsVoice[]).map((v) => ({
        value: `studio:${v}`,
        label: `棚录 · ${VOICE_LABELS[v].zh}`,
      })),
    ];
    if (customVoicePrints.length > 0) {
      for (const rec of customVoicePrints) {
        base.push({ value: rec.id, label: `自定义 · ${rec.label}` });
      }
    }
    return base;
  }, [customVoicePrints]);

  if (!track) return null;

  const score = track.score;
  const keyBase = parseKeyTonicMidi(track.key);
  const bpm = score.bpm ?? 96;

  const patchScore = (updater: (prev: VocalScore) => VocalScore, recordUndo = true) => {
    updateTrack(
      track.id,
      (t) => {
        const nextScore = updater(t.score);
        return {
          ...t,
          voice: nextScore.voice ?? t.voice,
          style: nextScore.style ?? t.style,
          score: nextScore,
          dsl: vocalScoreToDsl(nextScore, { key: t.key }),
          parseError: null,
        };
      },
      recordUndo
    );
  };

  const singleIdx = selectedNoteIndices.length === 1 ? selectedNoteIndices[0] : null;
  const selectedNote: SingingNote | null =
    singleIdx !== null && singleIdx >= 0 && singleIdx < score.notes.length
      ? score.notes[singleIdx]
      : null;

  const patchSingleNote = (updater: (note: SingingNote) => SingingNote, recordUndo = true) => {
    if (singleIdx === null) return;
    patchScore(
      (prev) => ({
        ...prev,
        notes: prev.notes.map((n, i) => (i === singleIdx ? updater(n) : n)),
      }),
      recordUndo
    );
  };

  const patchSelectedNotes = (updater: (note: SingingNote) => SingingNote, recordUndo = true) => {
    const set = new Set(selectedNoteIndices);
    if (set.size === 0) return;
    patchScore(
      (prev) => ({
        ...prev,
        notes: prev.notes.map((n, i) => (set.has(i) ? updater(n) : n)),
      }),
      recordUndo
    );
  };

  const toggleOrnament = (kind: PitchOrnament['kind']) => {
    if (!selectedNote) return;
    const current = selectedNote.ornaments ?? [];
    const exists = current.some((o) => o.kind === kind);
    if (exists) {
      const rest = current.filter((o) => o.kind !== kind);
      patchSingleNote((n) => {
        const copy = { ...n };
        if (rest.length > 0) copy.ornaments = rest;
        else delete copy.ornaments;
        return copy;
      });
    } else {
      const meta = ORNAMENT_META.find((m) => m.kind === kind);
      if (!meta) return;
      const baseMidi = noteNameToMidi(selectedNote.pitch, keyBase) ?? 64;
      const item: PitchOrnament =
        meta.defaults.kind === 'graceNote'
          ? { kind: 'graceNote', midi: Math.max(36, Math.min(86, baseMidi - 2)), durMs: 55 }
          : { ...meta.defaults };
      patchSingleNote((n) => ({ ...n, ornaments: [...(n.ornaments ?? []), item] }));
    }
  };

  const updateOrnament = (index: number, next: PitchOrnament, recordUndo = false) => {
    patchSingleNote(
      (n) => ({
        ...n,
        ornaments: (n.ornaments ?? []).map((o, i) => (i === index ? next : o)),
      }),
      recordUndo
    );
  };

  const handleImportF0 = async () => {
    try {
      const file = await openTextFile([
        { name: 'F0 音高曲线 (JSON / CSV)', extensions: ['json', 'csv', 'txt'] },
      ]);
      if (!file) return;
      const curve = parseExternalPitchText(file.name, file.content);
      patchScore((s) => ({ ...s, pitchOverride: curve }), true);
      pushToast(`已导入 F0 曲线（${curve.f0Hz.length} 点，dt=${(curve.dtSec * 1000).toFixed(1)}ms）`, 'success');
    } catch (err) {
      pushToast(err instanceof Error ? err.message : '导入外部 F0 曲线失败', 'error');
    }
  };

  const handleSampleCurrentF0 = () => {
    const curves = audio?.curves;
    if (!curves || curves.times.length < 2 || curves.f0.length !== curves.times.length) {
      pushToast('请先渲染生成音频后再采样其基频 F0 曲线', 'warn');
      return;
    }
    const times = curves.times;
    const dtSec = Math.max(0.001, (times[times.length - 1] - times[0]) / (times.length - 1));
    const curve: ExternalPitchCurve = {
      dtSec: Number(dtSec.toFixed(5)),
      startSec: Number(times[0].toFixed(5)),
      f0Hz: curves.f0.map((v) => (Number.isFinite(v) ? Number(v.toFixed(2)) : 0)),
      mixMode: score.pitchOverride?.mixMode ?? 'replace',
    };
    patchScore((s) => ({ ...s, pitchOverride: curve }), true);
    pushToast(`已从当前音频写入 ${curve.f0Hz.length} 点 F0 基准曲线`, 'success');
  };

  const globalVib = resolveVibratoConfig(score.vibrato);
  const humanize: HumanizeConfig = score.humanize ?? {};
  const rdBias = score.rdBias ?? 0;

  const noteVibState: 'off' | 'auto' | 'custom' = !selectedNote
    ? 'auto'
    : selectedNote.vibrato === false
      ? 'off'
      : typeof selectedNote.vibrato === 'object' && selectedNote.vibrato !== null
        ? 'custom'
        : 'auto';

  const noteVibCfg = selectedNote ? resolveVibratoConfig(selectedNote.vibrato) : DEFAULT_VIBRATO;

  const patchHumanize = (patch: Partial<HumanizeConfig>, recordUndo = false) => {
    patchScore((s) => ({ ...s, humanize: { ...(s.humanize ?? {}), ...patch } }), recordUndo);
  };

  return (
    <aside className="singing-inspector" aria-label="歌唱参数检查器">
      <div className="inspector-tabs" role="tablist">
        {(
          [
            { id: 'score', label: '乐曲' },
            { id: 'note', label: selectedNoteIndices.length > 0 ? `音符(${selectedNoteIndices.length})` : '音符' },
            { id: 'choir', label: '合唱·ADT' },
            { id: 'humanize', label: '人性化·F0' },
          ] as const
        ).map((tab) => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={inspectorTab === tab.id}
            className={`inspector-tab-btn${inspectorTab === tab.id ? ' is-active' : ''}`}
            onClick={() => patchSinging({ inspectorTab: tab.id })}
          >
            {tab.label}
          </button>
        ))}
      </div>

      <div className="inspector-scroll">
        {/* ==================== 乐曲 ==================== */}
        {inspectorTab === 'score' && (
          <>
            <div className="inspector-section">
              <h4 className="inspector-section-title">基础乐谱</h4>
              <div className="inspector-grid-2">
                <div className="inspector-field">
                  <ParamLabel label="速度 BPM" api="bpm" />
                  <NumberStepper
                    size="sm"
                    min={30}
                    max={260}
                    step={1}
                    value={bpm}
                    onChange={(v) => patchScore((s) => ({ ...s, bpm: Math.round(v) }))}
                  />
                </div>
                <div className="inspector-field">
                  <ParamLabel label="拍号" api="timeSig" />
                  <StudioSelect
                    size="sm"
                    value={score.timeSig ?? '4/4'}
                    options={TIME_SIG_OPTIONS}
                    onChange={(v) => patchScore((s) => ({ ...s, timeSig: v }))}
                  />
                </div>
                <div className="inspector-field">
                  <ParamLabel label="简谱调号" api="@key" />
                  <StudioSelect
                    size="sm"
                    value={track.key}
                    options={KEY_SELECT_OPTIONS}
                    onChange={(v) =>
                      updateTrack(
                        track.id,
                        (t) => ({
                          ...t,
                          key: v,
                          dsl: vocalScoreToDsl(t.score, { key: v }),
                          parseError: null,
                        }),
                        true
                      )
                    }
                  />
                </div>
                <div className="inspector-field">
                  <ParamLabel label="默认语种" api="lang" />
                  <StudioSelect
                    size="sm"
                    value={String(score.lang ?? 'auto')}
                    options={scoreLangOptions}
                    onChange={(v) => patchScore((s) => ({ ...s, lang: v }))}
                  />
                </div>
              </div>

              <div className="inspector-field">
                <ParamLabel label="默认音色" api="voice" />
                <StudioSelect
                  size="sm"
                  value={track.voice}
                  options={VOICE_OPTIONS}
                  onChange={(v) => patchScore((s) => ({ ...s, voice: v as PhoneticsVoice }))}
                />
              </div>

              <div className="inspector-field">
                <ParamLabel label="演唱风格" api="style" />
                <StudioSelect
                  size="sm"
                  value={track.style}
                  options={STYLE_OPTIONS}
                  onChange={(v) => patchScore((s) => ({ ...s, style: v as SingingStyle }))}
                />
              </div>

              <div className="inspector-field">
                <ParamLabel label="中文声调模式" api="toneMode" />
                <SegmentedControl
                  size="sm"
                  fullWidth
                  value={score.toneMode ?? 'ornamental'}
                  options={TONE_MODE_OPTIONS}
                  onChange={(v) => patchScore((s) => ({ ...s, toneMode: v as MandarinSingingToneMode }))}
                />
              </div>
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <h4 className="inspector-section-title">声学与发声偏置</h4>
              <FlipToggle
                label="高音共振峰跟踪"
                api="f1Tracking"
                checked={score.f1Tracking ?? true}
                onChange={(checked) => patchScore((s) => ({ ...s, f1Tracking: checked }))}
              />
              <FlipToggle
                label="自动乐句强弱"
                api="autoDynamics"
                checked={score.autoDynamics ?? true}
                onChange={(checked) => patchScore((s) => ({ ...s, autoDynamics: checked }))}
              />

              <div className="inspector-field">
                <ParamLabel label="全局移调" api="transposeSemitones" />
                <NumberStepper
                  size="sm"
                  min={-24}
                  max={24}
                  step={1}
                  unit="st"
                  value={score.transposeSemitones ?? 0}
                  onChange={(v) => patchScore((s) => ({ ...s, transposeSemitones: Math.round(v) }))}
                />
              </div>

              <div className="inspector-field">
                <ParamLabel label="声道体型" api="vtScale" />
                <PillFader
                  min={0.75}
                  max={1.3}
                  step={0.005}
                  defaultValue={1}
                  bipolar
                  unit="×"
                  value={score.vtScale ?? 1}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchScore((s) => ({ ...s, vtScale: Number(v.toFixed(3)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>

              <div className="inspector-field">
                <ParamLabel label="声门松紧偏置" api="rdBias" />
                <PillFader
                  min={-0.25}
                  max={0.25}
                  step={0.005}
                  defaultValue={0}
                  bipolar
                  safeRange={[-0.03, 0.05]}
                  warnBelow={-0.1}
                  value={rdBias}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchScore((s) => ({ ...s, rdBias: Number(v.toFixed(3)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
                <div className="polarity-note">
                  <IconWarning size={13} style={{ flexShrink: 0, marginTop: 1, color: 'var(--polarity-pressed)' }} />
                  {showApi ? (
                    <span>
                      极性相反：全局 <code className="mono">rdBias &lt; 0</code> 发紧强混、<code className="mono">&gt; 0</code> 松弛气声（推荐 -0.03 至 +0.05）；而音符与曲线的 <code className="mono">tension &gt; 0</code> 才是发紧。
                    </span>
                  ) : (
                    <span>
                      极性相反：全局声门松紧偏置 &lt; 0 发紧强混、&gt; 0 松弛气声（推荐 -0.03 至 +0.05）；而音符与曲线的声带发紧 &gt; 0 才是发紧。
                    </span>
                  )}
                </div>
              </div>
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <h4 className="inspector-section-title">全局颤音</h4>
              <FlipToggle
                label="启用自然颤音"
                api="vibrato.enabled"
                checked={globalVib.enabled}
                onChange={(checked) =>
                  patchScore((s) => ({ ...s, vibrato: { ...globalVib, enabled: checked } }))
                }
              />
              {globalVib.enabled && (
                <>
                  <div className="inspector-field">
                    <ParamLabel label="颤音速率" api="rateHz" />
                    <PillFader
                      min={2.5}
                      max={9}
                      step={0.1}
                      defaultValue={5.5}
                      unit="Hz"
                      value={globalVib.rateHz}
                      onChange={(v) => {
                        beginContinuousEdit();
                        patchScore((s) => ({ ...s, vibrato: { ...globalVib, rateHz: Number(v.toFixed(1)) } }), false);
                      }}
                      onCommit={endContinuousEdit}
                    />
                  </div>
                  <div className="inspector-field">
                    <ParamLabel label="颤音深度" api="depthCents" />
                    <PillFader
                      min={0}
                      max={120}
                      step={1}
                      defaultValue={26}
                      unit="c"
                      value={globalVib.depthCents}
                      onChange={(v) => {
                        beginContinuousEdit();
                        patchScore((s) => ({ ...s, vibrato: { ...globalVib, depthCents: Math.round(v) } }), false);
                      }}
                      onCommit={endContinuousEdit}
                    />
                  </div>
                  <div className="inspector-field">
                    <ParamLabel label="起颤延迟" api="delaySec" />
                    <PillFader
                      min={0}
                      max={1.2}
                      step={0.01}
                      defaultValue={0.18}
                      unit="s"
                      value={globalVib.delaySec}
                      onChange={(v) => {
                        beginContinuousEdit();
                        patchScore((s) => ({ ...s, vibrato: { ...globalVib, delaySec: Number(v.toFixed(2)) } }), false);
                      }}
                      onCommit={endContinuousEdit}
                    />
                  </div>
                  <div className="inspector-grid-2">
                    <div className="inspector-field">
                      <ParamLabel label="淡入" api="fadeInSec" />
                      <NumberStepper
                        size="sm"
                        min={0}
                        max={1.2}
                        step={0.02}
                        unit="s"
                        value={globalVib.fadeInSec}
                        onChange={(v) =>
                          patchScore((s) => ({ ...s, vibrato: { ...globalVib, fadeInSec: Number(v.toFixed(2)) } }), true)
                        }
                      />
                    </div>
                    <div className="inspector-field">
                      <ParamLabel label="淡出" api="fadeOutSec" />
                      <NumberStepper
                        size="sm"
                        min={0}
                        max={1.2}
                        step={0.02}
                        unit="s"
                        value={globalVib.fadeOutSec}
                        onChange={(v) =>
                          patchScore((s) => ({ ...s, vibrato: { ...globalVib, fadeOutSec: Number(v.toFixed(2)) } }), true)
                        }
                      />
                    </div>
                  </div>
                </>
              )}
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <h4 className="inspector-section-title">底噪与前后留白</h4>
              <FlipToggle
                label="清除模拟底噪"
                api="clearNoiseFloor"
                checked={track.clearNoiseFloor}
                onChange={(checked) => updateTrack(track.id, (t) => ({ ...t, clearNoiseFloor: checked }), true)}
              />
              {!track.clearNoiseFloor && (
                <div className="inspector-field">
                  <ParamLabel label="室噪电平" api="noiseFloorDb" />
                  <PillFader
                    min={-90}
                    max={-36}
                    step={1}
                    defaultValue={-68}
                    unit="dB"
                    value={score.noiseFloorDb ?? -68}
                    onChange={(v) => {
                      beginContinuousEdit();
                      patchScore((s) => ({ ...s, noiseFloorDb: Math.round(v) }), false);
                    }}
                    onCommit={endContinuousEdit}
                  />
                </div>
              )}
              <div className="inspector-grid-2">
                <div className="inspector-field">
                  <ParamLabel label="前导静音" api="leadSilenceSec" />
                  <NumberStepper
                    size="sm"
                    min={0}
                    max={5}
                    step={0.05}
                    unit="s"
                    value={score.leadSilenceSec ?? 0}
                    onChange={(v) => patchScore((s) => ({ ...s, leadSilenceSec: Number(v.toFixed(2)) }))}
                  />
                </div>
                <div className="inspector-field">
                  <ParamLabel label="尾部静音" api="tailSilenceSec" />
                  <NumberStepper
                    size="sm"
                    min={0}
                    max={5}
                    step={0.05}
                    unit="s"
                    value={score.tailSilenceSec ?? 0.25}
                    onChange={(v) => patchScore((s) => ({ ...s, tailSilenceSec: Number(v.toFixed(2)) }))}
                  />
                </div>
              </div>
              <div className="inspector-field">
                <ParamLabel label="随机种子" api="seed" />
                <NumberStepper
                  size="sm"
                  min={0}
                  max={99999}
                  step={1}
                  value={score.seed ?? 42}
                  onChange={(v) => patchScore((s) => ({ ...s, seed: Math.round(v) }))}
                />
              </div>
            </div>
          </>
        )}

        {/* ==================== 音符 ==================== */}
        {inspectorTab === 'note' && selectedNoteIndices.length === 0 && (
          <div className="inspector-empty">
            <IconSparkle size={18} style={{ color: 'var(--accent-primary)' }} />
            <div>在乐谱中单击音符调节逐音符表现力与 7 种装饰音</div>
            <div style={{ fontSize: 11, color: 'var(--text-tertiary)' }}>
              按住 Shift 单击或拖拽空白处可框选多个音符进行批量编辑
            </div>
          </div>
        )}

        {inspectorTab === 'note' && selectedNote && (
          <>
            <div className="inspector-section">
              <div className="inspector-section-head">
                <h4 className="inspector-section-title">音符 #{singleIdx! + 1}</h4>
                <button
                  type="button"
                  className="sv-btn sv-btn-sm sv-btn-ghost"
                  onClick={() => {
                    const m = noteNameToMidi(selectedNote.pitch, keyBase);
                    if (m !== null) audioPlayer.auditionMidi(m, 260);
                  }}
                >
                  试听音高
                </button>
              </div>
              <div className="inspector-grid-2">
                <div className="inspector-field">
                  <ParamLabel label="歌词" api="lyric" />
                  <input
                    type="text"
                    className="sv-input"
                    value={selectedNote.lyric ?? ''}
                    onChange={(e) => {
                      const val = e.target.value;
                      if (!lyricUndoOpenRef.current) {
                        pushUndo();
                        lyricUndoOpenRef.current = true;
                      }
                      patchSingleNote((n) => ({ ...n, lyric: val }), false);
                    }}
                    onBlur={() => {
                      lyricUndoOpenRef.current = false;
                    }}
                  />
                </div>
                <div className="inspector-field">
                  <ParamLabel label="音高" api="pitch" tooltip="输入音名（如 C4、F#4）、简谱数字或 0（休止），按回车或失焦生效" />
                  <input
                    type="text"
                    className="sv-input mono"
                    value={pitchDraft}
                    onChange={(e) => setPitchDraft(e.target.value)}
                    onBlur={() => {
                      const raw = pitchDraft.trim();
                      const currentStr =
                        selectedNote.pitch === null || selectedNote.pitch === undefined
                          ? '0'
                          : String(selectedNote.pitch);
                      if (raw === '' || raw === '0' || raw.toLowerCase() === 'r' || raw.toLowerCase() === 'rest') {
                        if (selectedNote.pitch !== null && selectedNote.pitch !== undefined && selectedNote.pitch !== '0' && selectedNote.pitch !== 0) {
                          patchSingleNote((n) => ({ ...n, pitch: null }), true);
                        }
                        setPitchDraft('0');
                        return;
                      }
                      if (noteNameToMidi(raw, keyBase) !== null) {
                        if (raw !== currentStr) {
                          patchSingleNote((n) => ({ ...n, pitch: raw }), true);
                        }
                        setPitchDraft(raw);
                      } else {
                        setPitchDraft(currentStr);
                        pushToast(`无效音高「${raw}」（支持 C4 / F#4 / 1 / 0 休止）`, 'warn');
                      }
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                        e.preventDefault();
                        e.currentTarget.blur();
                      } else if (e.key === 'Escape') {
                        e.preventDefault();
                        e.stopPropagation();
                        setPitchDraft(
                          selectedNote.pitch === null || selectedNote.pitch === undefined
                            ? '0'
                            : String(selectedNote.pitch)
                        );
                        e.currentTarget.blur();
                      }
                    }}
                  />
                </div>

                {(() => {
                  const isSecMode =
                    typeof selectedNote.durationSec === 'number' &&
                    Number.isFinite(selectedNote.durationSec) &&
                    selectedNote.durationSec > 0 &&
                    selectedNote.beats === undefined;
                  const computedBeats = isSecMode
                    ? Number(Math.max(0.125, (selectedNote.durationSec! * bpm) / 60).toFixed(3))
                    : (selectedNote.beats ?? 1);
                  const computedSec = Number(((computedBeats * 60) / bpm).toFixed(3));
                  return (
                    <>
                      <div className="inspector-field" style={{ gridColumn: '1 / -1' }}>
                        <ParamLabel label="时值基准" tooltip="切换按节拍计算时值，或按绝对秒数锁定音符时长" />
                        <SegmentedControl
                          size="sm"
                          fullWidth
                          value={isSecMode ? 'sec' : 'beats'}
                          options={[
                            { value: 'beats', label: '按拍长' },
                            { value: 'sec', label: '显式秒长' },
                          ]}
                          onChange={(mode) => {
                            if (mode === 'sec') {
                              patchSingleNote((n) => {
                                const copy = { ...n };
                                delete copy.beats;
                                copy.durationSec = Math.max(0.02, computedSec);
                                return copy;
                              }, true);
                            } else {
                              patchSingleNote((n) => {
                                const copy = { ...n };
                                delete copy.durationSec;
                                copy.beats = Math.max(0.125, computedBeats);
                                return copy;
                              }, true);
                            }
                          }}
                        />
                      </div>

                      <div className="inspector-field">
                        <ParamLabel label={isSecMode ? '折合拍长' : '拍长'} api="beats" />
                        <NumberStepper
                          size="sm"
                          min={0.125}
                          max={16}
                          step={0.125}
                          unit="拍"
                          value={computedBeats}
                          onChange={(v) =>
                            patchSingleNote((n) => {
                              const copy = { ...n, beats: Number(v.toFixed(3)) };
                              delete copy.durationSec;
                              return copy;
                            }, true)
                          }
                        />
                      </div>
                      <div className="inspector-field">
                        <ParamLabel label={isSecMode ? '显式秒长（生效）' : '显式秒长'} api="durationSec" />
                        <input
                          type="number"
                          className="sv-input mono"
                          min={0.02}
                          max={20}
                          step={0.02}
                          placeholder={`≈ ${computedSec.toFixed(2)}s`}
                          value={durSecDraft}
                          onChange={(e) => setDurSecDraft(e.target.value)}
                          onBlur={() => {
                            const raw = durSecDraft.trim();
                            if (raw === '') {
                              if (selectedNote.durationSec !== undefined) {
                                patchSingleNote((n) => {
                                  const copy = { ...n };
                                  delete copy.durationSec;
                                  if (copy.beats === undefined) copy.beats = computedBeats;
                                  return copy;
                                }, true);
                              }
                              return;
                            }
                            const num = Number(raw);
                            if (Number.isFinite(num) && num > 0) {
                              const clampedSec = Number(Math.max(0.02, Math.min(20, num)).toFixed(3));
                              if (selectedNote.durationSec !== clampedSec || selectedNote.beats !== undefined) {
                                patchSingleNote((n) => {
                                  const copy = { ...n, durationSec: clampedSec };
                                  delete copy.beats;
                                  return copy;
                                }, true);
                              }
                              setDurSecDraft(String(clampedSec));
                            } else {
                              setDurSecDraft(
                                typeof selectedNote.durationSec === 'number'
                                  ? String(Number(selectedNote.durationSec.toFixed(3)))
                                  : ''
                              );
                            }
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                              e.preventDefault();
                              e.currentTarget.blur();
                            } else if (e.key === 'Escape') {
                              e.preventDefault();
                              e.stopPropagation();
                              setDurSecDraft(
                                typeof selectedNote.durationSec === 'number'
                                  ? String(Number(selectedNote.durationSec.toFixed(3)))
                                  : ''
                              );
                              e.currentTarget.blur();
                            }
                          }}
                        />
                      </div>
                    </>
                  );
                })()}

                <div className="inspector-field">
                  <ParamLabel label="句内语种" api="lang" />
                  <StudioSelect
                    size="sm"
                    value={selectedNote.lang ?? ''}
                    options={noteLangOptions}
                    onChange={(v) =>
                      patchSingleNote((n) => {
                        const copy = { ...n };
                        if (v) copy.lang = v as SingingLanguage;
                        else delete copy.lang;
                        return copy;
                      })
                    }
                  />
                </div>
                <div className="inspector-field">
                  <ParamLabel label="声区" api="register" />
                  <StudioSelect
                    size="sm"
                    value={selectedNote.register ?? ''}
                    options={registerOptions}
                    onChange={(v) =>
                      patchSingleNote((n) => {
                        const copy = { ...n };
                        if (v) copy.register = v;
                        else delete copy.register;
                        return copy;
                      })
                    }
                  />
                </div>
              </div>
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <h4 className="inspector-section-title">逐音符表现力</h4>
              <div className="inspector-field">
                <ParamLabel label="力度" api="dynamics" />
                <PillFader
                  min={0.05}
                  max={1.2}
                  step={0.01}
                  defaultValue={0.85}
                  value={selectedNote.dynamics ?? 0.85}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchSingleNote((n) => ({ ...n, dynamics: Number(v.toFixed(2)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="辅音咬字力度" api="consonantVelocity" />
                <PillFader
                  min={0.2}
                  max={2}
                  step={0.02}
                  defaultValue={1}
                  value={selectedNote.consonantVelocity ?? 1}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchSingleNote((n) => ({ ...n, consonantVelocity: Number(v.toFixed(2)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="气声柔度" api="breathiness" />
                <PillFader
                  min={0}
                  max={1}
                  step={0.01}
                  defaultValue={0}
                  value={selectedNote.breathiness ?? 0}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchSingleNote((n) => ({ ...n, breathiness: Number(v.toFixed(2)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="声带发紧" api="tension" />
                <PillFader
                  min={-1}
                  max={1}
                  step={0.01}
                  defaultValue={0}
                  bipolar
                  value={selectedNote.tension ?? 0}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchSingleNote((n) => ({ ...n, tension: Number(v.toFixed(2)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
                <div className="inspector-row" style={{ fontSize: 10.5, color: 'var(--text-tertiary)' }}>
                  <span style={{ color: 'var(--polarity-relaxed)' }}>← 松弛轻柔</span>
                  <span>{showApi ? '与 rdBias 反向' : '与声门松紧反向'}</span>
                  <span style={{ color: 'var(--polarity-pressed)' }}>发紧强混 →</span>
                </div>
              </div>
              <div className="inspector-field">
                <ParamLabel label="嘶吼颗粒" api="growl" />
                <PillFader
                  min={0}
                  max={1}
                  step={0.01}
                  defaultValue={0}
                  value={selectedNote.growl ?? 0}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchSingleNote((n) => ({ ...n, growl: Number(v.toFixed(2)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="静态弯音偏移" api="pitchBendCents" />
                <PillFader
                  min={-400}
                  max={400}
                  step={2}
                  defaultValue={0}
                  bipolar
                  unit="c"
                  value={selectedNote.pitchBendCents ?? 0}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchSingleNote((n) => ({ ...n, pitchBendCents: Math.round(v) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <h4 className="inspector-section-title">衔接与演唱技法</h4>
              <FlipToggle
                label="连奏"
                api="legato"
                checked={!!selectedNote.legato}
                onChange={(c) => patchSingleNote((n) => ({ ...n, legato: c || undefined }))}
              />
              <FlipToggle
                label="滑音"
                api="portamento"
                checked={!!selectedNote.portamento}
                onChange={(c) => patchSingleNote((n) => ({ ...n, portamento: c || undefined }))}
              />
              <FlipToggle
                label="换气标记"
                api="breath"
                checked={!!selectedNote.breath}
                onChange={(c) => patchSingleNote((n) => ({ ...n, breath: c || undefined }))}
              />
              <FlipToggle
                label="轻装饰"
                api="ornament"
                checked={!!selectedNote.ornament}
                onChange={(c) => patchSingleNote((n) => ({ ...n, ornament: c || undefined }))}
              />
              <FlipToggle
                label="气声叹息"
                api="sigh"
                checked={!!selectedNote.sigh}
                onChange={(c) => patchSingleNote((n) => ({ ...n, sigh: c || undefined }))}
              />
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <h4 className="inspector-section-title">单音符颤音覆盖</h4>
              <TriStateToggle
                value={noteVibState}
                options={[
                  { value: 'off', label: '关闭' },
                  { value: 'auto', label: '跟随乐曲' },
                  { value: 'custom', label: '自定义' },
                ]}
                onChange={(mode) => {
                  patchSingleNote((n) => {
                    const copy = { ...n };
                    if (mode === 'off') copy.vibrato = false;
                    else if (mode === 'auto') delete copy.vibrato;
                    else copy.vibrato = { ...globalVib, enabled: true };
                    return copy;
                  });
                }}
              />
              {noteVibState === 'custom' && (
                <div className="inspector-section" style={{ marginTop: 4 }}>
                  <div className="inspector-field">
                    <ParamLabel label="速率" api="rateHz" />
                    <PillFader
                      min={2.5}
                      max={9}
                      step={0.1}
                      defaultValue={5.5}
                      unit="Hz"
                      value={noteVibCfg.rateHz}
                      onChange={(v) => {
                        beginContinuousEdit();
                        patchSingleNote((n) => ({ ...n, vibrato: { ...noteVibCfg, enabled: true, rateHz: Number(v.toFixed(1)) } }), false);
                      }}
                      onCommit={endContinuousEdit}
                    />
                  </div>
                  <div className="inspector-field">
                    <ParamLabel label="深度" api="depthCents" />
                    <PillFader
                      min={0}
                      max={120}
                      step={1}
                      defaultValue={26}
                      unit="c"
                      value={noteVibCfg.depthCents}
                      onChange={(v) => {
                        beginContinuousEdit();
                        patchSingleNote((n) => ({ ...n, vibrato: { ...noteVibCfg, enabled: true, depthCents: Math.round(v) } }), false);
                      }}
                      onCommit={endContinuousEdit}
                    />
                  </div>
                  <div className="inspector-field">
                    <ParamLabel label="延迟" api="delaySec" />
                    <PillFader
                      min={0}
                      max={1.2}
                      step={0.01}
                      defaultValue={0.18}
                      unit="s"
                      value={noteVibCfg.delaySec}
                      onChange={(v) => {
                        beginContinuousEdit();
                        patchSingleNote((n) => ({ ...n, vibrato: { ...noteVibCfg, enabled: true, delaySec: Number(v.toFixed(2)) } }), false);
                      }}
                      onCommit={endContinuousEdit}
                    />
                  </div>
                  <div className="inspector-grid-2">
                    <div className="inspector-field">
                      <ParamLabel label="淡入" api="fadeInSec" />
                      <NumberStepper
                        size="sm"
                        min={0}
                        max={1.2}
                        step={0.02}
                        unit="s"
                        value={noteVibCfg.fadeInSec}
                        onChange={(v) =>
                          patchSingleNote((n) => ({ ...n, vibrato: { ...noteVibCfg, enabled: true, fadeInSec: Number(v.toFixed(2)) } }), true)
                        }
                      />
                    </div>
                    <div className="inspector-field">
                      <ParamLabel label="淡出" api="fadeOutSec" />
                      <NumberStepper
                        size="sm"
                        min={0}
                        max={1.2}
                        step={0.02}
                        unit="s"
                        value={noteVibCfg.fadeOutSec}
                        onChange={(v) =>
                          patchSingleNote((n) => ({ ...n, vibrato: { ...noteVibCfg, enabled: true, fadeOutSec: Number(v.toFixed(2)) } }), true)
                        }
                      />
                    </div>
                  </div>
                </div>
              )}
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <h4 className="inspector-section-title">7 种音高装饰音</h4>
              <div className="ornament-palette">
                {ORNAMENT_META.map((m) => {
                  const isOn = (selectedNote.ornaments ?? []).some((o) => o.kind === m.kind);
                  return (
                    <button
                      key={m.kind}
                      type="button"
                      className={`ornament-chip${isOn ? ' is-on' : ''}`}
                      title={formatOrnamentLabel(m.label, showApi)}
                      onClick={() => toggleOrnament(m.kind)}
                    >
                      {m.short}
                    </button>
                  );
                })}
              </div>

              {(selectedNote.ornaments ?? []).map((orn, idx) => {
                const meta = ORNAMENT_META.find((m) => m.kind === orn.kind);
                return (
                  <div key={`${orn.kind}-${idx}`} className="ornament-card">
                    <div className="ornament-card-head">
                      <span>{meta ? formatOrnamentLabel(meta.label, showApi) : orn.kind}</span>
                      <button
                        type="button"
                        className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                        title="移除此装饰音"
                        onClick={() =>
                          patchSingleNote((n) => {
                            const rest = (n.ornaments ?? []).filter((_, i) => i !== idx);
                            const copy = { ...n };
                            if (rest.length > 0) copy.ornaments = rest;
                            else delete copy.ornaments;
                            return copy;
                          }, true)
                        }
                      >
                        <IconTrash size={12} />
                      </button>
                    </div>

                    {'depthCents' in orn && (
                      <div className="inspector-field">
                        <ParamLabel label="幅度" api="depthCents" />
                        <PillFader
                          compact
                          min={20}
                          max={600}
                          step={5}
                          defaultValue={180}
                          unit="c"
                          value={orn.depthCents ?? 180}
                          onChange={(v) => {
                            beginContinuousEdit();
                            updateOrnament(idx, { ...orn, depthCents: Math.round(v) });
                          }}
                          onCommit={endContinuousEdit}
                        />
                      </div>
                    )}

                    {orn.kind === 'kobushi' && (
                      <div className="inspector-field">
                        <ParamLabel label="转音周期" api="cycles" />
                        <NumberStepper
                          size="sm"
                          min={1}
                          max={6}
                          step={1}
                          value={orn.cycles ?? 2}
                          onChange={(v) => updateOrnament(idx, { ...orn, cycles: Math.round(v) }, true)}
                        />
                      </div>
                    )}

                    {orn.kind === 'graceNote' && (
                      <div className="inspector-field">
                        <div className="inspector-row">
                          <ParamLabel label="倚音音高" api="midi" />
                          <button
                            type="button"
                            className="mono"
                            style={{ fontSize: 11, color: 'var(--accent-primary)' }}
                            onClick={() => audioPlayer.auditionMidi(orn.midi, 180)}
                          >
                            {midiToNoteName(orn.midi)}
                          </button>
                        </div>
                        <NumberStepper
                          size="sm"
                          min={36}
                          max={86}
                          step={1}
                          value={orn.midi}
                          onChange={(v) => {
                            const nextMidi = Math.round(v);
                            updateOrnament(idx, { ...orn, midi: nextMidi }, true);
                            audioPlayer.auditionMidi(nextMidi, 150);
                          }}
                        />
                      </div>
                    )}

                    {orn.kind === 'blueNoteBend' && (
                      <div className="inspector-field">
                        <ParamLabel label="弯音音分" api="cents" />
                        <PillFader
                          compact
                          min={-200}
                          max={200}
                          step={2}
                          defaultValue={-30}
                          bipolar
                          unit="c"
                          value={orn.cents}
                          onChange={(v) => {
                            beginContinuousEdit();
                            updateOrnament(idx, { ...orn, cents: Math.round(v) });
                          }}
                          onCommit={endContinuousEdit}
                        />
                      </div>
                    )}

                    <div className="inspector-field">
                      <ParamLabel label="时长" api="durMs" />
                      <PillFader
                        compact
                        min={15}
                        max={400}
                        step={5}
                        defaultValue={90}
                        unit="ms"
                        value={orn.durMs ?? 90}
                        onChange={(v) => {
                          beginContinuousEdit();
                          updateOrnament(idx, { ...orn, durMs: Math.round(v) });
                        }}
                        onCommit={endContinuousEdit}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          </>
        )}

        {inspectorTab === 'note' && selectedNoteIndices.length >= 2 && (
          <div className="inspector-section">
            <h4 className="inspector-section-title">批量编辑已选 {selectedNoteIndices.length} 个音符</h4>
            <div className="inspector-field">
              <ParamLabel label="快捷移调（半音）" />
              <div className="inspector-batch-bar">
                {[-12, -1, 1, 12].map((delta) => (
                  <button
                    key={delta}
                    type="button"
                    className="sv-btn sv-btn-sm mono"
                    onClick={() =>
                      patchSelectedNotes((n) => {
                        const m = noteNameToMidi(n.pitch, keyBase);
                        if (m === null) return n;
                        return { ...n, pitch: midiToNoteName(Math.max(36, Math.min(86, m + delta))) };
                      }, true)
                    }
                  >
                    {delta > 0 ? `+${delta}` : delta}
                  </button>
                ))}
              </div>
            </div>

            <div className="inspector-field">
              <ParamLabel label="批量设置声区" api="register" />
              <StudioSelect
                size="sm"
                value=""
                placeholder="选择要应用的声区…"
                options={registerOptions}
                onChange={(v) =>
                  patchSelectedNotes((n) => {
                    const copy = { ...n };
                    if (v) copy.register = v;
                    else delete copy.register;
                    return copy;
                  }, true)
                }
              />
            </div>

            <div className="inspector-field">
              <ParamLabel label="批量设置语种" api="lang" />
              <StudioSelect
                size="sm"
                value=""
                placeholder="选择要应用的语种…"
                options={noteLangOptions}
                onChange={(v) =>
                  patchSelectedNotes((n) => {
                    const copy = { ...n };
                    if (v) copy.lang = v as SingingLanguage;
                    else delete copy.lang;
                    return copy;
                  }, true)
                }
              />
            </div>

            <div className="inspector-field">
              <div className="inspector-row">
                <ParamLabel label="批量力度" api="dynamics" />
                <button
                  type="button"
                  className="sv-btn sv-btn-sm"
                  onClick={() => patchSelectedNotes((n) => ({ ...n, dynamics: batchDyn }), true)}
                >
                  应用
                </button>
              </div>
              <PillFader
                min={0.05}
                max={1.2}
                step={0.01}
                defaultValue={0.85}
                value={batchDyn}
                onChange={(v) => setBatchDyn(Number(v.toFixed(2)))}
              />
            </div>

            <div className="sv-divider" />

            <div className="inspector-grid-2">
              <button
                type="button"
                className="sv-btn sv-btn-sm"
                onClick={() => {
                  const res = mergeAdjacentNotes(score.notes, selectedNoteIndices);
                  const nextNotes = Array.isArray(res) ? res : score.notes;
                  patchScore((s) => ({ ...s, notes: nextNotes }), true);
                  patchSinging({ selectedNoteIndices: [Math.min(...selectedNoteIndices)] });
                }}
              >
                <IconMerge size={13} />
                <span>合并相邻</span>
              </button>
              <button
                type="button"
                className="sv-btn sv-btn-sm sv-btn-danger"
                onClick={() => {
                  const nextNotes = deleteNotesKeepingTime(score.notes, selectedNoteIndices, bpm, keyBase);
                  patchScore((s) => ({ ...s, notes: nextNotes }), true);
                  patchSinging({ selectedNoteIndices: [] });
                }}
              >
                <IconTrash size={13} />
                <span>保拍删除</span>
              </button>
            </div>
          </div>
        )}

        {/* ==================== 合唱 · ADT ==================== */}
        {inspectorTab === 'choir' && (
          <>
            <div className="inspector-section">
              <h4 className="inspector-section-title">当前声部：{track.name}</h4>
              <div className="inspector-field">
                <ParamLabel label="声部增益" api="gainDb" />
                <PillFader
                  min={-18}
                  max={6}
                  step={0.1}
                  defaultValue={0}
                  unit="dB"
                  value={track.gainDb}
                  onChange={(v) => {
                    beginContinuousEdit();
                    updateTrack(track.id, (t) => ({ ...t, gainDb: Number(v.toFixed(1)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="声像定位" api="pan" />
                <PillFader
                  min={-1}
                  max={1}
                  step={0.01}
                  defaultValue={0}
                  bipolar
                  value={track.pan}
                  onChange={(v) => {
                    beginContinuousEdit();
                    updateTrack(track.id, (t) => ({ ...t, pan: Number(v.toFixed(2)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="时序微偏移抖动" api="timingJitterMs" />
                <PillFader
                  min={0}
                  max={35}
                  step={0.5}
                  defaultValue={0}
                  unit="ms"
                  value={track.timingJitterMs}
                  onChange={(v) => {
                    beginContinuousEdit();
                    updateTrack(track.id, (t) => ({ ...t, timingJitterMs: Number(v.toFixed(1)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="合唱微失谐" api="pitchDetuneCents" />
                <PillFader
                  min={0}
                  max={25}
                  step={0.5}
                  defaultValue={0}
                  unit="c"
                  value={track.pitchDetuneCents}
                  onChange={(v) => {
                    beginContinuousEdit();
                    updateTrack(track.id, (t) => ({ ...t, pitchDetuneCents: Number(v.toFixed(1)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="声道体型微离散" api="vtScaleJitter" />
                <PillFader
                  min={0}
                  max={0.08}
                  step={0.001}
                  defaultValue={0}
                  value={track.vtScaleJitter}
                  onChange={(v) => {
                    beginContinuousEdit();
                    updateTrack(track.id, (t) => ({ ...t, vtScaleJitter: Number(v.toFixed(3)) }), false);
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="随机种子偏移" api="seedOffset" />
                <NumberStepper
                  size="sm"
                  min={0}
                  max={999}
                  step={1}
                  value={track.seedOffset}
                  onChange={(v) => updateTrack(track.id, (t) => ({ ...t, seedOffset: Math.round(v) }), true)}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="独立声纹基底" api="voicePrint" />
                <StudioSelect
                  size="sm"
                  value={track.voicePrintId}
                  options={voicePrintOptions}
                  onChange={(v) => updateTrack(track.id, (t) => ({ ...t, voicePrintId: v }), true)}
                />
              </div>
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <div className="inspector-section-head">
                <h4 className="inspector-section-title">自动双轨加宽 (ADT)</h4>
                <span style={{ fontSize: 10.5, color: 'var(--text-tertiary)' }}>
                  {tracks.length === 1 ? '单轨可用' : '仅单轨生效'}
                </span>
              </div>
              <FlipToggle
                label="启用立体声 ADT"
                api="singAutoDoubleTrack"
                checked={adtEnabled}
                onChange={(checked) => patchSinging({ adtEnabled: checked })}
              />
              {tracks.length > 1 && adtEnabled && (
                <div style={{ fontSize: 11, color: 'var(--status-warn)', lineHeight: 1.4 }}>
                  当前工程包含 {tracks.length} 条声部，合成时将优先走多声部合唱混音。
                </div>
              )}
              <div className="inspector-field">
                <ParamLabel label="叠录轨数" api="copies" />
                <NumberStepper
                  size="sm"
                  min={1}
                  max={6}
                  step={1}
                  value={adt.copies}
                  onChange={(v) => patchAdt({ copies: Math.round(v) })}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="立体声展宽" api="spreadPan" />
                <PillFader
                  min={0}
                  max={1}
                  step={0.01}
                  defaultValue={0.62}
                  value={adt.spreadPan}
                  onChange={(v) => patchAdt({ spreadPan: Number(v.toFixed(2)) })}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="最大微延迟" api="maxDelayMs" />
                <PillFader
                  min={0}
                  max={50}
                  step={1}
                  defaultValue={18}
                  unit="ms"
                  value={adt.maxDelayMs}
                  onChange={(v) => patchAdt({ maxDelayMs: Math.round(v) })}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="音高离散" api="detuneCents" />
                <PillFader
                  min={0}
                  max={35}
                  step={0.5}
                  defaultValue={7}
                  unit="c"
                  value={adt.detuneCents}
                  onChange={(v) => patchAdt({ detuneCents: Number(v.toFixed(1)) })}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="共振峰展宽" api="formantSpread" />
                <PillFader
                  min={0}
                  max={0.12}
                  step={0.002}
                  defaultValue={0.025}
                  value={adt.formantSpread}
                  onChange={(v) => patchAdt({ formantSpread: Number(v.toFixed(3)) })}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="叠轨电平" api="doubleGainDb" />
                <PillFader
                  min={-18}
                  max={0}
                  step={0.5}
                  defaultValue={-5}
                  unit="dB"
                  value={adt.doubleGainDb}
                  onChange={(v) => patchAdt({ doubleGainDb: Number(v.toFixed(1)) })}
                />
              </div>
              <FlipToggle
                label="保留中置主唱"
                api="includeCenterLead"
                checked={adt.includeCenterLead}
                onChange={(checked) => patchAdt({ includeCenterLead: checked })}
              />
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <h4 className="inspector-section-title">合唱全局混音</h4>
              <div className="inspector-field">
                <ParamLabel label="峰值归一化" api="normalizePeak" />
                <PillFader
                  min={0.5}
                  max={1}
                  step={0.01}
                  defaultValue={0.92}
                  value={ensemble.normalizePeak}
                  onChange={(v) => patchEnsemble({ normalizePeak: Number(v.toFixed(2)) })}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="基础种子" api="baseSeed" />
                <NumberStepper
                  size="sm"
                  min={0}
                  max={99999}
                  step={1}
                  value={ensemble.baseSeed}
                  onChange={(v) => patchEnsemble({ baseSeed: Math.round(v) })}
                />
              </div>
              <FlipToggle
                label="保留分轨干声"
                api="includeStems"
                checked={ensemble.includeStems}
                onChange={(checked) => patchEnsemble({ includeStems: checked })}
              />
            </div>
          </>
        )}

        {/* ==================== 人性化 · F0 ==================== */}
        {inspectorTab === 'humanize' && (
          <>
            <div className="inspector-section">
              <div className="inspector-section-head">
                <h4 className="inspector-section-title">人性化摇摆与微起伏</h4>
                <button
                  type="button"
                  className="sv-btn sv-btn-sm sv-btn-ghost"
                  onClick={() =>
                    patchScore((s) => {
                      const copy = { ...s };
                      delete copy.humanize;
                      return copy;
                    }, true)
                  }
                >
                  <IconRefresh size={11} />
                  <span>一键复位</span>
                </button>
              </div>
              <div className="inspector-field">
                <ParamLabel label="摇摆比" api="swingRatio" />
                <PillFader
                  min={0.5}
                  max={0.75}
                  step={0.01}
                  defaultValue={0.5}
                  value={humanize.swingRatio ?? 0.5}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchHumanize({ swingRatio: Number(v.toFixed(2)) });
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="摇摆网格" api="swingGridBeats" />
                <StudioSelect
                  size="sm"
                  value={String(humanize.swingGridBeats ?? 0.5)}
                  options={SWING_GRID_OPTIONS}
                  onChange={(v) => patchHumanize({ swingGridBeats: Number(v) }, true)}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="起音时序抖动" api="timingJitterMs" />
                <PillFader
                  min={0}
                  max={40}
                  step={0.5}
                  defaultValue={0}
                  unit="ms"
                  value={humanize.timingJitterMs ?? 0}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchHumanize({ timingJitterMs: Number(v.toFixed(1)) });
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="音准慢漂移" api="pitchDriftCents" />
                <PillFader
                  min={0}
                  max={30}
                  step={0.5}
                  defaultValue={0}
                  unit="c"
                  value={humanize.pitchDriftCents ?? 0}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchHumanize({ pitchDriftCents: Number(v.toFixed(1)) });
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="力度随机起伏" api="dynamicsJitter" />
                <PillFader
                  min={0}
                  max={0.3}
                  step={0.01}
                  defaultValue={0}
                  value={humanize.dynamicsJitter ?? 0}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchHumanize({ dynamicsJitter: Number(v.toFixed(2)) });
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
              <div className="inspector-field">
                <ParamLabel label="乐句起吸气概率" api="onsetBreathProb" />
                <PillFader
                  min={0}
                  max={1}
                  step={0.02}
                  defaultValue={0}
                  value={humanize.onsetBreathProb ?? 0}
                  onChange={(v) => {
                    beginContinuousEdit();
                    patchHumanize({ onsetBreathProb: Number(v.toFixed(2)) });
                  }}
                  onCommit={endContinuousEdit}
                />
              </div>
            </div>

            <div className="sv-divider" />

            <div className="inspector-section">
              <h4 className="inspector-section-title">外部 F0 音高覆盖</h4>
              <div className="f0-status-box">
                {score.pitchOverride ? (
                  <>
                    <div className="inspector-row">
                      <strong style={{ color: 'var(--text-primary)' }}>已启用外部曲线</strong>
                      <span className="mono">{score.pitchOverride.f0Hz.length} 点</span>
                    </div>
                    <div className="mono" style={{ fontSize: 11 }}>
                      步长 {(score.pitchOverride.dtSec * 1000).toFixed(1)} ms · 起点 {(score.pitchOverride.startSec ?? 0).toFixed(2)} s · 总长 {(score.pitchOverride.f0Hz.length * score.pitchOverride.dtSec).toFixed(2)} s
                    </div>
                    <div style={{ fontSize: 11 }}>
                      模式：
                      {score.pitchOverride.mixMode === 'residualCents'
                        ? showApi
                          ? '音分残差 (residualCents)'
                          : '音分残差'
                        : showApi
                          ? '直接替换 (replace)'
                          : '直接替换'}
                    </div>
                  </>
                ) : (
                  <div>当前未加载外部 F0 曲线，由乐谱音高、装饰音与颤音自动生成。</div>
                )}
              </div>

              <button type="button" className="sv-btn sv-btn-sm" onClick={handleImportF0}>
                导入 JSON / CSV 音高曲线…
              </button>
              <button
                type="button"
                className="sv-btn sv-btn-sm"
                onClick={handleSampleCurrentF0}
                disabled={!audio?.curves || audio.curves.f0.length < 2}
              >
                从当前渲染音高采样写入
              </button>

              {score.pitchOverride && (
                <>
                  <div className="inspector-field">
                    <ParamLabel label="混合模式" api="mixMode" />
                    <SegmentedControl
                      size="sm"
                      fullWidth
                      value={score.pitchOverride.mixMode}
                      options={pitchOverrideModes}
                      onChange={(v) =>
                        patchScore((s) =>
                          s.pitchOverride
                            ? { ...s, pitchOverride: { ...s.pitchOverride, mixMode: v as PitchOverrideMode } }
                            : s
                        )
                      }
                    />
                  </div>
                  <button
                    type="button"
                    className="sv-btn sv-btn-sm sv-btn-ghost"
                    style={{ color: 'var(--status-danger)' }}
                    onClick={() =>
                      patchScore((s) => {
                        const copy = { ...s };
                        delete copy.pitchOverride;
                        return copy;
                      }, true)
                    }
                  >
                    <IconTrash size={12} />
                    <span>清除 F0 覆盖</span>
                  </button>
                </>
              )}
            </div>
          </>
        )}
      </div>
    </aside>
  );
};
