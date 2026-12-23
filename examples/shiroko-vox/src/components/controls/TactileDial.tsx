import React, { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import { useStudioStore } from '../../store/useStudioStore';
import { ParamLabel } from './ParamLabel';
import './controls.css';

export interface TactileDialProps {
  label: string;
  apiKey?: string;
  api?: string;
  tooltip?: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  defaultValue?: number;
  unit?: string;
  formatValue?: (v: number) => string;
  size?: 'sm' | 'md' | 'lg';
  bipolar?: boolean;
  safeRange?: [number, number];
  warnBelow?: number;
  warnAbove?: number;
  lowLabel?: string;
  highLabel?: string;
  reserveEndSpace?: boolean;
  disabled?: boolean;
  compact?: boolean;
  onChange: (v: number) => void;
  onCommit?: (v: number) => void;
}

const DIAL_METRICS = {
  sm: { cap: 32, svg: 44, r: 19.25, stroke: 2.6, pinW: 2.5, pinH: 7.5, pinTop: 4 },
  md: { cap: 46, svg: 60, r: 27, stroke: 3.1, pinW: 3, pinH: 10.5, pinTop: 5.5 },
  lg: { cap: 54, svg: 70, r: 31.75, stroke: 3.4, pinW: 3.25, pinH: 12.5, pinTop: 6.5 },
} as const;

const MIN_ANGLE = -135;
const MAX_ANGLE = 135;
const SWEEP_DEG = MAX_ANGLE - MIN_ANGLE;
const DRAG_SPAN_PX = 140;

function clamp(v: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, v));
}

function decimalsForStep(step: number): number {
  if (!Number.isFinite(step) || step <= 0) return 2;
  const s = step.toExponential();
  const [mantissa, expStr] = s.split('e');
  const exp = Number(expStr);
  const fracLen = (mantissa.split('.')[1] ?? '').replace(/0+$/, '').length;
  return Math.max(0, Math.min(6, fracLen - exp));
}

function quantize(v: number, min: number, max: number, step?: number): number {
  const clamped = clamp(v, min, max);
  if (!step || step <= 0) return Number(clamped.toFixed(4));
  const dec = decimalsForStep(step);
  const snapped = Math.round((clamped - min) / step) * step + min;
  return clamp(Number(snapped.toFixed(dec)), min, max);
}

function polarPoint(cx: number, cy: number, r: number, degFromTop: number) {
  const rad = ((degFromTop - 90) * Math.PI) / 180;
  return {
    x: cx + r * Math.cos(rad),
    y: cy + r * Math.sin(rad),
  };
}

function describeArc(cx: number, cy: number, r: number, startDeg: number, endDeg: number): string {
  if (Math.abs(endDeg - startDeg) < 0.15) return '';
  const s = Math.min(startDeg, endDeg);
  const e = Math.max(startDeg, endDeg);
  const p1 = polarPoint(cx, cy, r, s);
  const p2 = polarPoint(cx, cy, r, e);
  const largeArc = e - s > 180 ? 1 : 0;
  return `M ${p1.x.toFixed(2)} ${p1.y.toFixed(2)} A ${r} ${r} 0 ${largeArc} 1 ${p2.x.toFixed(2)} ${p2.y.toFixed(2)}`;
}

