import React, { useCallback, useEffect } from 'react';
import { ContextMenu, ToastHost } from './components/controls';
import { CodeExportDrawer } from './components/export/CodeExportDrawer';
import { ExportPopover } from './components/export/ExportPopover';
import { SettingsPopover } from './components/export/SettingsPopover';
import { IconRefresh, IconWarning } from './components/icons/StudioIcons';
import { TitleBar } from './components/layout/TitleBar';
import { TransportBar } from './components/layout/TransportBar';
import { audioPlayer } from './engine/audioPlayer';
import { klattClient } from './engine/klattClient';
import { compileTrackGroundTruth, synthesizeActiveTab } from './engine/synthActions';
import {
  copyToClipboard,
  isEditableElement,
  isTauriRuntime,
  openTextFile,
  saveTextFile,
  setWindowTitle,
} from './platform/desktop';
import { useStudioStore } from './store/useStudioStore';
import type { ContextMenuItem, StudioTab } from './types/studio';
import { parseProjectJson, serializeProject } from './utils/project';
import { IpaView } from './views/IpaView';
import { PlanLabView } from './views/PlanLabView';
import { SingingView } from './views/SingingView';
import { SpeechView } from './views/SpeechView';
import { VoicePrintDictView } from './views/VoicePrintDictView';

const TAB_ORDER: StudioTab[] = ['speech', 'singing', 'ipa', 'voiceprint', 'plan'];

function replaceSelectionText(el: HTMLInputElement | HTMLTextAreaElement, insertText: string): void {
  const start = el.selectionStart ?? el.value.length;
  const end = el.selectionEnd ?? el.value.length;
  const next = el.value.slice(0, start) + insertText + el.value.slice(end);
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
  if (setter) {
    setter.call(el, next);
  } else {
    el.value = next;
  }
  el.setSelectionRange(start + insertText.length, start + insertText.length);
  el.dispatchEvent(new Event('input', { bubbles: true }));
}

