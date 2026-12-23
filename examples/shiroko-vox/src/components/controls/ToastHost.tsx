import React from 'react';
import { useStudioStore } from '../../store/useStudioStore';
import type { ToastItem } from '../../types/studio';
import { IconCheck, IconClose, IconInfo, IconWarning } from '../icons/StudioIcons';
import './controls.css';

function renderToneIcon(tone: ToastItem['tone']) {
  switch (tone) {
    case 'success':
      return <IconCheck size={14} color="var(--status-safe)" />;
    case 'warn':
      return <IconWarning size={14} color="var(--status-warn)" accent="var(--status-warn)" />;
    case 'error':
      return <IconWarning size={14} color="var(--status-danger)" accent="var(--status-danger)" />;
    case 'info':
    default:
      return <IconInfo size={14} color="var(--accent-primary)" accent="var(--accent-primary)" />;
  }
}

export function ToastHost() {
  const toasts = useStudioStore((s) => s.toasts);
  const dismissToast = useStudioStore((s) => s.dismissToast);

  if (toasts.length === 0) return null;

  return (
    <div className="sv-toast-host" role="region" aria-live="polite" aria-label="状态通知">
      {toasts.map((toast) => (
        <div key={toast.id} role="status" className={`sv-toast sv-toast-${toast.tone}`}>
          <span className="sv-toast-icon" aria-hidden="true">
            {renderToneIcon(toast.tone)}
          </span>
          <span className="sv-toast-msg">{toast.message}</span>
          <button
            type="button"
            className="sv-toast-close"
            aria-label="关闭通知"
            onClick={() => dismissToast(toast.id)}
          >
            <IconClose size={11} />
          </button>
        </div>
      ))}
    </div>
  );
}
