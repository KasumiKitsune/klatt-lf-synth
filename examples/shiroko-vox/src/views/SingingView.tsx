import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type {
  MidiOverlapPolicy,
  PhoneticsVoice,
  SingingLanguage,
  SingingStyle,
} from 'klatt-lf-synth';
import { useStudioStore } from '../store/useStudioStore';
import type { SingingEditorMode, PitchAxisMode } from '../types/studio';
import { ENSEMBLE_TEMPLATES, SINGING_STYLES, VOICE_LABELS } from '../utils/constants';
import { computePositionedNotes, deleteNotesKeepingTime, parseKeyTonicMidi, vocalScoreToDsl } from '../utils/dsl';
import { klattClient } from '../engine/klattClient';
import {
  applyEnsembleTemplate,
  loadSingingPreset,
  synthesizeTab,
} from '../engine/synthActions';
import { isEditableElement, openBinaryFile } from '../platform/desktop';
import { createScrollSync } from '../utils/scrollSync';
import {
  IconAutomation,
  IconChevronDown,
  IconClose,
  IconCodeView,
  IconCursor,
  IconEye,
  IconFollowPlayhead,
  IconJianpu,
  IconMidi,
  IconPencil,
  IconPiano,
  IconPlay,
  IconPlus,
  IconSliders,
  IconSparkle,
  IconSplitView,
  IconTempo,
  IconVisualView,
  IconZoomIn,
  IconZoomOut,
} from '../components/icons/StudioIcons';
import { NumberStepper, SegmentedControl, StudioSelect } from '../components/controls';
import { TrackArranger } from '../components/singing/TrackArranger';
import { TempoMapStrip } from '../components/singing/TempoMapStrip';
import { PianoRoll } from '../components/singing/PianoRoll';
import { AutomationLaneEditor } from '../components/singing/AutomationLaneEditor';
import { SingingInspector } from '../components/singing/SingingInspector';
import { SingingSourcePane } from '../components/singing/SingingSourcePane';
import '../components/singing/singing.css';

const EDITOR_MODE_OPTIONS = [
  { value: 'visual', label: '可视化乐谱', icon: <IconVisualView size={13} /> },
  { value: 'split', label: '双栏对照', icon: <IconSplitView size={13} /> },
  { value: 'source', label: 'DSL 源码', icon: <IconCodeView size={13} /> },
];

const AXIS_MODE_OPTIONS = [
  { value: 'jianpu', label: '简谱 123', icon: <IconJianpu size={13} /> },
  { value: 'piano', label: '钢琴 C4', icon: <IconPiano size={13} /> },
];

const GRID_OPTIONS = [
  { value: '1', label: '1 拍' },
  { value: '0.5', label: '1/2 拍' },
  { value: '0.25', label: '1/4 拍' },
  { value: '0.125', label: '1/8 拍' },
  { value: String(1 / 3), label: '三连音' },
];

const VOICE_OPTIONS = (Object.keys(VOICE_LABELS) as PhoneticsVoice[]).map((id) => ({
  value: id,
  label: VOICE_LABELS[id].zh,
}));

const STYLE_OPTIONS = SINGING_STYLES.map((s) => ({
  value: s.value,
  label: s.label,
}));

const LANG_GROUP_LABELS: Record<string, string> = {
  zh: '中文民谣 · 流行',
  ja: '日语动漫 · 抒情',
  en: '英语经典 · 合唱',
  ipa: '国际音标 · 古典',
};

