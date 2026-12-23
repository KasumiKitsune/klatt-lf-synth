import React from 'react';
import './controls.css';

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  icon?: React.ReactNode;
  title?: string;
}

export interface SegmentedControlProps<T extends string> {
  options: Array<SegmentedOption<T>>;
  value: T;
  size?: 'sm' | 'md';
  fullWidth?: boolean;
  onChange: (value: T) => void;
}

export function SegmentedControl<T extends string>({
  options,
  value,
  size = 'md',
  fullWidth = false,
  onChange,
}: SegmentedControlProps<T>) {
  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (options.length === 0) return;
    const idx = options.findIndex((o) => o.value === value);
    let nextIdx = -1;
    if (e.key === 'ArrowRight') {
      nextIdx = (idx + 1) % options.length;
    } else if (e.key === 'ArrowLeft') {
      nextIdx = (idx - 1 + options.length) % options.length;
    } else if (e.key === 'Home') {
      nextIdx = 0;
    } else if (e.key === 'End') {
      nextIdx = options.length - 1;
    }
    if (nextIdx >= 0) {
      e.preventDefault();
      onChange(options[nextIdx].value);
    }
  };

  const cls = ['sv-seg', size === 'sm' ? 'sv-seg-sm' : '', fullWidth ? 'sv-seg-full' : '']
    .filter(Boolean)
    .join(' ');

  return (
    <div role="radiogroup" className={cls} onKeyDown={handleKeyDown}>
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            role="radio"
            aria-checked={active}
            tabIndex={active ? 0 : -1}
            title={opt.title}
            className={`sv-seg-item${active ? ' sv-seg-item-active' : ''}`}
            onClick={() => onChange(opt.value)}
          >
            {opt.icon}
            <span>{opt.label}</span>
          </button>
        );
      })}
    </div>
  );
}
