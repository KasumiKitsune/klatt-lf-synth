import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useStudioStore } from '../../store/useStudioStore';
import './controls.css';

export interface ParamLabelProps {
  label: string;
  apiKey?: string;
  /** 兼容别名，优先使用 apiKey */
  api?: string;
  tooltip?: string;
  rangeHint?: string;
  htmlFor?: string;
  compact?: boolean;
  align?: 'left' | 'center';
}

const VIEWPORT_PAD = 8;
const HOVER_DELAY_MS = 320;

export function ParamLabel({
  label,
  apiKey,
  api,
  tooltip,
  rangeHint,
  htmlFor,
  compact = false,
  align = 'left',
}: ParamLabelProps) {
  const resolvedApiKey = apiKey ?? api;
  const disclosure = useStudioStore((s) => s.disclosure);
  const showApiInline = Boolean(resolvedApiKey) && disclosure !== 'friendly';
  const hasTip = Boolean(tooltip || rangeHint || resolvedApiKey);

  const anchorRef = useRef<HTMLElement | null>(null);
  const tipRef = useRef<HTMLDivElement | null>(null);
  const timerRef = useRef<number | null>(null);
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: -9999, top: -9999 });

  const clearTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  const hide = useCallback(() => {
    clearTimer();
    setOpen(false);
  }, [clearTimer]);

  const scheduleShow = useCallback(() => {
    if (!hasTip) return;
    clearTimer();
    timerRef.current = window.setTimeout(() => {
      timerRef.current = null;
      setOpen(true);
    }, HOVER_DELAY_MS);
  }, [clearTimer, hasTip]);

  useEffect(() => {
    if (!open) return;
    const onDismiss = () => setOpen(false);
    window.addEventListener('pointerdown', onDismiss, true);
    window.addEventListener('scroll', onDismiss, true);
    window.addEventListener('resize', onDismiss);
    return () => {
      window.removeEventListener('pointerdown', onDismiss, true);
      window.removeEventListener('scroll', onDismiss, true);
      window.removeEventListener('resize', onDismiss);
    };
  }, [open]);

  useEffect(() => clearTimer, [clearTimer]);

  useLayoutEffect(() => {
    if (!open || !anchorRef.current || !tipRef.current) return;
    const rect = anchorRef.current.getBoundingClientRect();
    const tip = tipRef.current.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    let left = align === 'center' ? rect.left + rect.width / 2 - tip.width / 2 : rect.left;
    left = Math.max(VIEWPORT_PAD, Math.min(left, vw - tip.width - VIEWPORT_PAD));

    const spaceAbove = rect.top - VIEWPORT_PAD;
    const spaceBelow = vh - rect.bottom - VIEWPORT_PAD;
    let top: number;
    if (spaceAbove >= tip.height + 6 || spaceAbove >= spaceBelow) {
      top = Math.max(VIEWPORT_PAD, rect.top - tip.height - 6);
    } else {
      top = Math.min(vh - tip.height - VIEWPORT_PAD, rect.bottom + 6);
    }
    setPos({ left: Math.round(left), top: Math.round(top) });
  }, [open, align, label, resolvedApiKey, tooltip, rangeHint]);

  const className = [
    'sv-plabel',
    compact ? 'sv-plabel-compact' : '',
    align === 'center' ? 'sv-plabel-center' : '',
    hasTip ? 'sv-plabel-has-tip' : '',
  ]
    .filter(Boolean)
    .join(' ');

  const content = (
    <>
      <span className="sv-plabel-text">{label}</span>
      {showApiInline && <code className="sv-plabel-api">{resolvedApiKey}</code>}
    </>
  );

  return (
    <>
      {htmlFor ? (
        <label
          ref={(el) => {
            anchorRef.current = el;
          }}
          htmlFor={htmlFor}
          className={className}
          onMouseEnter={scheduleShow}
          onMouseLeave={hide}
          onPointerDown={hide}
        >
          {content}
        </label>
      ) : (
        <span
          ref={(el) => {
            anchorRef.current = el;
          }}
          className={className}
          onMouseEnter={scheduleShow}
          onMouseLeave={hide}
          onPointerDown={hide}
        >
          {content}
        </span>
      )}
      {open &&
        createPortal(
          <div
            ref={tipRef}
            role="tooltip"
            className="sv-tooltip"
            style={{ left: pos.left, top: pos.top }}
          >
            <div className="sv-tooltip-head">
              <span className="sv-tooltip-title">{label}</span>
              {resolvedApiKey && <code className="sv-plabel-api">{resolvedApiKey}</code>}
            </div>
            {tooltip && <p className="sv-tooltip-body">{tooltip}</p>}
            {rangeHint && <div className="sv-tooltip-range">{rangeHint}</div>}
          </div>,
          document.body
        )}
    </>
  );
}
