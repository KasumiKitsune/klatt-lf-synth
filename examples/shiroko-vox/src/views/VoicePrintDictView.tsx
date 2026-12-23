import React, { useEffect, useMemo, useRef, useState } from 'react';
import type { PhoneticsVoice, VoicePrint } from 'klatt-lf-synth';
import {
  InlineConfirm,
  ParamLabel,
  SegmentedControl,
  StudioSelect,
  TactileDial,
} from '../components/controls';
import {
  IconBook,
  IconCheck,
  IconDownload,
  IconMic,
  IconPlay,
  IconPlus,
  IconRefresh,
  IconSparkle,
  IconStop,
  IconTrash,
  IconUpload,
} from '../components/icons/StudioIcons';
import { VoicePrintCharts } from '../components/visualizers/VoicePrintCharts';
import { audioPlayer } from '../engine/audioPlayer';
import { klattClient } from '../engine/klattClient';
import { synthesizeVoicePrintAudition } from '../engine/synthActions';
import { openBinaryFile, openTextFile, saveTextFile } from '../platform/desktop';
import { useStudioStore } from '../store/useStudioStore';
import type { CustomVoicePrintRecord, JapaneseLexiconRow, VoicePrintAssignment } from '../types/studio';
import { VOICE_LABELS } from '../utils/constants';
import { vocalScoreToDsl } from '../utils/dsl';
import { deserializeVoicePrint, serializeVoicePrint } from '../utils/project';
import './views.css';

type SubSection = 'voiceprint' | 'lexicon';

const STUDIO_ORDER: PhoneticsVoice[] = [
  'female',
  'female_warm',
  'female_bright',
  'male',
  'male_bright',
  'male_deep',
];

const DEFAULT_EXTRACT_PARAMS: CustomVoicePrintRecord['extractParams'] = {
  targetSampleRate: 24000,
  f0MinHz: 75,
  f0MaxHz: 480,
  residualMix: 0.45,
  cavityMix: 0.65,
  flutterCents: 3.5,
  airShelfDb: 0,
};

const TARGET_SR_OPTIONS = [
  { value: '16000', label: '16 kHz' },
  { value: '24000', label: '24 kHz' },
  { value: '44100', label: '44.1 kHz' },
  { value: '48000', label: '48 kHz' },
];

const SAMPLE_LEXICON_ROWS: Array<{ surface: string; kana: string; accent: number | null }> = [
  { surface: '白子', kana: 'シロコ', accent: 1 },
  { surface: '晴嵐', kana: 'セイラン', accent: 0 },
  { surface: '初音ミク', kana: 'ハツネミク', accent: 4 },
];

const makeRowId = () => `lex-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
const makeVpId = () => `vp-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;

