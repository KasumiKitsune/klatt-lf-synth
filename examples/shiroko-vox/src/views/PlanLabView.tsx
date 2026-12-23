import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type {
  ConsonantDescriptor,
  PhoneticsVoice,
  StopClosureInterval,
  SynthesisKnot,
  SynthesisPlan,
} from 'klatt-lf-synth';
import {
  FlipToggle,
  InlineConfirm,
  NumberStepper,
  ParamLabel,
  SegmentedControl,
  StudioSelect,
} from '../components/controls';
import {
  IconChevronDown,
  IconChevronRight,
  IconPlay,
  IconPlus,
  IconRefresh,
  IconTrash,
  IconUpload,
  IconWaveform,
} from '../components/icons/StudioIcons';
import { AcousticCanvas } from '../components/visualizers/AcousticCanvas';
import { audioPlayer } from '../engine/audioPlayer';
import { synthesizeTab } from '../engine/synthActions';
import { openTextFile } from '../platform/desktop';
import { useStudioStore } from '../store/useStudioStore';
import { formatSynthesisPlanJson } from '../utils/codegen';
import { PLAN_PARAM_META, PRINCIPLES_META, VOICE_LABELS } from '../utils/constants';
import './views.css';

const VOICE_OPTIONS = (Object.keys(VOICE_LABELS) as PhoneticsVoice[]).map((id) => ({
  value: id,
  label: VOICE_LABELS[id].zh,
}));

const VIEW_OPTIONS: Array<{ value: 'visual' | 'table' | 'json'; label: string }> = [
  { value: 'visual', label: '可视化曲线' },
  { value: 'table', label: '节点表格' },
  { value: 'json', label: 'JSON 源码' },
];

const OVERSAMPLE_OPTIONS = [
  { value: '1', label: '1×' },
  { value: '2', label: '2×' },
  { value: '4', label: '4×' },
];

type KnotNumericKey = Exclude<keyof SynthesisKnot, 'nasZeroDirect'>;

const ALL_KNOT_FIELDS: Array<{
  key: KnotNumericKey;
  label: string;
  short: string;
  tooltip: string;
  step: number;
  min?: number;
  max?: number;
}> = [
  { key: 't', label: '时间 (s)', short: '时间', tooltip: '节点在时间轴上的位置（秒）', step: 0.005, min: 0 },
  { key: 'f0', label: '基频 F0', short: '基频', tooltip: '声带基频（Hz），决定音高', step: 1, min: 40, max: 1200 },
  { key: 'av', label: '浊音激励', short: '浊音', tooltip: '声门周期性脉冲幅度（浊音响度）', step: 0.02, min: 0, max: 1.5 },
  { key: 'rd', label: '声门形状', short: 'Rd', tooltip: 'LF 声门波形状参数：越小越紧实，越大越气声', step: 0.02, min: 0.3, max: 2.7 },
  { key: 'ah', label: '送气噪声', short: '送气', tooltip: '声门湍流送气噪声幅度', step: 0.02, min: 0, max: 1.2 },
  { key: 'breathyAh', label: '开相气声', short: '气声', tooltip: '随声门开相调制的呼吸气声成分', step: 0.02, min: 0, max: 1.2 },
  { key: 'tiltDb', label: '频谱倾斜', short: '倾斜', tooltip: '高频滚降斜率（dB）：越大音色越柔和', step: 0.5, min: -10, max: 35 },
  { key: 'f1', label: '共振峰 F1', short: 'F1', tooltip: '第一共振峰频率（Hz），决定开口度与舌位高低', step: 10, min: 120, max: 1500 },
  { key: 'f2', label: '共振峰 F2', short: 'F2', tooltip: '第二共振峰频率（Hz），决定舌位前后与圆唇', step: 15, min: 400, max: 3400 },
  { key: 'f3', label: '共振峰 F3', short: 'F3', tooltip: '第三共振峰频率（Hz），影响卷舌与明亮度', step: 20, min: 1100, max: 4500 },
  { key: 'f4', label: '共振峰 F4', short: 'F4', tooltip: '第四共振峰频率（Hz），影响咽腔与歌手共鸣', step: 25, min: 2200, max: 5500 },
  { key: 'f5', label: '共振峰 F5', short: 'F5', tooltip: '第五共振峰频率（Hz），影响高频空间清晰度', step: 25, min: 3000, max: 6500 },
  { key: 'bw1', label: '带宽 BW1', short: 'BW1', tooltip: '第一共振峰阻尼带宽（Hz）', step: 5, min: 20, max: 800 },
  { key: 'bw2', label: '带宽 BW2', short: 'BW2', tooltip: '第二共振峰阻尼带宽（Hz）', step: 5, min: 30, max: 1000 },
  { key: 'bw3', label: '带宽 BW3', short: 'BW3', tooltip: '第三共振峰阻尼带宽（Hz）', step: 10, min: 40, max: 1400 },
  { key: 'bw4', label: '带宽 BW4', short: 'BW4', tooltip: '第四共振峰阻尼带宽（Hz）', step: 10, min: 60, max: 2000 },
  { key: 'bw5', label: '带宽 BW5', short: 'BW5', tooltip: '第五共振峰阻尼带宽（Hz）', step: 10, min: 80, max: 2500 },
  { key: 'wNas', label: '鼻腔耦合', short: '鼻音', tooltip: '鼻音支路混合权重（0–1）', step: 0.02, min: 0, max: 1 },
  { key: 'nasZeroHz', label: '鼻腔零点', short: '鼻零', tooltip: '鼻腔反共振陷波频率（Hz）', step: 15, min: 150, max: 3000 },
  { key: 'nasPoleHz', label: '鼻腔极点', short: '鼻极', tooltip: '鼻腔共振峰频率（Hz）', step: 15, min: 150, max: 3000 },
  { key: 'wLat', label: '边音耦合', short: '边音', tooltip: '舌侧边音支路权重（/l/ 等）', step: 0.02, min: 0, max: 1 },
  { key: 'voicedStop', label: '浊塞音带', short: '浊塞', tooltip: '浊塞音闭塞期的喉音能量权重', step: 0.02, min: 0, max: 1 },
  { key: 'creak', label: '气泡音', short: '气泡', tooltip: '声带低频挤喉/气泡音强度', step: 0.02, min: 0, max: 1 },
  { key: 'creakIrregularity', label: '气泡不规则度', short: '抖动', tooltip: '气泡音周期抖动的随机程度', step: 0.02, min: 0, max: 1 },
  { key: 'subharmonicMix', label: '次谐波混合', short: '次谐波', tooltip: '半频次谐波混合权重，增强低沉颗粒感', step: 0.02, min: 0, max: 1 },
  { key: 'oqOverride', label: '开相占比覆盖', short: 'OQ', tooltip: '手动覆盖声门开相商 OQ（0.2–0.95）', step: 0.02, min: 0.2, max: 0.95 },
];

const KNOT_FIELD_BY_KEY = Object.fromEntries(
  ALL_KNOT_FIELDS.map((f) => [f.key, f])
) as Record<KnotNumericKey, (typeof ALL_KNOT_FIELDS)[number]>;

const TABLE_COLS: Array<typeof PLAN_PARAM_META[number]['key']> = [
  'f0',
  'f1',
  'f2',
  'f3',
  'av',
  'rd',
  'ah',
  'breathyAh',
  'tiltDb',
  'wNas',
  'creak',
  'subharmonicMix',
];

const DENSE_KNOT_THRESHOLD = 85;
const TABLE_PAGE_SIZE = 80;

