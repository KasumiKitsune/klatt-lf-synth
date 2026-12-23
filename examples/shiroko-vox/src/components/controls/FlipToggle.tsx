import React, { useId } from 'react';
import { ParamLabel } from './ParamLabel';
import './controls.css';

export interface FlipToggleProps {
  label?: string;
  apiKey?: string;
  api?: string;
  tooltip?: string;
  checked: boolean;
  disabled?: boolean;
  size?: 'sm' | 'md';
  onChange: (checked: boolean) => void;
}

export function FlipToggle({
  label,
  apiKey,
  api,
  tooltip,
  checked,
  disabled = false,
  size = 'md',
  onChange,
}: FlipToggleProps) {
  const id = useId();
  const resolvedApiKey = apiKey ?? api;
  const isSm = size === 'sm';

  const switchBtn = (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={!label ? resolvedApiKey ?? '开关' : undefined}
      disabled={disabled}
      className={`sv-toggle sv-toggle-${size}${checked ? ' sv-toggle-checked' : ''}`}
      onClick={() => onChange(!checked)}
    >
      <span className="sv-toggle-glyph sv-toggle-glyph-on" aria-hidden="true">
        <svg width={isSm ? 5 : 6} height={isSm ? 7 : 8} viewBox="0 0 6 8" fill="none">
          <line x1="3" y1="1" x2="3" y2="7" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        </svg>
      </span>
      <span className="sv-toggle-glyph sv-toggle-glyph-off" aria-hidden="true">
        <svg width={isSm ? 7 : 8} height={isSm ? 7 : 8} viewBox="0 0 8 8" fill="none">
          <circle cx="4" cy="4" r="2.5" stroke="currentColor" strokeWidth="1.4" />
        </svg>
      </span>
      <span className="sv-toggle-thumb" aria-hidden="true" />
    </button>
  );

  if (!label) return switchBtn;

  return (
    <div className="sv-toggle-field">
      <ParamLabel label={label} apiKey={resolvedApiKey} tooltip={tooltip} htmlFor={id} compact={isSm} />
      {switchBtn}
    </div>
  );
}

export interface MiniLatchProps {
  label?: string;
  children?: React.ReactNode;
  title?: string;
  active: boolean;
  tone?: 'accent' | 'warn' | 'danger' | 'safe';
  onClick: () => void;
}

export function MiniLatch({ label, children, title, active, tone = 'accent', onClick }: MiniLatchProps) {
  return (
    <button
      type="button"
      title={title}
      aria-pressed={active}
      className={`sv-latch sv-latch-${tone}${active ? ' sv-latch-active' : ''}`}
      onClick={onClick}
    >
      {label ?? children}
    </button>
  );
}

export type TriStateValue = 'inherit' | 'off' | 'custom';

export interface TriStateToggleProps<T extends string = TriStateValue> {
  label?: string;
  apiKey?: string;
  api?: string;
  tooltip?: string;
  options?: ReadonlyArray<{ value: T; label: string }>;
  value: T;
  onChange: (v: T) => void;
}

const TRI_OPTIONS: ReadonlyArray<{ value: TriStateValue; label: string }> = [
  { value: 'inherit', label: '继承' },
  { value: 'off', label: '关闭' },
  { value: 'custom', label: '自定义' },
];

export function TriStateToggle<T extends string = TriStateValue>({
  label,
  apiKey,
  api,
  tooltip,
  options,
  value,
  onChange,
}: TriStateToggleProps<T>) {
  const resolvedApiKey = apiKey ?? api;
  const items = (options ?? TRI_OPTIONS) as ReadonlyArray<{ value: T; label: string }>;

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (items.length === 0) return;
    const idx = items.findIndex((o) => o.value === value);
    if (e.key === 'ArrowRight') {
      e.preventDefault();
      onChange(items[(idx + 1) % items.length].value);
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      onChange(items[(idx - 1 + items.length) % items.length].value);
    }
  };

  const group = (
    <div
      role="radiogroup"
      aria-label={label ?? resolvedApiKey ?? '三态开关'}
      className="sv-tristate"
      onKeyDown={handleKeyDown}
    >
      {items.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            role="radio"
            aria-checked={active}
            tabIndex={active ? 0 : -1}
            className={`sv-tristate-btn sv-tristate-btn-${opt.value}${active ? ' sv-tristate-btn-active' : ''}`}
            onClick={() => onChange(opt.value)}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );

  if (!label) return group;

  return (
    <div className="sv-tristate-field">
      <ParamLabel label={label} apiKey={resolvedApiKey} tooltip={tooltip} compact />
      {group}
    </div>
  );
}