function formatRecTime(sec: number): string {
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

function inferVoiceFromVoicePrint(
  studioVoice: PhoneticsVoice | null,
  vp: VoicePrint | null
): PhoneticsVoice | null {
  if (studioVoice) return studioVoice;
  const f0 = vp?.f0MedianHz;
  if (typeof f0 !== 'number' || !Number.isFinite(f0) || f0 < 55 || f0 > 450) {
    return null;
  }
  if (f0 < 92) return 'male_deep';
  if (f0 < 152) return 'male';
  if (f0 < 202) return 'female_warm';
  if (f0 <= 238) return 'female';
  return 'female_bright';
}

export const VoicePrintDictView: React.FC = () => {
  const catalog = useStudioStore((s) => s.catalog);
  const engineReady = useStudioStore((s) => s.engineReady);
  const isSynthesizing = useStudioStore((s) => s.isSynthesizing);
  const customVoicePrints = useStudioStore((s) => s.customVoicePrints);
  const addCustomVoicePrint = useStudioStore((s) => s.addCustomVoicePrint);
  const updateCustomVoicePrint = useStudioStore((s) => s.updateCustomVoicePrint);
  const removeCustomVoicePrint = useStudioStore((s) => s.removeCustomVoicePrint);
  const japaneseLexicon = useStudioStore((s) => s.japaneseLexicon);
  const setJapaneseLexicon = useStudioStore((s) => s.setJapaneseLexicon);
  const japaneseDictLoaded = useStudioStore((s) => s.japaneseDictLoaded);
  const japaneseDictName = useStudioStore((s) => s.japaneseDictName);
  const setJapaneseDictState = useStudioStore((s) => s.setJapaneseDictState);
  const speechVoice = useStudioStore((s) => s.speech.voice);
  const speechVoicePrintId = useStudioStore((s) => s.speech.voicePrintId);
  const ipaVoice = useStudioStore((s) => s.ipa.voice);
  const ipaVoicePrintId = useStudioStore((s) => s.ipa.voicePrintId);
  const patchSpeech = useStudioStore((s) => s.patchSpeech);
  const patchIpa = useStudioStore((s) => s.patchIpa);
  const singing = useStudioStore((s) => s.singing);
  const updateTrack = useStudioStore((s) => s.updateTrack);
  const setTracks = useStudioStore((s) => s.setTracks);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [sub, setSub] = useState<SubSection>('voiceprint');
  const [selectedKey, setSelectedKey] = useState<string>('studio:female_warm');
  const [dragOver, setDragOver] = useState(false);
  const [extractBusy, setExtractBusy] = useState(false);
  const [auditionBusy, setAuditionBusy] = useState(false);

  // 麦克风录音
  const stopMicRef = useRef<(() => Promise<{ pcm: Float32Array; sampleRate: number }>) | null>(null);
  const disclosure = useStudioStore((s) => s.disclosure);
  const showApi = disclosure !== 'friendly';
  const [recording, setRecording] = useState(false);
  const [recSeconds, setRecSeconds] = useState(0);

  // 日语词典
  const [newSurface, setNewSurface] = useState('');
  const [newKana, setNewKana] = useState('');
  const [newAccent, setNewAccent] = useState('');
  const [showBulkImport, setShowBulkImport] = useState(false);
  const [bulkDraft, setBulkDraft] = useState('');
  const [syncBusy, setSyncBusy] = useState(false);
  const [lexiconDirty, setLexiconDirty] = useState(false);
  const [dictBusy, setDictBusy] = useState(false);
  const [jpreprocessActive, setJpreprocessActive] = useState<boolean>(
    Boolean(catalog?.jpreprocessEnabled)
  );

  useEffect(() => {
    if (catalog) setJpreprocessActive(catalog.jpreprocessEnabled);
  }, [catalog]);

  useEffect(() => {
    if (!recording) return;
    const id = window.setInterval(() => setRecSeconds((s) => s + 1), 1000);
    return () => window.clearInterval(id);
  }, [recording]);

  useEffect(() => {
    return () => {
      if (stopMicRef.current) {
        void stopMicRef.current().catch(() => {});
        stopMicRef.current = null;
      }
    };
  }, []);

  const selectedCustom = useMemo(
    () => customVoicePrints.find((r) => r.id === selectedKey) ?? null,
    [customVoicePrints, selectedKey]
  );

  const selectedStudioVoice: PhoneticsVoice | null = selectedKey.startsWith('studio:')
    ? (selectedKey.slice(7) as PhoneticsVoice)
    : null;

  const selectedVoicePrint: VoicePrint | null = useMemo(() => {
    if (selectedCustom) return selectedCustom.data;
    if (selectedStudioVoice && catalog?.studioVoicePrints) {
      return catalog.studioVoicePrints[selectedStudioVoice] ?? null;
    }
    return null;
  }, [selectedCustom, selectedStudioVoice, catalog]);

  const extractFromPcm = async (
    pcm: Float32Array,
    sampleRate: number,
    label: string,
    source: 'wav' | 'mic'
  ) => {
    setExtractBusy(true);
    try {
      const id = makeVpId();
      const params = { ...DEFAULT_EXTRACT_PARAMS };
      const data = await klattClient.extractVoicePrint(pcm, sampleRate, {
        id,
        targetSampleRate: params.targetSampleRate,
        f0MinHz: params.f0MinHz,
        f0MaxHz: params.f0MaxHz,
        residualMix: params.residualMix,
        cavityMix: params.cavityMix,
        flutterCents: params.flutterCents,
        airShelfDb: params.airShelfDb,
      });
      const rec: CustomVoicePrintRecord = {
        id,
        label,
        source,
        createdAt: new Date().toISOString(),
        data,
        extractParams: params,
        rawPcm: pcm,
        rawSampleRate: sampleRate,
      };
      addCustomVoicePrint(rec);
      setSelectedKey(id);
      pushToast(`已提取声纹「${label}」（中位基频 ${Math.round(data.f0MedianHz)} Hz）`, 'success');
    } catch (err) {
      pushToast(`声纹提取失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    } finally {
      setExtractBusy(false);
    }
  };

  const handleImportWavBytes = async (bytes: Uint8Array, filename: string) => {
    if (!engineReady) {
      pushToast('声学引擎尚未就绪，请稍候', 'warn');
      return;
    }
    setExtractBusy(true);
    try {
      const decoded = await klattClient.decodeWav(bytes);
      const label = filename.replace(/\.wav$/i, '') || '参考 WAV 声纹';
      await extractFromPcm(decoded.pcm, decoded.sampleRate, label, 'wav');
    } catch (err) {
      setExtractBusy(false);
      pushToast(`WAV 解码失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    }
  };

  const handlePickWav = async () => {
    const file = await openBinaryFile([{ name: 'WAV 参考音频', extensions: ['wav'] }]);
    if (!file) return;
    await handleImportWavBytes(file.bytes, file.name);
  };

  const handleToggleMic = async () => {
    if (recording && stopMicRef.current) {
      const stopFn = stopMicRef.current;
      stopMicRef.current = null;
      setRecording(false);
      try {
        const captured = await stopFn();
        const label = `麦克风录音 ${new Date().toLocaleTimeString('zh-CN', { hour12: false })}`;
        await extractFromPcm(captured.pcm, captured.sampleRate, label, 'mic');
      } catch (err) {
        pushToast(err instanceof Error ? err.message : String(err), 'error');
      }
      return;
    }

    try {
      const stopFn = await audioPlayer.startMicCapture();
      stopMicRef.current = stopFn;
      setRecSeconds(0);
      setRecording(true);
      pushToast('正在录制参考人声，建议平稳朗读 2–5 秒元音丰富句', 'info');
    } catch (err) {
      pushToast(err instanceof Error ? err.message : String(err), 'error');
    }
  };

  const handleImportJsonContent = (raw: string, filename: string) => {
    try {
      const vp = deserializeVoicePrint(raw);
      const id = makeVpId();
      const rec: CustomVoicePrintRecord = {
        id,
        label: vp.id || filename.replace(/\.json$/i, '') || '导入声纹',
        source: 'json',
        createdAt: new Date().toISOString(),
        data: vp,
        extractParams: {
          ...DEFAULT_EXTRACT_PARAMS,
          targetSampleRate: vp.sampleRate || 24000,
          residualMix: vp.residualMix,
          cavityMix: vp.cavityMix,
          flutterCents: vp.flutterCents,
        },
      };
      addCustomVoicePrint(rec);
      setSelectedKey(id);
      pushToast(`已导入声纹「${rec.label}」`, 'success');
    } catch (err) {
      pushToast(`导入声纹 JSON 失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    }
  };

  const handlePickJson = async () => {
    const file = await openTextFile([{ name: '声纹 JSON', extensions: ['json'] }]);
    if (!file) return;
    handleImportJsonContent(file.content, file.name);
  };

  const handleDropFile = (e: React.DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    setDragOver(false);
    const file = e.dataTransfer?.files?.[0];
    if (!file) return;
    const lower = file.name.toLowerCase();
    if (lower.endsWith('.wav')) {
      void file.arrayBuffer().then((buf) => handleImportWavBytes(new Uint8Array(buf), file.name));
    } else if (lower.endsWith('.json')) {
      void file.text().then((txt) => handleImportJsonContent(txt, file.name));
    } else {
      pushToast('仅支持拖入 .wav 参考音频或 .json 声纹文件', 'warn');
    }
  };

  const handleExportVpJson = async (vp: VoicePrint, label: string) => {
    const safe = label.replace(/[\\/:*?"<>|\s]+/g, '_') || 'voiceprint';
    const content = JSON.stringify(serializeVoicePrint(vp), null, 2);
    const saved = await saveTextFile(
      content,
      `${safe}.voiceprint.json`,
      [{ name: 'Shiroko Vox 声纹 JSON', extensions: ['json'] }],
      'application/json;charset=utf-8'
    );
    if (saved) pushToast(`已导出声纹「${safe}.voiceprint.json」`, 'success');
  };

  const handleReExtract = async () => {
    if (!selectedCustom?.rawPcm || !selectedCustom.rawSampleRate) return;
    setExtractBusy(true);
    try {
      const p = selectedCustom.extractParams;
      const data = await klattClient.extractVoicePrint(
        selectedCustom.rawPcm,
        selectedCustom.rawSampleRate,
        {
          id: selectedCustom.id,
          targetSampleRate: p.targetSampleRate,
          f0MinHz: p.f0MinHz,
          f0MaxHz: p.f0MaxHz,
          residualMix: p.residualMix,
          cavityMix: p.cavityMix,
          flutterCents: p.flutterCents,
          airShelfDb: p.airShelfDb,
        }
      );
      updateCustomVoicePrint(selectedCustom.id, (rec) => ({ ...rec, data }));
      pushToast(`已按新参数重新提取「${selectedCustom.label}」`, 'success');
    } catch (err) {
      pushToast(`重新提取失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    } finally {
      setExtractBusy(false);
    }
  };

  const currentAssignment: VoicePrintAssignment = selectedKey;
  const matchedVoice = inferVoiceFromVoicePrint(selectedStudioVoice, selectedVoicePrint);
  const matchesAssignment = (assigned: VoicePrintAssignment, baseVoice: PhoneticsVoice) =>
    assigned === currentAssignment ||
    (assigned === 'studio' && selectedStudioVoice === baseVoice);
  const speechApplied = Boolean(selectedVoicePrint) && matchesAssignment(speechVoicePrintId, speechVoice);
  const ipaApplied = Boolean(selectedVoicePrint) && matchesAssignment(ipaVoicePrintId, ipaVoice);
  const activeSingingTrack = singing.tracks.find((t) => t.id === singing.activeTrackId);
  const activeTrackApplied =
    Boolean(selectedVoicePrint && activeSingingTrack) &&
    matchesAssignment(activeSingingTrack!.voicePrintId, activeSingingTrack!.voice);
  const allTracksApplied =
    Boolean(selectedVoicePrint && singing.tracks.length > 0) &&
    singing.tracks.every((t) => matchesAssignment(t.voicePrintId, t.voice));
  const currentLabel = selectedCustom
    ? selectedCustom.label
    : selectedStudioVoice
      ? `棚录 · ${VOICE_LABELS[selectedStudioVoice].zh}`
      : '';

  const handleAuditionVoicePrint = async () => {
    if (!engineReady || isSynthesizing || auditionBusy || !selectedVoicePrint) return;
    setAuditionBusy(true);
    try {
      await synthesizeVoicePrintAudition(currentAssignment);
    } finally {
      setAuditionBusy(false);
    }
  };

  // 日语词典同步与编辑
  const syncRows = async (rows: JapaneseLexiconRow[], silent = false) => {
    setJapaneseLexicon(rows);
    if (!engineReady) return;
    setSyncBusy(true);
    try {
      await klattClient.syncJapaneseLexicon(rows);
      setLexiconDirty(false);
      if (!silent) {
        const validCount = rows.filter((r) => r.surface.trim() && r.kana.trim()).length;
        pushToast(`已同步 ${validCount} 条日语自定义读音到合成引擎`, 'success');
      }
    } catch (err) {
      pushToast(`同步词典失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    } finally {
      setSyncBusy(false);
    }
  };

  const handleAddLexRow = () => {
    const surface = newSurface.trim();
    const kana = newKana.trim();
    if (!surface || !kana) {
      pushToast('请填写表层形与假名读音', 'warn');
      return;
    }
    const accentParsed = newAccent.trim() === '' ? null : Number.parseInt(newAccent.trim(), 10);
    const row: JapaneseLexiconRow = {
      id: makeRowId(),
      surface,
      kana,
      accent: accentParsed !== null && Number.isFinite(accentParsed) ? accentParsed : null,
    };
    const next = [...japaneseLexicon.filter((r) => r.surface !== surface), row];
    setNewSurface('');
    setNewKana('');
    setNewAccent('');
    void syncRows(next);
  };

  const handleBulkParse = () => {
    const raw = bulkDraft.trim();
    if (!raw) return;
    const parsed: JapaneseLexiconRow[] = [];
    try {
      if (raw.startsWith('{') || raw.startsWith('[')) {
        const obj = JSON.parse(raw) as unknown;
        if (Array.isArray(obj)) {
          for (const item of obj) {
            if (item && typeof item === 'object') {
              const rec = item as Record<string, unknown>;
              const surface = String(rec.surface ?? '').trim();
              const kana = String(rec.kana ?? '').trim();
              const acc = rec.accent === null || rec.accent === undefined || rec.accent === '' ? null : Number(rec.accent);
              if (surface && kana) {
                parsed.push({
                  id: makeRowId(),
                  surface,
                  kana,
                  accent: acc !== null && Number.isFinite(acc) ? Math.trunc(acc) : null,
                });
              }
            }
          }
        } else if (obj && typeof obj === 'object') {
          for (const [surface, val] of Object.entries(obj as Record<string, unknown>)) {
            if (typeof val === 'string' && surface.trim() && val.trim()) {
              parsed.push({ id: makeRowId(), surface: surface.trim(), kana: val.trim(), accent: null });
            } else if (val && typeof val === 'object') {
              const rec = val as Record<string, unknown>;
              const kana = String(rec.kana ?? '').trim();
              const acc = rec.accent === null || rec.accent === undefined || rec.accent === '' ? null : Number(rec.accent);
              if (surface.trim() && kana) {
                parsed.push({
                  id: makeRowId(),
                  surface: surface.trim(),
                  kana,
                  accent: acc !== null && Number.isFinite(acc) ? Math.trunc(acc) : null,
                });
              }
            }
          }
        }
      } else {
        for (const line of raw.split(/\r?\n/)) {
          const trimmed = line.trim();
          if (!trimmed || trimmed.startsWith('#')) continue;
          const parts = trimmed.split(/[\t,]+/).map((s) => s.trim());
          if (parts.length >= 2 && parts[0] && parts[1]) {
            const acc = parts[2] !== undefined && parts[2] !== '' ? Number.parseInt(parts[2], 10) : null;
            parsed.push({
              id: makeRowId(),
              surface: parts[0],
              kana: parts[1],
              accent: acc !== null && Number.isFinite(acc) ? acc : null,
            });
          }
        }
      }
      if (parsed.length === 0) {
        pushToast('未解析到有效词条，请检查 TSV 或 JSON 格式', 'warn');
        return;
      }
      const map = new Map<string, JapaneseLexiconRow>();
      for (const r of japaneseLexicon) map.set(r.surface, r);
      for (const r of parsed) map.set(r.surface, r);
      const merged = Array.from(map.values());
      setBulkDraft('');
      setShowBulkImport(false);
      void syncRows(merged);
    } catch (err) {
      pushToast(`批量解析失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    }
  };

  const handleLoadExternalDict = async () => {
    const file = await openBinaryFile([
      { name: '日语词典二进制文件', extensions: ['bin', 'dic', 'dat', 'zst', 'tar', 'gz'] },
    ]);
    if (!file) return;
    setDictBusy(true);
    try {
      const res = await klattClient.loadJapaneseDict(file.bytes);
      setJapaneseDictState(res.hasDict, file.name);
      setJpreprocessActive(res.jpreprocessEnabled);
      pushToast(`已加载外部日语词典「${file.name}」`, 'success');
    } catch (err) {
      pushToast(`加载词典失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    } finally {
      setDictBusy(false);
    }
  };

  const handleClearExternalDict = async () => {
    setDictBusy(true);
    try {
      const res = await klattClient.clearJapaneseDict();
      setJapaneseDictState(res.hasDict, null);
      setJpreprocessActive(res.jpreprocessEnabled);
      pushToast('已清除外部日语词典', 'success');
    } catch (err) {
      pushToast(`清除失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    } finally {
      setDictBusy(false);
    }
  };

  return (
    <div className="sv-view-shell">
      <div className="sv-view-scroll">
        <div className="vp-stage">
          {/* 顶部子切换 */}
          <div className="vp-subbar">
            <SegmentedControl
              value={sub}
              options={[
                { value: 'voiceprint', label: `声纹工坊 (${STUDIO_ORDER.length + customVoicePrints.length})` },
                { value: 'lexicon', label: `日语自定义词典 (${japaneseLexicon.length})` },
              ]}
              onChange={(v) => setSub(v)}
            />

            {sub === 'voiceprint' ? (
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                <button
                  type="button"
                  className="sv-btn sv-btn-sm"
                  disabled={!engineReady || extractBusy || recording}
                  onClick={() => void handlePickWav()}
                >
                  <IconUpload size={13} />
                  <span>{extractBusy ? '提取中…' : '导入参考 WAV'}</span>
                </button>
                <button
                  type="button"
                  className={`sv-btn sv-btn-sm ${recording ? 'sv-btn-danger' : ''}`}
                  disabled={!engineReady || extractBusy}
                  onClick={() => void handleToggleMic()}
                >
                  {recording ? (
                    <>
                      <span className="vp-rec-dot" />
                      <IconStop size={12} />
                      <span className="mono tabular">停止并提取 {formatRecTime(recSeconds)}</span>
                    </>
                  ) : (
                    <>
                      <IconMic size={13} />
                      <span>麦克风录制</span>
                    </>
                  )}
                </button>
                <button
                  type="button"
                  className="sv-btn sv-btn-sm"
                  disabled={recording}
                  onClick={() => void handlePickJson()}
                >
                  <IconPlus size={13} />
                  <span>导入 .json</span>
                </button>
              </div>
            ) : (
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                <span className={`sv-pill-tag ${jpreprocessActive ? 'sv-pill-tag--safe' : ''}`}>
                  {showApi ? 'jpreprocess: ' : '日语分词引擎：'}
                  {jpreprocessActive ? '已启用' : '未启用'}
                </span>
                <span className={`sv-pill-tag ${japaneseDictLoaded ? 'sv-pill-tag--accent' : ''}`}>
                  外部词库：{japaneseDictLoaded ? japaneseDictName || '已加载' : '未加载'}
                </span>
              </div>
            )}
          </div>

          {/* ---------- 子工坊 A：声纹工坊 ---------- */}
          {sub === 'voiceprint' && (
            <div
              className={`vp-dropzone ${dragOver ? 'vp-dropzone--over' : ''}`}
              style={{ borderColor: dragOver ? undefined : 'transparent', padding: dragOver ? 6 : 0 }}
              onDragOver={(e) => {
                e.preventDefault();
                e.stopPropagation();
                setDragOver(true);
              }}
              onDragLeave={() => setDragOver(false)}
              onDrop={handleDropFile}
            >
              <div className="vp-split">
                {/* 左侧列表 */}
                <div className="vp-list-card">
                  <div className="vp-list-section-label">内置棚录声纹（6 组）</div>
                  <div className="vp-list-rows">
                    {STUDIO_ORDER.map((v) => {
                      const key = `studio:${v}`;
                      const vp = catalog?.studioVoicePrints?.[v];
                      const active = selectedKey === key;
                      return (
                        <button
                          key={key}
                          type="button"
                          className={`vp-list-item ${active ? 'vp-list-item--active' : ''}`}
                          onClick={() => setSelectedKey(key)}
                        >
                          <div className="vp-list-item__info">
                            <span className="vp-list-item__title">{VOICE_LABELS[v].zh}</span>
                            <span className="vp-list-item__sub">
                              {showApi ? v : VOICE_LABELS[v].timbre}
                              {vp ? ` · ${Math.round(vp.f0MedianHz)} Hz` : ''}
                            </span>
                          </div>
                          <span className="sv-pill-tag">棚录</span>
                        </button>
                      );
                    })}
                  </div>

                  <div className="sv-divider" />

                  <div className="vp-list-section-label">
                    自定义声纹（{customVoicePrints.length}）
                  </div>
                  {customVoicePrints.length === 0 ? (
                    <div className="sv-muted vp-empty-drop">
                      将 <span className="mono">.wav</span> 或 <span className="mono">.json</span>{' '}
                      拖放到此处，或点击上方导入 / 麦克风录制提取专属声纹
                    </div>
                  ) : (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                      {customVoicePrints.map((rec) => {
                        const active = selectedKey === rec.id;
                        const srcTag = rec.source === 'mic' ? '录音' : rec.source === 'wav' ? 'WAV' : 'JSON';
                        return (
                          <div
                            key={rec.id}
                            className={`vp-list-item ${active ? 'vp-list-item--active' : ''}`}
                            onClick={() => setSelectedKey(rec.id)}
                          >
                            <div className="vp-list-item__info">
                              <span className="vp-list-item__title">{rec.label}</span>
                              <span className="vp-list-item__sub">
                                {srcTag} · {Math.round(rec.data.f0MedianHz)} Hz
                              </span>
                            </div>
                            <div
                              style={{ display: 'flex', alignItems: 'center', gap: 2, flexShrink: 0 }}
                              onClick={(e) => e.stopPropagation()}
                            >
                              <button
                                type="button"
                                className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                                title="导出 .json 声纹"
                                onClick={() => void handleExportVpJson(rec.data, rec.label)}
                              >
                                <IconDownload size={12} />
                              </button>
                              <InlineConfirm
                                confirmLabel="删"
                                title="删除此自定义声纹"
                                icon={<IconTrash size={12} />}
                                onConfirm={() => {
                                  removeCustomVoicePrint(rec.id);
                                  if (selectedKey === rec.id) setSelectedKey('studio:female_warm');
                                  pushToast(`已删除声纹「${rec.label}」`, 'info');
                                }}
                              />
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>

                {/* 右侧详情与诊断图 */}
                <div className="vp-detail-card">
                  <div className="sv-field-row">
                    {selectedCustom ? (
                      <input
                        type="text"
                        className="sv-input"
                        style={{ maxWidth: 280, fontWeight: 600 }}
                        value={selectedCustom.label}
                        onChange={(e) =>
                          updateCustomVoicePrint(selectedCustom.id, (r) => ({
                            ...r,
                            label: e.target.value,
                          }))
                        }
                      />
                    ) : (
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <span style={{ fontSize: 15, fontWeight: 600 }}>{currentLabel}</span>
                        <span className="sv-pill-tag sv-pill-tag--accent">内置棚录基底</span>
                      </div>
                    )}
                    {selectedVoicePrint && (
                      <button
                        type="button"
                        className="sv-btn sv-btn-sm"
                        onClick={() => void handleExportVpJson(selectedVoicePrint, currentLabel)}
                      >
                        <IconDownload size={12} />
                        <span>导出 .json</span>
                      </button>
                    )}
                  </div>

                  {selectedVoicePrint && (
                    <div className="vp-stat-strip">
                      <div className="vp-stat">
                        <span className="vp-stat__k">{showApi ? '中位基频 f0MedianHz' : '中位基频'}</span>
                        <span className="vp-stat__v tabular">
                          {selectedVoicePrint.f0MedianHz.toFixed(1)} Hz
                        </span>
                      </div>
                      <div className="vp-stat">
                        <span className="vp-stat__k">{showApi ? '采样率 sampleRate' : '采样率'}</span>
                        <span className="vp-stat__v tabular">
                          {selectedVoicePrint.sampleRate} Hz
                        </span>
                      </div>
                      <div className="vp-stat">
                        <span className="vp-stat__k">残差 / 腔体混合</span>
                        <span className="vp-stat__v tabular">
                          {Math.round(selectedVoicePrint.residualMix * 100)}% /{' '}
                          {Math.round(selectedVoicePrint.cavityMix * 100)}%
                        </span>
                      </div>
                      <div className="vp-stat">
                        <span className="vp-stat__k">{showApi ? '声纹标识 id' : '声纹名称'}</span>
                        <span
                          className="vp-stat__v selectable"
                          title={selectedVoicePrint.id}
                          style={{ fontSize: 12, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}
                        >
                          {showApi ? selectedVoicePrint.id : currentLabel}
                        </span>
                      </div>
                    </div>
                  )}

                  <VoicePrintCharts voicePrint={selectedVoicePrint} />

                  {/* 含原始 PCM 的自定义声纹支持 7 项提取参数重提取 */}
                  {selectedCustom?.rawPcm && (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                      <div className="sv-field-row">
                        <span className="sv-section-title">提取参数微调（7 项）</span>
                        <button
                          type="button"
                          className="sv-btn sv-btn-sm sv-btn-primary"
                          disabled={extractBusy}
                          onClick={() => void handleReExtract()}
                        >
                          <IconRefresh size={12} />
                          <span>{extractBusy ? '重新提取中…' : '重新提取'}</span>
                        </button>
                      </div>
                      <div className="vp-extract-grid">
                        <div className="sv-field-col" style={{ width: '100%', justifyContent: 'center' }}>
                          <ParamLabel label="目标采样率" apiKey="targetSampleRate" compact />
                          <StudioSelect
                            size="sm"
                            value={String(selectedCustom.extractParams.targetSampleRate)}
                            options={TARGET_SR_OPTIONS}
                            onChange={(v) =>
                              updateCustomVoicePrint(selectedCustom.id, (r) => ({
                                ...r,
                                extractParams: { ...r.extractParams, targetSampleRate: Number(v) },
                              }))
                            }
                          />
                        </div>
                        <TactileDial
                          size="sm"
                          label="最低基频"
                          apiKey="f0MinHz"
                          value={selectedCustom.extractParams.f0MinHz}
                          min={50}
                          max={240}
                          step={5}
                          defaultValue={75}
                          unit="Hz"
                          onChange={(v) =>
                            updateCustomVoicePrint(selectedCustom.id, (r) => ({
                              ...r,
                              extractParams: { ...r.extractParams, f0MinHz: Math.round(v) },
                            }))
                          }
                        />
                        <TactileDial
                          size="sm"
                          label="最高基频"
                          apiKey="f0MaxHz"
                          value={selectedCustom.extractParams.f0MaxHz}
                          min={200}
                          max={780}
                          step={5}
                          defaultValue={480}
                          unit="Hz"
                          onChange={(v) =>
                            updateCustomVoicePrint(selectedCustom.id, (r) => ({
                              ...r,
                              extractParams: { ...r.extractParams, f0MaxHz: Math.round(v) },
                            }))
                          }
                        />
                        <TactileDial
                          size="sm"
                          label="残差混合"
                          apiKey="residualMix"
                          value={selectedCustom.extractParams.residualMix}
                          min={0}
                          max={1}
                          step={0.01}
                          defaultValue={0.45}
                          onChange={(v) => {
                            const val = Number(v.toFixed(2));
                            updateCustomVoicePrint(selectedCustom.id, (r) => ({
                              ...r,
                              data: { ...r.data, residualMix: val },
                              extractParams: { ...r.extractParams, residualMix: val },
                            }));
                          }}
                        />
                        <TactileDial
                          size="sm"
                          label="腔体着色"
                          apiKey="cavityMix"
                          value={selectedCustom.extractParams.cavityMix}
                          min={0}
                          max={1}
                          step={0.01}
                          defaultValue={0.65}
                          onChange={(v) => {
                            const val = Number(v.toFixed(2));
                            updateCustomVoicePrint(selectedCustom.id, (r) => ({
                              ...r,
                              data: { ...r.data, cavityMix: val },
                              extractParams: { ...r.extractParams, cavityMix: val },
                            }));
                          }}
                        />
                        <TactileDial
                          size="sm"
                          label="微颤扰动"
                          apiKey="flutterCents"
                          value={selectedCustom.extractParams.flutterCents}
                          min={0}
                          max={15}
                          step={0.1}
                          defaultValue={3.5}
                          unit="c"
                          onChange={(v) => {
                            const val = Number(v.toFixed(1));
                            updateCustomVoicePrint(selectedCustom.id, (r) => ({
                              ...r,
                              data: { ...r.data, flutterCents: val },
                              extractParams: { ...r.extractParams, flutterCents: val },
                            }));
                          }}
                        />
                        <TactileDial
                          size="sm"
                          label="空气感搁架"
                          apiKey="airShelfDb"
                          value={selectedCustom.extractParams.airShelfDb}
                          min={-8}
                          max={8}
                          step={0.2}
                          defaultValue={0}
                          unit="dB"
                          bipolar
                          onChange={(v) =>
                            updateCustomVoicePrint(selectedCustom.id, (r) => ({
                              ...r,
                              extractParams: { ...r.extractParams, airShelfDb: Number(v.toFixed(1)) },
                            }))
                          }
                        />
                      </div>
                    </div>
                  )}

                  {/* 一键应用区 */}
                  <div className="vp-apply-bar">
                    <button
                      type="button"
                      className="sv-btn sv-btn-primary sv-btn-sm"
                      disabled={!engineReady || isSynthesizing || auditionBusy || !selectedVoicePrint}
                      onClick={() => void handleAuditionVoicePrint()}
                    >
                      <IconPlay size={12} />
                      <span>{auditionBusy ? '试听合成中…' : '试听此声纹'}</span>
                    </button>
                    <button
                      type="button"
                      className={`sv-btn sv-btn-sm${speechApplied ? ' vp-btn-applied' : ''}`}
                      disabled={!selectedVoicePrint}
                      onClick={() => {
                        patchSpeech(
                          {
                            voicePrintId: currentAssignment,
                            ...(matchedVoice ? { voice: matchedVoice } : {}),
                          },
                          true
                        );
                        pushToast(`已将「${currentLabel}」应用到朗读工坊`, 'success');
                      }}
                    >
                      {speechApplied && <IconCheck size={12} />}
                      <span>应用到朗读</span>
                    </button>
                    <button
                      type="button"
                      className={`sv-btn sv-btn-sm${ipaApplied ? ' vp-btn-applied' : ''}`}
                      disabled={!selectedVoicePrint}
                      onClick={() => {
                        patchIpa(
                          {
                            voicePrintId: currentAssignment,
                            ...(matchedVoice ? { voice: matchedVoice } : {}),
                          },
                          true
                        );
                        pushToast(`已将「${currentLabel}」应用到音标工坊`, 'success');
                      }}
                    >
                      {ipaApplied && <IconCheck size={12} />}
                      <span>应用到音标</span>
                    </button>
                    <button
                      type="button"
                      className={`sv-btn sv-btn-sm${activeTrackApplied ? ' vp-btn-applied' : ''}`}
                      disabled={!selectedVoicePrint}
                      onClick={() => {
                        updateTrack(
                          singing.activeTrackId,
                          (t) => {
                            if (!matchedVoice) return { ...t, voicePrintId: currentAssignment };
                            const nextScore = { ...t.score, voice: matchedVoice };
                            return {
                              ...t,
                              voicePrintId: currentAssignment,
                              voice: matchedVoice,
                              score: nextScore,
                              dsl: vocalScoreToDsl(nextScore, { key: t.key }),
                              parseError: null,
                            };
                          },
                          true
                        );
                        pushToast(`已将「${currentLabel}」应用到当前歌唱声部`, 'success');
                      }}
                    >
                      {activeTrackApplied && <IconCheck size={12} />}
                      <span>应用到当前歌唱声部</span>
                    </button>
                    <button
                      type="button"
                      className={`sv-btn sv-btn-sm${allTracksApplied ? ' vp-btn-applied' : ''}`}
                      disabled={!selectedVoicePrint}
                      onClick={() => {
                        setTracks(
                          singing.tracks.map((t) => {
                            if (!matchedVoice) return { ...t, voicePrintId: currentAssignment };
                            const nextScore = { ...t.score, voice: matchedVoice };
                            return {
                              ...t,
                              voicePrintId: currentAssignment,
                              voice: matchedVoice,
                              score: nextScore,
                              dsl: vocalScoreToDsl(nextScore, { key: t.key }),
                              parseError: null,
                            };
                          }),
                          singing.activeTrackId,
                          true
                        );
                        pushToast(
                          `已将「${currentLabel}」应用到全部 ${singing.tracks.length} 个合唱声部`,
                          'success'
                        );
                      }}
                    >
                      {allTracksApplied && <IconCheck size={12} />}
                      <span>应用到所有合唱声部</span>
                    </button>
                  </div>
                </div>
              </div>
            </div>
          )}

          {/* ---------- 子工坊 B：日语词典与外部词库 ---------- */}
          {sub === 'lexicon' && (
            <div className="dict-grid">
              <section className="vp-detail-card">
                <div className="sv-field-row" style={{ flexWrap: 'wrap' }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 7, flexWrap: 'wrap' }}>
                    <IconBook size={15} />
                    <span className="sv-section-title">
                      日语自定义读音表（{japaneseLexicon.length} 条）
                    </span>
                    {lexiconDirty && (
                      <span className="sv-pill-tag sv-pill-tag--warn">未同步更改</span>
                    )}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                    <button
                      type="button"
                      className="sv-btn sv-btn-sm"
                      onClick={() => {
                        const existing = new Set(japaneseLexicon.map((r) => r.surface));
                        const added = SAMPLE_LEXICON_ROWS.filter((s) => !existing.has(s.surface)).map(
                          (s) => ({ id: makeRowId(), ...s })
                        );
                        if (added.length === 0) {
                          pushToast('示例词条已在词表中', 'info');
                          return;
                        }
                        void syncRows([...japaneseLexicon, ...added]);
                      }}
                    >
                      <IconSparkle size={12} />
                      <span>填入 3 条示例</span>
                    </button>
                    <button
                      type="button"
                      className={`sv-btn sv-btn-sm ${showBulkImport ? 'sv-btn-active' : ''}`}
                      onClick={() => setShowBulkImport((v) => !v)}
                    >
                      <span>批量粘贴 TSV / JSON</span>
                    </button>
                    <button
                      type="button"
                      className={`sv-btn sv-btn-sm ${lexiconDirty ? 'sv-btn-primary' : ''}`}
                      disabled={!engineReady || syncBusy}
                      title={
                        lexiconDirty
                          ? '有未同步的表格修改，点击同步到合成引擎'
                          : '将当前自定义词表同步到合成引擎'
                      }
                      onClick={() => void syncRows(japaneseLexicon)}
                    >
                      <IconRefresh size={12} />
                      <span>{syncBusy ? '同步中…' : '同步到合成引擎'}</span>
                    </button>
                    {japaneseLexicon.length > 0 && (
                      <InlineConfirm
                        label="清空"
                        confirmLabel="确认清空"
                        icon={<IconTrash size={12} />}
                        onConfirm={() => void syncRows([])}
                      />
                    )}
                  </div>
                </div>

                {/* 内联新增行 */}
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 96px auto', gap: 8 }}>
                  <input
                    type="text"
                    className="sv-input"
                    placeholder={showApi ? '表层形 surface（如 白子）' : '原文写法（如 白子）'}
                    value={newSurface}
                    onChange={(e) => setNewSurface(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') handleAddLexRow();
                    }}
                  />
                  <input
                    type="text"
                    className="sv-input"
                    placeholder={showApi ? '假名读音 kana（如 シロコ）' : '假名读音（如 シロコ）'}
                    value={newKana}
                    onChange={(e) => setNewKana(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') handleAddLexRow();
                    }}
                  />
                  <input
                    type="number"
                    className="sv-input mono"
                    placeholder="音调核"
                    min={0}
                    max={20}
                    step={1}
                    value={newAccent}
                    onChange={(e) => setNewAccent(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') handleAddLexRow();
                    }}
                  />
                  <button type="button" className="sv-btn" onClick={handleAddLexRow}>
                    <IconPlus size={13} />
                    <span>添加</span>
                  </button>
                </div>

                {/* 批量粘贴导入区 */}
                {showBulkImport && (
                  <div
                    style={{
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 8,
                      padding: 10,
                      borderRadius: 'var(--radius-sm)',
                      background: 'var(--bg-canvas)',
                      border: '1px solid var(--border-subtle)',
                    }}
                  >
                    <span className="sv-muted" style={{ fontSize: 11.5 }}>
                      每行输入 <span className="mono">表层形[Tab]假名[Tab]可选音调核</span>，或粘贴 JSON 对象/数组：
                    </span>
                    <textarea
                      className="sv-textarea mono"
                      style={{ minHeight: 88, fontSize: 12 }}
                      placeholder={'白子\tシロコ\t1\n晴嵐\tセイラン\t0'}
                      value={bulkDraft}
                      onChange={(e) => setBulkDraft(e.target.value)}
                    />
                    <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 6 }}>
                      <button
                        type="button"
                        className="sv-btn sv-btn-sm"
                        onClick={() => setShowBulkImport(false)}
                      >
                        取消
                      </button>
                      <button
                        type="button"
                        className="sv-btn sv-btn-primary sv-btn-sm"
                        onClick={handleBulkParse}
                      >
                        解析并合并同步
                      </button>
                    </div>
                  </div>
                )}

                <div className="sv-table-wrap">
                  <table className="sv-table">
                    <thead>
                      <tr>
                        <th>{showApi ? '表层形 surface' : '原文写法'}</th>
                        <th>{showApi ? '假名读音 kana' : '假名读音'}</th>
                        <th style={{ width: 110 }}>{showApi ? '音调核 accent' : '音调核'}</th>
                        <th style={{ width: 46 }} />
                      </tr>
                    </thead>
                    <tbody>
                      {japaneseLexicon.map((row) => (
                        <tr key={row.id}>
                          <td>
                            <input
                              type="text"
                              className="sv-table-input"
                              value={row.surface}
                              onChange={(e) => {
                                setLexiconDirty(true);
                                setJapaneseLexicon(
                                  japaneseLexicon.map((r) =>
                                    r.id === row.id ? { ...r, surface: e.target.value } : r
                                  )
                                );
                              }}
                            />
                          </td>
                          <td>
                            <input
                              type="text"
                              className="sv-table-input"
                              value={row.kana}
                              onChange={(e) => {
                                setLexiconDirty(true);
                                setJapaneseLexicon(
                                  japaneseLexicon.map((r) =>
                                    r.id === row.id ? { ...r, kana: e.target.value } : r
                                  )
                                );
                              }}
                            />
                          </td>
                          <td>
                            <input
                              type="number"
                              className="sv-table-input mono"
                              min={0}
                              max={20}
                              step={1}
                              placeholder="自动"
                              value={row.accent ?? ''}
                              onChange={(e) => {
                                const raw = e.target.value.trim();
                                const parsed = raw === '' ? null : Number.parseInt(raw, 10);
                                setLexiconDirty(true);
                                setJapaneseLexicon(
                                  japaneseLexicon.map((r) =>
                                    r.id === row.id
                                      ? {
                                          ...r,
                                          accent:
                                            parsed !== null && Number.isFinite(parsed)
                                              ? parsed
                                              : null,
                                        }
                                      : r
                                  )
                                );
                              }}
                            />
                          </td>
                          <td>
                            <button
                              type="button"
                              className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                              title="删除词条"
                              onClick={() =>
                                void syncRows(japaneseLexicon.filter((r) => r.id !== row.id), true)
                              }
                            >
                              <IconTrash size={12} />
                            </button>
                          </td>
                        </tr>
                      ))}
                      {japaneseLexicon.length === 0 && (
                        <tr>
                          <td colSpan={4} className="sv-muted" style={{ textAlign: 'center', padding: 20 }}>
                            暂无自定义词条，可上方添加或点击「填入 3 条示例」。编辑单元格后点击「同步到合成引擎」生效。
                          </td>
                        </tr>
                      )}
                    </tbody>
                  </table>
                </div>
              </section>

              {/* 外部日语词典二进制卡 */}
              <aside className="vp-detail-card">
                <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <span className="sv-section-title">外部日语系统词典</span>
                  <span className="sv-muted" style={{ fontSize: 11.5, lineHeight: 1.55 }}>
                    支持载入本地二进制词典包供引擎进行更完整的日语汉字分词与重音核推定。
                  </span>
                </div>

                <div className="vp-stat">
                  <span className="vp-stat__k">当前加载状态</span>
                  <span className="vp-stat__v" style={{ fontSize: 12.5 }}>
                    {japaneseDictLoaded ? japaneseDictName || '已载入词典字节' : '未加载外部词典'}
                  </span>
                </div>

                <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <button
                    type="button"
                    className="sv-btn sv-btn-primary"
                    disabled={!engineReady || dictBusy}
                    onClick={() => void handleLoadExternalDict()}
                  >
                    <IconUpload size={13} />
                    <span>{dictBusy ? '正在载入…' : '选择外部词典文件'}</span>
                  </button>
                  {japaneseDictLoaded && (
                    <InlineConfirm
                      label="清除已加载词典"
                      confirmLabel="确认清除"
                      icon={<IconTrash size={12} />}
                      disabled={dictBusy}
                      onConfirm={() => void handleClearExternalDict()}
                    />
                  )}
                </div>
              </aside>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

export default VoicePrintDictView;
