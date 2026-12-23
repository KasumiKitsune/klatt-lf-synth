import React, { useEffect, useMemo, useRef, useState } from 'react';
import type {
  IpaInputFormat,
  PhoneticsVoice,
  ToneDiacriticMode,
  ToneNumberMode,
} from 'klatt-lf-synth';
import {
  FlipToggle,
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
  IconKeyboard,
  IconPlay,
  IconSendToLab,
  IconSliders,
  IconWarning,
} from '../components/icons/StudioIcons';
import { AcousticCanvas } from '../components/visualizers/AcousticCanvas';
import { klattClient } from '../engine/klattClient';
import { synthesizeTab } from '../engine/synthActions';
import { copyToClipboard } from '../platform/desktop';
import { useStudioStore } from '../store/useStudioStore';
import type { RuntimeConcaveCircumflexMode, RuntimeIpaSandhiMode } from '../types/studio';
import { IPA_KEYBOARD_GROUPS, VOICE_LABELS } from '../utils/constants';
import './views.css';

const VOICE_ORDER: PhoneticsVoice[] = [
  'female',
  'female_warm',
  'female_bright',
  'male',
  'male_bright',
  'male_deep',
];

const VOICE_OPTIONS = VOICE_ORDER.map((id) => ({
  value: id,
  label: `${VOICE_LABELS[id].zh} · ${VOICE_LABELS[id].timbre}`,
}));

const FORMAT_OPTIONS: Array<{ value: IpaInputFormat; label: string }> = [
  { value: 'ipa', label: '通用 IPA' },
  { value: 'xsampa', label: 'X-SAMPA' },
];

const TONE_NUMBER_OPTIONS: Array<{ value: ToneNumberMode; label: string }> = [
  { value: 'chao', label: '五度 Chao (55/35/214)' },
  { value: 'mandarin', label: '普通话序数 (1–5)' },
];

const SEGMENT_ROLE_LABELS: Record<string, string> = {
  seg: '音段',
  vowel: '元音',
  consonant: '辅音',
  onset: '声母',
  rime: '韵母',
  coda: '韵尾',
  tone: '声调',
  pause: '停顿',
  boundary: '边界',
};

function truncateIpaLabel(text: string, maxLen = 24): string {
  const trimmed = text.trim();
  return trimmed.length > maxLen ? `${trimmed.slice(0, maxLen)}…` : trimmed;
}