export const App: React.FC = () => {
  const activeTab = useStudioStore((s) => s.activeTab);
  const projectName = useStudioStore((s) => s.projectName);
  const dirty = useStudioStore((s) => s.dirty);
  const engineError = useStudioStore((s) => s.engineError);

  const bootEngine = useCallback(async () => {
    const store = useStudioStore.getState();
    store.setEngineError('');
    store.setSynthesizing(false, '正在初始化 Klatt LF WASM 引擎…');
    try {
      const catalog = await klattClient.init();
      useStudioStore.getState().setEngineReady(catalog);
      const firstTrack = useStudioStore.getState().singing.tracks[0];
      if (firstTrack) {
        void compileTrackGroundTruth(firstTrack.id);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      useStudioStore.getState().setEngineError(msg || '无法加载声学合成引擎');
    }
  }, []);

  useEffect(() => {
    void bootEngine();
  }, [bootEngine]);

  useEffect(() => {
    const unsub = audioPlayer.subscribe((evt) => {
      const st = useStudioStore.getState();
      if (evt.reason !== 'tick' || evt.isPlaying !== st.isPlaying) {
        st.setPlaybackState(evt.isPlaying, evt.playheadSec);
      }
    });
    return unsub;
  }, []);

  useEffect(() => {
    void setWindowTitle(`${projectName}${dirty ? ' •' : ''} — Shiroko Vox`);
  }, [projectName, dirty]);

  const handleSaveProject = useCallback(async () => {
    const st = useStudioStore.getState();
    try {
      const json = serializeProject(st);
      const safeName = st.projectName.replace(/[\\/:*?"<>|]/g, '_').trim() || 'shiroko-vox';
      const saved = await saveTextFile(
        json,
        `${safeName}.kvox`,
        [{ name: 'Shiroko Vox 工程文件', extensions: ['kvox', 'json'] }],
        'application/json;charset=utf-8'
      );
      if (saved) {
        st.markClean();
        st.pushToast(`已保存工程「${safeName}.kvox」`, 'success');
      }
    } catch (err) {
      st.pushToast(`保存失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    }
  }, []);

  const loadProjectContent = useCallback(async (content: string, filename: string) => {
    const st = useStudioStore.getState();
    try {
      const parsed = parseProjectJson(content);
      st.hydrateProject(parsed);
      audioPlayer.stop();
      if (st.engineReady) {
        await klattClient.syncJapaneseLexicon(parsed.japaneseLexicon ?? []);
        const activeId = useStudioStore.getState().singing.activeTrackId;
        if (activeId) void compileTrackGroundTruth(activeId);
      }
      st.pushToast(`已载入工程「${parsed.projectName || filename}」`, 'success');
    } catch (err) {
      st.pushToast(`工程解析失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    }
  }, []);

  const handleOpenProject = useCallback(async () => {
    const file = await openTextFile([{ name: 'Shiroko Vox 工程文件', extensions: ['kvox', 'json'] }]);
    if (!file) return;
    await loadProjectContent(file.content, file.name);
  }, [loadProjectContent]);

  // 全局桌面交互与快捷键处理
  useEffect(() => {
    const onContextMenu = (e: MouseEvent) => {
      if (e.defaultPrevented) return;
      e.preventDefault();
      const target = e.target as HTMLElement | null;
      if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
        const hasSelection = (target.selectionEnd ?? 0) > (target.selectionStart ?? 0);
        const selected = hasSelection
          ? target.value.slice(target.selectionStart ?? 0, target.selectionEnd ?? 0)
          : '';
        const readOnly = target.readOnly || target.disabled;
        const items: ContextMenuItem[] = [
          {
            id: 'edit-cut',
            label: '剪切',
            shortcut: 'Ctrl+X',
            disabled: !hasSelection || readOnly,
            onSelect: async () => {
              await copyToClipboard(selected);
              replaceSelectionText(target, '');
              target.focus();
            },
          },
          {
            id: 'edit-copy',
            label: '复制',
            shortcut: 'Ctrl+C',
            disabled: !hasSelection,
            onSelect: () => {
              void copyToClipboard(selected);
              target.focus();
            },
          },
          {
            id: 'edit-paste',
            label: '粘贴',
            shortcut: 'Ctrl+V',
            disabled: readOnly,
            onSelect: async () => {
              try {
                const txt = await navigator.clipboard.readText();
                replaceSelectionText(target, txt);
                target.focus();
              } catch {
                useStudioStore.getState().pushToast('当前环境未授予剪贴板读取权限，请使用快捷键粘贴', 'warn');
              }
            },
          },
          {
            id: 'edit-select-all',
            label: '全选',
            shortcut: 'Ctrl+A',
            dividerBefore: true,
            onSelect: () => {
              target.focus();
              target.select();
            },
          },
        ];
        useStudioStore.getState().openContextMenu(e.clientX, e.clientY, items);
        return;
      }

      const selectedText = window.getSelection()?.toString() ?? '';
      if (selectedText.length > 0) {
        useStudioStore.getState().openContextMenu(e.clientX, e.clientY, [
          {
            id: 'sel-copy',
            label: '复制选中文本',
            shortcut: 'Ctrl+C',
            onSelect: () => void copyToClipboard(selectedText),
          },
        ]);
        return;
      }
      useStudioStore.getState().closeContextMenu();
    };

    const onKeyDown = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      const key = e.key.toLowerCase();
      const editing = isEditableElement(e.target);

      const inCodeDrawer =
        e.target instanceof HTMLElement && Boolean(e.target.closest('.code-drawer'));

      // 在桌面容器内拦截刷新/打印/源码查看/历史导航；文本编辑与代码抽屉保留 Ctrl+F
      if (
        (isTauriRuntime() && (e.key === 'F5' || (mod && key === 'r'))) ||
        (mod && (key === 'p' || key === 'u')) ||
        (mod && key === 'f' && !editing && !inCodeDrawer && !useStudioStore.getState().codeDrawerOpen) ||
        (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight'))
      ) {
        e.preventDefault();
        return;
      }

      if (e.key === 'Escape') {
        if (e.defaultPrevented) return;
        const st = useStudioStore.getState();
        st.closeContextMenu();
        if (st.exportPopoverOpen) st.setExportPopoverOpen(false);
        if (st.settingsPopoverOpen) st.setSettingsPopoverOpen(false);
        if (st.codeDrawerOpen) st.setCodeDrawerOpen(false);
        return;
      }

      if (mod && key === 's') {
        e.preventDefault();
        void handleSaveProject();
        return;
      }

      if (mod && key === 'o') {
        e.preventDefault();
        void handleOpenProject();
        return;
      }

      if (mod && key === 'e') {
        e.preventDefault();
        const st = useStudioStore.getState();
        st.setCodeDrawerOpen(!st.codeDrawerOpen);
        return;
      }

      if (mod && e.key === '/') {
        e.preventDefault();
        useStudioStore.getState().cycleDisclosure();
        return;
      }

      if (mod && e.key === 'Enter') {
        e.preventDefault();
        void synthesizeActiveTab(true);
        return;
      }

      if (mod && !e.shiftKey && !e.altKey && ['1', '2', '3', '4', '5'].includes(e.key)) {
        e.preventDefault();
        const tab = TAB_ORDER[Number(e.key) - 1];
        if (tab) useStudioStore.getState().setActiveTab(tab);
        return;
      }

      if (!editing && mod && key === 'z') {
        e.preventDefault();
        if (e.shiftKey) {
          useStudioStore.getState().redo();
        } else {
          useStudioStore.getState().undo();
        }
        return;
      }

      if (!editing && e.ctrlKey && key === 'y') {
        e.preventDefault();
        useStudioStore.getState().redo();
        return;
      }

      if (!editing && e.code === 'Space') {
        const activeEl = document.activeElement as HTMLElement | null;
        const activeTag = activeEl?.tagName;
        const activeRole = activeEl?.getAttribute('role');
        if (
          activeTag === 'SELECT' ||
          activeRole === 'slider' ||
          activeRole === 'combobox' ||
          activeRole === 'listbox' ||
          activeRole === 'option' ||
          activeRole === 'menuitem' ||
          activeRole === 'switch' ||
          activeRole === 'checkbox'
        ) {
          return;
        }
        e.preventDefault();
        const st = useStudioStore.getState();
        if (!st.engineReady || st.isSynthesizing) return;
        if (st.isPlaying) {
          audioPlayer.pause();
        } else if (st.audio && st.audio.sourceTab === st.activeTab) {
          if (audioPlayer.getPlayheadSec() >= st.audio.duration - 0.04) audioPlayer.seek(0);
          audioPlayer.play();
        } else {
          void synthesizeActiveTab(true);
        }
      }
    };

    const onDragOver = (e: DragEvent) => {
      e.preventDefault();
    };

    const onDrop = (e: DragEvent) => {
      if (e.defaultPrevented) return;
      e.preventDefault();
      const file = e.dataTransfer?.files?.[0];
      if (!file) return;
      if (file.name.toLowerCase().endsWith('.kvox')) {
        void file.text().then((txt) => loadProjectContent(txt, file.name));
      }
    };

    window.addEventListener('contextmenu', onContextMenu);
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('dragover', onDragOver);
    window.addEventListener('drop', onDrop);
    return () => {
      window.removeEventListener('contextmenu', onContextMenu);
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('dragover', onDragOver);
      window.removeEventListener('drop', onDrop);
    };
  }, [handleOpenProject, handleSaveProject, loadProjectContent]);

  return (
    <div className="app-shell">
      <TitleBar onOpenProject={() => void handleOpenProject()} onSaveProject={() => void handleSaveProject()} />

      {engineError && (
        <div className="sv-engine-banner" role="alert">
          <div className="sv-engine-banner-left">
            <IconWarning size={15} color="#B44343" accent="#B44343" />
            <span>声学引擎启动失败：{engineError}</span>
          </div>
          <button type="button" className="sv-btn sv-btn-sm" onClick={() => void bootEngine()}>
            <IconRefresh size={13} />
            <span>重试加载</span>
          </button>
        </div>
      )}

      <main className="app-main">
        {activeTab === 'speech' && <SpeechView />}
        {activeTab === 'singing' && <SingingView />}
        {activeTab === 'ipa' && <IpaView />}
        {activeTab === 'voiceprint' && <VoicePrintDictView />}
        {activeTab === 'plan' && <PlanLabView />}

        <CodeExportDrawer />
        <ExportPopover />
        <SettingsPopover />
      </main>

      <TransportBar />
      <ContextMenu />
      <ToastHost />
    </div>
  );
};

export default App;
