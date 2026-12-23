import React, { useEffect, useMemo, useState } from 'react';
import type {
  IpaInputFormat,
  MultilingualStructuredInput,
  PhoneticsLanguage,
  PhoneticsVoice,
  ToneDiacriticMode,
  ToneNumberMode,
} from 'klatt-lf-synth';
import {
  FlipToggle,
  InlineConfirm,
  MiniLatch,
  NumberStepper,
  ParamLabel,
  PillFader,
  SegmentedControl,
  StudioSelect,
  TactileDial,
} from '../components/controls';
import {
  IconCheck,
  IconChevronDown,
  IconChevronRight,
  IconClose,
  IconCopy,
  IconPlay,
  IconRefresh,
  IconSendToLab,
  IconSliders,
  IconWaveform,
} from '../components/icons/StudioIcons';
import { AcousticCanvas } from '../components/visualizers/AcousticCanvas';
import { klattClient } from '../engine/klattClient';
import { synthesizeTab } from '../engine/synthActions';
import { copyToClipboard, isMacPlatform } from '../platform/desktop';
import { INITIAL_SPEECH, useStudioStore } from '../store/useStudioStore';
import type { RuntimeConcaveCircumflexMode, RuntimeIpaSandhiMode } from '../types/studio';
import { DEFAULT_PRINCIPLES, PRINCIPLES_META, VOICE_LABELS } from '../utils/constants';
import './views.css';

type SpeechLangChoice = PhoneticsLanguage | 'auto' | 'mix';

const LANG_OPTIONS: Array<{ value: SpeechLangChoice; label: string }> = [
  { value: 'auto', label: '自动' },
  { value: 'mix', label: '混读' },
  { value: 'zh', label: '中文' },
  { value: 'ja', label: '日语' },
  { value: 'en', label: '英语' },
  { value: 'ipa', label: '音标' },
];

const VOICE_ORDER: PhoneticsVoice[] = [
  'female',
  'female_warm',
  'female_bright',
  'male',
  'male_bright',
  'male_deep',
];

const STRUCTURED_FIELDS: Array<{
  key: 'text' | 'pinyin' | 'kana' | 'romaji' | 'ipa' | 'xsampa' | 'arpabet';
  label: string;
  placeholder: string;
  full?: boolean;
}> = [
  { key: 'text', label: '原始文本', placeholder: '输入汉字、假名或英文句子', full: true },
  { key: 'pinyin', label: '汉语拼音', placeholder: '例如：qing2 lan2 wei1 feng1' },
  { key: 'kana', label: '日语假名', placeholder: '例如：せいらんの かぜ' },
  { key: 'romaji', label: '日语罗马音', placeholder: '例如：seiran no kaze' },
  { key: 'ipa', label: '国际音标', placeholder: '例如：/tɕʰiŋ˧˥ lan˧˥/' },
  { key: 'xsampa', label: 'X-SAMPA', placeholder: '例如：tC_hiN35 lan35' },
  { key: 'arpabet', label: '英语 ARPAbet', placeholder: '例如：W EH1 L K AH0 M' },
];

const IPA_FORMAT_OPTIONS: Array<{ value: IpaInputFormat; label: string }> = [
  { value: 'ipa', label: '通用 IPA' },
  { value: 'xsampa', label: 'X-SAMPA' },
];

const TONE_NUMBER_OPTIONS: Array<{ value: ToneNumberMode; label: string }> = [
  { value: 'chao', label: '五度 Chao (55/35/214)' },
  { value: 'mandarin', label: '普通话序数 (1–5)' },
];

const SHOWCASE_PRESET_IDS: Record<PhoneticsLanguage, string[]> = {
  zh: ['ni-hao', 'ma-4tones', 'shi-jie'],
  ja: ['ja-sakura-vowels', 'ja-arigatou', 'ja-5vowels'],
  en: ['en-hello-sentence', 'en-light-right'],
  ipa: ['ipa-cmn-jintian', 'ipa-yue-kwongtung', 'ipa-wuu-shanghai'],
};

const LANG_GROUP_LABEL: Record<PhoneticsLanguage, string> = {
  zh: '中文',
  ja: '日语',
  en: '英语',
  ipa: '国际音标',
};

function compactPresetTitle(raw: string): string {
  const stripped = raw.replace(/\s*[（(][^）)]*[）)]\s*$/g, '').trim();
  return stripped || raw.trim();
}

function truncateIpaLabel(text: string, maxLen = 24): string {
  const trimmed = text.trim();
  return trimmed.length > maxLen ? `${trimmed.slice(0, maxLen)}…` : trimmed;
}

const OVERSAMPLE_OPTIONS = [
  { value: '1', label: '1×' },
  { value: '2', label: '2×' },
  { value: '4', label: '4×' },
];

