import React, { useEffect, useMemo, useRef, useState } from 'react';
import type { ChoirPart, VocalScore } from 'klatt-lf-synth';
import { useStudioStore } from '../../store/useStudioStore';
import { compileTrackGroundTruth, parseAndUpdateTrackDsl } from '../../engine/synthActions';
import { copyToClipboard } from '../../platform/desktop';
import { vocalScoreToDsl } from '../../utils/dsl';
import {
  IconCheck,
  IconChevronDown,
  IconChevronRight,
  IconCopy,
  IconRefresh,
  IconWarning,
} from '../icons/StudioIcons';
import { SegmentedControl } from '../controls';

const FORMAT_OPTIONS = [
  { value: 'dsl', label: 'Slash-DSL' },
  { value: 'json', label: 'JSON' },
];

const DSL_SNIPPETS: Array<{ label: string; insert: string; title: string }> = [
  { label: '@rit', insert: '@rit 110->82 /4\n', title: '插入渐慢速度坡度（4拍内 110→82 BPM）' },
  { label: '[shakuri]', insert: '[shakuri]', title: '上滑起音 (しゃくり)' },
  { label: '[kobushi]', insert: '[kobushi]', title: '民族转音 (こぶし)' },
  { label: '[falloff]', insert: '[falloff]', title: '尾音坠落' },
  { label: '[doit]', insert: '[doit]', title: '尾音上挑' },
  { label: '[tension,growl]', insert: '[tension=0.22,growl=0.2]', title: '声带发紧 + 嘶吼颗粒表现力' },
  { label: '0/0.5 br', insert: '0/0.5 br ', title: '插入 0.5 拍换气休止符' },
  { label: '+', insert: ' + ', title: '延续格（日语多拍汉字/英文多音节）' },
  { label: '-', insert: ' - ', title: '延音转韵 (Melisma)' },
  { label: '|', insert: ' | ', title: '小节分隔线' },
];

function serializeTracksJson(
  tracks: ReturnType<typeof useStudioStore.getState>['singing']['tracks'],
  activeTrack: ReturnType<typeof useStudioStore.getState>['singing']['tracks'][number]
): string {
  if (tracks.length <= 1) {
    return JSON.stringify(activeTrack.score, null, 2);
  }
  const parts: Array<Omit<ChoirPart, 'options'> & { name: string; key: string }> = tracks.map((t) => ({
    name: t.name,
    key: t.key,
    voice: t.voice,
    style: t.style,
    gainDb: t.gainDb,
    pan: t.pan,
    timingJitterMs: t.timingJitterMs,
    pitchDetuneCents: t.pitchDetuneCents,
    vtScaleJitter: t.vtScaleJitter,
    seedOffset: t.seedOffset,
    score: t.score,
  }));
  return JSON.stringify(parts, null, 2);
}