export const IpaView: React.FC = () => {
  const ipa = useStudioStore((s) => s.ipa);
  const patchIpa = useStudioStore((s) => s.patchIpa);
  const drawerOpen = useStudioStore((s) => s.ipaDrawerOpen);
  const setDrawerOpen = useStudioStore((s) => s.setIpaDrawerOpen);
  const catalog = useStudioStore((s) => s.catalog);
  const engineReady = useStudioStore((s) => s.engineReady);
  const isSynthesizing = useStudioStore((s) => s.isSynthesizing);
  const audio = useStudioStore((s) => s.audio);
  const disclosure = useStudioStore((s) => s.disclosure);
  const customVoicePrints = useStudioStore((s) => s.customVoicePrints);
  const loadPlanIntoLab = useStudioStore((s) => s.loadPlanIntoLab);
  const pushToast = useStudioStore((s) => s.pushToast);

  const inputRef = useRef<HTMLTextAreaElement | null>(null);
  const [hoverSymbol, setHoverSymbol] = useState<{ char: string; hint: string } | null>(null);
  const [showTokens, setShowTokens] = useState(false);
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

  // 实时防抖校验通用 IPA 与 X-SAMPA -> IPA 互转
  useEffect(() => {
    if (!engineReady) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      klattClient
        .checkIpa(ipa.input, ipa.xsampaScratch)
        .then((res) => {
          if (!cancelled) {
            patchIpa({
              isValidUniversalIpa: res.isValid,
              convertedIpaPreview: res.convertedIpa,
            });
          }
        })
        .catch(() => {
          // 忽略校验瞬时异常
        });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [engineReady, ipa.input, ipa.xsampaScratch]);

  // 汉字 -> 拼音速查防抖
  useEffect(() => {
    if (!engineReady) return;
    const src = ipa.hanziScratch.trim();
    if (!src) {
      if (ipa.hanziPinyinResult) patchIpa({ hanziPinyinResult: '' });
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      klattClient
        .hanziToPinyin(src)
        .then((py) => {
          if (!cancelled) patchIpa({ hanziPinyinResult: py });
        })
        .catch(() => {
          // 忽略
        });
    }, 220);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [engineReady, ipa.hanziScratch]);

  const allIpaPresets = useMemo(() => {
    const pack = catalog?.speechPresets?.ipa;
    if (!pack) return [];
    const out: Array<{
      id: string;
      group: string;
      title: string;
      value: string;
      format: IpaInputFormat;
    }> = [];
    for (const grp of pack.presets ?? []) {
      for (const item of grp.items ?? []) {
        const isXs = Boolean(!item.ipa && item.xsampa);
        const value = item.ipa || item.xsampa || item.input || item.text || '';
        if (!value) continue;
        const rawTitle = item.title || value.slice(0, 14);
        out.push({
          id: `${grp.group}::${item.id || out.length}::${out.length}`,
          group: grp.group,
          title: rawTitle,
          value,
          format: isXs ? 'xsampa' : 'ipa',
        });
      }
    }
    return out;
  }, [catalog]);

  const ipaPresets = useMemo(() => allIpaPresets.slice(0, 10), [allIpaPresets]);

  const ipaPresetOptions = useMemo(
    () =>
      allIpaPresets.map((p) => ({
        value: p.id,
        label: p.value.length > 34 ? `${p.value.slice(0, 34)}…` : p.value,
        sublabel: p.title,
        group: p.group,
      })),
    [allIpaPresets]
  );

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

  const insertAtCursor = (symbol: string) => {
    const el = inputRef.current;
    if (!el) {
      patchIpa({ input: ipa.input + symbol });
      return;
    }
    const start = el.selectionStart ?? ipa.input.length;
    const end = el.selectionEnd ?? ipa.input.length;
    const next = ipa.input.slice(0, start) + symbol + ipa.input.slice(end);
    patchIpa({ input: next });
    window.requestAnimationFrame(() => {
      el.focus();
      const pos = start + symbol.length;
      el.setSelectionRange(pos, pos);
    });
  };

  const autoF0Estimate = ipa.voice.startsWith('male') ? 128 : 220;
  const hasIpaAudio = Boolean(audio && audio.sourceTab === 'ipa');

  return (
    <div className="sv-view-shell">
      <div className="sv-view-column">
        {/* 顶栏 */}
        <div className="ipa-toolbar">
          <div
            className="ipa-toolbar__left"
            style={{ flex: 1, minWidth: 0, flexWrap: 'nowrap', overflow: 'hidden' }}
          >
            <SegmentedControl
              size="sm"
              value={ipa.format}
              options={FORMAT_OPTIONS}
              onChange={(v) => patchIpa({ format: v }, true)}
            />
            {ipaPresets.length > 0 && (
              <div
                className="sv-preset-strip sv-preset-strip--fade"
                style={{ minWidth: 80 }}
                onWheel={(e) => {
                  const el = e.currentTarget;
                  if (el.scrollWidth > el.clientWidth && Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
                    el.scrollLeft += e.deltaY;
                  }
                }}
              >
                {ipaPresets.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    className="sv-preset-chip"
                    title={`${p.title} — ${p.value}`}
                    onClick={() => patchIpa({ input: p.value, format: p.format }, true)}
                  >
                    <span className="mono">{truncateIpaLabel(p.value)}</span>
                  </button>
                ))}
              </div>
            )}
            {allIpaPresets.length > 0 && (
              <div className="sv-preset-more">
                <StudioSelect
                  size="sm"
                  width="100%"
                  value=""
                  placeholder={`全部 (${allIpaPresets.length})`}
                  options={ipaPresetOptions}
                  onChange={(id) => {
                    const hit = allIpaPresets.find((p) => p.id === id);
                    if (hit) patchIpa({ input: hit.value, format: hit.format }, true);
                  }}
                />
              </div>
            )}
          </div>

          <div className="ipa-toolbar__right">
            <button
              type="button"
              className={`sv-btn sv-btn-sm ${ipa.showKeyboard ? 'sv-btn-active' : ''}`}
              onClick={() => patchIpa({ showKeyboard: !ipa.showKeyboard })}
            >
              <IconKeyboard size={13} />
              <span>软键盘</span>
            </button>
            <button
              type="button"
              className={`sv-btn sv-btn-sm ${drawerOpen ? 'sv-btn-active' : ''}`}
              onClick={() => setDrawerOpen(!drawerOpen)}
            >
              <IconSliders size={13} />
              <span>参数抽屉</span>
            </button>
            <button
              type="button"
              className="sv-btn sv-btn-primary sv-btn-sm"
              disabled={!engineReady || isSynthesizing}
              onClick={() => void synthesizeTab('ipa', true)}
            >
              <IconPlay size={12} />
              <span>{isSynthesizing ? '合成中…' : '合成试听'}</span>
            </button>
          </div>
        </div>

        <div className="sv-view-scroll sv-view-scroll--compact">
          <div className="ipa-stage">
            {/* 主输入卡片 + 实时互转与速查 */}
            <section className="ipa-card">
              <div className="sv-field-row">
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <span className="sv-section-title">
                    {ipa.format === 'ipa' ? '通用 IPA 音标串' : 'X-SAMPA 转写串'}
                  </span>
                  {ipa.format === 'ipa' ? (
                    ipa.input.trim() ? (
                      ipa.isValidUniversalIpa ? (
                        <span className="sv-pill-tag sv-pill-tag--safe">
                          <IconCheck size={11} color="var(--status-safe)" />
                          {disclosure === 'friendly' ? '通用音标格式有效' : 'isUniversalIpaString 有效'}
                        </span>
                      ) : (
                        <span className="sv-pill-tag sv-pill-tag--warn">
                          <IconWarning size={11} color="var(--status-warn)" accent="var(--status-warn)" />
                          非标准通用 IPA 包裹或含普通文本
                        </span>
                      )
                    ) : null
                  ) : (
                    <span className="sv-pill-tag sv-pill-tag--accent">按 X-SAMPA 语法解析</span>
                  )}
                </div>
                <span className="sv-principle-item__api">
                  {VOICE_LABELS[ipa.voice].zh} · {ipa.speed.toFixed(2)}×
                </span>
              </div>

              <textarea
                ref={inputRef}
                className="ipa-input"
                spellCheck={false}
                placeholder={
                  ipa.format === 'ipa'
                    ? '例如：/sɪk5 fɐn55 | nei23 hou35/'
                    : '例如："h@loU "w3:ld | s@."ku.4a'
                }
                value={ipa.input}
                onChange={(e) => patchIpa({ input: e.target.value })}
              />

              <div className="ipa-scratch-grid">
                {/* X-SAMPA -> IPA 实时互转板 */}
                <div className="ipa-scratch-box">
                  <div className="sv-field-row" style={{ minHeight: 'auto' }}>
                    <span style={{ fontSize: 11.5, fontWeight: 600 }}>X-SAMPA → IPA 实时互转</span>
                    <button
                      type="button"
                      className="sv-btn sv-btn-sm"
                      disabled={!ipa.convertedIpaPreview.trim()}
                      onClick={() => {
                        const wrapped = ipa.convertedIpaPreview.trim();
                        patchIpa(
                          {
                            format: 'ipa',
                            input: wrapped.startsWith('/') ? wrapped : `/${wrapped}/`,
                          },
                          true
                        );
                        pushToast('已将转换后的 IPA 填入主输入框', 'success');
                      }}
                    >
                      填入主输入框
                    </button>
                  </div>
                  <input
                    type="text"
                    className="sv-input mono"
                    style={{ height: 28, fontSize: 12 }}
                    spellCheck={false}
                    placeholder="输入 X-SAMPA，如 &quot;h@loU &quot;w3:ld | s@.&quot;ku.4a"
                    value={ipa.xsampaScratch}
                    onChange={(e) => patchIpa({ xsampaScratch: e.target.value })}
                  />
                  <div className="ipa-scratch-preview selectable">
                    <span>{ipa.convertedIpaPreview || '—'}</span>
                  </div>
                </div>

                {/* 汉字 -> 拼音速查板 */}
                <div className="ipa-scratch-box">
                  <div className="sv-field-row" style={{ minHeight: 'auto' }}>
                    <span style={{ fontSize: 11.5, fontWeight: 600 }}>汉字 → 拼音速查</span>
                    <button
                      type="button"
                      className="sv-btn sv-btn-sm"
                      disabled={!ipa.hanziPinyinResult.trim()}
                      onClick={async () => {
                        const ok = await copyToClipboard(ipa.hanziPinyinResult);
                        if (ok) {
                          setCopiedPinyin(true);
                          window.setTimeout(() => setCopiedPinyin(false), 1400);
                        }
                      }}
                    >
                      {copiedPinyin ? <IconCheck size={11} color="var(--status-safe)" /> : <IconCopy size={11} />}
                      <span>{copiedPinyin ? '已复制' : '复制'}</span>
                    </button>
                  </div>
                  <input
                    type="text"
                    className="sv-input"
                    style={{ height: 28, fontSize: 12 }}
                    placeholder="输入汉字词组，如 一点儿花儿 展览馆"
                    value={ipa.hanziScratch}
                    onChange={(e) => patchIpa({ hanziScratch: e.target.value })}
                  />
                  <div className="ipa-scratch-preview selectable">
                    <span>{ipa.hanziPinyinResult || '—'}</span>
                  </div>
                </div>
              </div>
            </section>

            {/* 分类 IPA 软键盘 */}
            {ipa.showKeyboard && (
              <section className="ipa-card" aria-label="IPA 符号软键盘">
                <div className="sv-field-row" style={{ minHeight: 'auto' }}>
                  <span className="sv-section-title">分类 IPA 软键盘</span>
                  <span className="sv-muted" style={{ fontSize: 11.5 }}>
                    {hoverSymbol ? (
                      <>
                        <span className="mono" style={{ color: 'var(--accent-primary)', fontWeight: 600 }}>
                          {hoverSymbol.char}
                        </span>{' '}
                        · {hoverSymbol.hint}（单击插入光标处）
                      </>
                    ) : (
                      '悬停查看发音提示，单击插入主输入框光标处'
                    )}
                  </span>
                </div>
                <div className="ipa-kbd-groups">
                  {IPA_KEYBOARD_GROUPS.map((group) => (
                    <div key={group.title}>
                      <div className="ipa-kbd-group__title">{group.title}</div>
                      <div className="ipa-kbd-keys">
                        {group.symbols.map((sym) => (
                          <button
                            key={`${group.title}-${sym.char}`}
                            type="button"
                            className="ipa-key-btn"
                            title={`${sym.char} — ${sym.hint}`}
                            onMouseEnter={() => setHoverSymbol(sym)}
                            onMouseLeave={() => setHoverSymbol(null)}
                            onClick={() => insertAtCursor(sym.char)}
                          >
                            {sym.char}
                          </button>
                        ))}
                      </div>
                    </div>
                  ))}
                </div>
              </section>
            )}

            {/* 合成声学画布 */}
            {hasIpaAudio && (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                <div className="sv-field-row">
                  <span className="sv-section-title">IPA 合成声学分析</span>
                  {audio?.plan && (
                    <button
                      type="button"
                      className="sv-btn sv-btn-sm"
                      onClick={() => loadPlanIntoLab(audio.plan!, `来自音标 · ${audio.title}`)}
                    >
                      <IconSendToLab size={12} />
                      <span>送入声道实验室</span>
                    </button>
                  )}
                </div>
                <AcousticCanvas audio={audio} height={180} />
              </div>
            )}

            {/* targetGuide 解析引导 */}
            {ipa.targetGuide && (
              <section className="ipa-card">
                <div className="sv-field-row" style={{ minHeight: 'auto' }}>
                  <span className="sv-section-title">
                    {disclosure === 'friendly' ? '目标音段解析' : '目标音段解析（targetGuide）'}
                  </span>
                  <span className="sv-principle-item__api">
                    {ipa.targetGuide.segments.length} 段 · {ipa.targetGuide.boundaryCount} 边界
                  </span>
                </div>
                {ipa.targetGuide.summary && (
                  <div style={{ fontSize: 12.5, color: 'var(--text-primary)' }}>
                    {ipa.targetGuide.summary}
                  </div>
                )}
                {ipa.targetGuide.ruleSummary && (
                  <div className="sv-muted" style={{ fontSize: 11.5 }}>
                    {ipa.targetGuide.ruleSummary}
                  </div>
                )}
                {ipa.targetGuide.segments.length > 0 && (
                  <div className="sv-table-wrap">
                    <table className="sv-table">
                      <thead>
                        <tr>
                          <th>#</th>
                          <th>{showApi ? '音段 label' : '音段'}</th>
                          <th>{showApi ? '拼写 pinyinPart' : '拼写'}</th>
                          <th>{showApi ? '角色 role' : '角色'}</th>
                          <th>{showApi ? '声学提示 hint' : '声学提示'}</th>
                        </tr>
                      </thead>
                      <tbody>
                        {ipa.targetGuide.segments.map((seg, idx) => (
                          <tr key={idx}>
                            <td className="mono" style={{ color: 'var(--text-tertiary)' }}>
                              {idx + 1}
                            </td>
                            <td className="mono" style={{ fontWeight: 600 }}>
                              {seg.label}
                            </td>
                            <td className="mono">{seg.pinyinPart || '—'}</td>
                            <td>
                              <span className="sv-pill-tag">
                                {showApi
                                  ? seg.role || 'seg'
                                  : SEGMENT_ROLE_LABELS[seg.role || 'seg'] || seg.role || '音段'}
                              </span>
                            </td>
                            <td style={{ color: 'var(--text-secondary)' }}>{seg.hint || '—'}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </section>
            )}

            {/* 可折叠 tokens JSON 预览 */}
            {ipa.tokens.length > 0 && (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                <button
                  type="button"
                  className="speech-fold-header"
                  onClick={() => setShowTokens((v) => !v)}
                >
                  <span className="speech-fold-header__left">
                    {showTokens ? <IconChevronDown size={14} /> : <IconChevronRight size={14} />}
                    <span>
                      {disclosure === 'friendly'
                        ? `解析音素详情（${ipa.tokens.length} 项）`
                        : `解析结果 tokens JSON（${ipa.tokens.length} 项）`}
                    </span>
                  </span>
                  <span className="sv-principle-item__api">{showTokens ? '收起' : '展开'}</span>
                </button>
                {showTokens && (
                  <pre className="sv-json-pre selectable">{JSON.stringify(ipa.tokens, null, 2)}</pre>
                )}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* 右侧可折叠 310px 参数抽屉 */}
      {drawerOpen && (
        <aside className="sv-side-drawer sv-side-drawer--310" aria-label="IPA 参数抽屉">
          <div className="sv-side-drawer__head">
            <h3 className="sv-side-drawer__title">音标合成参数</h3>
            <button
              type="button"
              className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
              onClick={() => setDrawerOpen(false)}
              aria-label="关闭参数抽屉"
            >
              <IconClose size={14} />
            </button>
          </div>
          <div className="sv-side-drawer__body">
            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">音色与格式</div>
              <div className="sv-field-col">
                <ParamLabel label="人声音色" apiKey="voice" compact />
                <StudioSelect
                  size="sm"
                  value={ipa.voice}
                  options={VOICE_OPTIONS}
                  onChange={(v) => patchIpa({ voice: v as PhoneticsVoice }, true)}
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="输入格式" apiKey="format" compact />
                <SegmentedControl
                  size="sm"
                  fullWidth
                  value={ipa.format}
                  options={FORMAT_OPTIONS}
                  onChange={(v) => patchIpa({ format: v }, true)}
                />
              </div>
            </div>

            <div className="sv-divider" />

            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">声调与变调解析</div>
              <div className="sv-field-col">
                <ParamLabel label="声调符释义" apiKey="toneDiacriticMode" compact />
                <StudioSelect
                  size="sm"
                  value={ipa.toneDiacriticMode}
                  options={toneDiacriticOptions}
                  onChange={(v) => patchIpa({ toneDiacriticMode: v as ToneDiacriticMode }, true)}
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="数字声调制" apiKey="toneNumberMode" compact />
                <StudioSelect
                  size="sm"
                  value={ipa.toneNumberMode}
                  options={TONE_NUMBER_OPTIONS}
                  onChange={(v) => patchIpa({ toneNumberMode: v as ToneNumberMode }, true)}
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="抑扬符释义" apiKey="concaveCircumflexMode" compact />
                <StudioSelect
                  size="sm"
                  value={ipa.concaveCircumflexMode}
                  options={concaveOptions}
                  onChange={(v) =>
                    patchIpa({ concaveCircumflexMode: v as RuntimeConcaveCircumflexMode }, true)
                  }
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="变调策略" apiKey="sandhiMode" compact />
                <StudioSelect
                  size="sm"
                  value={ipa.sandhiMode}
                  options={sandhiOptions}
                  onChange={(v) => patchIpa({ sandhiMode: v as RuntimeIpaSandhiMode }, true)}
                />
              </div>
              <div className="sv-field-row">
                <ParamLabel label="声调音域 (st)" apiKey="toneRangeSt" compact />
                <NumberStepper
                  value={ipa.toneRangeSt}
                  min={2}
                  max={12}
                  step={0.2}
                  onChange={(v) => patchIpa({ toneRangeSt: Number(v.toFixed(1)) })}
                />
              </div>
              <div className="sv-field-row">
                <ParamLabel label="句末音高下倾" apiKey="declination" compact />
                <FlipToggle
                  size="sm"
                  checked={ipa.declination}
                  onChange={(v) => patchIpa({ declination: v }, true)}
                />
              </div>
            </div>

            <div className="sv-divider" />

            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">基础发声旋钮</div>
              <div className="sv-dial-row-2">
                <TactileDial
                  size="sm"
                  label="语速"
                  apiKey="speed"
                  value={ipa.speed}
                  min={0.55}
                  max={1.75}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  onChange={(v) => patchIpa({ speed: Number(v.toFixed(2)) })}
                />
                <TactileDial
                  size="sm"
                  label="声道体型"
                  apiKey="vtScale"
                  value={ipa.vtScale}
                  min={0.78}
                  max={1.28}
                  step={0.005}
                  defaultValue={1}
                  unit="×"
                  bipolar
                  onChange={(v) => patchIpa({ vtScale: Number(v.toFixed(3)) })}
                />
                <TactileDial
                  size="sm"
                  label="声门松紧"
                  apiKey="rdBias"
                  tooltip="推荐安全区间 [-0.03, +0.05]：<0 更紧实，>0 更气声。"
                  value={ipa.rdBias}
                  min={-0.25}
                  max={0.35}
                  step={0.005}
                  defaultValue={0}
                  bipolar
                  safeRange={[-0.03, 0.05]}
                  warnBelow={-0.08}
                  warnAbove={0.12}
                  formatValue={(v) => `${v >= 0 ? '+' : ''}${v.toFixed(3)}`}
                  onChange={(v) => patchIpa({ rdBias: Number(v.toFixed(3)) })}
                />
                <div className="speech-f0-cell">
                  <TactileDial
                    size="sm"
                    label="参考基频"
                    apiKey="f0"
                    value={ipa.f0 ?? autoF0Estimate}
                    min={75}
                    max={440}
                    step={1}
                    defaultValue={autoF0Estimate}
                    unit="Hz"
                    disabled={ipa.f0 === null}
                    formatValue={(v) => (ipa.f0 === null ? '自动' : `${Math.round(v)} Hz`)}
                    onChange={(v) => patchIpa({ f0: Math.round(v) })}
                  />
                  <MiniLatch
                    label={ipa.f0 === null ? '自动' : '锁定'}
                    active={ipa.f0 !== null}
                    tone="accent"
                    onClick={() => patchIpa({ f0: ipa.f0 === null ? autoF0Estimate : null }, true)}
                  />
                </div>
              </div>
            </div>

            <div className="sv-divider" />

            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">元音共振峰缩放</div>
              <div className="sv-dial-row-3">
                <TactileDial
                  size="sm"
                  label="F1"
                  apiKey="f1Scale"
                  value={ipa.f1Scale}
                  min={0.75}
                  max={1.28}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  bipolar
                  onChange={(v) => patchIpa({ f1Scale: Number(v.toFixed(2)) })}
                />
                <TactileDial
                  size="sm"
                  label="F2"
                  apiKey="f2Scale"
                  value={ipa.f2Scale}
                  min={0.75}
                  max={1.28}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  bipolar
                  onChange={(v) => patchIpa({ f2Scale: Number(v.toFixed(2)) })}
                />
                <TactileDial
                  size="sm"
                  label="F3"
                  apiKey="f3Scale"
                  value={ipa.f3Scale}
                  min={0.75}
                  max={1.28}
                  step={0.01}
                  defaultValue={1}
                  unit="×"
                  bipolar
                  onChange={(v) => patchIpa({ f3Scale: Number(v.toFixed(2)) })}
                />
              </div>
            </div>

            <div className="sv-divider" />

            <div className="sv-drawer-group">
              <div className="sv-drawer-group__label">底噪、种子与声纹</div>
              <div className="sv-field-row">
                <ParamLabel label="启用底噪" apiKey="noiseFloorDb" compact />
                <FlipToggle
                  size="sm"
                  checked={ipa.noiseFloorDb !== null}
                  onChange={(on) => patchIpa({ noiseFloorDb: on ? -64 : null }, true)}
                />
              </div>
              {ipa.noiseFloorDb !== null && (
                <PillFader
                  compact
                  label="底噪电平"
                  value={ipa.noiseFloorDb}
                  min={-96}
                  max={-30}
                  step={1}
                  defaultValue={-64}
                  unit="dB"
                  onChange={(v) => patchIpa({ noiseFloorDb: Math.round(v) })}
                />
              )}
              <div className="sv-field-row">
                <ParamLabel label="随机种子" apiKey="seed" compact />
                <NumberStepper
                  value={ipa.seed}
                  min={0}
                  max={999999}
                  step={1}
                  onChange={(v) => patchIpa({ seed: Math.round(v) })}
                />
              </div>
              <div className="sv-field-col">
                <ParamLabel label="挂接声纹" apiKey="voicePrint" compact />
                <StudioSelect
                  size="sm"
                  value={ipa.voicePrintId}
                  options={voicePrintOptions}
                  onChange={(v) => patchIpa({ voicePrintId: v }, true)}
                />
              </div>
            </div>
          </div>
        </aside>
      )}
    </div>
  );
};

export default IpaView;
