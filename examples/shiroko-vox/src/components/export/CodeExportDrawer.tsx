import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { IconCheck, IconClose, IconCopy, IconDownload } from '../icons/StudioIcons';
import { FlipToggle, SegmentedControl } from '../controls';
import { copyToClipboard, saveTextFile, type FileFilter } from '../../platform/desktop';
import { useStudioStore } from '../../store/useStudioStore';
import type { CodeExportTarget } from '../../types/studio';
import { generateCode, highlightCodeTokens } from '../../utils/codegen';
import '../../views/views.css';

const LINE_HEIGHT = 20;
const OVERSCAN = 18;
const MAX_HIGHLIGHT_LINE_LEN = 1200;

const TARGET_OPTIONS: Array<{ value: CodeExportTarget; label: string }> = [
  { value: 'python', label: 'Python' },
  { value: 'ts-esm', label: 'TS (ESM)' },
  { value: 'browser-wasm', label: 'Browser WASM' },
  { value: 'json', label: 'JSON' },
  { value: 'dsl', label: 'Slash-DSL' },
];

const TARGET_META: Record<
  CodeExportTarget,
  { ext: string; suffix: string; language: string; filter: FileFilter; mime: string }
> = {
  python: {
    ext: 'py',
    suffix: '',
    language: 'python',
    filter: { name: 'Python 脚本', extensions: ['py'] },
    mime: 'text/x-python;charset=utf-8',
  },
  'ts-esm': {
    ext: 'ts',
    suffix: '',
    language: 'ts',
    filter: { name: 'TypeScript 模块', extensions: ['ts', 'mts'] },
    mime: 'text/typescript;charset=utf-8',
  },
  'browser-wasm': {
    ext: 'ts',
    suffix: '_browser',
    language: 'ts',
    filter: { name: 'Browser WASM TypeScript', extensions: ['ts'] },
    mime: 'text/typescript;charset=utf-8',
  },
  json: {
    ext: 'json',
    suffix: '',
    language: 'json',
    filter: { name: 'JSON 配置', extensions: ['json'] },
    mime: 'application/json;charset=utf-8',
  },
  dsl: {
    ext: 'txt',
    suffix: '_score',
    language: 'dsl',
    filter: { name: 'Slash-DSL 乐谱', extensions: ['txt', 'dsl'] },
    mime: 'text/plain;charset=utf-8',
  },
};

