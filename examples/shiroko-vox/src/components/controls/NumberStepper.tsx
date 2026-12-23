import React, { useEffect, useId, useState } from 'react';
import { IconMinus, IconPlus } from '../icons/StudioIcons';
import { ParamLabel } from './ParamLabel';
import './controls.css';

export interface NumberStepperProps {
  label?: string;
  apiKey?: string;
  api?: string;
  tooltip?: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
  unit?: string;
  size?: 'sm' | 'md';
  width?: number | string;
  nullable?: boolean;
  nullLabel?: string;
  onChange: (v: number) => void;
}

function decimalsForStep(step: number): number {
  if (!Number.isFinite(step) || step <= 0) return 0;
  const s = step.toExponential();
  const [mantissa, expStr] = s.split('e');
  const exp = Number(expStr);
  const fracLen = (mantissa.split('.')[1] ?? '').replace(/0+$/, '').length;
  return Math.max(0, Math.min(6, fracLen - exp));
}

function clampOpt(v: number, min?: number, max?: number): number {
  let out = v;
  if (min !== undefined && out < min) out = min;
  if (max !== undefined && out > max) out = max;
  return out;
}

export function NumberStepper({
  label,
  apiKey,
  api,
  tooltip,
  value,
  min,
  max,
  step = 1,
  unit,
  size = 'md',
  width,
  nullable = false,
  nullLabel = '自动',
  onChange,
}: NumberStepperProps) {
  const id = useId();
  const resolvedApiKey = apiKey ?? api;
  const safeStep = step > 0 ? step : 1;
  const decimals = decimalsForStep(safeStep);
  const usesZeroSentinel = nullable && min !== undefined && min > 0;
  const isEmpty = nullable && (!Number.isFinite(value) || (usesZeroSentinel && value === 0));

  const formatVal = (v: number) => (decimals === 0 ? String(Math.round(v)) : String(Number(v.toFixed(decimals))));

  const [focused, setFocused] = useState(false);
  const [text, setText] = useState(() => (isEmpty ? '' : formatVal(value)));

  useEffect(() => {
    if (!focused) {
      setText(isEmpty ? '' : formatVal(value));
    }
  }, [value, isEmpty, focused, decimals]);

  const roundStep = (v: number) => {
    const clamped = clampOpt(v, min, max);
    return Number(clamped.toFixed(decimals));
  };

  const nudge = (delta: number) => {
    if (isEmpty) {
      const base = min !== undefined ? min : 0;
      onChange(roundStep(base));
      return;
    }
    const next = roundStep(value + delta);
    if (next !== value) onChange(next);
  };

  const commit = () => {
    const trimmed = text.trim();
    if (trimmed === '') {
      if (nullable) {
        onChange(usesZeroSentinel ? 0 : Number.NaN);
        return;
      }
      setText(formatVal(value));
      return;
    }
    const parsed = Number.parseFloat(trimmed);
    if (!Number.isFinite(parsed)) {
      setText(isEmpty ? '' : formatVal(value));
      return;
    }
    const next = roundStep(parsed);
    setText(formatVal(next));
    if (next !== value) onChange(next);
  };

  const atMin = !isEmpty && min !== undefined && value <= min;
  const atMax = !isEmpty && max !== undefined && value >= max;

  const rangeHint =
    min !== undefined && max !== undefined
      ? `${min}${unit ?? ''} ~ ${max}${unit ?? ''}`
      : min !== undefined
        ? `≥ ${min}${unit ?? ''}`
        : max !== undefined
          ? `≤ ${max}${unit ?? ''}`
          : undefined;

  const stepper = (
    <div
      className={`sv-stepper${size === 'sm' ? ' sv-stepper-sm' : ''}`}
      style={width !== undefined ? { width } : undefined}
    >
      <button
        type="button"
        className="sv-stepper-btn sv-stepper-btn-dec"
        aria-label={`减少${label ?? ''}`}
        disabled={atMin}
        onClick={(e) => nudge(-safeStep * (e.shiftKey ? 10 : 1))}
      >
        <IconMinus size={11} />
      </button>
      <div className="sv-stepper-mid">
        <input
          id={id}
          type="text"
          inputMode="decimal"
          className="sv-stepper-input"
          aria-label={!label ? resolvedApiKey ?? '数值' : undefined}
          placeholder={nullable ? nullLabel : undefined}
          value={text}
          onFocus={(e) => {
            setFocused(true);
            e.currentTarget.select();
          }}
          onChange={(e) => setText(e.target.value)}
          onBlur={() => {
            setFocused(false);
            commit();
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              commit();
              e.currentTarget.blur();
            } else if (e.key === 'Escape') {
              e.preventDefault();
              setText(isEmpty ? '' : formatVal(value));
              e.currentTarget.blur();
            } else if (e.key === 'ArrowUp') {
              e.preventDefault();
              nudge(safeStep * (e.shiftKey ? 10 : 1));
            } else if (e.key === 'ArrowDown') {
              e.preventDefault();
              nudge(-safeStep * (e.shiftKey ? 10 : 1));
            }
          }}
        />
        {unit && !isEmpty && <span className="sv-stepper-unit">{unit}</span>}
      </div>
      <button
        type="button"
        className="sv-stepper-btn sv-stepper-btn-inc"
        aria-label={`增加${label ?? ''}`}
        disabled={atMax}
        onClick={(e) => nudge(safeStep * (e.shiftKey ? 10 : 1))}
      >
        <IconPlus size={11} />
      </button>
    </div>
  );

  if (!label) return stepper;

  return (
    <div className="sv-stepper-field">
      <ParamLabel label={label} apiKey={resolvedApiKey} tooltip={tooltip} rangeHint={rangeHint} htmlFor={id} compact />
      {stepper}
    </div>
  );
}
