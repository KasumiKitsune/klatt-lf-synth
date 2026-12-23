import React, { useEffect, useRef, useState } from 'react';
import {
  closeWindow,
  getIsWindowMaximized,
  isMacPlatform,
  isTauriRuntime,
  minimizeWindow,
  subscribeWindowResize,
  toggleMaximizeWindow,
} from '../../platform/desktop';
import { useStudioStore } from '../../store/useStudioStore';
import type { DisclosureMode, StudioTab } from '../../types/studio';
import {
  FoxLogo,
  IconClose,
  IconFolderOpen,
  IconIpa,
  IconMaximize,
  IconMinimize,
  IconPlanLab,
  IconRedo,
  IconRestore,
  IconSave,
  IconSettings,
  IconSingPitch,
  IconSpeech,
  IconUndo,
  IconVoicePrint,
} from '../icons/StudioIcons';
import './layout.css';

export interface TitleBarProps {
  onOpenProject: () => void;
  onSaveProject: () => void;
}

const TABS: Array<{
  id: StudioTab;
  label: string;
  shortcut: string;
  Icon: React.ComponentType<{ size?: number; accent?: string }>;
}> = [
  { id: 'speech', label: '人声朗读', shortcut: '1', Icon: IconSpeech },
  { id: 'singing', label: '多人合唱', shortcut: '2', Icon: IconSingPitch },
  { id: 'ipa', label: '音标工坊', shortcut: '3', Icon: IconIpa },
  { id: 'voiceprint', label: '声纹词典', shortcut: '4', Icon: IconVoicePrint },
  { id: 'plan', label: '声道实验室', shortcut: '5', Icon: IconPlanLab },
];

const DISCLOSURE_META: Record<DisclosureMode, { label: string; level: number; tip: string }> = {
  friendly: {
    label: '直白友好',
    level: 1,
    tip: '当前为直白友好模式：仅显示核心中文滑块与旋钮（Ctrl+/ 切换）',
  },
  bilingual: {
    label: '双语 API',
    level: 2,
    tip: '当前为双语 API 模式：同步显示 klatt-lf-synth 参数名（Ctrl+/ 切换）',
  },
  expert: {
    label: '专家全展',
    level: 3,
    tip: '当前为专家全展模式：展开高级声学抽屉与全部参数名（Ctrl+/ 切换）',
  },
};