function formatByteSize(text: string): string {
  const bytes = text.length;
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

/**
 * 内部面板仅在抽屉打开时挂载，关闭状态下零 store 订阅与零重渲染。
 * 使用固定行高虚拟滚动（每次仅渲染与词法着色可视区 ~60 行），
 * 即使在声道实验室导出包含数百/数千控制节点的 SynthesisPlan 也能即时响应。
 */
const CodeExportDrawerContent: React.FC = () => {
  const setOpen = useStudioStore((s) => s.setCodeDrawerOpen);
  const target = useStudioStore((s) => s.codeExportTarget);
  const setTarget = useStudioStore((s) => s.setCodeExportTarget);
  const pushToast = useStudioStore((s) => s.pushToast);

  const projectName = useStudioStore((s) => s.projectName);
  const activeTab = useStudioStore((s) => s.activeTab);
  const sampleRate = useStudioStore((s) => s.sampleRate);
  const oversample = useStudioStore((s) => s.oversample);
  const principles = useStudioStore((s) => s.principles);
  const speech = useStudioStore((s) => s.speech);
  const ipa = useStudioStore((s) => s.ipa);
  const singing = useStudioStore((s) => s.singing);
  const customVoicePrints = useStudioStore((s) => s.customVoicePrints);
  const japaneseLexicon = useStudioStore((s) => s.japaneseLexicon);
  const plan = useStudioStore((s) => s.planLab.plan);
  const planVoicePrintId = useStudioStore((s) => s.planLab.voicePrintId);

  const [onlyChanged, setOnlyChanged] = useState(true);
  const [includeLexicon, setIncludeLexicon] = useState(true);
  const [includeVoicePrint, setIncludeVoicePrint] = useState(true);
  const [compactPlan, setCompactPlan] = useState(true);
  const [copied, setCopied] = useState(false);

  const scrollerRef = useRef<HTMLDivElement | null>(null);
  const rafRef = useRef<number | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportH, setViewportH] = useState(640);

  const meta = TARGET_META[target];
  const isPlanTab = activeTab === 'plan' && plan !== null && target !== 'dsl';

  const filename = useMemo(() => {
    const slug =
      projectName
        .replace(/[\\/:*?"<>|\s]+/g, '_')
        .replace(/^_+|_+$/g, '')
        .slice(0, 36) || 'shiroko_vox';
    return `${slug}${meta.suffix}.${meta.ext}`;
  }, [projectName, meta]);

  const code = useMemo(() => {
    try {
      return generateCode(target, useStudioStore.getState(), {
        onlyChanged,
        includeLexicon,
        includeVoicePrint,
        compactPlan,
      });
    } catch (err) {
      return `// 代码生成失败：${err instanceof Error ? err.message : String(err)}`;
    }
  }, [
    target,
    onlyChanged,
    includeLexicon,
    includeVoicePrint,
    compactPlan,
    projectName,
    activeTab,
    sampleRate,
    oversample,
    principles,
    speech,
    ipa,
    singing,
    customVoicePrints,
    japaneseLexicon,
    plan,
    planVoicePrintId,
  ]);

  const lines = useMemo(() => code.split('\n'), [code]);
  const totalLines = lines.length;
  const totalHeight = Math.max(LINE_HEIGHT, totalLines * LINE_HEIGHT);
  const gutterCh = Math.max(3, String(totalLines).length);
  const sizeLabel = useMemo(() => formatByteSize(code), [code]);

  useEffect(() => {
    const el = scrollerRef.current;
    if (!el) return;
    const measure = () => {
      const h = el.clientHeight;
      if (h > 0) setViewportH(h);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const el = scrollerRef.current;
    if (el) {
      el.scrollTop = 0;
      el.scrollLeft = 0;
    }
    setScrollTop(0);
  }, [target, activeTab, compactPlan]);

  useEffect(() => {
    return () => {
      if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
    };
  }, []);

  const handleScroll = useCallback((e: React.UIEvent<HTMLDivElement>) => {
    const top = e.currentTarget.scrollTop;
    if (rafRef.current !== null) cancelAnimationFrame(rafRef.current);
    rafRef.current = requestAnimationFrame(() => {
      setScrollTop(top);
      rafRef.current = null;
    });
  }, []);

  const startIdx = Math.max(0, Math.floor(scrollTop / LINE_HEIGHT) - OVERSCAN);
  const endIdx = Math.min(totalLines, Math.ceil((scrollTop + viewportH) / LINE_HEIGHT) + OVERSCAN);

  // 仅对当前可视窗口 + 上下缓冲行执行词法着色，长单行直接跳过正则避免卡顿
  const visibleRows = useMemo(() => {
    const rows: Array<{
      lineNo: number;
      raw: string;
      tokens: ReturnType<typeof highlightCodeTokens>[number] | null;
    }> = [];
    for (let i = startIdx; i < endIdx; i++) {
      const raw = lines[i] ?? '';
      const tokens =
        raw.length > 0 && raw.length <= MAX_HIGHLIGHT_LINE_LEN
          ? highlightCodeTokens(raw, meta.language)[0] ?? null
          : null;
      rows.push({ lineNo: i + 1, raw, tokens });
    }
    return rows;
  }, [lines, startIdx, endIdx, meta.language]);

  const handleCopy = async () => {
    const ok = await copyToClipboard(code);
    if (ok) {
      setCopied(true);
      pushToast(`已复制完整代码（${totalLines} 行 · ${sizeLabel}）`, 'success');
      window.setTimeout(() => setCopied(false), 1600);
    } else {
      pushToast('复制失败，请点击「保存文件」导出完整代码', 'warn');
    }
  };

  const handleSave = async () => {
    try {
      const saved = await saveTextFile(code, filename, [meta.filter], meta.mime);
      if (saved) pushToast(`已保存 ${filename}`, 'success');
    } catch (err) {
      pushToast(`保存失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    }
  };

  return (
    <>
      <div
        className="code-drawer-backdrop"
        onClick={() => setOpen(false)}
        aria-hidden="true"
      />
      <aside className="code-drawer" role="dialog" aria-label="代码导出抽屉">
        <div className="code-drawer__head">
          <SegmentedControl
            size="sm"
            value={target}
            options={TARGET_OPTIONS}
            onChange={(v) => setTarget(v)}
          />
          <button
            type="button"
            className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
            onClick={() => setOpen(false)}
            aria-label="关闭代码导出"
          >
            <IconClose size={14} />
          </button>
        </div>

        <div className="code-drawer__opts">
          <div className="code-drawer__toggles">
            <FlipToggle
              size="sm"
              label="仅改动参数"
              checked={onlyChanged}
              disabled={target === 'json' || target === 'dsl'}
              onChange={setOnlyChanged}
            />
            <FlipToggle
              size="sm"
              label="含日语词典"
              checked={includeLexicon}
              disabled={target === 'json' || target === 'dsl'}
              onChange={setIncludeLexicon}
            />
            <FlipToggle
              size="sm"
              label="含声纹代码"
              checked={includeVoicePrint}
              disabled={target === 'json' || target === 'dsl'}
              onChange={setIncludeVoicePrint}
            />
            {isPlanTab && (
              <FlipToggle
                size="sm"
                label="单行压缩节点"
                tooltip="每个控制点单行排布并舍入浮点尾噪（保留 4 位小数），显著缩减行数"
                checked={compactPlan}
                onChange={setCompactPlan}
              />
            )}
          </div>
        </div>

        <div className="code-drawer__filebar">
          <span className="code-drawer__filename tabular">
            {filename} · {totalLines.toLocaleString()} 行 · {sizeLabel}
          </span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
            <button type="button" className="sv-btn sv-btn-sm" onClick={() => void handleCopy()}>
              {copied ? <IconCheck size={12} color="var(--status-safe)" /> : <IconCopy size={12} />}
              <span>{copied ? '已复制' : '复制全部'}</span>
            </button>
            <button type="button" className="sv-btn sv-btn-primary sv-btn-sm" onClick={() => void handleSave()}>
              <IconDownload size={12} />
              <span>保存文件</span>
            </button>
          </div>
        </div>

        <div
          ref={scrollerRef}
          className="code-drawer__body code-drawer__body--virtual"
          onScroll={handleScroll}
        >
          <div
            className="code-virtual-spacer"
            style={{
              height: totalHeight,
              ['--code-gutter-w' as string]: `${gutterCh + 2.2}ch`,
            }}
          >
            <div
              className="code-virtual-slice"
              style={{ transform: `translateY(${startIdx * LINE_HEIGHT}px)` }}
            >
              {visibleRows.map((row) => (
                <div
                  key={row.lineNo}
                  className="code-vline"
                  style={{ height: LINE_HEIGHT, lineHeight: `${LINE_HEIGHT}px` }}
                >
                  <span className="code-vline-no">{row.lineNo}</span>
                  <span className="code-vline-src selectable">
                    {row.tokens
                      ? row.tokens.map((tok, tokIdx) =>
                          tok.className ? (
                            <span key={tokIdx} className={tok.className}>
                              {tok.text}
                            </span>
                          ) : (
                            <React.Fragment key={tokIdx}>{tok.text}</React.Fragment>
                          )
                        )
                      : row.raw || ' '}
                  </span>
                </div>
              ))}
            </div>
          </div>
        </div>
      </aside>
    </>
  );
};

export const CodeExportDrawer: React.FC = () => {
  const open = useStudioStore((s) => s.codeDrawerOpen);
  if (!open) return null;
  return <CodeExportDrawerContent />;
};

export default CodeExportDrawer;