export const SingingSourcePane: React.FC = () => {
  const tracks = useStudioStore((s) => s.singing.tracks);
  const activeTrackId = useStudioStore((s) => s.singing.activeTrackId);
  const sourceFormat = useStudioStore((s) => s.singing.sourceFormat);
  const engineReady = useStudioStore((s) => s.engineReady);

  const patchSinging = useStudioStore((s) => s.patchSinging);
  const updateTrack = useStudioStore((s) => s.updateTrack);
  const pushToast = useStudioStore((s) => s.pushToast);

  const track = tracks.find((t) => t.id === activeTrackId) ?? tracks[0];

  const [dslDraft, setDslDraft] = useState(track?.dsl ?? '');
  const [jsonDraft, setJsonDraft] = useState('');
  const [jsonError, setJsonError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [gtOpen, setGtOpen] = useState(true);
  const [compiling, setCompiling] = useState(false);

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const gutterRef = useRef<HTMLDivElement | null>(null);
  const dslTimerRef = useRef<number | null>(null);
  const jsonTimerRef = useRef<number | null>(null);
  const pendingJsonCommitRef = useRef<(() => void) | null>(null);
  const lastDispatchedDslRef = useRef<string>(track?.dsl ?? '');
  const editingJsonRef = useRef(false);

  // Sync external DSL changes (from visual edits, presets, undo/redo, track switch)
  useEffect(() => {
    if (!track) return;
    if (track.dsl !== lastDispatchedDslRef.current) {
      setDslDraft(track.dsl);
      lastDispatchedDslRef.current = track.dsl;
    }
  }, [track?.id, track?.dsl]);

  // Reset draft immediately when track changes
  useEffect(() => {
    if (!track) return;
    if (jsonTimerRef.current !== null) {
      window.clearTimeout(jsonTimerRef.current);
      jsonTimerRef.current = null;
      pendingJsonCommitRef.current = null;
    }
    setDslDraft(track.dsl);
    lastDispatchedDslRef.current = track.dsl;
    editingJsonRef.current = false;
    setJsonDraft(serializeTracksJson(tracks, track));
    setJsonError(null);
  }, [track?.id]);

  // Sync external score changes into JSON view when not actively editing invalid draft
  useEffect(() => {
    if (!track || sourceFormat !== 'json') return;
    if (!editingJsonRef.current) {
      setJsonDraft(serializeTracksJson(tracks, track));
      setJsonError(null);
    }
  }, [sourceFormat, tracks, track]);

  // Auto-run lightweight alignment compile when opening source pane on an uncompiled track
  useEffect(() => {
    if (!track || !engineReady || track.compiledGt || track.parseError) return;
    void compileTrackGroundTruth(track.id);
  }, [track?.id, engineReady]);

  useEffect(() => {
    return () => {
      if (dslTimerRef.current !== null) {
        window.clearTimeout(dslTimerRef.current);
      }
      if (jsonTimerRef.current !== null) {
        window.clearTimeout(jsonTimerRef.current);
      }
    };
  }, []);

  const currentText = sourceFormat === 'dsl' ? dslDraft : jsonDraft;

  const lineNumbers = useMemo(() => {
    const count = Math.max(1, currentText.split('\n').length);
    return Array.from({ length: count }, (_, i) => i + 1).join('\n');
  }, [currentText]);

  if (!track) return null;

  const scheduleDslParse = (trackId: string, nextDsl: string) => {
    if (dslTimerRef.current !== null) {
      window.clearTimeout(dslTimerRef.current);
    }
    dslTimerRef.current = window.setTimeout(async () => {
      dslTimerRef.current = null;
      lastDispatchedDslRef.current = nextDsl;
      try {
        await parseAndUpdateTrackDsl(trackId, nextDsl);
        if (useStudioStore.getState().engineReady) {
          await compileTrackGroundTruth(trackId);
        }
      } catch {
        // Error banner is handled via track.parseError while preserving existing visual score
      }
    }, 260);
  };

  const flushPendingJsonCommit = () => {
    if (jsonTimerRef.current !== null) {
      window.clearTimeout(jsonTimerRef.current);
      jsonTimerRef.current = null;
    }
    if (pendingJsonCommitRef.current) {
      const fn = pendingJsonCommitRef.current;
      pendingJsonCommitRef.current = null;
      fn();
    }
  };

  const handleTextChange = (val: string) => {
    if (sourceFormat === 'dsl') {
      setDslDraft(val);
      scheduleDslParse(track.id, val);
    } else {
      editingJsonRef.current = true;
      setJsonDraft(val);
      if (jsonTimerRef.current !== null) {
        window.clearTimeout(jsonTimerRef.current);
        jsonTimerRef.current = null;
      }
      pendingJsonCommitRef.current = null;

      try {
        const parsed = JSON.parse(val);
        if (Array.isArray(parsed)) {
          if (parsed.length === 0) {
            setJsonError('ChoirPart[] 数组不能为空，已保留当前可视化乐谱。');
            return;
          }
          for (let i = 0; i < parsed.length; i++) {
            const p = parsed[i];
            if (!p || typeof p !== 'object' || !p.score || !Array.isArray(p.score.notes)) {
              setJsonError(`第 ${i + 1} 个声部缺少合法的 score.notes 数组。`);
              return;
            }
          }
          setJsonError(null);
          const commitFn = () => {
            const state = useStudioStore.getState();
            const curTracks = state.singing.tracks;
            const curActiveId = state.singing.activeTrackId;
            const prevIdx = Math.max(0, curTracks.findIndex((t) => t.id === curActiveId));

            const nextTracks = parsed.map((p, idx) => {
              const existing = curTracks[idx];
              const score = p.score as VocalScore;
              const key = typeof p.key === 'string' && p.key ? p.key : existing?.key ?? 'C4';
              const voice = p.voice ?? score.voice ?? existing?.voice ?? 'female';
              const style = p.style ?? score.style ?? existing?.style ?? 'pop';
              return {
                id: existing?.id ?? `track-json-${idx + 1}`,
                name: typeof p.name === 'string' && p.name ? p.name : existing?.name ?? `声部 ${idx + 1}`,
                colorIndex: existing?.colorIndex ?? idx,
                voice,
                style,
                gainDb: typeof p.gainDb === 'number' ? p.gainDb : existing?.gainDb ?? 0,
                pan: typeof p.pan === 'number' ? p.pan : existing?.pan ?? 0,
                timingJitterMs: typeof p.timingJitterMs === 'number' ? p.timingJitterMs : existing?.timingJitterMs ?? 0,
                pitchDetuneCents: typeof p.pitchDetuneCents === 'number' ? p.pitchDetuneCents : existing?.pitchDetuneCents ?? 0,
                vtScaleJitter: typeof p.vtScaleJitter === 'number' ? p.vtScaleJitter : existing?.vtScaleJitter ?? 0,
                seedOffset: typeof p.seedOffset === 'number' ? p.seedOffset : existing?.seedOffset ?? idx,
                mute: existing?.mute ?? false,
                solo: existing?.solo ?? false,
                visibleGhost: existing?.visibleGhost ?? true,
                voicePrintId: existing?.voicePrintId ?? 'studio',
                clearNoiseFloor: existing?.clearNoiseFloor ?? true,
                key,
                dsl: vocalScoreToDsl(score, { key }),
                score,
                parseError: null,
                compiledGt: null,
              };
            });

            const nextActiveId = nextTracks.some((t) => t.id === curActiveId)
              ? curActiveId
              : (nextTracks[Math.min(prevIdx, nextTracks.length - 1)]?.id ?? nextTracks[0].id);

            useStudioStore.getState().setTracks(nextTracks, nextActiveId, true);
            if (useStudioStore.getState().engineReady) {
              void compileTrackGroundTruth(nextActiveId);
            }
          };
          pendingJsonCommitRef.current = commitFn;
          jsonTimerRef.current = window.setTimeout(() => {
            jsonTimerRef.current = null;
            pendingJsonCommitRef.current = null;
            commitFn();
          }, 260);
        } else if (parsed && typeof parsed === 'object' && Array.isArray(parsed.notes)) {
          const score = parsed as VocalScore;
          const targetTrackId = track.id;
          setJsonError(null);
          const commitFn = () => {
            updateTrack(
              targetTrackId,
              (t) => ({
                ...t,
                voice: score.voice ?? t.voice,
                style: score.style ?? t.style,
                score,
                dsl: vocalScoreToDsl(score, { key: t.key }),
                parseError: null,
                compiledGt: null,
              }),
              true
            );
            if (useStudioStore.getState().engineReady) {
              void compileTrackGroundTruth(targetTrackId);
            }
          };
          pendingJsonCommitRef.current = commitFn;
          jsonTimerRef.current = window.setTimeout(() => {
            jsonTimerRef.current = null;
            pendingJsonCommitRef.current = null;
            commitFn();
          }, 260);
        } else {
          setJsonError('请输入合法的 VocalScore 对象（含 notes 数组）或 ChoirPart[] 数组。');
        }
      } catch (err) {
        setJsonError(err instanceof Error ? err.message : 'JSON 语法解析失败，已保留当前可视化乐谱。');
      }
    }
  };

  const handleInsertSnippet = (snippet: string) => {
    const ta = textareaRef.current;
    if (!ta || sourceFormat !== 'dsl') return;
    const start = ta.selectionStart ?? dslDraft.length;
    const end = ta.selectionEnd ?? dslDraft.length;
    const next = dslDraft.slice(0, start) + snippet + dslDraft.slice(end);
    handleTextChange(next);
    requestAnimationFrame(() => {
      ta.focus();
      const pos = start + snippet.length;
      ta.setSelectionRange(pos, pos);
    });
  };

  const handleCopy = async () => {
    const ok = await copyToClipboard(currentText);
    if (ok) {
      setCopied(true);
      pushToast(`已复制当前 ${sourceFormat === 'dsl' ? 'Slash-DSL' : 'JSON'}`, 'success');
      window.setTimeout(() => setCopied(false), 1600);
    }
  };

  const handleCompileNow = async () => {
    if (!engineReady) return;
    setCompiling(true);
    try {
      if (sourceFormat === 'dsl') {
        lastDispatchedDslRef.current = dslDraft;
        await parseAndUpdateTrackDsl(track.id, dslDraft);
      } else {
        flushPendingJsonCommit();
      }
      await compileTrackGroundTruth(useStudioStore.getState().singing.activeTrackId || track.id);
    } finally {
      setCompiling(false);
    }
  };

  const handleSyncScroll = () => {
    if (textareaRef.current && gutterRef.current) {
      gutterRef.current.scrollTop = textareaRef.current.scrollTop;
    }
  };

  const activeError = sourceFormat === 'dsl' ? track.parseError : jsonError;
  const syllables = track.compiledGt?.syllables ?? [];

  return (
    <div className="source-pane">
      <div className="source-pane-header">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
          <SegmentedControl
            size="sm"
            value={sourceFormat}
            options={FORMAT_OPTIONS}
            onChange={(v) => {
              const fmt = v as 'dsl' | 'json';
              editingJsonRef.current = false;
              patchSinging({ sourceFormat: fmt });
              if (fmt === 'json') {
                setJsonDraft(serializeTracksJson(tracks, track));
                setJsonError(null);
              }
            }}
          />
          <span
            className="sv-muted"
            style={{ fontSize: 11, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}
          >
            {sourceFormat === 'dsl'
              ? track.name
              : tracks.length > 1
                ? `ChoirPart[] (${tracks.length} 轨)`
                : 'VocalScore'}
          </span>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <button
            type="button"
            className="sv-btn sv-btn-sm sv-btn-ghost"
            disabled={!engineReady || compiling}
            title="立即解析并刷新音节对齐预检"
            onClick={handleCompileNow}
          >
            <IconRefresh size={12} className={compiling ? 'sv-spin' : undefined} />
            <span>预检</span>
          </button>
          <button
            type="button"
            className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
            title="复制源码"
            onClick={handleCopy}
          >
            {copied ? <IconCheck size={13} /> : <IconCopy size={13} />}
          </button>
        </div>
      </div>

      {sourceFormat === 'dsl' && (
        <div className="source-pane-snippets" aria-label="DSL 语法快捷插入">
          {DSL_SNIPPETS.map((s) => (
            <button
              key={s.label}
              type="button"
              className="source-snippet-btn"
              title={s.title}
              onClick={() => handleInsertSnippet(s.insert)}
            >
              {s.label}
            </button>
          ))}
        </div>
      )}

      <div className="source-editor-wrap">
        <div ref={gutterRef} className="source-gutter" aria-hidden="true">
          <pre style={{ margin: 0, fontFamily: 'inherit', lineHeight: 'inherit' }}>{lineNumbers}</pre>
        </div>
        <textarea
          ref={textareaRef}
          className="source-textarea"
          spellCheck={false}
          autoCapitalize="off"
          autoCorrect="off"
          value={currentText}
          onChange={(e) => handleTextChange(e.target.value)}
          onBlur={() => {
            if (sourceFormat === 'json') {
              flushPendingJsonCommit();
              if (!jsonError) {
                editingJsonRef.current = false;
              }
            }
          }}
          onScroll={handleSyncScroll}
          placeholder={sourceFormat === 'dsl' ? '输入 Slash-DSL，例如：@bpm 96 @lang zh\nC4/1 你 D4/1 好 E4/2 呀' : ''}
        />
      </div>

      {activeError && (
        <div className="source-error-banner" role="alert">
          <IconWarning size={14} style={{ flexShrink: 0, marginTop: 1 }} />
          <div style={{ minWidth: 0, wordBreak: 'break-word' }}>
            <strong>解析提示（已保留可视化乐谱）：</strong> {activeError}
          </div>
        </div>
      )}

      <div className="source-gt-panel">
        <button
          type="button"
          className="source-gt-toggle"
          onClick={() => setGtOpen((o) => !o)}
        >
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
            {gtOpen ? <IconChevronDown size={13} /> : <IconChevronRight size={13} />}
            <span>编译对齐预检</span>
            <span className="tabular" style={{ fontWeight: 400, color: 'var(--text-tertiary)' }}>
              {syllables.length > 0 ? `${syllables.length} 项 · ${(track.compiledGt?.duration ?? 0).toFixed(2)}s` : '未编译'}
            </span>
          </span>
          <span style={{ fontSize: 10.5, fontWeight: 400, color: 'var(--text-tertiary)' }}>
            核对多拍 + 延续格与音素展开
          </span>
        </button>

        {gtOpen && (
          <div className="source-gt-list">
            {syllables.length === 0 ? (
              <div style={{ fontSize: 11.5, color: 'var(--text-tertiary)', padding: '6px 2px' }}>
                点击上方「预检」或编辑 DSL 后，将展示每个音节的起止秒数、展开音素与基频 Hz。
              </div>
            ) : (
              syllables.map((syl, idx) => (
                <div
                  key={`${syl.index}-${idx}`}
                  className={`source-gt-row${syl.isRest ? ' is-rest' : ''}${syl.isMelisma ? ' is-melisma' : ''}`}
                >
                  <span className="source-gt-time mono">
                    {syl.xmin.toFixed(2)}–{syl.xmax.toFixed(2)}s
                  </span>
                  <span className="source-gt-lyric" title={syl.text}>
                    {syl.isRest ? '𝄽 休止' : syl.isMelisma ? `↳ ${syl.text || '-'}` : syl.text}
                  </span>
                  <span className="source-gt-phonetic mono" title={syl.phonetic}>
                    {syl.phonetic || '—'}
                  </span>
                  <span className="source-gt-hz mono">
                    {syl.isRest || syl.f0Hz <= 0 ? '—' : `${syl.f0Hz.toFixed(1)}Hz`}
                  </span>
                </div>
              ))
            )}
          </div>
        )}
      </div>
    </div>
  );
};