export const SingingView: React.FC = () => {
  const catalog = useStudioStore((s) => s.catalog);
  const engineReady = useStudioStore((s) => s.engineReady);
  const isSynthesizing = useStudioStore((s) => s.isSynthesizing);
  const disclosure = useStudioStore((s) => s.disclosure);
  const showApi = disclosure !== 'friendly';

  const midiLangOptions = useMemo(
    () => [
      { value: 'ja', label: showApi ? '日语 ja' : '日语' },
      { value: 'zh', label: showApi ? '中文 zh' : '中文' },
      { value: 'en', label: showApi ? '英语 en' : '英语' },
      { value: 'ipa', label: showApi ? '国际音标 ipa' : '国际音标' },
    ],
    [showApi]
  );

  const midiOverlapOptions = useMemo(
    () => [
      { value: 'truncatePrev', label: showApi ? '截断前一音符 (truncatePrev)' : '截断前一音符' },
      { value: 'splitVoice', label: showApi ? '拆分声部 (splitVoice)' : '拆分声部' },
      { value: 'error', label: showApi ? '遇到重叠报错 (error)' : '遇到重叠报错' },
    ],
    [showApi]
  );

  const tracks = useStudioStore((s) => s.singing.tracks);
  const activeTrackId = useStudioStore((s) => s.singing.activeTrackId);
  const editorMode = useStudioStore((s) => s.singing.editorMode);
  const pitchAxis = useStudioStore((s) => s.singing.pitchAxis);
  const tool = useStudioStore((s) => s.singing.tool);
  const gridBeats = useStudioStore((s) => s.singing.gridBeats);
  const pxPerBeat = useStudioStore((s) => s.singing.pxPerBeat);
  const showGhosts = useStudioStore((s) => s.singing.showGhosts);
  const showTempoMap = useStudioStore((s) => s.singing.showTempoMap);
  const showAutomation = useStudioStore((s) => s.singing.showAutomation);
  const followPlayhead = useStudioStore((s) => s.singing.followPlayhead);
  const activePresetId = useStudioStore((s) => s.singing.activePresetId);
  const inspectorOpen = useStudioStore((s) => s.singing.inspectorOpen);
  const midiDefaults = useStudioStore((s) => s.singing.midiImportDefaults);

  const patchSinging = useStudioStore((s) => s.patchSinging);
  const addTrack = useStudioStore((s) => s.addTrack);
  const updateTrack = useStudioStore((s) => s.updateTrack);
  const pushToast = useStudioStore((s) => s.pushToast);

  const scrollSync = useMemo(() => createScrollSync(), []);
  const [followSuppressed, setFollowSuppressed] = useState(false);
  const [templateOpen, setTemplateOpen] = useState(false);
  const [midiOpen, setMidiOpen] = useState(false);
  const [importingMidi, setImportingMidi] = useState(false);

  const templateAnchorRef = useRef<HTMLDivElement | null>(null);
  const midiAnchorRef = useRef<HTMLDivElement | null>(null);

  // Dismiss open popovers on outside click / Escape
  useEffect(() => {
    if (!templateOpen && !midiOpen) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (templateOpen && templateAnchorRef.current && !templateAnchorRef.current.contains(target)) {
        setTemplateOpen(false);
      }
      if (midiOpen && midiAnchorRef.current && !midiAnchorRef.current.contains(target)) {
        setMidiOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        setTemplateOpen(false);
        setMidiOpen(false);
      }
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [templateOpen, midiOpen]);

  const activeTrack = tracks.find((t) => t.id === activeTrackId) ?? tracks[0];

  const presetOptions = useMemo(() => {
    const groups = catalog?.singingPresetGroups ?? [];
    const list: Array<{ value: string; label: string; sublabel?: string; group: string }> = [];
    for (const grp of groups) {
      const groupName = LANG_GROUP_LABELS[grp.lang] ?? grp.group ?? grp.lang.toUpperCase();
      for (const item of grp.items) {
        list.push({
          value: item.id,
          label: item.title,
          sublabel: item.subtitle,
          group: groupName,
        });
      }
    }
    return list;
  }, [catalog?.singingPresetGroups]);

  const totalBeats = useMemo(() => {
    let maxB = 16;
    for (const t of tracks) {
      const keyBase = parseKeyTonicMidi(t.key);
      const { totalBeats: trackBeats } = computePositionedNotes(t.score.notes, keyBase, t.score.bpm ?? 96);
      if (trackBeats > 0) {
        maxB = Math.max(maxB, trackBeats + 8);
      }
      for (const ev of t.score.tempoMap ?? []) {
        maxB = Math.max(maxB, ev.beat + 4);
      }
    }
    return Math.ceil(maxB / 4) * 4;
  }, [tracks]);

  const activeTempoCount = (activeTrack?.score.tempoMap ?? []).filter((e) => e.beat > 0.0001).length;
  const activeAutoCount = useMemo(() => {
    const auto = activeTrack?.score.automation;
    if (!auto) return 0;
    return Object.values(auto).reduce((sum, lane) => sum + (lane?.points?.length ?? 0), 0);
  }, [activeTrack?.score.automation]);

  const patchMidiDefaults = (patch: Partial<typeof midiDefaults>) => {
    patchSinging({ midiImportDefaults: { ...midiDefaults, ...patch } });
  };

  const handleImportMidi = async (mode: 'new' | 'replace') => {
    if (!engineReady || importingMidi) return;
    setImportingMidi(true);
    try {
      const picked = await openBinaryFile([{ name: 'MIDI', extensions: ['mid', 'midi'] }]);
      if (!picked) return;

      const options = {
        defaultLang: midiDefaults.defaultLang,
        pitchBendRangeCents: midiDefaults.pitchBendRangeCents,
        overlapPolicy: midiDefaults.overlapPolicy,
        defaultVoice: midiDefaults.defaultVoice,
        defaultStyle: midiDefaults.defaultStyle,
        ...(midiDefaults.track !== undefined ? { track: midiDefaults.track } : {}),
        ...(midiDefaults.channel !== undefined ? { channel: midiDefaults.channel } : {}),
      };
      const importedScore = await klattClient.importMidiVocal(picked.bytes, options);
      const key = activeTrack?.key ?? 'C4';
      const dsl = vocalScoreToDsl(importedScore, { key });
      const baseName = picked.name.replace(/\.(mid|midi)$/i, '');

      if (mode === 'new' || !activeTrack) {
        addTrack({
          name: baseName || `MIDI 声部`,
          voice: importedScore.voice ?? midiDefaults.defaultVoice,
          style: importedScore.style ?? midiDefaults.defaultStyle,
          key,
          score: importedScore,
          dsl,
        });
      } else {
        updateTrack(
          activeTrack.id,
          (t) => ({
            ...t,
            voice: importedScore.voice ?? midiDefaults.defaultVoice,
            style: importedScore.style ?? midiDefaults.defaultStyle,
            score: importedScore,
            dsl,
            parseError: null,
            compiledGt: null,
          }),
          true
        );
        patchSinging({ selectedNoteIndices: [] });
      }
      setMidiOpen(false);
      pushToast(`已导入 MIDI「${picked.name}」（${importedScore.notes.length} 个事件）`, 'success');
    } catch (err) {
      pushToast(err instanceof Error ? err.message : '导入 MIDI 人声失败', 'error');
    } finally {
      setImportingMidi(false);
    }
  };

  useEffect(() => {
    if (editorMode === 'source' || !followPlayhead) {
      setFollowSuppressed(false);
    }
  }, [editorMode, followPlayhead]);

  // Global singing shortcuts when not editing inputs: F (follow), V (select), B (pencil), Delete/Backspace (delete selected notes)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      if (e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return;
      if (isEditableElement(e.target)) return;
      const state = useStudioStore.getState();
      if (state.activeTab !== 'singing') return;
      if (state.singing.editorMode === 'source') return;

      const lower = e.key.toLowerCase();
      if (lower === 'f') {
        e.preventDefault();
        const curFollow = state.singing.followPlayhead;
        if (curFollow && followSuppressed) {
          scrollSync.requestJumpToPlayhead(true);
        } else {
          const next = !curFollow;
          patchSinging({ followPlayhead: next });
          if (next) scrollSync.requestJumpToPlayhead(true);
        }
        return;
      }

      if (lower === 'v') {
        e.preventDefault();
        patchSinging({ tool: 'select' });
        return;
      }

      if (lower === 'b') {
        e.preventDefault();
        patchSinging({ tool: 'pencil' });
        return;
      }

      if (e.key === 'Delete' || e.key === 'Backspace') {
        const sel = state.singing.selectedNoteIndices;
        if (sel.length === 0) return;
        const curTrack =
          state.singing.tracks.find((t) => t.id === state.singing.activeTrackId) ??
          state.singing.tracks[0];
        if (!curTrack) return;
        e.preventDefault();
        const nextNotes = deleteNotesKeepingTime(
          curTrack.score.notes,
          sel,
          curTrack.score.bpm ?? 96,
          parseKeyTonicMidi(curTrack.key)
        );
        updateTrack(
          curTrack.id,
          (t) => {
            const nextScore = { ...t.score, notes: nextNotes };
            return {
              ...t,
              score: nextScore,
              dsl: vocalScoreToDsl(nextScore, { key: t.key }),
              parseError: null,
            };
          },
          true
        );
        patchSinging({ selectedNoteIndices: [] });
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [followSuppressed, patchSinging, scrollSync, updateTrack]);

  const adjustZoom = useCallback(
    (factor: number, anchorOffsetX?: number) => {
      const curPx = useStudioStore.getState().singing.pxPerBeat;
      const nextPx = Math.round(Math.max(44, Math.min(260, curPx * factor)));
      if (nextPx === curPx) return;
      const viewW = scrollSync.getViewportWidth();
      const pivot = anchorOffsetX !== undefined ? Math.max(0, anchorOffsetX) : viewW * 0.5;
      const anchorBeat = (scrollSync.getScrollLeft() + pivot) / curPx;
      const nextLeft = Math.max(0, anchorBeat * nextPx - pivot);
      patchSinging({ pxPerBeat: nextPx });
      requestAnimationFrame(() => {
        scrollSync.requestScrollTo(nextLeft);
      });
    },
    [patchSinging, scrollSync]
  );

  const currentGridValue =
    GRID_OPTIONS.find((o) => Math.abs(Number(o.value) - gridBeats) < 0.005)?.value ?? '0.5';

  return (
    <section className="singing-view" aria-label="多人歌唱工作室">
      {/* 顶部主工具栏 */}
      <header className="singing-toolbar">
        <div className="singing-toolbar-left">
          <div className="singing-preset-wrap">
            <StudioSelect
              size="sm"
              value={activePresetId ?? ''}
              placeholder="选择内置示范曲…"
              options={presetOptions}
              onChange={(id) => {
                if (id) void loadSingingPreset(id);
              }}
            />
          </div>

          <div ref={templateAnchorRef} className="singing-popover-anchor">
            <button
              type="button"
              className={`sv-btn sv-btn-sm${templateOpen ? ' sv-btn-active' : ''}`}
              onClick={() => {
                setTemplateOpen((v) => !v);
                setMidiOpen(false);
              }}
            >
              <IconSparkle size={13} />
              <span>合唱模板</span>
              <IconChevronDown size={12} />
            </button>

            {templateOpen && (
              <div className="singing-popover singing-template-menu" role="menu">
                {ENSEMBLE_TEMPLATES.map((tpl) => (
                  <button
                    key={tpl.id}
                    type="button"
                    role="menuitem"
                    className="singing-template-item"
                    onClick={() => {
                      setTemplateOpen(false);
                      void applyEnsembleTemplate(tpl.id);
                    }}
                  >
                    <div className="singing-template-head">
                      <span className="singing-template-title">{tpl.title}</span>
                      <span className="singing-template-badge tabular">
                        {tpl.adtEnabled ? '单轨 ADT' : `${tpl.parts.length} 声部`}
                      </span>
                    </div>
                    <span className="singing-template-sub">{tpl.subtitle}</span>
                  </button>
                ))}
              </div>
            )}
          </div>

          <div ref={midiAnchorRef} className="singing-popover-anchor">
            <button
              type="button"
              className={`sv-btn sv-btn-sm${midiOpen ? ' sv-btn-active' : ''}`}
              onClick={() => {
                setMidiOpen((v) => !v);
                setTemplateOpen(false);
              }}
            >
              <IconMidi size={13} />
              <span>导入 MIDI</span>
            </button>

            {midiOpen && (
              <div className="singing-popover singing-midi-popover">
                <div className="singing-midi-head">
                  <h4 className="sv-section-title">导入 .mid 人声旋律</h4>
                  <button
                    type="button"
                    className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                    onClick={() => setMidiOpen(false)}
                  >
                    <IconClose size={13} />
                  </button>
                </div>

                <div className="singing-midi-grid">
                  <div className="singing-midi-field">
                    <span className="singing-midi-label">
                      {showApi ? '轨道号 track（留空自动）' : '轨道号（留空自动）'}
                    </span>
                    <input
                      type="number"
                      className="sv-input mono"
                      style={{ height: 26, fontSize: 12 }}
                      min={0}
                      max={127}
                      placeholder="自动"
                      value={midiDefaults.track ?? ''}
                      onChange={(e) => {
                        const raw = e.target.value.trim();
                        patchMidiDefaults({ track: raw === '' ? undefined : Math.max(0, Number(raw)) });
                      }}
                    />
                  </div>
                  <div className="singing-midi-field">
                    <span className="singing-midi-label">
                      {showApi ? '通道 channel (0–15)' : '通道 (0–15)'}
                    </span>
                    <input
                      type="number"
                      className="sv-input mono"
                      style={{ height: 26, fontSize: 12 }}
                      min={0}
                      max={15}
                      placeholder="全部"
                      value={midiDefaults.channel ?? ''}
                      onChange={(e) => {
                        const raw = e.target.value.trim();
                        patchMidiDefaults({
                          channel: raw === '' ? undefined : Math.max(0, Math.min(15, Number(raw))),
                        });
                      }}
                    />
                  </div>
                  <div className="singing-midi-field">
                    <span className="singing-midi-label">默认语种</span>
                    <StudioSelect
                      size="sm"
                      value={midiDefaults.defaultLang}
                      options={midiLangOptions}
                      onChange={(v) => patchMidiDefaults({ defaultLang: v as SingingLanguage })}
                    />
                  </div>
                  <div className="singing-midi-field">
                    <span className="singing-midi-label">
                      {showApi ? '弯音轮范围 (cents)' : '弯音轮范围（音分）'}
                    </span>
                    <NumberStepper
                      size="sm"
                      min={100}
                      max={2400}
                      step={100}
                      value={midiDefaults.pitchBendRangeCents}
                      onChange={(v) => patchMidiDefaults({ pitchBendRangeCents: Math.round(v) })}
                    />
                  </div>
                  <div className="singing-midi-field">
                    <span className="singing-midi-label">默认音色</span>
                    <StudioSelect
                      size="sm"
                      value={midiDefaults.defaultVoice}
                      options={VOICE_OPTIONS}
                      onChange={(v) => patchMidiDefaults({ defaultVoice: v as PhoneticsVoice })}
                    />
                  </div>
                  <div className="singing-midi-field">
                    <span className="singing-midi-label">默认唱法</span>
                    <StudioSelect
                      size="sm"
                      value={midiDefaults.defaultStyle}
                      options={STYLE_OPTIONS}
                      onChange={(v) => patchMidiDefaults({ defaultStyle: v as SingingStyle })}
                    />
                  </div>
                  <div className="singing-midi-field span-2">
                    <span className="singing-midi-label">复音重叠处理</span>
                    <StudioSelect
                      size="sm"
                      value={midiDefaults.overlapPolicy}
                      options={midiOverlapOptions}
                      onChange={(v) => patchMidiDefaults({ overlapPolicy: v as MidiOverlapPolicy })}
                    />
                  </div>
                </div>

                <div className="singing-midi-actions">
                  <button
                    type="button"
                    className="sv-btn sv-btn-sm sv-btn-primary"
                    disabled={!engineReady || importingMidi}
                    onClick={() => void handleImportMidi('new')}
                  >
                    作为新声部导入
                  </button>
                  <button
                    type="button"
                    className="sv-btn sv-btn-sm"
                    disabled={!engineReady || importingMidi}
                    onClick={() => void handleImportMidi('replace')}
                  >
                    替换当前声部
                  </button>
                </div>
              </div>
            )}
          </div>

          <button
            type="button"
            className="sv-btn sv-btn-sm"
            onClick={() => addTrack()}
            title="新增合唱声部"
          >
            <IconPlus size={13} />
            <span>添加声部</span>
          </button>
        </div>

        <div className="singing-toolbar-center">
          <SegmentedControl
            size="sm"
            value={editorMode}
            options={EDITOR_MODE_OPTIONS}
            onChange={(v) => patchSinging({ editorMode: v as SingingEditorMode })}
          />
        </div>

        <div className="singing-toolbar-right">
          <button
            type="button"
            className={`sv-btn sv-btn-sm${inspectorOpen ? ' sv-btn-active' : ''}`}
            onClick={() => patchSinging({ inspectorOpen: !inspectorOpen })}
            title={inspectorOpen ? '收起右侧参数检查器' : '展开右侧参数检查器'}
          >
            <IconSliders size={13} />
            <span>参数</span>
          </button>
        </div>
      </header>

      {/* 可视化次级微工具条 */}
      {editorMode !== 'source' && (
        <div className="singing-subbar">
          <div className="singing-subbar-group">
            <button
              type="button"
              className={`sv-btn sv-btn-sm sv-btn-icon${tool === 'select' ? ' sv-btn-active' : ''}`}
              title="选择与拖拽工具 (V)"
              onClick={() => patchSinging({ tool: 'select' })}
            >
              <IconCursor size={13} />
            </button>
            <button
              type="button"
              className={`sv-btn sv-btn-sm sv-btn-icon${tool === 'pencil' ? ' sv-btn-active' : ''}`}
              title="画笔绘制音符工具 (B)"
              onClick={() => patchSinging({ tool: 'pencil' })}
            >
              <IconPencil size={13} />
            </button>

            <span className="singing-vsep" />

            <SegmentedControl
              size="sm"
              value={pitchAxis}
              options={AXIS_MODE_OPTIONS}
              onChange={(v) => patchSinging({ pitchAxis: v as PitchAxisMode })}
            />

            <span className="singing-vsep" />

            <span style={{ fontSize: 11, color: 'var(--text-tertiary)' }}>吸附</span>
            <div className="singing-grid-select">
              <StudioSelect
                size="sm"
                value={currentGridValue}
                options={GRID_OPTIONS}
                onChange={(v) => patchSinging({ gridBeats: Number(v) })}
              />
            </div>

            <span className="singing-vsep" />

            <button
              type="button"
              className={`singing-toggle-chip${showGhosts ? ' is-active' : ''}`}
              title="显示其他未静音声部的幽灵音（双击幽灵音可切轨）"
              onClick={() => patchSinging({ showGhosts: !showGhosts })}
            >
              <IconEye size={12} />
              <span>幽灵音</span>
            </button>
            <button
              type="button"
              className={`singing-toggle-chip${showTempoMap ? ' is-active' : ''}`}
              title={showApi ? '展开 / 折叠 @rit·@accel 速度坡度轨' : '展开 / 折叠渐慢与渐快速度轨'}
              onClick={() => patchSinging({ showTempoMap: !showTempoMap })}
            >
              <IconTempo size={12} />
              <span>速度轨</span>
              {activeTempoCount > 0 && <span className="dot-indicator" />}
            </button>
            <button
              type="button"
              className={`singing-toggle-chip${showAutomation ? ' is-active' : ''}`}
              title="展开 / 折叠 8 轨连续表现力自动化曲线"
              onClick={() => patchSinging({ showAutomation: !showAutomation })}
            >
              <IconAutomation size={12} />
              <span>自动化</span>
              {activeAutoCount > 0 && <span className="dot-indicator" />}
            </button>
            <button
              type="button"
              className={`sv-btn sv-btn-sm pr-follow-btn${followPlayhead ? ' is-active' : ''}${followPlayhead && followSuppressed ? ' is-suppressed' : ''}`}
              title={
                !followPlayhead
                  ? '开启播放视野自动跟随（快捷键 F）'
                  : followSuppressed
                    ? '手动滚动已暂停跟随 — 点击立即回到播放指针（F）'
                    : '播放时自动翻页跟随指针（快捷键 F；手动滚动自动暂停）'
              }
              aria-pressed={followPlayhead}
              onClick={() => {
                if (followPlayhead && followSuppressed) {
                  scrollSync.requestJumpToPlayhead(true);
                } else {
                  const next = !followPlayhead;
                  patchSinging({ followPlayhead: next });
                  if (next) scrollSync.requestJumpToPlayhead(true);
                }
              }}
            >
              <IconFollowPlayhead size={13} />
              <span>跟随</span>
              {followPlayhead && followSuppressed && <span className="pr-follow-dot" aria-hidden="true" />}
            </button>
          </div>

          <div className="singing-subbar-group">
            <span className="singing-meta-pill tabular" title="双击空白处插入音符，双击音符编辑歌词">
              {Math.round(activeTrack?.score.bpm ?? 96)} BPM · 双击编辑
            </span>
            <button
              type="button"
              className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
              title="水平缩小"
              onClick={() => adjustZoom(0.8)}
            >
              <IconZoomOut size={13} />
            </button>
            <span className="singing-zoom-readout mono">{Math.round((pxPerBeat / 108) * 100)}%</span>
            <button
              type="button"
              className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
              title="水平放大"
              onClick={() => adjustZoom(1.25)}
            >
              <IconZoomIn size={13} />
            </button>

            <span className="singing-vsep" />

            <button
              type="button"
              className="sv-btn sv-btn-sm sv-btn-primary"
              disabled={!engineReady || isSynthesizing}
              onClick={() => void synthesizeTab('singing', true)}
            >
              <IconPlay size={12} />
              <span>{isSynthesizing ? '合成中…' : '试听当前乐谱'}</span>
            </button>
          </div>
        </div>
      )}

      {/* 中部主体编辑区 + 右侧检查器 */}
      <div className="singing-body">
        <div className={`singing-stage${editorMode === 'split' ? ' is-split' : ''}`}>
          {editorMode !== 'source' && (
            <div className="singing-visual-col">
              <TrackArranger totalBeats={totalBeats} />
              {showTempoMap && <TempoMapStrip scrollSync={scrollSync} totalBeats={totalBeats} />}
              <PianoRoll
                scrollSync={scrollSync}
                totalBeats={totalBeats}
                onFollowSuppressedChange={setFollowSuppressed}
              />
              {showAutomation && (
                <AutomationLaneEditor scrollSync={scrollSync} totalBeats={totalBeats} />
              )}
            </div>
          )}

          {editorMode !== 'visual' && (
            <div className="singing-source-col">
              <SingingSourcePane />
            </div>
          )}
        </div>

        {inspectorOpen && <SingingInspector />}
      </div>
    </section>
  );
};
