import React, { useEffect, useRef } from 'react';
import pkg from '../../../package.json';
import { FoxLogo, IconClose } from '../icons/StudioIcons';
import { SegmentedControl } from '../controls';
import { isMacPlatform } from '../../platform/desktop';
import { useStudioStore } from '../../store/useStudioStore';
import type { DisclosureMode } from '../../types/studio';
import '../../views/views.css';

const SAMPLE_RATE_OPTIONS: Array<{ value: string; label: string }> = [
  { value: '24000', label: '24 kHz' },
  { value: '44100', label: '44.1 kHz' },
  { value: '48000', label: '48 kHz' },
];

const OVERSAMPLE_OPTIONS: Array<{ value: string; label: string }> = [
  { value: '1', label: '1×' },
  { value: '2', label: '2×' },
  { value: '4', label: '4×' },
];

const DISCLOSURE_OPTIONS: Array<{ value: DisclosureMode; label: string }> = [
  { value: 'friendly', label: '直白友好' },
  { value: 'bilingual', label: '双语 API' },
  { value: 'expert', label: '专家全展' },
];

export const SettingsPopover: React.FC = () => {
  const open = useStudioStore((s) => s.settingsPopoverOpen);
  const setOpen = useStudioStore((s) => s.setSettingsPopoverOpen);
  const sampleRate = useStudioStore((s) => s.sampleRate);
  const setSampleRate = useStudioStore((s) => s.setSampleRate);
  const oversample = useStudioStore((s) => s.oversample);
  const setOversample = useStudioStore((s) => s.setOversample);
  const disclosure = useStudioStore((s) => s.disclosure);
  const setDisclosure = useStudioStore((s) => s.setDisclosure);
  const catalog = useStudioStore((s) => s.catalog);

  const panelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (!panelRef.current) return;
      if (panelRef.current.contains(e.target as Node)) return;
      // 若点击的是标题栏设置按钮则交由其自身切换
      const el = e.target as HTMLElement | null;
      if (el?.closest('[data-popover-trigger="settings"], [aria-label="引擎设置"]')) return;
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

  const mod = isMacPlatform() ? '⌘' : 'Ctrl+';
  const shortcuts: Array<[string, string]> = [
    ['播放 / 暂停 / 合成', 'Space'],
    ['强制重新合成并试听', `${mod}Enter`],
    ['保存 .kvox 工程', `${mod}S`],
    ['打开工程文件', `${mod}O`],
    ['撤销 / 重做', `${mod}Z / ${mod}⇧Z`],
    ['切换 API 键名显示', `${mod}/`],
    ['打开代码导出抽屉', `${mod}E`],
    ['切换五大工坊', `${mod}1..5`],
    ['播放头自动跟随 / 跳转', 'F'],
    ['歌唱选择 / 画笔工具', 'V / B'],
    ['删除选中音符', 'Del / Backspace'],
    ['音高半音 / 八度微调', '↑ / ↓ (⇧+↑/↓)'],
    ['关闭浮层 / 取消编辑', 'Esc'],
  ];

  return (
    <div
      ref={panelRef}
      className="sv-popover sv-popover--settings"
      role="dialog"
      aria-label="工作室设置"
    >
      <div className="sv-popover__head">
        <span className="sv-section-title">工作室设置</span>
        <button
          type="button"
          className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
          onClick={() => setOpen(false)}
          aria-label="关闭设置"
        >
          <IconClose size={14} />
        </button>
      </div>

      <div className="sv-popover__body">
        <div className="sv-field-col">
          <div className="sv-field-row" style={{ minHeight: 'auto' }}>
            <span style={{ fontSize: 12, fontWeight: 500 }}>全局采样率</span>
            {disclosure !== 'friendly' && <span className="sv-principle-item__api">sampleRate</span>}
          </div>
          <SegmentedControl
            size="sm"
            fullWidth
            value={String(sampleRate)}
            options={SAMPLE_RATE_OPTIONS}
            onChange={(v) => {
              const n = Number(v);
              if (n === 24000 || n === 44100 || n === 48000) setSampleRate(n);
            }}
          />
        </div>

        <div className="sv-field-col">
          <div className="sv-field-row" style={{ minHeight: 'auto' }}>
            <span style={{ fontSize: 12, fontWeight: 500 }}>声门过采样倍率</span>
            {disclosure !== 'friendly' && <span className="sv-principle-item__api">oversample</span>}
          </div>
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

        <div className="sv-field-col">
          <span style={{ fontSize: 12, fontWeight: 500 }}>标签显示模式</span>
          <SegmentedControl
            size="sm"
            fullWidth
            value={disclosure}
            options={DISCLOSURE_OPTIONS}
            onChange={(v) => setDisclosure(v as DisclosureMode)}
          />
        </div>

        <div className="sv-divider" />

        <div className="sv-field-col" style={{ gap: 7 }}>
          <span className="sv-drawer-group__label">常用快捷键</span>
          <div className="sv-shortcut-list">
            {shortcuts.map(([desc, keys]) => (
              <div key={desc} className="sv-shortcut-row">
                <span>{desc}</span>
                <span className="sv-kbd">{keys}</span>
              </div>
            ))}
          </div>
        </div>

        <div className="sv-divider" />

        <div className="sv-about-box">
          <FoxLogo size={34} />
          <div className="sv-about-box__meta">
            <span className="sv-about-box__name">Shiroko Vox v{pkg.version}</span>
            <span className="sv-about-box__sub mono">
              klatt-lf-synth v{catalog?.version ?? '0.7.2'}
            </span>
            <span className="sv-about-box__sub">
              离线 WebAssembly 物理声道引擎 · Tauri v2 桌面端
            </span>
          </div>
        </div>
      </div>
    </div>
  );
};

export default SettingsPopover;