function formatKnotNum(val: number | undefined): string | number {
  if (typeof val !== 'number' || !Number.isFinite(val)) return '';
  return Number(val.toFixed(4));
}

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function roundForParam(key: string, val: number): number {
  if (key === 't') return Number(val.toFixed(4));
  if (['f0', 'f1', 'f2', 'f3', 'f4', 'f5', 'bw1', 'bw2', 'bw3', 'bw4', 'bw5', 'nasZeroHz', 'nasPoleHz', 'tiltDb'].includes(key)) {
    return Number(val.toFixed(1));
  }
  return Number(val.toFixed(3));
}

function defaultKnotVal(key: typeof PLAN_PARAM_META[number]['key'], plan: SynthesisPlan): number {
  switch (key) {
    case 'f0':
      return plan.f0Ref || 210;
    case 'f1':
      return 520;
    case 'f2':
      return 1550;
    case 'f3':
      return 2650;
    case 'av':
      return 0.8;
    case 'rd':
      return 1.1;
    case 'tiltDb':
      return 8;
    default:
      return 0;
  }
}

export const PlanLabView: React.FC = () => {
  const planLab = useStudioStore((s) => s.planLab);
  const patchPlanLab = useStudioStore((s) => s.patchPlanLab);
  const loadPlanIntoLab = useStudioStore((s) => s.loadPlanIntoLab);
  const audio = useStudioStore((s) => s.audio);
  const engineReady = useStudioStore((s) => s.engineReady);
  const isSynthesizing = useStudioStore((s) => s.isSynthesizing);
  const oversample = useStudioStore((s) => s.oversample);
  const setOversample = useStudioStore((s) => s.setOversample);
  const principles = useStudioStore((s) => s.principles);
  const setPrinciple = useStudioStore((s) => s.setPrinciple);
  const disclosure = useStudioStore((s) => s.disclosure);
  const customVoicePrints = useStudioStore((s) => s.customVoicePrints);
  const pushUndo = useStudioStore((s) => s.pushUndo);
  const pushToast = useStudioStore((s) => s.pushToast);

  const svgRef = useRef<SVGSVGElement | null>(null);
  const playheadRef = useRef<SVGGElement | null>(null);
  const dragIdxRef = useRef<number | null>(null);
  const jsonUndoPushedRef = useRef(false);
  const jsonUndoTimerRef = useRef<number | null>(null);
  const [dragging, setDragging] = useState(false);
  const [showEventsFold, setShowEventsFold] = useState(false);
  const [hoverInfo, setHoverInfo] = useState<{ t: number; v: number; idx: number | null } | null>(null);
  const [tablePage, setTablePage] = useState(0);
  const [planDirtySinceRender, setPlanDirtySinceRender] = useState(false);
  const showApi = disclosure !== 'friendly';

  useEffect(() => {
    if (audio?.sourceTab === 'plan') {
      setPlanDirtySinceRender(false);
    }
  }, [audio]);

  useEffect(() => {
    return () => {
      if (jsonUndoTimerRef.current !== null) {
        window.clearTimeout(jsonUndoTimerRef.current);
      }
    };
  }, []);

  const voicePrintOptions = useMemo(() => {
    const studioItems = (Object.keys(VOICE_LABELS) as PhoneticsVoice[]).map((v) => ({
      value: `studio:${v}`,
      label: `棚录 · ${VOICE_LABELS[v].zh}`,
    }));
    const customItems = customVoicePrints.map((c) => ({
      value: c.id,
      label: `自定义 · ${c.label}`,
    }));
    return [
      { value: 'studio', label: '跟随音色棚录默认' },
      { value: 'none', label: '禁用声纹（纯 LF+级联）' },
      ...studioItems,
      ...customItems,
    ];
  }, [customVoicePrints]);

  const plan = planLab.plan;
  const activeMeta = useMemo(
    () => PLAN_PARAM_META.find((m) => m.key === planLab.activeParam) ?? PLAN_PARAM_META[0],
    [planLab.activeParam]
  );

  const isDense = Boolean(plan && plan.knots.length > DENSE_KNOT_THRESHOLD);
  const totalPages = plan ? Math.max(1, Math.ceil(plan.knots.length / TABLE_PAGE_SIZE)) : 1;
  const safePage = clamp(tablePage, 0, totalPages - 1);
  const pageStart = safePage * TABLE_PAGE_SIZE;
  const pageEnd = plan ? Math.min(plan.knots.length, pageStart + TABLE_PAGE_SIZE) : 0;

  // 若处于 JSON 视图且外部载入了新计划，延迟按压缩格式生成文本
  useEffect(() => {
    if (planLab.viewMode === 'json' && plan && !planLab.jsonDraft && !planLab.jsonError) {
      patchPlanLab({ jsonDraft: formatSynthesisPlanJson(plan, true), jsonError: null });
    }
  }, [planLab.viewMode, plan, planLab.jsonDraft, planLab.jsonError, patchPlanLab]);

  useEffect(() => {
    if (tablePage !== safePage) setTablePage(safePage);
  }, [tablePage, safePage]);

  const switchViewMode = (mode: 'visual' | 'table' | 'json') => {
    jsonUndoPushedRef.current = false;
    if (mode === 'json' && plan) {
      patchPlanLab({
        viewMode: 'json',
        jsonDraft: formatSynthesisPlanJson(plan, true),
        jsonError: null,
      });
      return;
    }
    if (mode === 'table' && planLab.selectedKnotIndex !== null) {
      setTablePage(Math.floor(planLab.selectedKnotIndex / TABLE_PAGE_SIZE));
    }
    patchPlanLab({ viewMode: mode });
  };

  const commitPlan = (next: SynthesisPlan, recordUndo = false, selectedIdx?: number | null) => {
    if (recordUndo) pushUndo();
    setPlanDirtySinceRender(true);
    const inJsonMode = useStudioStore.getState().planLab.viewMode === 'json';
    patchPlanLab({
      plan: next,
      jsonDraft: inJsonMode ? formatSynthesisPlanJson(next, true) : '',
      jsonError: null,
      ...(selectedIdx !== undefined ? { selectedKnotIndex: selectedIdx } : {}),
    });
  };

  const handleLoadFromSpeech = async () => {
    const snap = await synthesizeTab('speech', false);
    if (!snap) return;
    if (snap.plan) {
      loadPlanIntoLab(snap.plan, `来自朗读 · ${snap.title}`);
      pushToast('已合成朗读并载入声学计划', 'success');
    } else {
      pushToast('未能获取到朗读的声学控制计划', 'warn');
    }
  };

  const handleLoadFromSinging = async () => {
    const existing = useStudioStore.getState().audio;
    if (existing?.sourceTab === 'singing' && existing.plan) {
      loadPlanIntoLab(existing.plan, `来自歌唱 · ${existing.title}`);
      pushToast('已载入当前歌唱声学计划', 'success');
      return;
    }
    const snap = await synthesizeTab('singing', false);
    if (!snap) return;
    if (snap.plan) {
      loadPlanIntoLab(snap.plan, `来自歌唱 · ${snap.title}`);
      pushToast('已载入歌唱声学计划', 'success');
    } else {
      pushToast('当前合唱模式不返回单一计划，请切换独唱后重试', 'warn');
    }
  };

  const handleImportJson = async () => {
    try {
      const file = await openTextFile([{ name: 'SynthesisPlan JSON', extensions: ['json'] }]);
      if (!file) return;
      const parsed = JSON.parse(file.content) as SynthesisPlan;
      if (!parsed || typeof parsed.duration !== 'number' || !Array.isArray(parsed.knots)) {
        throw new Error('缺少必需的 duration 或 knots 数组字段');
      }
      const normalized: SynthesisPlan = {
        ...parsed,
        landmarks: Array.isArray(parsed.landmarks) ? parsed.landmarks : [],
        stopClosures: Array.isArray(parsed.stopClosures) ? parsed.stopClosures : [],
        consonants: Array.isArray(parsed.consonants) ? parsed.consonants : [],
      };
      loadPlanIntoLab(normalized, `导入 · ${file.name}`);
      pushToast(`已导入计划「${file.name}」（${normalized.knots.length} 个节点）`, 'success');
    } catch (err) {
      pushToast(`导入 JSON 失败：${err instanceof Error ? err.message : String(err)}`, 'error');
    }
  };

  // SVG 坐标系常量（使用响应式 viewBox，矢量锐利）
  const VB_W = 820;
  const VB_H = 264;
  const PAD_L = 50;
  const PAD_R = 16;
  const PAD_T = 16;
  const PAD_B = 26;
  const PLOT_W = VB_W - PAD_L - PAD_R;
  const PLOT_H = VB_H - PAD_T - PAD_B;

  const duration = Math.max(0.05, plan?.duration ?? 1);
  const playCtxRef = useRef({ audioSourceTab: audio?.sourceTab, duration });
  playCtxRef.current = { audioSourceTab: audio?.sourceTab, duration };

  const syncPlayhead = useCallback((sec: number) => {
    const g = playheadRef.current;
    if (!g) return;
    const sourceTab = useStudioStore.getState().audio?.sourceTab ?? playCtxRef.current.audioSourceTab;
    if (sourceTab !== 'plan') {
      if (g.style.display !== 'none') g.style.display = 'none';
      return;
    }
    const x = PAD_L + clamp(sec / playCtxRef.current.duration, 0, 1) * PLOT_W;
    if (g.style.display !== '') g.style.display = '';
    g.setAttribute('transform', `translate(${x.toFixed(2)}, 0)`);
  }, [PAD_L, PLOT_W]);

  const hasVisualSvg = Boolean(plan && planLab.viewMode === 'visual');
  useLayoutEffect(() => {
    if (!hasVisualSvg) return;
    syncPlayhead(audioPlayer.getPlayheadSec());
  }, [hasVisualSvg, audio?.sourceTab, duration, syncPlayhead]);

  useEffect(() => {
    if (!hasVisualSvg) return;
    return audioPlayer.subscribe((evt) => syncPlayhead(evt.playheadSec));
  }, [hasVisualSvg, syncPlayhead]);

  const toX = (t: number) => PAD_L + clamp(t / duration, 0, 1) * PLOT_W;
  const toY = (v: number) =>
    PAD_T + (1 - clamp((v - activeMeta.min) / Math.max(1e-6, activeMeta.max - activeMeta.min), 0, 1)) * PLOT_H;

  const clientToData = (clientX: number, clientY: number): { t: number; v: number } => {
    const svg = svgRef.current;
    if (!svg) return { t: 0, v: activeMeta.min };
    const rect = svg.getBoundingClientRect();
    const sx = ((clientX - rect.left) / Math.max(1, rect.width)) * VB_W;
    const sy = ((clientY - rect.top) / Math.max(1, rect.height)) * VB_H;
    const tFrac = clamp((sx - PAD_L) / PLOT_W, 0, 1);
    const vFrac = clamp(1 - (sy - PAD_T) / PLOT_H, 0, 1);
    return {
      t: roundForParam('t', tFrac * duration),
      v: roundForParam(activeMeta.key, activeMeta.min + vFrac * (activeMeta.max - activeMeta.min)),
    };
  };

  const findNearestKnotIndex = (t: number): number | null => {
    if (!plan || plan.knots.length === 0) return null;
    const knots = plan.knots;
    let lo = 0;
    let hi = knots.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (knots[mid].t < t) lo = mid + 1;
      else hi = mid;
    }
    if (lo > 0 && Math.abs(knots[lo - 1].t - t) <= Math.abs(knots[lo].t - t)) {
      return lo - 1;
    }
    return lo;
  };

  const handleKnotPointerDown = (e: React.PointerEvent<SVGCircleElement>, idx: number) => {
    if (e.button !== 0 || !plan) return;
    e.stopPropagation();
    svgRef.current?.setPointerCapture(e.pointerId);
    pushUndo();
    dragIdxRef.current = idx;
    setDragging(true);
    patchPlanLab({ selectedKnotIndex: idx });
  };

  const handleSvgPointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!isDense || e.button !== 0 || !plan || plan.knots.length === 0) return;
    const pt = clientToData(e.clientX, e.clientY);
    const nearest = findNearestKnotIndex(pt.t);
    if (nearest === null) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    pushUndo();
    dragIdxRef.current = nearest;
    setDragging(true);
    patchPlanLab({ selectedKnotIndex: nearest });
  };

  const handleSvgPointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!plan) return;
    const pt = clientToData(e.clientX, e.clientY);
    const idx = dragIdxRef.current;
    if (idx === null || !plan.knots[idx]) {
      if (isDense) {
        const nearest = findNearestKnotIndex(pt.t);
        if (nearest !== null) {
          const nk = plan.knots[nearest];
          const rawVal = nk[activeMeta.key];
          const val = typeof rawVal === 'number' && Number.isFinite(rawVal)
            ? roundForParam(activeMeta.key, rawVal)
            : roundForParam(activeMeta.key, defaultKnotVal(activeMeta.key, plan));
          setHoverInfo({ t: nk.t, v: val, idx: nearest });
          return;
        }
      }
      setHoverInfo({ t: pt.t, v: pt.v, idx: null });
      return;
    }

    const knots = plan.knots.map((k, i) => (i === idx ? { ...k, t: pt.t, [activeMeta.key]: pt.v } : k));
    const targetRef = knots[idx];
    knots.sort((a, b) => a.t - b.t);
    const newIdx = knots.indexOf(targetRef);
    dragIdxRef.current = newIdx;
    setHoverInfo({ t: pt.t, v: pt.v, idx: newIdx });
    commitPlan({ ...plan, knots }, false, newIdx);
  };

  const handleSvgPointerUp = (e: React.PointerEvent<SVGSVGElement>) => {
    if (dragIdxRef.current === null) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    dragIdxRef.current = null;
    setDragging(false);
  };

  const handleSvgDoubleClick = (e: React.MouseEvent<SVGSVGElement>) => {
    if (!plan) return;
    const pt = clientToData(e.clientX, e.clientY);
    const sorted = [...plan.knots].sort((a, b) => a.t - b.t);
    let prev = sorted[0];
    let next = sorted[sorted.length - 1];
    for (let i = 0; i < sorted.length; i++) {
      if (sorted[i].t <= pt.t) prev = sorted[i];
      if (sorted[i].t >= pt.t) {
        next = sorted[i];
        break;
      }
    }
    const base: SynthesisKnot = prev ? { ...prev } : { t: pt.t };
    if (prev && next && next.t > prev.t) {
      const alpha = (pt.t - prev.t) / (next.t - prev.t);
      for (const meta of PLAN_PARAM_META) {
        const a = prev[meta.key];
        const b = next[meta.key];
        if (typeof a === 'number' && typeof b === 'number') {
          base[meta.key] = roundForParam(meta.key, a + (b - a) * alpha);
        }
      }
    }
    base.t = pt.t;
    base[activeMeta.key] = pt.v;
    const nextKnots = [...plan.knots, base].sort((a, b) => a.t - b.t);
    const insertedIdx = nextKnots.indexOf(base);
    commitPlan({ ...plan, knots: nextKnots }, true, insertedIdx);
  };

  const deleteKnot = (idx: number) => {
    if (!plan) return;
    if (plan.knots.length <= 1) {
      pushToast(showApi ? '至少需保留 1 个 SynthesisKnot 控制节点' : '至少需保留 1 个控制节点', 'warn');
      return;
    }
    const nextKnots = plan.knots.filter((_, i) => i !== idx);
    const nextSel = Math.min(idx, nextKnots.length - 1);
    commitPlan({ ...plan, knots: nextKnots }, true, nextSel);
  };

  const updateKnotField = (idx: number, key: KnotNumericKey, raw: string) => {
    if (!plan || !plan.knots[idx]) return;
    const trimmed = raw.trim();
    const nextKnots = [...plan.knots];
    const updated: SynthesisKnot = { ...nextKnots[idx] };
    if (trimmed === '') {
      if (key === 't') return;
      delete updated[key];
    } else {
      const num = Number(trimmed);
      if (!Number.isFinite(num)) return;
      updated[key] = key === 't' ? clamp(num, 0, Math.max(plan.duration, num)) : num;
    }
    nextKnots[idx] = updated;
    if (key === 't') {
      nextKnots.sort((a, b) => a.t - b.t);
      const newIdx = nextKnots.indexOf(updated);
      const newDur = Math.max(plan.duration, updated.t);
      commitPlan({ ...plan, duration: newDur, knots: nextKnots }, false, newIdx);
    } else {
      commitPlan({ ...plan, knots: nextKnots }, false);
    }
  };

  const updateStopClosure = (idx: number, patch: Partial<StopClosureInterval>) => {
    if (!plan) return;
    const next = plan.stopClosures.map((s, i) => (i === idx ? { ...s, ...patch } : s));
    commitPlan({ ...plan, stopClosures: next }, false);
  };

  const updateConsonant = (idx: number, patch: Partial<ConsonantDescriptor>) => {
    if (!plan) return;
    const next = plan.consonants.map((c, i) => (i === idx ? { ...c, ...patch } : c));
    commitPlan({ ...plan, consonants: next }, false);
  };

  const selectedKnot =
    plan && planLab.selectedKnotIndex !== null ? plan.knots[planLab.selectedKnotIndex] ?? null : null;

  const { polylinePoints, areaPathD } = useMemo(() => {
    if (!plan) return { polylinePoints: '', areaPathD: '' };
    const coords: Array<{ x: string; y: string }> = [];
    for (const k of plan.knots) {
      const val = k[activeMeta.key];
      if (typeof val !== 'number' || !Number.isFinite(val)) continue;
      coords.push({ x: toX(k.t).toFixed(1), y: toY(val).toFixed(1) });
    }
    if (coords.length === 0) return { polylinePoints: '', areaPathD: '' };
    const pts = coords.map((c) => `${c.x},${c.y}`).join(' ');
    if (coords.length < 2) return { polylinePoints: pts, areaPathD: '' };
    const baseY = (PAD_T + PLOT_H).toFixed(1);
    const lineSegs = coords.map((c, i) => `${i === 0 ? 'M' : 'L'} ${c.x} ${c.y}`).join(' ');
    const area = `${lineSegs} L ${coords[coords.length - 1].x} ${baseY} L ${coords[0].x} ${baseY} Z`;
    return { polylinePoints: pts, areaPathD: area };
  }, [plan, activeMeta, duration]);

  return (
    <div className="sv-view-shell">
      <div className="sv-view-column">
        <div className="plan-toolbar">
          <div className="plan-toolbar__group" style={{ minWidth: 0 }}>
            <span className="sv-section-title" style={{ flexShrink: 0 }}>声道实验室</span>
            <span
              className="sv-pill-tag"
              title={planLab.sourceLabel}
              style={{ maxWidth: 180, overflow: 'hidden', textOverflow: 'ellipsis', display: 'inline-block', lineHeight: '20px' }}
            >
              {planLab.sourceLabel}
            </span>
            {audio?.plan && (
              <button
                type="button"
                className="sv-btn sv-btn-sm"
                onClick={() => {
                  const prefix =
                    audio.sourceTab === 'speech'
                      ? '来自朗读'
                      : audio.sourceTab === 'ipa'
                        ? '来自音标'
                        : audio.sourceTab === 'singing'
                          ? '来自歌唱'
                          : '来自音频';
                  loadPlanIntoLab(audio.plan!, `${prefix} · ${audio.title}`);
                  pushToast('已载入当前音频的声学计划', 'success');
                }}
              >
                <IconRefresh size={12} />
                <span>载入当前音频</span>
              </button>
            )}
            <button type="button" className="sv-btn sv-btn-sm" onClick={() => void handleImportJson()}>
              <IconUpload size={12} />
              <span>导入 JSON</span>
            </button>
          </div>

          <div className="plan-toolbar__center">
            <SegmentedControl
              size="sm"
              value={planLab.viewMode}
              options={VIEW_OPTIONS}
              onChange={(v) => switchViewMode(v as 'visual' | 'table' | 'json')}
            />
          </div>

          <div className="plan-toolbar__right">
            <button
              type="button"
              className="sv-btn sv-btn-primary sv-btn-sm"
              disabled={!engineReady || isSynthesizing || !plan}
              onClick={() => void synthesizeTab('plan', true)}
            >
              <IconPlay size={12} />
              <span>{isSynthesizing ? '合成中…' : '重新合成'}</span>
            </button>
          </div>
        </div>

        {!plan ? (
          <div className="plan-empty-wrap">
            <div className="plan-empty-card">
              <div
                style={{
                  width: 44,
                  height: 44,
                  borderRadius: 'var(--radius-md)',
                  background: 'var(--accent-tint)',
                  border: '1px solid var(--border-accent, #C0D5EA)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  color: 'var(--accent-primary)',
                }}
              >
                <IconWaveform size={22} />
              </div>
              <div style={{ fontSize: 15, fontWeight: 600 }}>尚未载入声学合成计划</div>
              <div className="sv-muted" style={{ lineHeight: 1.6 }}>
                {disclosure === 'friendly' ? (
                  '可直接在朗读或音标工坊展开波形后点击「送入声道实验室」，或从下方一键生成一份声学控制曲线进行逐点雕琢。'
                ) : (
                  <>
                    可直接在朗读或音标工坊展开波形后点击「送入声道实验室」，或从下方一键生成一份底层{' '}
                    <span className="mono">SynthesisPlan</span> 控制节点曲线进行逐点雕琢。
                  </>
                )}
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', justifyContent: 'center', marginTop: 6 }}>
                <button
                  type="button"
                  className="sv-btn sv-btn-primary"
                  disabled={!engineReady || isSynthesizing}
                  onClick={() => void handleLoadFromSpeech()}
                >
                  <IconPlay size={13} />
                  <span>先合成默认朗读并载入计划</span>
                </button>
                <button
                  type="button"
                  className="sv-btn"
                  disabled={!engineReady || isSynthesizing}
                  onClick={() => void handleLoadFromSinging()}
                >
                  <span>载入当前歌唱计划</span>
                </button>
              </div>
            </div>
          </div>
        ) : (
          <div className="sv-view-scroll sv-view-scroll--compact">
            <div style={{ display: 'flex', flexDirection: 'column', gap: 14, maxWidth: 1080, margin: '0 auto' }}>
              {planLab.viewMode === 'visual' && (
                <>
                  <div className="plan-channel-strip">
                    {PLAN_PARAM_META.map((meta) => {
                      const active = meta.key === activeMeta.key;
                      return (
                        <button
                          key={meta.key}
                          type="button"
                          className={`plan-channel-chip ${active ? 'plan-channel-chip--active' : ''}`}
                          onClick={() => patchPlanLab({ activeParam: meta.key })}
                        >
                          <span className="ac-legend-dot" style={{ background: meta.color }} />
                          <span>{meta.label}</span>
                        </button>
                      );
                    })}
                  </div>

                  <div className="plan-editor-box">
                    <div className="plan-editor-hint">
                      <span>
                        {isDense ? '高密度吸附：按住曲线拖拽最近节点调整 ' : '拖拽节点调整时间与 '}
                        <strong>{activeMeta.label}</strong> · 双击新增 · 右键删除
                      </span>
                      <span className="mono tabular" style={{ color: 'var(--text-tertiary)' }}>
                        {hoverInfo
                          ? `${hoverInfo.idx !== null ? `#${hoverInfo.idx + 1} · ` : ''}${showApi ? 't' : '时间'}=${hoverInfo.t.toFixed(3)}s · ${showApi ? activeMeta.key : activeMeta.label}=${hoverInfo.v}${activeMeta.unit}`
                          : disclosure === 'friendly'
                            ? `${plan.knots.length} 节点 · ${plan.stopClosures.length} 闭塞 · ${plan.consonants.length} 辅音`
                            : `${plan.knots.length} knots · ${plan.stopClosures.length} closures · ${plan.consonants.length} consonants`}
                      </span>
                    </div>

                    <svg
                      ref={svgRef}
                      viewBox={`0 0 ${VB_W} ${VB_H}`}
                      style={{
                        width: '100%',
                        height: 264,
                        background: '#FAF9F6',
                        cursor: dragging ? 'grabbing' : 'crosshair',
                        touchAction: 'none',
                      }}
                      onPointerDown={handleSvgPointerDown}
                      onPointerMove={handleSvgPointerMove}
                      onPointerUp={handleSvgPointerUp}
                      onPointerLeave={() => {
                        if (!dragging) setHoverInfo(null);
                      }}
                      onDoubleClick={handleSvgDoubleClick}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        if (isDense && plan) {
                          const pt = clientToData(e.clientX, e.clientY);
                          const nearest = findNearestKnotIndex(pt.t);
                          if (nearest !== null && Math.abs(toX(plan.knots[nearest].t) - toX(pt.t)) <= 14) {
                            deleteKnot(nearest);
                          }
                        }
                      }}
                    >
                      {/* 水平网格与 Y 轴刻度 */}
                      {[0, 0.25, 0.5, 0.75, 1].map((frac) => {
                        const val = activeMeta.min + frac * (activeMeta.max - activeMeta.min);
                        const y = PAD_T + (1 - frac) * PLOT_H;
                        return (
                          <g key={frac}>
                            <line x1={PAD_L} y1={y} x2={VB_W - PAD_R} y2={y} stroke="#EAE6DE" strokeWidth={1} />
                            <text
                              x={PAD_L - 6}
                              y={y + 3}
                              textAnchor="end"
                              fill="var(--text-tertiary)"
                              fontSize="10"
                              fontFamily="var(--font-mono)"
                            >
                              {Math.abs(val) >= 100 ? Math.round(val) : Number(val.toFixed(2))}
                            </text>
                          </g>
                        );
                      })}

                      {/* 时间 X 轴刻度 */}
                      {[0, 0.2, 0.4, 0.6, 0.8, 1].map((frac) => {
                        const t = frac * duration;
                        const x = PAD_L + frac * PLOT_W;
                        return (
                          <g key={frac}>
                            <line x1={x} y1={PAD_T} x2={x} y2={PAD_T + PLOT_H} stroke="#EFECE5" strokeWidth={1} />
                            <text
                              x={x}
                              y={VB_H - 8}
                              textAnchor={frac === 0 ? 'start' : frac === 1 ? 'end' : 'middle'}
                              fill="var(--text-tertiary)"
                              fontSize="10"
                              fontFamily="var(--font-mono)"
                            >
                              {t.toFixed(2)}s
                            </text>
                          </g>
                        );
                      })}

                      {/* 淡赭色塞音闭塞带 stopClosures */}
                      {plan.stopClosures.map((sc, i) => {
                        const x1 = toX(sc.start);
                        const x2 = toX(sc.end);
                        return (
                          <rect
                            key={`sc-${i}`}
                            x={x1}
                            y={PAD_T}
                            width={Math.max(2, x2 - x1)}
                            height={PLOT_H}
                            fill="rgba(176, 118, 40, 0.14)"
                            stroke="rgba(176, 118, 40, 0.34)"
                            strokeWidth={0.8}
                          />
                        );
                      })}

                      {/* 淡青色辅音事件带 consonants */}
                      {plan.consonants.map((c, i) => {
                        const x1 = toX(c.start);
                        const x2 = toX(c.end);
                        return (
                          <rect
                            key={`cs-${i}`}
                            x={x1}
                            y={PAD_T}
                            width={Math.max(2, x2 - x1)}
                            height={PLOT_H}
                            fill="rgba(46, 122, 128, 0.13)"
                            stroke="rgba(46, 122, 128, 0.3)"
                            strokeWidth={0.8}
                          />
                        );
                      })}

                      {/* landmarks 虚竖线 */}
                      {plan.landmarks.map((t, i) => {
                        const x = toX(t);
                        return (
                          <line
                            key={`lm-${i}`}
                            x1={x}
                            y1={PAD_T}
                            x2={x}
                            y2={PAD_T + PLOT_H}
                            stroke="rgba(93, 98, 107, 0.38)"
                            strokeWidth={1}
                            strokeDasharray="3 3"
                          />
                        );
                      })}

                      {/* 参数折线 */}
                      {areaPathD && (
                        <path d={areaPathD} fill={activeMeta.color} fillOpacity={0.07} pointerEvents="none" />
                      )}
                      {polylinePoints && (
                        <polyline
                          fill="none"
                          stroke={activeMeta.color}
                          strokeWidth={2}
                          strokeLinejoin="round"
                          strokeLinecap="round"
                          points={polylinePoints}
                        />
                      )}

                      {/* 播放头 */}
                      <g ref={playheadRef} className="plan-playhead" style={{ display: 'none', pointerEvents: 'none' }}>
                        <line x1={0} y1={PAD_T} x2={0} y2={PAD_T + PLOT_H} stroke="var(--accent-primary)" strokeWidth={1.5} />
                        <polygon points="-4,0 4,0 0,6" transform={`translate(0, ${PAD_T})`} fill="var(--accent-primary)" />
                      </g>

                      {/* 控制节点（>85 节点自动切换纯折线 + 悬停吸附点，避免点阵糊成粗带与卡顿） */}
                      {!isDense ? (
                        plan.knots.map((k, idx) => {
                          const rawVal = k[activeMeta.key];
                          const defined = typeof rawVal === 'number' && Number.isFinite(rawVal);
                          const val = defined ? rawVal : defaultKnotVal(activeMeta.key, plan);
                          const cx = toX(k.t);
                          const cy = toY(val);
                          const selected = planLab.selectedKnotIndex === idx;
                          return (
                            <circle
                              key={idx}
                              cx={cx}
                              cy={cy}
                              r={selected ? 6 : defined ? 4.2 : 3}
                              fill={selected ? activeMeta.color : '#FFFFFF'}
                              fillOpacity={defined || selected ? 1 : 0.65}
                              stroke={activeMeta.color}
                              strokeWidth={selected ? 2 : 1.5}
                              style={{ cursor: 'grab' }}
                              onPointerDown={(e) => handleKnotPointerDown(e, idx)}
                              onContextMenu={(e) => {
                                e.preventDefault();
                                e.stopPropagation();
                                deleteKnot(idx);
                              }}
                            />
                          );
                        })
                      ) : (
                        <>
                          {hoverInfo && hoverInfo.idx !== null && plan.knots[hoverInfo.idx] && (() => {
                            const hk = plan.knots[hoverInfo.idx];
                            const rawVal = hk[activeMeta.key];
                            const val = typeof rawVal === 'number' && Number.isFinite(rawVal)
                              ? rawVal
                              : defaultKnotVal(activeMeta.key, plan);
                            const hx = toX(hk.t);
                            const hy = toY(val);
                            return (
                              <g pointerEvents="none">
                                <line
                                  x1={hx}
                                  y1={PAD_T}
                                  x2={hx}
                                  y2={PAD_T + PLOT_H}
                                  stroke={activeMeta.color}
                                  strokeOpacity={0.28}
                                  strokeWidth={1}
                                  strokeDasharray="2 2"
                                />
                                {hoverInfo.idx !== planLab.selectedKnotIndex && (
                                  <circle
                                    cx={hx}
                                    cy={hy}
                                    r={4.5}
                                    fill="#FFFFFF"
                                    stroke={activeMeta.color}
                                    strokeWidth={1.8}
                                  />
                                )}
                              </g>
                            );
                          })()}
                          {selectedKnot && planLab.selectedKnotIndex !== null && (() => {
                            const rawVal = selectedKnot[activeMeta.key];
                            const val = typeof rawVal === 'number' && Number.isFinite(rawVal)
                              ? rawVal
                              : defaultKnotVal(activeMeta.key, plan);
                            return (
                              <circle
                                cx={toX(selectedKnot.t)}
                                cy={toY(val)}
                                r={5.6}
                                fill={activeMeta.color}
                                stroke="#FFFFFF"
                                strokeWidth={2}
                                style={{ cursor: 'grab' }}
                                onPointerDown={(e) => handleKnotPointerDown(e, planLab.selectedKnotIndex!)}
                              />
                            );
                          })()}
                        </>
                      )}
                    </svg>
                  </div>

                  {/* 已选节点完整字段微调面板 */}
                  {selectedKnot && planLab.selectedKnotIndex !== null && (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                      <div className="sv-field-row">
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                          <span className="sv-section-title">
                            已选节点 #{planLab.selectedKnotIndex + 1}
                          </span>
                          <span className="sv-principle-item__api">
                            t = {selectedKnot.t.toFixed(4)} s
                          </span>
                        </div>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                          <button
                            type="button"
                            className="sv-btn sv-btn-sm"
                            disabled={planLab.selectedKnotIndex <= 0}
                            onClick={() => patchPlanLab({ selectedKnotIndex: planLab.selectedKnotIndex! - 1 })}
                          >
                            上一个
                          </button>
                          <button
                            type="button"
                            className="sv-btn sv-btn-sm"
                            disabled={planLab.selectedKnotIndex >= plan.knots.length - 1}
                            onClick={() => patchPlanLab({ selectedKnotIndex: planLab.selectedKnotIndex! + 1 })}
                          >
                            下一个
                          </button>
                          <InlineConfirm
                            label="删除节点"
                            confirmLabel="确认删除"
                            icon={<IconTrash size={12} />}
                            onConfirm={() => deleteKnot(planLab.selectedKnotIndex!)}
                          />
                        </div>
                      </div>
                      <div className="plan-knot-grid">
                        {ALL_KNOT_FIELDS.map((field) => {
                          const val = selectedKnot[field.key];
                          return (
                            <div key={field.key} className="plan-knot-field">
                              <ParamLabel
                                label={field.label}
                                apiKey={field.key}
                                tooltip={field.tooltip}
                                compact
                              />
                              <input
                                type="number"
                                className="sv-input"
                                step={field.step}
                                min={field.min}
                                max={field.max}
                                placeholder="—"
                                value={formatKnotNum(val)}
                                onChange={(e) =>
                                  updateKnotField(planLab.selectedKnotIndex!, field.key, e.target.value)
                                }
                              />
                            </div>
                          );
                        })}
                      </div>
                    </div>
                  )}
                </>
              )}

              {planLab.viewMode === 'table' && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                  <div className="sv-field-row" style={{ flexWrap: 'wrap' }}>
                    <span className="sv-section-title">
                      {disclosure === 'friendly'
                        ? `控制节点表（共 ${plan.knots.length} 个）`
                        : `控制节点表 knots（${plan.knots.length}）`}
                    </span>
                    <div className="plan-pager">
                      {totalPages > 1 && (
                        <>
                          <span className="sv-principle-item__api tabular">
                            {pageStart + 1}–{pageEnd} / {plan.knots.length}
                          </span>
                          <button
                            type="button"
                            className="sv-btn sv-btn-sm"
                            disabled={safePage <= 0}
                            onClick={() => setTablePage((p) => Math.max(0, p - 1))}
                          >
                            上一页
                          </button>
                          <button
                            type="button"
                            className="sv-btn sv-btn-sm"
                            disabled={safePage >= totalPages - 1}
                            onClick={() => setTablePage((p) => Math.min(totalPages - 1, p + 1))}
                          >
                            下一页
                          </button>
                        </>
                      )}
                      <button
                        type="button"
                        className="sv-btn sv-btn-sm"
                        onClick={() => {
                          const last = plan.knots[plan.knots.length - 1];
                          const nextT = last ? roundForParam('t', Math.min(plan.duration, last.t + 0.05)) : 0;
                          const copy: SynthesisKnot = last ? { ...last, t: nextT } : { t: 0, f0: plan.f0Ref, av: 0.7 };
                          const knots = [...plan.knots, copy].sort((a, b) => a.t - b.t);
                          const insertedIdx = knots.indexOf(copy);
                          setTablePage(Math.floor(insertedIdx / TABLE_PAGE_SIZE));
                          commitPlan({ ...plan, knots }, true, insertedIdx);
                        }}
                      >
                        <IconPlus size={12} />
                        <span>新增节点</span>
                      </button>
                    </div>
                  </div>

                  <div className="sv-table-wrap" style={{ background: 'var(--bg-surface)', maxHeight: 360, overflow: 'auto' }}>
                    <table className="sv-table mono">
                      <thead>
                        <tr>
                          <th>#</th>
                          <th title="节点在时间轴上的位置（秒）">{showApi ? '时间 t (s)' : '时间 (s)'}</th>
                          {TABLE_COLS.map((c) => {
                            const f = KNOT_FIELD_BY_KEY[c];
                            return (
                              <th key={c} title={`${f.label} (${c}) — ${f.tooltip}`}>
                                {showApi ? `${f.short} ${c}` : f.short}
                              </th>
                            );
                          })}
                          <th />
                        </tr>
                      </thead>
                      <tbody>
                        {plan.knots.slice(pageStart, pageEnd).map((k, relIdx) => {
                          const idx = pageStart + relIdx;
                          return (
                          <tr
                            key={idx}
                            className={planLab.selectedKnotIndex === idx ? 'sv-row-selected' : undefined}
                            onClick={() => patchPlanLab({ selectedKnotIndex: idx })}
                          >
                            <td style={{ color: 'var(--text-tertiary)' }}>{idx + 1}</td>
                            <td>
                              <input
                                type="number"
                                step={0.005}
                                className="sv-table-input mono"
                                value={formatKnotNum(k.t)}
                                onChange={(e) => updateKnotField(idx, 't', e.target.value)}
                              />
                            </td>
                            {TABLE_COLS.map((col) => (
                              <td key={col}>
                                <input
                                  type="number"
                                  step={['av', 'rd', 'ah', 'breathyAh', 'wNas', 'creak', 'subharmonicMix'].includes(col) ? 0.02 : 1}
                                  className="sv-table-input mono"
                                  placeholder="—"
                                  value={formatKnotNum(k[col])}
                                  onChange={(e) => updateKnotField(idx, col, e.target.value)}
                                />
                              </td>
                            ))}
                            <td>
                              <button
                                type="button"
                                className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                                title="删除节点"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  deleteKnot(idx);
                                }}
                              >
                                <IconTrash size={12} />
                              </button>
                            </td>
                          </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>

                  {/* 闭塞带与辅音事件折叠编辑 */}
                  <button
                    type="button"
                    className="speech-fold-header"
                    onClick={() => setShowEventsFold((v) => !v)}
                  >
                    <span className="speech-fold-header__left">
                      {showEventsFold ? <IconChevronDown size={14} /> : <IconChevronRight size={14} />}
                      <span>
                        {showApi
                          ? `闭塞区间 stopClosures（${plan.stopClosures.length}）与辅音事件 consonants（${plan.consonants.length}）`
                          : `塞音闭塞区间（${plan.stopClosures.length}）与辅音噪声事件（${plan.consonants.length}）`}
                      </span>
                    </span>
                    <span className="sv-principle-item__api">{showEventsFold ? '收起' : '展开编辑'}</span>
                  </button>

                  {showEventsFold && (
                    <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
                      <div className="ipa-card" style={{ padding: 12 }}>
                        <div className="sv-field-row">
                          <span className="sv-section-title">
                            {showApi ? '塞音闭塞 stopClosures' : '塞音闭塞区间'}
                          </span>
                          <button
                            type="button"
                            className="sv-btn sv-btn-sm"
                            onClick={() =>
                              commitPlan(
                                {
                                  ...plan,
                                  stopClosures: [...plan.stopClosures, { start: 0, end: 0.04, attenDb: -36 }],
                                },
                                true
                              )
                            }
                          >
                            <IconPlus size={12} />
                            <span>添加</span>
                          </button>
                        </div>
                        <div className="sv-table-wrap">
                          <table className="sv-table mono">
                            <thead>
                              <tr>
                                <th title="闭塞开始时间（秒）">{showApi ? '起点 start' : '起点 (s)'}</th>
                                <th title="闭塞结束时间（秒）">{showApi ? '终点 end' : '终点 (s)'}</th>
                                <th title="闭塞期声音衰减量（dB）">{showApi ? '衰减 attenDb' : '衰减 (dB)'}</th>
                                <th />
                              </tr>
                            </thead>
                            <tbody>
                              {plan.stopClosures.map((sc, i) => (
                                <tr key={i}>
                                  <td>
                                    <input
                                      type="number"
                                      step={0.005}
                                      className="sv-table-input mono"
                                      value={formatKnotNum(sc.start)}
                                      onChange={(e) => updateStopClosure(i, { start: Number(e.target.value) || 0 })}
                                    />
                                  </td>
                                  <td>
                                    <input
                                      type="number"
                                      step={0.005}
                                      className="sv-table-input mono"
                                      value={formatKnotNum(sc.end)}
                                      onChange={(e) => updateStopClosure(i, { end: Number(e.target.value) || 0 })}
                                    />
                                  </td>
                                  <td>
                                    <input
                                      type="number"
                                      step={1}
                                      className="sv-table-input mono"
                                      value={sc.attenDb ?? ''}
                                      placeholder="-36"
                                      onChange={(e) =>
                                        updateStopClosure(i, {
                                          attenDb: e.target.value === '' ? undefined : Number(e.target.value),
                                        })
                                      }
                                    />
                                  </td>
                                  <td>
                                    <button
                                      type="button"
                                      className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                                      onClick={() =>
                                        commitPlan(
                                          { ...plan, stopClosures: plan.stopClosures.filter((_, j) => j !== i) },
                                          true
                                        )
                                      }
                                    >
                                      <IconTrash size={12} />
                                    </button>
                                  </td>
                                </tr>
                              ))}
                              {plan.stopClosures.length === 0 && (
                                <tr>
                                  <td colSpan={4} className="sv-muted" style={{ textAlign: 'center' }}>
                                    无闭塞区间
                                  </td>
                                </tr>
                              )}
                            </tbody>
                          </table>
                        </div>
                      </div>

                      <div className="ipa-card" style={{ padding: 12 }}>
                        <div className="sv-field-row">
                          <span className="sv-section-title">
                            {showApi ? '辅音事件 consonants' : '辅音噪声事件'}
                          </span>
                          <span className="sv-principle-item__api">共 {plan.consonants.length} 条</span>
                        </div>
                        <div className="sv-table-wrap">
                          <table className="sv-table mono">
                            <thead>
                              <tr>
                                <th title="辅音发声方式与噪声类型">{showApi ? '类型 kind' : '类型'}</th>
                                <th title="辅音事件开始时间（秒）">{showApi ? '起点 start' : '起点 (s)'}</th>
                                <th title="辅音事件结束时间（秒）">{showApi ? '终点 end' : '终点 (s)'}</th>
                                <th title="相对噪声幅值比例">{showApi ? '幅度 ampRel' : '相对幅度'}</th>
                                <th />
                              </tr>
                            </thead>
                            <tbody>
                              {plan.consonants.map((c, i) => (
                                <tr key={i}>
                                  <td>{c.kind || c.manner || 'noise'}</td>
                                  <td>
                                    <input
                                      type="number"
                                      step={0.005}
                                      className="sv-table-input mono"
                                      value={formatKnotNum(c.start)}
                                      onChange={(e) => updateConsonant(i, { start: Number(e.target.value) || 0 })}
                                    />
                                  </td>
                                  <td>
                                    <input
                                      type="number"
                                      step={0.005}
                                      className="sv-table-input mono"
                                      value={formatKnotNum(c.end)}
                                      onChange={(e) => updateConsonant(i, { end: Number(e.target.value) || 0 })}
                                    />
                                  </td>
                                  <td>
                                    <input
                                      type="number"
                                      step={0.05}
                                      className="sv-table-input mono"
                                      value={formatKnotNum(c.ampRel)}
                                      placeholder="—"
                                      onChange={(e) =>
                                        updateConsonant(i, {
                                          ampRel: e.target.value === '' ? undefined : Number(e.target.value),
                                        })
                                      }
                                    />
                                  </td>
                                  <td>
                                    <button
                                      type="button"
                                      className="sv-btn sv-btn-sm sv-btn-icon sv-btn-ghost"
                                      onClick={() =>
                                        commitPlan(
                                          { ...plan, consonants: plan.consonants.filter((_, j) => j !== i) },
                                          true
                                        )
                                      }
                                    >
                                      <IconTrash size={12} />
                                    </button>
                                  </td>
                                </tr>
                              ))}
                              {plan.consonants.length === 0 && (
                                <tr>
                                  <td colSpan={5} className="sv-muted" style={{ textAlign: 'center' }}>
                                    无辅音噪声事件
                                  </td>
                                </tr>
                              )}
                            </tbody>
                          </table>
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              )}

              {planLab.viewMode === 'json' && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <div className="sv-field-row">
                    <span className="sv-section-title">
                      {showApi ? 'SynthesisPlan JSON 源码' : '声学计划 JSON 源码'}
                    </span>
                    {planLab.jsonError ? (
                      <span className="sv-pill-tag sv-pill-tag--danger">解析错误：{planLab.jsonError}</span>
                    ) : (
                      <span className="sv-pill-tag sv-pill-tag--safe">已同步有效计划</span>
                    )}
                  </div>
                  <textarea
                    className={`plan-json-editor ${planLab.jsonError ? 'plan-json-editor--error' : ''}`}
                    spellCheck={false}
                    value={planLab.jsonDraft}
                    onBlur={() => {
                      jsonUndoPushedRef.current = false;
                      if (jsonUndoTimerRef.current !== null) {
                        window.clearTimeout(jsonUndoTimerRef.current);
                        jsonUndoTimerRef.current = null;
                      }
                    }}
                    onChange={(e) => {
                      const draft = e.target.value;
                      try {
                        const parsed = JSON.parse(draft) as SynthesisPlan;
                        if (!parsed || typeof parsed.duration !== 'number' || !Array.isArray(parsed.knots)) {
                          patchPlanLab({ jsonDraft: draft, jsonError: '需包含 duration 数值与 knots 数组' });
                          return;
                        }
                        if (!jsonUndoPushedRef.current) {
                          pushUndo();
                          jsonUndoPushedRef.current = true;
                        }
                        if (jsonUndoTimerRef.current !== null) {
                          window.clearTimeout(jsonUndoTimerRef.current);
                        }
                        jsonUndoTimerRef.current = window.setTimeout(() => {
                          jsonUndoPushedRef.current = false;
                          jsonUndoTimerRef.current = null;
                        }, 1200);
                        setPlanDirtySinceRender(true);
                        patchPlanLab({
                          jsonDraft: draft,
                          jsonError: null,
                          plan: {
                            ...parsed,
                            landmarks: Array.isArray(parsed.landmarks) ? parsed.landmarks : [],
                            stopClosures: Array.isArray(parsed.stopClosures) ? parsed.stopClosures : [],
                            consonants: Array.isArray(parsed.consonants) ? parsed.consonants : [],
                          },
                        });
                      } catch (err) {
                        patchPlanLab({
                          jsonDraft: draft,
                          jsonError: err instanceof Error ? err.message : 'JSON 语法无效',
                        });
                      }
                    }}
                  />
                </div>
              )}

              {/* 下方声学输出对比与同步状态提示 */}
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                <div className="sv-field-row" style={{ minHeight: 'auto' }}>
                  <span className="sv-section-title">渲染波形与共振峰对照</span>
                  {!audio ? (
                    <span className="sv-pill-tag">尚未合成音频</span>
                  ) : audio.sourceTab !== 'plan' ? (
                    <span className="sv-pill-tag sv-pill-tag--warn">
                      当前音频来自其他工坊 · 点击「重新合成」预览本计划
                    </span>
                  ) : planDirtySinceRender ? (
                    <span className="sv-pill-tag sv-pill-tag--warn">
                      计划已修改 · 点击「重新合成」更新波形
                    </span>
                  ) : (
                    <span className="sv-pill-tag sv-pill-tag--safe">已同步当前计划音频</span>
                  )}
                </div>
                <AcousticCanvas audio={audio} height={152} compact />
              </div>
            </div>
          </div>
        )}
      </div>

      {/* 右侧 290px 顶层属性与物理开关面板 */}
      <aside className="sv-side-drawer sv-side-drawer--290" aria-label="计划顶层属性">
        <div className="sv-side-drawer__head">
          <h3 className="sv-side-drawer__title">计划属性与声道模型</h3>
        </div>
        <div className="sv-side-drawer__body">
          {plan ? (
            <>
              <div className="sv-drawer-group">
                <div className="sv-drawer-group__label">顶层参数</div>

                <div className="sv-field-row">
                  <ParamLabel label="总时长 (s)" apiKey="duration" compact />
                  <NumberStepper
                    value={Number(plan.duration.toFixed(3))}
                    min={0.05}
                    max={25}
                    step={0.05}
                    onChange={(v) => commitPlan({ ...plan, duration: v }, false)}
                  />
                </div>

                <div className="sv-field-col">
                  <ParamLabel label="基底音色" apiKey="voice" compact />
                  <StudioSelect
                    size="sm"
                    value={plan.voice}
                    options={VOICE_OPTIONS}
                    onChange={(v) => commitPlan({ ...plan, voice: v as PhoneticsVoice }, true)}
                  />
                </div>

                <div className="sv-field-row">
                  <ParamLabel label="参考基频 (Hz)" apiKey="f0Ref" compact />
                  <NumberStepper
                    value={Math.round(plan.f0Ref)}
                    min={60}
                    max={600}
                    step={2}
                    onChange={(v) => commitPlan({ ...plan, f0Ref: v }, false)}
                  />
                </div>

                <div className="sv-field-row">
                  <ParamLabel label="声道缩放" apiKey="vtScale" compact />
                  <NumberStepper
                    value={Number(plan.vtScale.toFixed(2))}
                    min={0.75}
                    max={1.3}
                    step={0.01}
                    onChange={(v) => commitPlan({ ...plan, vtScale: v }, false)}
                  />
                </div>

                <div className="sv-field-row">
                  <ParamLabel label="音高平滑 (s)" apiKey="pitchSmoothSec" compact />
                  <NumberStepper
                    value={Number((plan.pitchSmoothSec ?? 0.012).toFixed(3))}
                    min={0}
                    max={0.2}
                    step={0.002}
                    onChange={(v) => commitPlan({ ...plan, pitchSmoothSec: v }, false)}
                  />
                </div>

                <div className="sv-field-row">
                  <ParamLabel label="随机种子" apiKey="seed" compact />
                  <NumberStepper
                    value={plan.seed}
                    min={0}
                    max={999999}
                    step={1}
                    onChange={(v) => commitPlan({ ...plan, seed: Math.round(v) }, false)}
                  />
                </div>

                <div className="sv-field-row">
                  <ParamLabel label="启用底噪" apiKey="noiseFloorDb" compact />
                  <FlipToggle
                    size="sm"
                    checked={plan.noiseFloorDb !== null}
                    onChange={(on) => commitPlan({ ...plan, noiseFloorDb: on ? -64 : null }, true)}
                  />
                </div>

                {plan.noiseFloorDb !== null && (
                  <div className="sv-field-row">
                    <span className="sv-muted">底噪电平 (dB)</span>
                    <NumberStepper
                      value={plan.noiseFloorDb}
                      min={-96}
                      max={-30}
                      step={2}
                      onChange={(v) => commitPlan({ ...plan, noiseFloorDb: v }, false)}
                    />
                  </div>
                )}

                <div className="sv-field-row">
                  <ParamLabel label="禁用喉部耦合" apiKey="disableLarynxCoupling" compact />
                  <FlipToggle
                    size="sm"
                    checked={Boolean(plan.disableLarynxCoupling)}
                    onChange={(v) => commitPlan({ ...plan, disableLarynxCoupling: v }, true)}
                  />
                </div>

                <div className="sv-field-row">
                  <ParamLabel label="歌唱模式" apiKey="isSinging" compact />
                  <FlipToggle
                    size="sm"
                    checked={Boolean(plan.isSinging)}
                    onChange={(v) => commitPlan({ ...plan, isSinging: v }, true)}
                  />
                </div>
              </div>

              <div className="sv-divider" />
            </>
          ) : (
            <div className="sv-muted">
              {disclosure === 'friendly'
                ? '载入计划后可在此调整总时长、基底音色、参考基频与声道缩放等全局属性。'
                : '载入计划后可在此调整 duration、f0Ref、vtScale 等顶层字段。'}
            </div>
          )}

          <div className="sv-drawer-group">
            <div className="sv-drawer-group__label">声纹与过采样</div>
            <div className="sv-field-col">
              <ParamLabel label="挂接声纹" apiKey="voicePrint" compact />
              <StudioSelect
                size="sm"
                value={planLab.voicePrintId}
                options={voicePrintOptions}
                onChange={(v) => patchPlanLab({ voicePrintId: v })}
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

          <div className="sv-drawer-group">
            <div className="sv-drawer-group__label">
              <span>物理声学原理开关</span>
              {disclosure !== 'friendly' && <span className="sv-principle-item__api">principles</span>}
            </div>
            {PRINCIPLES_META.map((item) => (
              <div key={item.key} className="sv-principle-item" title={item.desc}>
                <div className="sv-principle-item__meta">
                  <span className="sv-principle-item__name">{item.label}</span>
                  {disclosure !== 'friendly' && <span className="sv-principle-item__api">{item.key}</span>}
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
    </div>
  );
};

export default PlanLabView;