function extractItemText(lang: PhoneticsLanguage, item: MultilingualStructuredInput): string {
  if (lang === 'ipa') {
    return item.ipa || item.xsampa || item.input || item.text || '';
  }
  return (
    item.input ||
    item.text ||
    item.pinyin ||
    item.kana ||
    item.romaji ||
    item.ipa ||
    item.xsampa ||
    item.arpabet ||
    ''
  );
}

export const SpeechView: React.FC = () => {
  const speech = useStudioStore((s) => s.speech);
  const patchSpeech = useStudioStore((s) => s.patchSpeech);
  const patchSpeechStructured = useStudioStore((s) => s.patchSpeechStructured);
  const drawerOpen = useStudioStore((s) => s.speechDrawerOpen);
  const setDrawerOpen = useStudioStore((s) => s.setSpeechDrawerOpen);
  const catalog = useStudioStore((s) => s.catalog);
  const engineReady = useStudioStore((s) => s.engineReady);
  const isSynthesizing = useStudioStore((s) => s.isSynthesizing);
  const audio = useStudioStore((s) => s.audio);
  const disclosure = useStudioStore((s) => s.disclosure);
  const oversample = useStudioStore((s) => s.oversample);
  const setOversample = useStudioStore((s) => s.setOversample);
  const principles = useStudioStore((s) => s.principles);
  const setPrinciple = useStudioStore((s) => s.setPrinciple);
  const customVoicePrints = useStudioStore((s) => s.customVoicePrints);
  const loadPlanIntoLab = useStudioStore((s) => s.loadPlanIntoLab);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [pinyinBusy, setPinyinBusy] = useState(false);
  const [copiedPinyin, setCopiedPinyin] = useState(false);
  const showApi = disclosure !== 'friendly';

  const toneDiacriticOptions = useMemo<Array<{ value: ToneDiacriticMode; label: string }>>(
    () => [
      { value: 'ipa', label: showApi ? 'IPA 声调符 (ipa)' : 'IPA 声调符' },
      { value: 'pinyin', label: showApi ? '拼音调号 (pinyin)' : '拼音调号' },
    ],
    [showApi]
  );

  const concaveOptions = useMemo<Array<{ value: RuntimeConcaveCircumflexMode; label: string }>>(
    () => [
      { value: 'sinological', label: showApi ? '汉学凹调 (sinological)' : '汉学凹调' },
      { value: 'strict-ipa', label: showApi ? '严格国际音标 (strict-ipa)' : '严格国际音标' },
    ],
    [showApi]
  );

  const sandhiOptions = useMemo<Array<{ value: RuntimeIpaSandhiMode; label: string }>>(
    () => [
      { value: 'auto', label: showApi ? '自动变调 (auto)' : '自动变调' },
      { value: 'none', label: showApi ? '关闭变调 (none)' : '关闭变调' },
    ],
    [showApi]
  );

  // 200ms 防抖语码切分预览
  useEffect(() => {
    if (!engineReady || speech.useStructured) return;
    const raw = speech.text.trim();
    if (!raw) {
      if (speech.spans.length > 0) patchSpeech({ spans: [] });
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      klattClient
        .segmentCodeSwitch(raw)
        .then((spans) => {
          if (!cancelled) patchSpeech({ spans });
        })
        .catch(() => {
          // 切分预览失败不打扰输入
        });
    }, 200);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [engineReady, speech.text, speech.useStructured]);

  const profileMap = useMemo(() => {
    const map = new Map<PhoneticsVoice, (typeof catalog extends null ? never : NonNullable<typeof catalog>['voiceProfiles'][number])>();
    for (const p of catalog?.voiceProfiles ?? []) {
      map.set(p.id, p);
    }
    return map;
  }, [catalog]);

  // 完整示例条目（按语种与分组归类，供“全部”下拉检索）
  const allPresetEntries = useMemo(() => {
    if (!catalog?.speechPresets) return [];
    const list: Array<{
      id: string;
      rawId: string;
      lang: PhoneticsLanguage;
      group: string;
      title: string;
      shortTitle: string;
      text: string;
      item: MultilingualStructuredInput;
    }> = [];
    const langs: PhoneticsLanguage[] =
      speech.lang === 'auto' || speech.lang === 'mix'
        ? ['zh', 'ja', 'en', 'ipa']
        : [speech.lang];
    const multi = langs.length > 1;
    for (const lg of langs) {
      const pack = catalog.speechPresets[lg];
      if (!pack) continue;
      let idx = 0;
      for (const grp of pack.presets ?? []) {
        for (const item of grp.items ?? []) {
          const text = extractItemText(lg, item);
          if (!text) continue;
          const rawTitle = item.title || text.slice(0, 12);
          list.push({
            id: `${lg}::${item.id || idx}::${idx}`,
            rawId: item.id || '',
            lang: lg,
            group: multi ? `${LANG_GROUP_LABEL[lg]} · ${grp.group}` : grp.group,
            title: rawTitle,
            shortTitle: compactPresetTitle(rawTitle),
            text,
            item,
          });
          idx++;
        }
      }
    }
    return list;
  }, [catalog, speech.lang]);

  // 精选示例预设胶囊（优先展示自然短句且免外部日语词典的示例）
  const presetChips = useMemo(() => {
    if (allPresetEntries.length === 0) return [];
    const langs: PhoneticsLanguage[] =
      speech.lang === 'auto' || speech.lang === 'mix'
        ? ['zh', 'ja', 'en', 'ipa']
        : [speech.lang];
    const multi = langs.length > 1;
    const perLangCap = multi ? 2 : 10;
    const picked: typeof allPresetEntries = [];
    const used = new Set<string>();
    for (const lg of langs) {
      const pool = allPresetEntries.filter((e) => e.lang === lg);
      const preferredIds = SHOWCASE_PRESET_IDS[lg] ?? [];
      let count = 0;
      for (const pid of preferredIds) {
        if (count >= perLangCap) break;
        const hit = pool.find((e) => e.rawId === pid && !used.has(e.id));
        if (hit) {
          picked.push(hit);
          used.add(hit.id);
          count++;
        }
      }
      for (const entry of pool) {
        if (count >= perLangCap) break;
        if (used.has(entry.id)) continue;
        picked.push(entry);
        used.add(entry.id);
        count++;
      }
    }
    return picked;
  }, [allPresetEntries, speech.lang]);

  const presetSelectOptions = useMemo(
    () =>
      allPresetEntries.map((entry) => {
        const compactText = entry.text.length > 34 ? `${entry.text.slice(0, 34)}…` : entry.text;
        return entry.lang === 'ipa'
          ? {
              value: entry.id,
              label: compactText,
              sublabel: entry.title,
              group: entry.group,
            }
          : {
              value: entry.id,
              label: entry.title,
              sublabel: compactText,
              group: entry.group,
            };
      }),
    [allPresetEntries]
  );

  // 统计「进阶声学」非默认改动项数量
  const advancedChangeCount = useMemo(() => {
    let n = 0;
    if (speech.useStructured) n++;
    if (speech.votBiasMs !== INITIAL_SPEECH.votBiasMs) n++;
    if (speech.nasalBias !== INITIAL_SPEECH.nasalBias) n++;
    if (speech.declination !== INITIAL_SPEECH.declination) n++;
    if (speech.toneRangeSt !== INITIAL_SPEECH.toneRangeSt) n++;
    if (speech.f1Scale !== INITIAL_SPEECH.f1Scale) n++;
    if (speech.f2Scale !== INITIAL_SPEECH.f2Scale) n++;
    if (speech.f3Scale !== INITIAL_SPEECH.f3Scale) n++;
    if (speech.format !== INITIAL_SPEECH.format) n++;
    if (speech.toneDiacriticMode !== INITIAL_SPEECH.toneDiacriticMode) n++;
    if (speech.toneNumberMode !== INITIAL_SPEECH.toneNumberMode) n++;
    if (speech.concaveCircumflexMode !== INITIAL_SPEECH.concaveCircumflexMode) n++;
    if (speech.sandhiMode !== INITIAL_SPEECH.sandhiMode) n++;
    if (speech.noiseFloorDb !== INITIAL_SPEECH.noiseFloorDb) n++;
    if (speech.seed !== INITIAL_SPEECH.seed) n++;
    if (speech.voicePrintId !== INITIAL_SPEECH.voicePrintId) n++;
    if (oversample !== 4) n++;
    for (const k of Object.keys(DEFAULT_PRINCIPLES) as Array<keyof typeof DEFAULT_PRINCIPLES>) {
      if (principles[k] !== DEFAULT_PRINCIPLES[k]) n++;
    }
    return n;
  }, [speech, oversample, principles]);

  const voicePrintOptions = useMemo(() => {
    const studioItems = VOICE_ORDER.map((v) => ({
      value: `studio:${v}`,
      label: `棚录 · ${VOICE_LABELS[v].zh}`,
    }));
    const customItems = customVoicePrints.map((c) => ({
      value: c.id,
      label: `自定义 · ${c.label}`,
    }));
    return [
      { value: 'studio', label: '跟随音色棚录默认' },
      { value: 'none', label: '禁用声纹（纯物理声道）' },
      ...studioItems,
      ...customItems,
    ];
  }, [customVoicePrints]);

  const handleApplyPreset = (lang: PhoneticsLanguage, item: MultilingualStructuredInput) => {
    const text = extractItemText(lang, item);
    const ipaFormat: IpaInputFormat | undefined =
      lang === 'ipa' ? (!item.ipa && item.xsampa ? 'xsampa' : 'ipa') : undefined;
    patchSpeech(
      {
        useStructured: false,
        text,
        lang: speech.lang === 'auto' && lang !== 'ipa' ? 'auto' : lang,
        ...(ipaFormat ? { format: ipaFormat } : {}),
        pinyinPreview: '',
      },
      true
    );
  };

  const handleHanziToPinyin = async () => {
    const src = (speech.useStructured ? speech.structured.text : speech.text).trim();
    if (!src) {
      pushToast('请先输入需要转写的中文文本', 'info');
      return;
    }
    setPinyinBusy(true);
    try {
      const py = await klattClient.hanziToPinyin(src);
      patchSpeech({ pinyinPreview: py });
    } catch (err) {
      pushToast(`转写拼音失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    } finally {
      setPinyinBusy(false);
    }
  };

  const handleResetSpeech = () => {
    const fresh = structuredClone(INITIAL_SPEECH);
    patchSpeech(
      {
        ...fresh,
        text: speech.text,
        spans: speech.spans,
        showAcousticPanel: speech.showAcousticPanel,
      },
      true
    );
    setOversample(4);
    for (const k of Object.keys(DEFAULT_PRINCIPLES) as Array<keyof typeof DEFAULT_PRINCIPLES>) {
      setPrinciple(k, DEFAULT_PRINCIPLES[k]);
    }
    pushToast('已复位朗读声学参数（保留当前文本）', 'success');
  };

  const activeProfile = profileMap.get(speech.voice);
  const autoF0Estimate = Math.round(
    (speech.voice.startsWith('male') ? 128 : 220) * (activeProfile?.f0Scale ?? 1)
  );

  return (
    <div className="sv-view-shell">
      <div className="sv-view-scroll">
        <div className="speech-stage">
          <section className="speech-card" aria-label="人声朗读创作区">
            {/* 顶行：语言分段选择 + 进阶声学抽屉开关 */}
            <div className="speech-topbar">
              <SegmentedControl
                size="sm"
                value={speech.lang}
                options={LANG_OPTIONS}
                onChange={(v) => patchSpeech({ lang: v }, true)}
              />
              <div className="speech-topbar__right">
                <button
                  type="button"
                  className={`sv-btn sv-btn-sm ${drawerOpen ? 'sv-btn-active' : ''}`}
                  onClick={() => setDrawerOpen(!drawerOpen)}
                >
                  <IconSliders size={13} />
                  <span>进阶声学</span>
                  {advancedChangeCount > 0 && (
                    <span className="sv-badge-count">{advancedChangeCount}</span>
                  )}
                </button>
              </div>
            </div>

            {/* 示例预设轻量胶囊条 */}
            {presetChips.length > 0 && (
              <div className="speech-presets-row">
                <span className="speech-presets-row__label">示例</span>
                <div
                  className="sv-preset-strip sv-preset-strip--fade"
                  onWheel={(e) => {
                    const el = e.currentTarget;
                    if (el.scrollWidth > el.clientWidth && Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
                      el.scrollLeft += e.deltaY;
                    }
                  }}
                >
                  {presetChips.map((chip) => (
                    <button
                      key={chip.id}
                      type="button"
                      className="sv-preset-chip"
                      onClick={() => handleApplyPreset(chip.lang, chip.item)}
                      title={`${chip.title} — ${chip.text}`}
                    >
                      {(speech.lang === 'auto' || speech.lang === 'mix') && (
                        <span className="sv-preset-chip__lang">{chip.lang}</span>
                      )}
                      {chip.lang === 'ipa' ? (
                        <span className="mono">{truncateIpaLabel(chip.text)}</span>
                      ) : (
                        <span>{chip.shortTitle}</span>
                      )}
                    </button>
                  ))}
                </div>
                {allPresetEntries.length > presetChips.length && (
                  <div className="sv-preset-more">
                    <StudioSelect
                      size="sm"
                      width="100%"
                      value=""
                      placeholder={`全部 (${allPresetEntries.length})`}
                      options={presetSelectOptions}
                      onChange={(id) => {
                        const entry = allPresetEntries.find((e) => e.id === id);
                        if (entry) handleApplyPreset(entry.lang, entry.item);
                      }}
                    />
                  </div>
                )}
              </div>
            )}

            {/* 主文本区 / 结构化 7 字段覆盖 */}
            <div className="speech-textarea-wrap">
              {!speech.useStructured ? (
                <textarea
                  className="speech-textarea"
                  placeholder="输入中文、日语、英语、多语混读句子，或 /IPA/ 音标串…"
                  value={speech.text}
                  onChange={(e) => patchSpeech({ text: e.target.value })}
                />
              ) : (
                <div className="speech-structured-grid">
                  {STRUCTURED_FIELDS.map((f) => (
                    <div
                      key={f.key}
                      className={`sv-field-col ${f.full ? 'speech-structured-grid__full' : ''}`}
                    >
                      <ParamLabel label={f.label} apiKey={f.key} compact />
                      <input
                        type="text"
                        className="sv-input"
                        placeholder={f.placeholder}
                        value={speech.structured[f.key]}
                        onChange={(e) => patchSpeechStructured({ [f.key]: e.target.value })}
                      />
                    </div>
                  ))}
                </div>
              )}

              {/* 实时语码切分胶囊带 + 快捷操作与主按钮 */}
              <div className="speech-action-bar">
                <div className="speech-spans-bar" aria-label="语码切分预览">
                  {!speech.useStructured &&
                    speech.spans.map((sp, i) => (
                      <span
                        key={`${sp.lang}-${i}`}
                        className={`speech-span-pill speech-span-pill--${sp.lang}`}
                        title={`语种：${sp.lang}${sp.pauseAfterSec > 0 ? ` · 句后停顿 ${sp.pauseAfterSec.toFixed(2)}s` : ''}`}
                      >
                        <span className="speech-span-pill__tag">{sp.lang}</span>
                        <span className="speech-span-pill__text">{sp.text}</span>
                        {sp.pauseAfterSec > 0 && (
                          <span className="speech-span-pill__pause">
                            +{sp.pauseAfterSec.toFixed(2)}s
                          </span>
                        )}
                      </span>
                    ))}
                  {speech.useStructured && (
                    <span className="sv-pill-tag sv-pill-tag--accent">
                      已启用结构化字段覆盖（在右侧抽屉可切回纯文本）
                    </span>
                  )}
                </div>

                <div className="speech-action-btns">
                  <button
                    type="button"
                    className="sv-btn"
                    disabled={!engineReady || pinyinBusy}
                    onClick={() => void handleHanziToPinyin()}
                    title="调用引擎词典将文本中的汉字转为带调拼音"
                  >
                    <span>{pinyinBusy ? '转写中…' : '汉字→拼音'}</span>
                  </button>
                  <button
                    type="button"
                    className="sv-btn sv-btn-primary speech-speak-btn"
                    disabled={!engineReady || isSynthesizing}
                    onClick={() => void synthesizeTab('speech', true)}
                  >
                    <IconPlay size={14} />
                    <span>{isSynthesizing ? '合成中…' : '合成并朗读'}</span>
                  </button>
                </div>
              </div>

              {speech.pinyinPreview && (
                <div className="speech-pinyin-bar">
                  <span className="speech-pinyin-bar__text selectable">{speech.pinyinPreview}</span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexShrink: 0 }}>
                    <button
                      type="button"
                      className="sv-btn sv-btn-sm"
                      onClick={async () => {
                        const ok = await copyToClipboard(speech.pinyinPreview);
                        if (ok) {
                          setCopiedPinyin(true);
                          window.setTimeout(() => setCopiedPinyin(false), 1400);
                        }
                      }}
                    >
                      {copiedPinyin ? <IconCheck size={12} color="var(--status-safe)" /> : <IconCopy size={12} />}
                      <span>{copiedPinyin ? '已复制' : '复制'}</span>
                    </button>
                    <button
                      type="button"
                      className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                      onClick={() => patchSpeech({ pinyinPreview: '' })}
                      aria-label="收起拼音预览"
                    >
                      <IconClose size={12} />
                    </button>
                  </div>
                </div>
              )}
            </div>

            {/* 6 张音色选择卡（3×2 柔角网格） */}
            <div className="sv-field-col" style={{ gap: 8 }}>
              <div className="sv-field-row" style={{ minHeight: 'auto' }}>
                <ParamLabel label="人声音色" apiKey="voice" compact />
                <span className="sv-muted" style={{ fontSize: 11.5 }}>
                  {VOICE_LABELS[speech.voice].zh} · {VOICE_LABELS[speech.voice].timbre}
                </span>
              </div>
              <div className="voice-grid" role="radiogroup" aria-label="人声音色">
                {VOICE_ORDER.map((id) => {
                  const meta = VOICE_LABELS[id];
                  const profile = profileMap.get(id);
                  const active = speech.voice === id;
                  return (
                    <button
                      key={id}
                      type="button"
                      role="radio"
                      aria-checked={active}
                      className={`voice-card ${active ? 'voice-card--active' : ''}`}
                      onClick={() => patchSpeech({ voice: id }, true)}
                    >
                      <div className="voice-card__top">
                        <span className="voice-card__name">{meta.zh}</span>
                        <span className="voice-card__timbre">{meta.timbre}</span>
                      </div>
                      {disclosure !== 'friendly' && (
                        <div className="voice-card__tech tabular">
                          {id}
                          {profile
                            ? ` · f0×${profile.f0Scale.toFixed(2)} · fmt×${profile.formantScale[0].toFixed(2)}`
                            : ''}
                        </div>
                      )}
                    </button>
                  );
                })}
              </div>
            </div>

            {/* 核心 6 枚柔沿圆盘旋钮 + 3 枚翻转拨片 */}
            <div className="speech-controls-panel">
              <div className="speech-dials-6">
                <TactileDial
                  label="语速"
                  apiKey="speed"
                  tooltip="整体说话速度倍率，1.00× 为自然常速。"
                  value={speech.speed}
                  min={0.55}
                  max={1.75}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  reserveEndSpace
                  onChange={(v) => patchSpeech({ speed: Number(v.toFixed(2)) })}
                />
                <TactileDial
                  label="音高倍率"
                  apiKey="f0Scale"
                  tooltip="相对当前音色基准基频的比例缩放。"
                  value={speech.f0Scale}
                  min={0.65}
                  max={1.55}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  bipolar
                  reserveEndSpace
                  onChange={(v) => patchSpeech({ f0Scale: Number(v.toFixed(2)) })}
                />
                <TactileDial
                  label="语调起伏"
                  apiKey="f0Span"
                  tooltip="放大或收敛声调与句调的音高摆幅。"
                  value={speech.f0Span}
                  min={0.3}
                  max={1.8}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  reserveEndSpace
                  onChange={(v) => patchSpeech({ f0Span: Number(v.toFixed(2)) })}
                />
                <TactileDial
                  label="声门松紧"
                  apiKey="rdBias"
                  tooltip="Fant LF 声门开相偏置：<0 更紧实有力，>0 更松弛气声。推荐安全区间 [-0.03, +0.05]。"
                  value={speech.rdBias}
                  min={-0.25}
                  max={0.35}
                  step={0.005}
                  defaultValue={0}
                  bipolar
                  safeRange={[-0.03, 0.05]}
                  warnBelow={-0.08}
                  warnAbove={0.12}
                  lowLabel="压紧"
                  highLabel="气声"
                  formatValue={(v) => `${v >= 0 ? '+' : ''}${v.toFixed(3)}`}
                  onChange={(v) => patchSpeech({ rdBias: Number(v.toFixed(3)) })}
                />
                <TactileDial
                  label="声道体型"
                  apiKey="vtScale"
                  tooltip="等比缩放声道共振腔长度：<1 更纤细明亮，>1 更宽厚沉稳。"
                  value={speech.vtScale}
                  min={0.78}
                  max={1.28}
                  step={0.005}
                  defaultValue={1}
                  unit="×"
                  bipolar
                  lowLabel="纤细"
                  highLabel="宽厚"
                  onChange={(v) => patchSpeech({ vtScale: Number(v.toFixed(3)) })}
                />
                <div className="speech-f0-cell">
                  <TactileDial
                    label="参考基频"
                    apiKey="f0"
                    tooltip="手动锁定参考 F0（Hz）；开启下方「自动」则随所选音色默认基频。"
                    value={speech.f0 ?? autoF0Estimate}
                    min={75}
                    max={440}
                    step={1}
                    defaultValue={autoF0Estimate}
                    unit="Hz"
                    disabled={speech.f0 === null}
                    reserveEndSpace
                    formatValue={(v) => (speech.f0 === null ? '跟随音色' : `${Math.round(v)} Hz`)}
                    onChange={(v) => patchSpeech({ f0: Math.round(v) })}
                  />
                  <MiniLatch
                    label={speech.f0 === null ? '自动' : '固定'}
                    active={speech.f0 !== null}
                    tone="accent"
                    title="切换自动跟随音色基频或手动锁定参考基频"
                    onClick={() =>
                      patchSpeech({ f0: speech.f0 === null ? autoF0Estimate : null }, true)
                    }
                  />
                </div>
              </div>

              <div className="speech-toggles-row">
                <div className="speech-toggles-group">
                  <FlipToggle
                    size="sm"
                    label="连续变调"
                    apiKey="toneSandhi"
                    tooltip="自动处理普通话上声连读及「一/不」变调规则。"
                    checked={speech.toneSandhi}
                    onChange={(v) => patchSpeech({ toneSandhi: v }, true)}
                  />
                  <FlipToggle
                    size="sm"
                    label="词法轻声"
                    apiKey="lexicalNeutralTone"
                    tooltip="保留汉语常见词尾与助词的自然轻声弱化。"
                    checked={speech.lexicalNeutralTone}
                    onChange={(v) => patchSpeech({ lexicalNeutralTone: v }, true)}
                  />
                  <FlipToggle
                    size="sm"
                    label="日语元音清化"
                    apiKey="devoicing"
                    tooltip="在清辅音夹持的 /i/、/ɯ/ 音拍处应用东京音自然清化。"
                    checked={speech.devoicing}
                    onChange={(v) => patchSpeech({ devoicing: v }, true)}
                  />
                </div>
                <span className="speech-footer-hint mono tabular">
                  {isMacPlatform() ? '⌘Enter' : 'Ctrl+Enter'} 合成 · {speech.text.trim().length} 字
                </span>
              </div>
            </div>
          </section>

          {/* 可折叠声学波形与共振峰图 */}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <button
                type="button"
                className="speech-fold-header"
                onClick={() => patchSpeech({ showAcousticPanel: !speech.showAcousticPanel })}
              >
                <span className="speech-fold-header__left">
                  {speech.showAcousticPanel ? (
                    <IconChevronDown size={14} />
                  ) : (
                    <IconChevronRight size={14} />
                  )}
                  <IconWaveform size={14} />
                  <span>声学波形、语谱图与共振峰轨迹</span>
                </span>
                <span className="sv-principle-item__api">
                  {audio
                    ? `${audio.duration.toFixed(2)}s · ${speech.showAcousticPanel ? '收起' : '展开'}`
                    : speech.showAcousticPanel
                      ? '收起'
                      : '展开'}
                </span>
              </button>
              {audio?.plan && (
                <button
                  type="button"
                  className="sv-btn"
                  style={{ height: 38, flexShrink: 0 }}
                  onClick={() => {
                    const srcPrefix =
                      audio.sourceTab === 'speech'
                        ? '来自朗读'
                        : audio.sourceTab === 'ipa'
                          ? '来自音标'
                          : audio.sourceTab === 'singing'
                            ? '来自歌唱'
                            : '来自音频';
                    loadPlanIntoLab(audio.plan!, `${srcPrefix} · ${audio.title}`);
                  }}
                  title={
                    showApi
                      ? '将本次合成生成的底层 SynthesisPlan 送入声道实验室细调'
                      : '将本次合成生成的声学控制曲线送入声道实验室细调'
                  }
                >
                  <IconSendToLab size={13} />
                  <span>送入声道实验室</span>
                </button>
              )}
            </div>

            {speech.showAcousticPanel && <AcousticCanvas audio={audio} height={184} />}
          </div>
        </div>
      </div>

      {/* 右侧可折叠 320px「进阶声学」抽屉 */}
      {drawerOpen && (
        <aside className="sv-side-drawer" aria-label="进阶声学参数抽屉">
          <div className="sv-side-drawer__head">
            <h3 className="sv-side-drawer__title">进阶声学</h3>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
              <InlineConfirm
                label="复位"
                confirmLabel="确认复位"
                icon={<IconRefresh size={12} />}
                title="复位全部朗读声学参数（保留当前文本）"
                onConfirm={handleResetSpeech}
              />
              <button
                type="button"
                className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                onClick={() => setDrawerOpen(false)}
                aria-label="关闭进阶声学抽屉"
              >
                <IconClose size={14} />
              </button>
            </div>
          </div>

          <div className="sv-side-drawer__body">
            {/* 结构化覆盖 */}
            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">输入模式</div>
              <div className="sv-field-row">
                <ParamLabel
                  label="结构化字段覆盖"
                  apiKey="structured"
                  tooltip="同时指定 text / pinyin / kana / romaji / ipa / xsampa / arpabet 多层读音覆盖。"
                  compact
                />
                <FlipToggle
                  size="sm"
                  checked={speech.useStructured}
                  onChange={(v) => patchSpeech({ useStructured: v }, true)}
                />
              </div>
            </div>

            <div className="sv-divider" />

            {/* 构音与韵律微调 */}
            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">构音与韵律偏置</div>
              <div className="sv-dial-row-3">
                <TactileDial
                  size="sm"
                  label="送气偏移"
                  apiKey="votBiasMs"
                  value={speech.votBiasMs}
                  min={-25}
                  max={35}
                  step={1}
                  defaultValue={0}
                  unit="ms"
                  bipolar
                  onChange={(v) => patchSpeech({ votBiasMs: Math.round(v) })}
                />
                <TactileDial
                  size="sm"
                  label="鼻腔耦合"
                  apiKey="nasalBias"
                  value={speech.nasalBias}
                  min={-0.4}
                  max={0.5}
                  step={0.01}
                  defaultValue={0}
                  bipolar
                  onChange={(v) => patchSpeech({ nasalBias: Number(v.toFixed(2)) })}
                />
                <TactileDial
                  size="sm"
                  label="声调音域"
                  apiKey="toneRangeSt"
                  value={speech.toneRangeSt}
                  min={2}
                  max={12}
                  step={0.2}
                  defaultValue={6}
                  unit="st"
                  onChange={(v) => patchSpeech({ toneRangeSt: Number(v.toFixed(1)) })}
                />
              </div>
              <div className="sv-field-row">
                <ParamLabel
                  label="句末音高下倾"
                  apiKey="declination"
                  tooltip="模拟自然陈述句随呼吸气压回落产生的轻微基频下倾。"
                  compact
                />
                <FlipToggle
                  size="sm"
                  checked={speech.declination}
                  onChange={(v) => patchSpeech({ declination: v }, true)}
                />
              </div>
            </div>

            <div className="sv-divider" />

            {/* 元音共振峰缩放三联旋钮 */}
            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">元音共振峰缩放</div>
              <div className="sv-dial-row-3">
                <TactileDial
                  size="sm"
                  label="F1 开口度"
                  apiKey="f1Scale"
                  value={speech.f1Scale}
                  min={0.75}
                  max={1.28}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  bipolar
                  onChange={(v) => patchSpeech({ f1Scale: Number(v.toFixed(2)) })}
                />
                <TactileDial
                  size="sm"
                  label="F2 前后位"
                  apiKey="f2Scale"
                  value={speech.f2Scale}
                  min={0.75}
                  max={1.28}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  bipolar
                  onChange={(v) => patchSpeech({ f2Scale: Number(v.toFixed(2)) })}
                />
                <TactileDial
                  size="sm"
                  label="F3 明亮度"
                  apiKey="f3Scale"
                  value={speech.f3Scale}
                  min={0.75}
                  max={1.28}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  bipolar
                  onChange={(v) => patchSpeech({ f3Scale: Number(v.toFixed(2)) })}
                />
              </div>
            </div>

            <div className="sv-divider" />

            {/* 内联 IPA 解析策略 */}
            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">内联 IPA 解析策略</div>
              <div className="sv-field-col">
                <ParamLabel label="输入格式" apiKey="format" compact />
                <SegmentedControl
                  size="sm"
                  fullWidth
                  value={speech.format}
                  options={IPA_FORMAT_OPTIONS}
                  onChange={(v) => patchSpeech({ format: v }, true)}
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="声调符释义" apiKey="toneDiacriticMode" compact />
                <StudioSelect
                  size="sm"
                  value={speech.toneDiacriticMode}
                  options={toneDiacriticOptions}
                  onChange={(v) => patchSpeech({ toneDiacriticMode: v as ToneDiacriticMode }, true)}
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="数字声调制" apiKey="toneNumberMode" compact />
                <StudioSelect
                  size="sm"
                  value={speech.toneNumberMode}
                  options={TONE_NUMBER_OPTIONS}
                  onChange={(v) => patchSpeech({ toneNumberMode: v as ToneNumberMode }, true)}
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="抑扬符释义" apiKey="concaveCircumflexMode" compact />
                <StudioSelect
                  size="sm"
                  value={speech.concaveCircumflexMode}
                  options={concaveOptions}
                  onChange={(v) =>
                    patchSpeech({ concaveCircumflexMode: v as RuntimeConcaveCircumflexMode }, true)
                  }
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="IPA 变调策略" apiKey="sandhiMode" compact />
                <StudioSelect
                  size="sm"
                  value={speech.sandhiMode}
                  options={sandhiOptions}
                  onChange={(v) => patchSpeech({ sandhiMode: v as RuntimeIpaSandhiMode }, true)}
                />
              </div>
            </div>

            <div className="sv-divider" />

            {/* 底噪、种子、声纹与过采样 */}
            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">声纹、底噪与渲染精度</div>
              <div className="sv-field-col">
                <ParamLabel label="挂接声纹" apiKey="voicePrint" compact />
                <StudioSelect
                  size="sm"
                  value={speech.voicePrintId}
                  options={voicePrintOptions}
                  onChange={(v) => patchSpeech({ voicePrintId: v }, true)}
                />
              </div>
              <div className="sv-field-row">
                <ParamLabel label="启用房间底噪" apiKey="noiseFloorDb" compact />
                <FlipToggle
                  size="sm"
                  checked={speech.noiseFloorDb !== null}
                  onChange={(on) => patchSpeech({ noiseFloorDb: on ? -64 : null }, true)}
                />
              </div>
              {speech.noiseFloorDb !== null && (
                <PillFader
                  compact
                  label="底噪电平"
                  value={speech.noiseFloorDb}
                  min={-96}
                  max={-30}
                  step={1}
                  defaultValue={-64}
                  unit="dB"
                  onChange={(v) => patchSpeech({ noiseFloorDb: Math.round(v) })}
                />
              )}
              <div className="sv-field-row">
                <ParamLabel label="随机种子" apiKey="seed" compact />
                <NumberStepper
                  value={speech.seed}
                  min={0}
                  max={999999}
                  step={1}
                  onChange={(v) => patchSpeech({ seed: Math.round(v) })}
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="声门过采样" apiKey="oversample" compact />
                <SegmentedControl
                  size="sm"
                  fullWidth
                  value={String(oversample)}
                  options={OVERSAMPLE_OPTIONS}
                  onChange={(v) => {
                    const n = Number(v);
                    if (n === 1 || n === 2 || n === 4) setOversample(n);
                  }}
                />
              </div>
            </div>

            <div className="sv-divider" />

            {/* 7 项物理声学原理开关 */}
            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">
                <span>物理声学原理（7 项）</span>
                {disclosure !== 'friendly' && <span className="sv-principle-item__api">principles</span>}
              </div>
              {PRINCIPLES_META.map((item) => (
                <div key={item.key} className="sv-principle-item" title={item.desc}>
                  <div className="sv-principle-item__meta">
                    <span className="sv-principle-item__name">{item.label}</span>
                    {disclosure !== 'friendly' && (
                      <span className="sv-principle-item__api">{item.key}</span>
                    )}
                    <span className="sv-principle-item__desc">{item.desc}</span>
                  </div>
                  <FlipToggle
                    size="sm"
                    checked={principles[item.key]}
                    onChange={(v) => setPrinciple(item.key, v)}
                  />
                </div>
              ))}
            </div>
          </div>
        </aside>
      )}
    </div>
  );
};

export default SpeechView;