export function TactileDial({
  label,
  apiKey,
  api,
  tooltip,
  value,
  min,
  max,
  step,
  defaultValue,
  unit,
  formatValue,
  size = 'md',
  bipolar = false,
  safeRange,
  warnBelow,
  warnAbove,
  lowLabel,
  highLabel,
  reserveEndSpace = false,
  disabled = false,
  compact = false,
  onChange,
  onCommit,
}: TactileDialProps) {
  const controlId = useId();
  const stageRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  const [dragging, setDragging] = useState(false);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');

  const span = max > min ? max - min : 1;
  const effectiveStep = step && step > 0 ? step : Number((span / 100).toPrecision(2));
  const decimals = decimalsForStep(effectiveStep);
  const zeroValue = useMemo(() => {
    if (min <= 0 && max >= 0) return 0;
    if (defaultValue !== undefined && defaultValue >= min && defaultValue <= max) return defaultValue;
    return min + span / 2;
  }, [min, max, span, defaultValue]);

  const resolvedDefault = useMemo(() => {
    if (defaultValue !== undefined) return clamp(defaultValue, min, max);
    return bipolar ? zeroValue : min;
  }, [defaultValue, bipolar, zeroValue, min, max]);

  const safeVal = clamp(Number.isFinite(value) ? value : resolvedDefault, min, max);
  const isWarn =
    (warnBelow !== undefined && safeVal < warnBelow) ||
    (warnAbove !== undefined && safeVal > warnAbove);

  const fmt = useCallback(
    (v: number) => {
      if (formatValue) return formatValue(v);
      const numStr = decimals === 0 ? String(Math.round(v)) : v.toFixed(decimals);
      const signed = bipolar && v > 0 && min < 0 ? `+${numStr}` : numStr;
      return unit ? `${signed}${unit}` : signed;
    },
    [formatValue, decimals, bipolar, min, unit]
  );

  const displayText = fmt(safeVal);
  const rangeHint = useMemo(() => {
    const base = `${fmt(min)} ~ ${fmt(max)}`;
    return defaultValue !== undefined ? `${base} · 默认 ${fmt(defaultValue)}` : base;
  }, [fmt, min, max, defaultValue]);

  const toAngle = (v: number) => MIN_ANGLE + ((clamp(v, min, max) - min) / span) * SWEEP_DEG;
  const valDeg = toAngle(safeVal);
  const zeroDeg = toAngle(zeroValue);

  const dragRef = useRef<{
    pointerId: number;
    lastY: number;
    raw: number;
    lastEmitted: number;
    changed: boolean;
  } | null>(null);

  const latestPropsRef = useRef({ safeVal, min, max, span, step, effectiveStep, bipolar, zeroValue, onChange, onCommit });
  latestPropsRef.current = { safeVal, min, max, span, step, effectiveStep, bipolar, zeroValue, onChange, onCommit };

  const resetToDefault = useCallback(() => {
    if (disabled) return;
    const target = quantize(resolvedDefault, min, max, step);
    if (target !== safeVal) {
      onChange(target);
      onCommit?.(target);
    }
  }, [disabled, resolvedDefault, min, max, step, safeVal, onChange, onCommit]);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (disabled || e.button !== 0) return;
    e.preventDefault();
    stageRef.current?.focus();

    if (e.altKey) {
      resetToDefault();
      return;
    }

    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = {
      pointerId: e.pointerId,
      lastY: e.clientY,
      raw: safeVal,
      lastEmitted: safeVal,
      changed: false,
    };
    setDragging(true);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d || d.pointerId !== e.pointerId) return;
    const dy = d.lastY - e.clientY;
    d.lastY = e.clientY;
    if (dy === 0) return;

    const factor = e.shiftKey ? 0.1 : 1;
    d.raw = clamp(d.raw + (dy / DRAG_SPAN_PX) * span * factor, min, max);

    let candidate = d.raw;
    if (bipolar && !e.altKey && Math.abs(candidate - zeroValue) <= span * 0.028) {
      candidate = zeroValue;
    }
    const next = quantize(candidate, min, max, step);
    if (next !== d.lastEmitted) {
      d.lastEmitted = next;
      d.changed = true;
      onChange(next);
    }
  };

  const endDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d || d.pointerId !== e.pointerId) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    dragRef.current = null;
    setDragging(false);
    if (d.changed) {
      onCommit?.(d.lastEmitted);
    }
  };

  useEffect(() => {
    const el = stageRef.current;
    if (!el || disabled) return;
    const onWheel = (e: WheelEvent) => {
      if (document.activeElement !== el && !e.altKey) return;
      e.preventDefault();
      const p = latestPropsRef.current;
      const dir = e.deltaY < 0 ? 1 : -1;
      const wheelStep = p.effectiveStep * (e.shiftKey ? 0.1 : 1);
      const qStep = e.shiftKey && (!p.step || p.step < 1) ? wheelStep : p.step;
      const next = quantize(p.safeVal + dir * wheelStep, p.min, p.max, qStep);
      if (next !== p.safeVal) {
        p.onChange(next);
        p.onCommit?.(next);
      }
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [disabled]);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (disabled) return;
    let next: number | null = null;
    const fine = e.shiftKey && (!step || step < 1) ? 0.1 : 1;
    const coarse = Math.max(effectiveStep * 10, span * 0.1);
    switch (e.key) {
      case 'ArrowUp':
      case 'ArrowRight':
        next = quantize(safeVal + effectiveStep * fine, min, max, fine < 1 ? effectiveStep * fine : step);
        break;
      case 'ArrowDown':
      case 'ArrowLeft':
        next = quantize(safeVal - effectiveStep * fine, min, max, fine < 1 ? effectiveStep * fine : step);
        break;
      case 'PageUp':
        next = quantize(safeVal + coarse, min, max, step);
        break;
      case 'PageDown':
        next = quantize(safeVal - coarse, min, max, step);
        break;
      case 'Home':
        next = min;
        break;
      case 'End':
        next = max;
        break;
      default:
        return;
    }
    e.preventDefault();
    if (next !== null && next !== safeVal) {
      onChange(next);
      onCommit?.(next);
    }
  };

  const handleContextMenu = (e: React.MouseEvent) => {
    if (disabled) return;
    e.preventDefault();
    const { openContextMenu, pushToast } = useStudioStore.getState();
    const defTarget = quantize(resolvedDefault, min, max, step);
    const items = [
      {
        id: 'copy-value',
        label: '复制数值',
        sublabel: displayText,
        onSelect: () => {
          void navigator.clipboard?.writeText(String(safeVal));
          pushToast(`已复制 ${label}：${displayText}`, 'info');
        },
      },
      {
        id: 'reset-default',
        label: '复位默认',
        sublabel: fmt(defTarget),
        disabled: safeVal === defTarget,
        dividerBefore: true,
        onSelect: () => {
          onChange(defTarget);
          onCommit?.(defTarget);
        },
      },
    ];
    openContextMenu(e.clientX, e.clientY, items);
  };

  const beginEdit = () => {
    if (disabled) return;
    setDraft(decimals === 0 ? String(Math.round(safeVal)) : String(Number(safeVal.toFixed(decimals))));
    setEditing(true);
  };

  useEffect(() => {
    if (editing) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editing]);

  const commitEdit = () => {
    setEditing(false);
    const parsed = Number.parseFloat(draft.trim());
    if (!Number.isFinite(parsed)) return;
    const next = quantize(parsed, min, max, step);
    if (next !== safeVal) {
      onChange(next);
      onCommit?.(next);
    }
  };

  const m = DIAL_METRICS[size];
  const center = m.svg / 2;
  const trackPath = describeArc(center, center, m.r, MIN_ANGLE, MAX_ANGLE);
  const safePath = safeRange
    ? describeArc(center, center, m.r, toAngle(safeRange[0]), toAngle(safeRange[1]))
    : '';
  const activePath = describeArc(center, center, m.r, bipolar ? zeroDeg : MIN_ANGLE, valDeg);
  const zeroTick = bipolar ? polarPoint(center, center, m.r + m.stroke * 0.72, zeroDeg) : null;
  const zeroTickInner = bipolar ? polarPoint(center, center, m.r - m.stroke * 0.62, zeroDeg) : null;

  const rootCls = ['sv-dial', compact ? 'sv-dial-compact' : '', disabled ? 'sv-dial-disabled' : '']
    .filter(Boolean)
    .join(' ');
  const stageCls = [
    'sv-dial-stage',
    dragging ? 'sv-dial-stage-dragging' : '',
    isWarn ? 'sv-dial-stage-warn' : '',
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <div className={rootCls} onContextMenu={handleContextMenu}>
      <ParamLabel
        label={label}
        apiKey={apiKey ?? api}
        tooltip={tooltip}
        rangeHint={rangeHint}
        htmlFor={controlId}
        compact={compact}
        align="center"
      />
      <div
        id={controlId}
        ref={stageRef}
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-label={label}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={safeVal}
        aria-valuetext={displayText}
        aria-disabled={disabled || undefined}
        className={stageCls}
        style={{ width: m.svg, height: m.svg }}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onDoubleClick={resetToDefault}
        onKeyDown={handleKeyDown}
      >
        <svg width={m.svg} height={m.svg} viewBox={`0 0 ${m.svg} ${m.svg}`} className="sv-dial-svg" aria-hidden="true">
          <path d={trackPath} fill="none" stroke="var(--border-subtle)" strokeWidth={m.stroke} strokeLinecap="round" />
          {safePath && (
            <path d={safePath} fill="none" stroke="var(--status-safe-track)" strokeWidth={m.stroke} strokeLinecap="round" />
          )}
          {zeroTick && zeroTickInner && (
            <line
              x1={zeroTickInner.x}
              y1={zeroTickInner.y}
              x2={zeroTick.x}
              y2={zeroTick.y}
              stroke="var(--rim-active)"
              strokeWidth={1.5}
              strokeLinecap="round"
            />
          )}
          {activePath && (
            <path
              d={activePath}
              fill="none"
              stroke={isWarn ? 'var(--status-warn)' : 'var(--accent-primary)'}
              strokeWidth={m.stroke}
              strokeLinecap="round"
            />
          )}
        </svg>
        <div className="sv-dial-cap" style={{ width: m.cap, height: m.cap }}>
          <div className="sv-dial-rotor" style={{ transform: `rotate(${valDeg.toFixed(2)}deg)` }}>
            <span
              className="sv-dial-pin"
              style={{ width: m.pinW, height: m.pinH, top: m.pinTop }}
            />
          </div>
        </div>
      </div>

      {(lowLabel || highLabel || reserveEndSpace) && (
        <div className="sv-dial-ends" aria-hidden={!lowLabel && !highLabel ? true : undefined}>
          <span>{lowLabel ?? ''}</span>
          <span>{highLabel ?? ''}</span>
        </div>
      )}

      {editing ? (
        <input
          ref={inputRef}
          type="text"
          inputMode="decimal"
          className="sv-value-input"
          aria-label={`${label} 精确数值`}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commitEdit}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              commitEdit();
            } else if (e.key === 'Escape') {
              e.preventDefault();
              setEditing(false);
            }
          }}
        />
      ) : (
        <button
          type="button"
          className={`sv-value-btn${isWarn ? ' sv-value-btn-warn' : ''}`}
          disabled={disabled}
          onClick={beginEdit}
          title="单击输入精确数值，双击旋钮复位"
        >
          {displayText}
        </button>
      )}
    </div>
  );
}
