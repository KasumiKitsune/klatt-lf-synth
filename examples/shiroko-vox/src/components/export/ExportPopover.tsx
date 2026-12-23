import React, { useEffect, useRef, useState } from 'react';
import { IconClose, IconDownload } from '../icons/StudioIcons';
import { FlipToggle, NumberStepper, ParamLabel, SegmentedControl } from '../controls';
import { klattClient } from '../../engine/klattClient';
import { saveBinaryFile, saveTextFile } from '../../platform/desktop';
import { useStudioStore } from '../../store/useStudioStore';
import '../../views/views.css';

function sanitizeBaseName(raw: string): string {
  return (raw || 'shiroko-vox').replace(/[\\/:*?"<>|\s]+/g, '_').replace(/^_+|_+$/g, '') || 'shiroko-vox';
}

export const ExportPopover: React.FC = () => {
  const open = useStudioStore((s) => s.exportPopoverOpen);
  const setOpen = useStudioStore((s) => s.setExportPopoverOpen);
  const audio = useStudioStore((s) => s.audio);
  const projectName = useStudioStore((s) => s.projectName);
  const disclosure = useStudioStore((s) => s.disclosure);
  const pushToast = useStudioStore((s) => s.pushToast);
  const showApi = disclosure !== 'friendly';

  const panelRef = useRef<HTMLDivElement | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);

  // 单声道 / 立体声 WAV
  const [bitDepth, setBitDepth] = useState<16 | 32>(16);
  const [monoDither, setMonoDither] = useState(true);
  const [stereoDither, setStereoDither] = useState(true);

  // Praat TextGrid
  const [syllableTierName, setSyllableTierName] = useState('syllables');
  const [phoneTierName, setPhoneTierName] = useState('phones');
  const [includeEventsTier, setIncludeEventsTier] = useState(true);

  // Audacity TSV
  const [tsvTier, setTsvTier] = useState<'phones' | 'units'>('phones');
  const [tsvIncludeEmpty, setTsvIncludeEmpty] = useState(false);

  // 逐字 LRC & 卡拉 OK ASS
  const [lyricTitle, setLyricTitle] = useState('');
  const [lyricArtist, setLyricArtist] = useState('Shiroko Vox');
  const [enhancedWordTags, setEnhancedWordTags] = useState(true);
  const [assFontSize, setAssFontSize] = useState(44);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (!panelRef.current) return;
      if (panelRef.current.contains(e.target as Node)) return;
      const el = e.target as HTMLElement | null;
      if (el?.closest('[data-popover-trigger="export"], .sv-transport-actions button[aria-expanded="true"]')) return;
      setOpen(false);
    };
    const timer = window.setTimeout(() => {
      window.addEventListener('mousedown', onPointerDown);
    }, 0);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener('mousedown', onPointerDown);
    };
  }, [open, setOpen]);

  if (!open) return null;

  const baseName = sanitizeBaseName(audio?.title || projectName);

  const runExport = async (key: string, fn: () => Promise<boolean>, okMsg: string) => {
    setBusyKey(key);
    try {
      const saved = await fn();
      if (saved) pushToast(okMsg, 'success');
    } catch (err) {
      pushToast(`导出失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    } finally {
      setBusyKey(null);
    }
  };

  const handleExportMonoWav = () => {
    if (!audio) return;
    void runExport(
      'wav-mono',
      async () => {
        const bytes = await klattClient.exportWav(audio.pcmMono, audio.sampleRate, bitDepth, bitDepth === 16 ? monoDither : false);
        return saveBinaryFile(bytes, `${baseName}.wav`, [{ name: 'WAV 音频', extensions: ['wav'] }], 'audio/wav');
      },
      `已导出单声道 ${bitDepth}-bit WAV`
    );
  };

  const handleExportStereoWav = () => {
    if (!audio?.isStereo || !audio.pcmLeft || !audio.pcmRight) return;
    void runExport(
      'wav-stereo',
      async () => {
        const bytes = await klattClient.exportWavStereo(audio.pcmLeft!, audio.pcmRight!, audio.sampleRate, stereoDither);
        return saveBinaryFile(bytes, `${baseName}_stereo.wav`, [{ name: '立体声 WAV 音频', extensions: ['wav'] }], 'audio/wav');
      },
      '已导出立体声母带 WAV'
    );
  };

  const handleExportStem = (stem: NonNullable<typeof audio>['stems'] extends Array<infer U> | undefined ? U : never) => {
    if (!stem) return;
    const stemFile = `${baseName}_${sanitizeBaseName(stem.name)}.wav`;
    void runExport(
      `stem-${stem.trackId}`,
      async () => {
        const bytes = await klattClient.exportWav(stem.pcm, stem.sampleRate, bitDepth, bitDepth === 16 ? monoDither : false);
        return saveBinaryFile(bytes, stemFile, [{ name: 'WAV 分轨音频', extensions: ['wav'] }], 'audio/wav');
      },
      `已导出分轨「${stem.name}」`
    );
  };

  const handleExportTextGrid = () => {
    if (!audio?.groundTruth) return;
    void runExport(
      'textgrid',
      async () => {
        const text = await klattClient.exportAnnotations('textgrid', audio.groundTruth!, {
          syllableTierName: syllableTierName.trim() || 'syllables',
          phoneTierName: phoneTierName.trim() || 'phones',
          includeEventsTier,
        });
        return saveTextFile(text, `${baseName}.TextGrid`, [{ name: 'Praat TextGrid', extensions: ['TextGrid'] }]);
      },
      '已导出 Praat .TextGrid 标注'
    );
  };

  const handleExportTsv = () => {
    if (!audio?.groundTruth) return;
    void runExport(
      'tsv',
      async () => {
        const text = await klattClient.exportAnnotations('tsv', audio.groundTruth!, {
          tier: tsvTier,
          includeEmpty: tsvIncludeEmpty,
        });
        return saveTextFile(text, `${baseName}_${tsvTier}.tsv`, [{ name: 'Audacity TSV 标签', extensions: ['tsv', 'txt'] }], 'text/tab-separated-values;charset=utf-8');
      },
      '已导出 Audacity .tsv 标签'
    );
  };

  const handleExportLrc = () => {
    if (!audio?.groundTruth || !audio.isSingingGt) return;
    void runExport(
      'lrc',
      async () => {
        const text = await klattClient.exportAnnotations('lrc', audio.groundTruth!, {
          title: lyricTitle.trim() || audio.title || projectName,
          artist: lyricArtist.trim() || 'Shiroko Vox',
          enhancedWordTags,
        });
        return saveTextFile(text, `${baseName}.lrc`, [{ name: '逐字歌词 LRC', extensions: ['lrc'] }]);
      },
      '已导出逐字歌词 .lrc'
    );
  };

  const handleExportAss = () => {
    if (!audio?.groundTruth || !audio.isSingingGt) return;
    void runExport(
      'ass',
      async () => {
        const text = await klattClient.exportAnnotations('ass', audio.groundTruth!, {
          title: lyricTitle.trim() || audio.title || projectName,
          fontSize: assFontSize,
        });
        return saveTextFile(text, `${baseName}.ass`, [{ name: '卡拉 OK 字幕 ASS', extensions: ['ass'] }]);
      },
      '已导出卡拉 OK 字幕 .ass'
    );
  };

  return (
    <div
      ref={panelRef}
      className="sv-popover sv-popover--export"
      role="dialog"
      aria-label="导出音频与时间轴标注"
    >
      <div className="sv-popover__head">
        <span className="sv-section-title">导出音频与标注</span>
        <button
          type="button"
          className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
          onClick={() => setOpen(false)}
          aria-label="关闭导出面板"
        >
          <IconClose size={14} />
        </button>
      </div>

      <div className="sv-popover__body">
        {!audio ? (
          <div className="sv-muted" style={{ padding: '18px 8px', textAlign: 'center' }}>
            当前尚未生成音频，请先在任意工坊完成合成后再导出。
          </div>
        ) : (
          <>
            {/* 单声道 WAV */}
            <div className="sv-export-block">
              <div className="sv-export-block__head">
                <span className="sv-export-block__title">单声道 WAV</span>
                <span className="sv-micro-meta">
                  {(audio.sampleRate / 1000).toFixed(1).replace(/\.0$/, '')} kHz · {audio.duration.toFixed(2)}s
                </span>
              </div>
              <SegmentedControl
                size="sm"
                fullWidth
                value={String(bitDepth)}
                options={[
                  { value: '16', label: '16-bit PCM' },
                  { value: '32', label: '32-bit Float' },
                ]}
                onChange={(v) => setBitDepth(v === '32' ? 32 : 16)}
              />
              {bitDepth === 16 && (
                <div className="sv-field-row">
                  <ParamLabel label="TPDF 量化抖动" apiKey="dither" compact />
                  <FlipToggle checked={monoDither} onChange={setMonoDither} size="sm" />
                </div>
              )}
              <button
                type="button"
                className="sv-btn sv-btn-primary sv-btn-sm"
                disabled={busyKey !== null}
                onClick={handleExportMonoWav}
              >
                <IconDownload size={13} />
                <span>{busyKey === 'wav-mono' ? '正在编码…' : '导出单声道 .wav'}</span>
              </button>
            </div>

            {/* 立体声母带 + 合唱分轨 */}
            {audio.isStereo && audio.pcmLeft && audio.pcmRight && (
              <div className="sv-export-block">
                <div className="sv-export-block__head">
                  <span className="sv-export-block__title">立体声 WAV 母带</span>
                  <span className="sv-pill-tag sv-pill-tag--accent">L / R</span>
                </div>
                <div className="sv-field-row">
                  <ParamLabel label="TPDF 量化抖动" apiKey="dither" compact />
                  <FlipToggle checked={stereoDither} onChange={setStereoDither} size="sm" />
                </div>
                <button
                  type="button"
                  className="sv-btn sv-btn-sm"
                  disabled={busyKey !== null}
                  onClick={handleExportStereoWav}
                >
                  <IconDownload size={13} />
                  <span>{busyKey === 'wav-stereo' ? '正在编码…' : '导出立体声母带 .wav'}</span>
                </button>

                {audio.stems && audio.stems.length > 0 && (
                  <div className="sv-stem-list">
                    <span className="sv-drawer-group__label">
                      {showApi ? `声部分轨 Stems (${audio.stems.length})` : `声部分轨 (${audio.stems.length})`}
                    </span>
                    {audio.stems.map((stem) => (
                      <div key={stem.trackId} className="sv-stem-row">
                        <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                          {stem.name}
                        </span>
                        <button
                          type="button"
                          className="sv-btn sv-btn-sm"
                          disabled={busyKey !== null}
                          onClick={() => handleExportStem(stem)}
                        >
                          <IconDownload size={12} />
                          <span>{busyKey === `stem-${stem.trackId}` ? '导出中' : '导出'}</span>
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}

            {/* Praat .TextGrid */}
            {audio.groundTruth && (
              <div className="sv-export-block">
                <div className="sv-export-block__head">
                  <span className="sv-export-block__title">Praat .TextGrid</span>
                  <span className="sv-micro-meta">对齐标注</span>
                </div>
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
                  <div className="sv-field-col" style={{ gap: 3 }}>
                    <ParamLabel label="音节层名" apiKey="syllableTierName" compact />
                    <input
                      type="text"
                      className="sv-input"
                      style={{ height: 26, fontSize: 11.5 }}
                      value={syllableTierName}
                      onChange={(e) => setSyllableTierName(e.target.value)}
                    />
                  </div>
                  <div className="sv-field-col" style={{ gap: 3 }}>
                    <ParamLabel label="音素层名" apiKey="phoneTierName" compact />
                    <input
                      type="text"
                      className="sv-input"
                      style={{ height: 26, fontSize: 11.5 }}
                      value={phoneTierName}
                      onChange={(e) => setPhoneTierName(e.target.value)}
                    />
                  </div>
                </div>
                <div className="sv-field-row">
                  <ParamLabel label="包含声学事件层" apiKey="includeEventsTier" compact />
                  <FlipToggle checked={includeEventsTier} onChange={setIncludeEventsTier} size="sm" />
                </div>
                <button
                  type="button"
                  className="sv-btn sv-btn-sm"
                  disabled={busyKey !== null}
                  onClick={handleExportTextGrid}
                >
                  <IconDownload size={13} />
                  <span>导出 .TextGrid</span>
                </button>
              </div>
            )}

            {/* Audacity .tsv */}
            {audio.groundTruth && (
              <div className="sv-export-block">
                <div className="sv-export-block__head">
                  <span className="sv-export-block__title">Audacity .tsv</span>
                  <span className="sv-micro-meta">制表符标签</span>
                </div>
                <SegmentedControl
                  size="sm"
                  fullWidth
                  value={tsvTier}
                  options={[
                    { value: 'phones', label: showApi ? '音素 (phones)' : '音素层' },
                    { value: 'units', label: showApi ? '音节/词块 (units)' : '音节 / 词块' },
                  ]}
                  onChange={(v) => setTsvTier(v === 'units' ? 'units' : 'phones')}
                />
                <div className="sv-field-row">
                  <ParamLabel label="保留空白间隔" apiKey="includeEmpty" compact />
                  <FlipToggle checked={tsvIncludeEmpty} onChange={setTsvIncludeEmpty} size="sm" />
                </div>
                <button
                  type="button"
                  className="sv-btn sv-btn-sm"
                  disabled={busyKey !== null}
                  onClick={handleExportTsv}
                >
                  <IconDownload size={13} />
                  <span>导出 .tsv</span>
                </button>
              </div>
            )}

            {/* 增强逐字 .lrc & 卡拉 OK .ass */}
            {audio.groundTruth && audio.isSingingGt && (
              <div className="sv-export-block">
                <div className="sv-export-block__head">
                  <span className="sv-export-block__title">歌词与卡拉 OK 字幕</span>
                  <span className="sv-pill-tag sv-pill-tag--safe">.lrc / .ass</span>
                </div>
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
                  <div className="sv-field-col" style={{ gap: 3 }}>
                    <ParamLabel label="曲目标题" apiKey="title" compact />
                    <input
                      type="text"
                      className="sv-input"
                      style={{ height: 26, fontSize: 11.5 }}
                      placeholder={audio.title || projectName}
                      value={lyricTitle}
                      onChange={(e) => setLyricTitle(e.target.value)}
                    />
                  </div>
                  <div className="sv-field-col" style={{ gap: 3 }}>
                    <ParamLabel label="演唱者" apiKey="artist" compact />
                    <input
                      type="text"
                      className="sv-input"
                      style={{ height: 26, fontSize: 11.5 }}
                      value={lyricArtist}
                      onChange={(e) => setLyricArtist(e.target.value)}
                    />
                  </div>
                </div>
                <div className="sv-field-row">
                  <ParamLabel label="增强逐字时间戳" apiKey="enhancedWordTags" compact />
                  <FlipToggle checked={enhancedWordTags} onChange={setEnhancedWordTags} size="sm" />
                </div>
                <div className="sv-field-row">
                  <ParamLabel label="ASS 字号" apiKey="fontSize" compact />
                  <NumberStepper value={assFontSize} min={18} max={96} step={2} onChange={setAssFontSize} />
                </div>
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
                  <button
                    type="button"
                    className="sv-btn sv-btn-sm"
                    disabled={busyKey !== null}
                    onClick={handleExportLrc}
                  >
                    <IconDownload size={12} />
                    <span>导出 .lrc</span>
                  </button>
                  <button
                    type="button"
                    className="sv-btn sv-btn-sm"
                    disabled={busyKey !== null}
                    onClick={handleExportAss}
                  >
                    <IconDownload size={12} />
                    <span>导出 .ass</span>
                  </button>
                </div>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
};

export default ExportPopover;
