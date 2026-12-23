import React, { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import { useStudioStore } from '../../store/useStudioStore';
import { ParamLabel } from './ParamLabel';
import './controls.css';

export interface PillFaderProps {
  label?: string;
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
  bipolar?: boolean;
  safeRange?: [number, number];
  warnBelow?: number;
  warnAbove?: number;
  lowLabel?: string;
  highLabel?: string;
  showValue?: boolean;
  compact?: boolean;
  disabled?: boolean;
  color?: string;
  onChange: (v: number) => void;
  onCommit?: (v: number) => void;
}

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

export function PillFader({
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
  bipolar = false,
  safeRange,
  warnBelow,
  warnAbove,
  lowLabel,
  highLabel,
  showValue = true,
  compact = false,
  disabled = false,
  color,
  onChange,
  onCommit,
}: PillFaderProps) {
  const controlId = useId();
  const hitRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  const [dragging, setDragging] = useState(false);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');

  const span = max > min ? max - min : 1;
  const effectiveStep = step && step > 0 ? step : Number((span / 100).toPrecision(2));
  const decimals = decimalsForStep(effectiveStep);
  const resolvedApiKey = apiKey ?? api;
  const thumbW = compact ? 20 : 24;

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
  const isWarn = (warnBelow !== undefined && safeVal < warnBelow) || (warnAbove !== undefined && safeVal > warnAbove);
  const fillColor = isWarn ? 'var(--status-warn)' : (color ?? 'var(--accent-primary)');
  const ratio = (safeVal - min) / span;
  const zeroRatio = (zeroValue - min) / span;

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

  const dragRef = useRef<{
    pointerId: number;
    lastX: number;
    usableW: number;
    raw: number;
    lastEmitted: number;
    changed: boolean;
  } | null>(null);

  const latestRef = useRef({ safeVal, min, max, span, step, effectiveStep, onChange, onCommit });
  latestRef.current = { safeVal, min, max, span, step, effectiveStep, onChange, onCommit };

  const applySnap = useCallback(
    (rawVal: number, bypassSnap: boolean) => {
      if (bipolar && !bypassSnap && Math.abs(rawVal - zeroValue) <= span * 0.025) {
        return zeroValue;
      }
      return rawVal;
    },
    [bipolar, zeroValue, span]
  );

  const resetToDefault = useCallback(() => {
    if (disabled) return;
    const target = quantize(resolvedDefault, min, max, step);
    if (target !== safeVal) {
      onChange(target);
      onCommit?.(target);
    }
  }, [disabled, resolvedDefault, min, max, step, safeVal, onChange, onCommit]);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (disabled || e.button !== 0 || !hitRef.current) return;
    e.preventDefault();
    hitRef.current.focus();

    if (e.altKey) {
      resetToDefault();
      return;
    }

    const rect = hitRef.current.getBoundingClientRect();
    const usableW = Math.max(1, rect.width - thumbW);
    const thumbCenterX = rect.left + thumbW / 2 + ratio * usableW;
    const hitThumb = Math.abs(e.clientX - thumbCenterX) <= thumbW * 0.65;

    let startRaw = safeVal;
    let lastEmitted = safeVal;
    let changed = false;

    if (!hitThumb) {
      const clickRatio = clamp((e.clientX - (rect.left + thumbW / 2)) / usableW, 0, 1);
      startRaw = min + clickRatio * span;
      const next = quantize(applySnap(startRaw, e.altKey), min, max, step);
      if (next !== safeVal) {
        lastEmitted = next;
        changed = true;
        onChange(next);
      }
    }

    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = {
      pointerId: e.pointerId,
      lastX: e.clientX,
      usableW,
      raw: startRaw,
      lastEmitted,
      changed,
    };
    setDragging(true);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = dragRef.current;
    if (!d || d.pointerId !== e.pointerId) return;
    const dx = e.clientX - d.lastX;
    d.lastX = e.clientX;
    if (dx === 0) return;

    const factor = e.shiftKey ? 0.1 : 1;
    d.raw = clamp(d.raw + (dx / d.usableW) * span * factor, min, max);
    const next = quantize(applySnap(d.raw, e.altKey), min, max, step);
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
    const el = hitRef.current;
    if (!el || disabled) return;
    const onWheel = (e: WheelEvent) => {
      if (document.activeElement !== el && !e.altKey) return;
      e.preventDefault();
      const p = latestRef.current;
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
    const title = label ?? resolvedApiKey ?? '参数';
    openContextMenu(e.clientX, e.clientY, [
      {
        id: 'copy-value',
        label: '复制数值',
        sublabel: displayText,
        onSelect: () => {
          void navigator.clipboard?.writeText(String(safeVal));
          pushToast(`已复制 ${title}：${displayText}`, 'info');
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
    ]);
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

  const trackPos = (r: number) => `calc(${thumbW / 2}px + (100% - ${thumbW}px) * ${r.toFixed(5)})`;
  const thumbLeft = trackPos(ratio);
  const zeroLeft = trackPos(zeroRatio);
  const fillStart = bipolar ? Math.min(zeroRatio, ratio) : 0;
  const fillEnd = bipolar ? Math.max(zeroRatio, ratio) : ratio;
  const hasFill = fillEnd - fillStart > 0.0005;
  const safeStartR = safeRange ? (clamp(Math.min(safeRange[0], safeRange[1]), min, max) - min) / span : 0;
  const safeEndR = safeRange ? (clamp(Math.max(safeRange[0], safeRange[1]), min, max) - min) / span : 0;
  const showHeader = Boolean(label) || showValue;

  return (
    <div
      className={`sv-fader${compact ? ' sv-fader-compact' : ''}${disabled ? ' sv-fader-disabled' : ''}`}
      style={{ '--fader-color': fillColor } as React.CSSProperties}
      onContextMenu={handleContextMenu}
    >
      {showHeader && (
        <div className={`sv-fader-head${!label ? ' sv-fader-head-only-value' : ''}`}>
          {label && (
            <ParamLabel
              label={label}
              apiKey={resolvedApiKey}
              tooltip={tooltip}
              rangeHint={rangeHint}
              htmlFor={controlId}
              compact={compact}
            />
          )}
          {showValue &&
            (editing ? (
              <input
                ref={inputRef}
                type="text"
                inputMode="decimal"
                className="sv-value-input sv-value-input-right"
                aria-label={`${label ?? resolvedApiKey ?? '推子'} 精确数值`}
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
                title="单击输入精确数值，双击推子复位"
              >
                {displayText}
              </button>
            ))}
        </div>
      )}

      <div
        id={controlId}
        ref={hitRef}
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-label={label ?? resolvedApiKey ?? '推子'}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={safeVal}
        aria-valuetext={displayText}
        aria-disabled={disabled || undefined}
        className={`sv-fader-hit${dragging ? ' sv-fader-hit-dragging' : ''}`}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onDoubleClick={resetToDefault}
        onKeyDown={handleKeyDown}
      >
        <div className="sv-fader-rail">
          {safeRange && safeEndR > safeStartR && (
            <div
              className="sv-fader-safe"
              style={{
                left: trackPos(safeStartR),
                right: `calc(100% - ${trackPos(safeEndR)})`,
              }}
              aria-hidden="true"
            />
          )}
          {hasFill && (
            <div
              className="sv-fader-fill"
              style={{
                left: bipolar ? trackPos(fillStart) : '-1px',
                right: `calc(100% - ${trackPos(fillEnd)})`,
                backgroundColor: fillColor,
              }}
            />
          )}
          {bipolar && (
            <span
              className="sv-fader-zero"
              style={{ left: zeroLeft }}
              aria-hidden="true"
            />
          )}
        </div>
        <div className="sv-fader-thumb" style={{ left: thumbLeft }} aria-hidden="true">
          {dragging && <span className="sv-fader-bubble">{displayText}</span>}
          <span className="sv-fader-grip" />
        </div>
      </div>

      {(lowLabel || highLabel) && (
        <div className="sv-fader-ends">
          <span>{lowLabel ?? ''}</span>
          <span>{highLabel ?? ''}</span>
        </div>
      )}
    </div>
  );
}