export const TitleBar: React.FC<TitleBarProps> = ({ onOpenProject, onSaveProject }) => {
  const projectName = useStudioStore((s) => s.projectName);
  const dirty = useStudioStore((s) => s.dirty);
  const activeTab = useStudioStore((s) => s.activeTab);
  const disclosure = useStudioStore((s) => s.disclosure);
  const settingsPopoverOpen = useStudioStore((s) => s.settingsPopoverOpen);
  const canUndo = useStudioStore((s) => s.past.length > 0);
  const canRedo = useStudioStore((s) => s.future.length > 0);

  const setProjectName = useStudioStore((s) => s.setProjectName);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const cycleDisclosure = useStudioStore((s) => s.cycleDisclosure);
  const setSettingsPopoverOpen = useStudioStore((s) => s.setSettingsPopoverOpen);
  const setCodeDrawerOpen = useStudioStore((s) => s.setCodeDrawerOpen);
  const undo = useStudioStore((s) => s.undo);
  const redo = useStudioStore((s) => s.redo);

  const [editingName, setEditingName] = useState(false);
  const [nameDraft, setNameDraft] = useState(projectName);
  const [maximized, setMaximized] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  const inTauri = isTauriRuntime();
  const isMac = isMacPlatform();
  const modKey = isMac ? '⌘' : 'Ctrl+';

  useEffect(() => {
    setNameDraft(projectName);
  }, [projectName]);

  useEffect(() => {
    if (editingName) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editingName]);

  useEffect(() => {
    if (!inTauri) return;
    let active = true;
    getIsWindowMaximized().then((m) => {
      if (active) setMaximized(m);
    });
    let unlisten: (() => void) | undefined;
    subscribeWindowResize((m) => {
      if (active) setMaximized(m);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [inTauri]);

  const commitName = () => {
    setEditingName(false);
    if (nameDraft.trim() && nameDraft.trim() !== projectName) {
      setProjectName(nameDraft.trim());
    } else {
      setNameDraft(projectName);
    }
  };

  const handleBarDoubleClick = async (e: React.MouseEvent<HTMLElement>) => {
    if (!inTauri) return;
    const target = e.target as HTMLElement;
    if (target.closest('button, input, .sv-nav-track')) return;
    setMaximized(await toggleMaximizeWindow());
  };

  const disc = DISCLOSURE_META[disclosure];

  return (
    <header
      className={`sv-titlebar${inTauri && isMac ? ' is-mac-tauri' : ''}`}
      data-tauri-drag-region
      onDoubleClick={handleBarDoubleClick}
    >
      <div className="sv-titlebar-left" data-tauri-drag-region>
        <div className="sv-brand-mark" data-tauri-drag-region>
          <FoxLogo size={24} />
          <span className="sv-brand-name" data-tauri-drag-region>
            Shiroko Vox
          </span>
        </div>
        <span className="sv-titlebar-sep" aria-hidden="true" />
        {editingName ? (
          <input
            ref={inputRef}
            type="text"
            className="sv-project-input"
            value={nameDraft}
            maxLength={48}
            spellCheck={false}
            aria-label="工程名称"
            onChange={(e) => setNameDraft(e.target.value)}
            onBlur={commitName}
            onKeyDown={(e) => {
              if (e.key === 'Enter') commitName();
              if (e.key === 'Escape') {
                e.preventDefault();
                e.stopPropagation();
                setNameDraft(projectName);
                setEditingName(false);
              }
            }}
          />
        ) : (
          <button
            type="button"
            className="sv-project-btn"
            title="点击重命名工程"
            onClick={() => setEditingName(true)}
          >
            <span className="sv-project-name">{projectName}</span>
            {dirty && <span className="sv-dirty-dot" title="有未保存更改" />}
          </button>
        )}
      </div>

      <nav className="sv-nav-track" aria-label="工作区模块">
        {TABS.map(({ id, label, shortcut, Icon }) => {
          const active = activeTab === id;
          return (
            <button
              key={id}
              type="button"
              className={`sv-nav-tab${active ? ' is-active' : ''}`}
              aria-current={active ? 'page' : undefined}
              title={`${label}（${modKey}${shortcut}）`}
              onClick={() => setActiveTab(id)}
            >
              <Icon size={15} accent={active ? 'var(--accent-primary)' : 'currentColor'} />
              <span>{label}</span>
            </button>
          );
        })}
      </nav>

      <div className="sv-titlebar-right" data-tauri-drag-region>
        <div className="sv-tb-group">
          <button
            type="button"
            className="sv-btn sv-btn-ghost sv-btn-sm sv-btn-icon"
            disabled={!canUndo}
            title={`撤销（${modKey}Z）`}
            aria-label="撤销"
            onClick={undo}
          >
            <IconUndo size={15} />
          </button>
          <button
            type="button"
            className="sv-btn sv-btn-ghost sv-btn-sm sv-btn-icon"
            disabled={!canRedo}
            title={`重做（${modKey}Shift+Z）`}
            aria-label="重做"
            onClick={redo}
          >
            <IconRedo size={15} />
          </button>
        </div>

        <span className="sv-titlebar-sep" aria-hidden="true" />

        <div className="sv-tb-group">
          <button
            type="button"
            className="sv-btn sv-btn-ghost sv-btn-sm sv-btn-icon"
            title={`打开 .kvox 工程（${modKey}O）`}
            aria-label="打开工程"
            onClick={onOpenProject}
          >
            <IconFolderOpen size={15} />
          </button>
          <button
            type="button"
            className="sv-btn sv-btn-ghost sv-btn-sm sv-btn-icon"
            title={`保存 .kvox 工程（${modKey}S）`}
            aria-label="保存工程"
            onClick={onSaveProject}
          >
            <IconSave size={15} />
          </button>
        </div>

        <span className="sv-titlebar-sep" aria-hidden="true" />

        <button
          type="button"
          className={`sv-disclosure-pill mode-${disclosure}`}
          title={disc.tip}
          onClick={cycleDisclosure}
        >
          <span className="sv-disclosure-dots" aria-hidden="true">
            <span className={disc.level >= 1 ? 'on' : ''} />
            <span className={disc.level >= 2 ? 'on' : ''} />
            <span className={disc.level >= 3 ? 'on' : ''} />
          </span>
          <span>{disc.label}</span>
        </button>

        <button
          type="button"
          className={`sv-btn sv-btn-sm sv-btn-icon${settingsPopoverOpen ? ' sv-btn-active' : ' sv-btn-ghost'}`}
          title="引擎采样率、过采样与标签模式设置"
          aria-label="引擎设置"
          aria-expanded={settingsPopoverOpen}
          onClick={() => {
            const next = !settingsPopoverOpen;
            if (next) setCodeDrawerOpen(false);
            setSettingsPopoverOpen(next);
          }}
        >
          <IconSettings size={15} />
        </button>

        {inTauri && !isMac && (
          <div className="sv-win-controls">
            <button
              type="button"
              className="sv-win-btn"
              title="最小化"
              aria-label="最小化窗口"
              onClick={() => void minimizeWindow()}
            >
              <IconMinimize size={13} />
            </button>
            <button
              type="button"
              className="sv-win-btn"
              title={maximized ? '还原' : '最大化'}
              aria-label={maximized ? '还原窗口' : '最大化窗口'}
              onClick={async () => setMaximized(await toggleMaximizeWindow())}
            >
              {maximized ? <IconRestore size={13} /> : <IconMaximize size={13} />}
            </button>
            <button
              type="button"
              className="sv-win-btn is-close"
              title="关闭"
              aria-label="关闭窗口"
              onClick={() => void closeWindow()}
            >
              <IconClose size={13} />
            </button>
          </div>
        )}
      </div>
    </header>
  );
};
