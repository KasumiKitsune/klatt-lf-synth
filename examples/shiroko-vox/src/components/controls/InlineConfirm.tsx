import React, { useCallback, useEffect, useRef, useState } from 'react';
import { IconWarning } from '../icons/StudioIcons';
import './controls.css';

export interface InlineConfirmProps {
  label?: string;
  confirmLabel?: string;
  title?: string;
  icon?: React.ReactNode;
  size?: 'sm' | 'md';
  className?: string;
  disabled?: boolean;
  onConfirm: () => void;
}

const AUTO_RESET_MS = 3000;

export function InlineConfirm({
  label,
  confirmLabel = '确认',
  title,
  icon,
  size = 'md',
  className,
  disabled = false,
  onConfirm,
}: InlineConfirmProps) {
  const [armed, setArmed] = useState(false);
  const timerRef = useRef<number | null>(null);
  const btnRef = useRef<HTMLButtonElement | null>(null);

  const disarm = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    setArmed(false);
  }, []);

  useEffect(() => {
    if (disabled && armed) disarm();
  }, [disabled, armed, disarm]);

  useEffect(() => disarm, [disarm]);

  useEffect(() => {
    if (!armed) return;
    const onOutside = (e: PointerEvent) => {
      if (btnRef.current && e.target instanceof Node && btnRef.current.contains(e.target)) {
        return;
      }
      disarm();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') disarm();
    };
    window.addEventListener('pointerdown', onOutside, true);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('pointerdown', onOutside, true);
      window.removeEventListener('keydown', onKey);
    };
  }, [armed, disarm]);

  const handleClick = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    if (disabled) return;
    if (armed) {
      disarm();
      onConfirm();
      return;
    }
    setArmed(true);
    timerRef.current = window.setTimeout(() => {
      timerRef.current = null;
      setArmed(false);
    }, AUTO_RESET_MS);
  };

  const isIconOnly = !label && Boolean(icon) && !armed;
  const cls = [
    'sv-btn',
    size === 'sm' ? 'sv-btn-sm' : '',
    isIconOnly ? 'sv-btn-icon' : '',
    armed ? 'sv-btn-danger' : '',
    className ?? '',
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <button
      ref={btnRef}
      type="button"
      className={cls}
      title={armed ? `再次点击以${confirmLabel}` : title}
      aria-label={armed ? confirmLabel : title ?? label}
      disabled={disabled}
      onClick={handleClick}
    >
      {armed ? (
        <>
          <IconWarning size={size === 'sm' ? 13 : 14} accent="currentColor" />
          <span>{confirmLabel}</span>
        </>
      ) : (
        <>
          {icon}
          {label && <span>{label}</span>}
        </>
      )}
    </button>
  );
}
