import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useStudioStore } from '../../store/useStudioStore';
import { IconCheck } from '../icons/StudioIcons';
import './controls.css';

const VIEWPORT_PAD = 8;

export function ContextMenu() {
  const menu = useStudioStore((s) => s.contextMenu);
  const closeContextMenu = useStudioStore((s) => s.closeContextMenu);

  const menuRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({ left: -9999, top: -9999 });
  const [activeIdx, setActiveIdx] = useState<number>(-1);

  const hasCheckColumn = useMemo(
    () => Boolean(menu?.items.some((item) => item.checked !== undefined)),
    [menu]
  );

  useEffect(() => {
    setActiveIdx(-1);
  }, [menu]);

  useLayoutEffect(() => {
    if (!menu || !menuRef.current) return;
    const rect = menuRef.current.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    let left = menu.x;
    let top = menu.y;
    if (left + rect.width + VIEWPORT_PAD > vw) {
      left = menu.x - rect.width;
    }
    if (top + rect.height + VIEWPORT_PAD > vh) {
      top = menu.y - rect.height;
    }
    left = Math.max(VIEWPORT_PAD, Math.min(left, vw - rect.width - VIEWPORT_PAD));
    top = Math.max(VIEWPORT_PAD, Math.min(top, vh - rect.height - VIEWPORT_PAD));
    setPos({ left: Math.round(left), top: Math.round(top) });
  }, [menu]);

  useEffect(() => {
    if (!menu) return;
    const enabledIndices = menu.items
      .map((item, idx) => (item.disabled ? -1 : idx))
      .filter((idx) => idx >= 0);

    const onPointerDown = (e: PointerEvent) => {
      if (menuRef.current && e.target instanceof Node && menuRef.current.contains(e.target)) {
        return;
      }
      closeContextMenu();
    };

    const onWheel = (e: WheelEvent) => {
      if (menuRef.current && e.target instanceof Node && menuRef.current.contains(e.target)) {
        return;
      }
      closeContextMenu();
    };

    const onClose = () => closeContextMenu();

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        closeContextMenu();
        return;
      }
      if (enabledIndices.length === 0) return;

      if (e.key === 'ArrowDown') {
        e.preventDefault();
        const curPos = enabledIndices.indexOf(activeIdx);
        setActiveIdx(enabledIndices[(curPos + 1) % enabledIndices.length]);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        const curPos = enabledIndices.indexOf(activeIdx);
        setActiveIdx(enabledIndices[(curPos <= 0 ? enabledIndices.length : curPos) - 1]);
      } else if (e.key === 'Home') {
        e.preventDefault();
        setActiveIdx(enabledIndices[0]);
      } else if (e.key === 'End') {
        e.preventDefault();
        setActiveIdx(enabledIndices[enabledIndices.length - 1]);
      } else if (e.key === 'Enter' && activeIdx >= 0) {
        const chosen = menu.items[activeIdx];
        if (chosen && !chosen.disabled) {
          e.preventDefault();
          closeContextMenu();
          chosen.onSelect();
        }
      }
    };

    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('wheel', onWheel, true);
    window.addEventListener('resize', onClose);
    window.addEventListener('blur', onClose);
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('wheel', onWheel, true);
      window.removeEventListener('resize', onClose);
      window.removeEventListener('blur', onClose);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, [menu, activeIdx, closeContextMenu]);

  if (!menu || menu.items.length === 0) return null;

  return createPortal(
    <div
      ref={menuRef}
      role="menu"
      className="sv-ctx-menu"
      style={{ left: pos.left, top: pos.top }}
      onContextMenu={(e) => e.preventDefault()}
    >
      {menu.items.map((item, idx) => {
        const cls = [
          'sv-ctx-item',
          item.danger ? 'sv-ctx-item-danger' : '',
          idx === activeIdx ? 'sv-ctx-item-active' : '',
        ]
          .filter(Boolean)
          .join(' ');
        return (
          <React.Fragment key={item.id}>
            {item.dividerBefore && idx > 0 && <div role="separator" className="sv-ctx-divider" />}
            <button
              type="button"
              role={item.checked !== undefined ? 'menuitemcheckbox' : 'menuitem'}
              aria-checked={item.checked !== undefined ? item.checked : undefined}
              disabled={item.disabled}
              className={cls}
              onMouseEnter={() => setActiveIdx(item.disabled ? -1 : idx)}
              onMouseLeave={() => setActiveIdx(-1)}
              onClick={() => {
                if (item.disabled) return;
                closeContextMenu();
                item.onSelect();
              }}
            >
              <span className="sv-ctx-item-left">
                {hasCheckColumn && (
                  <span className="sv-ctx-check" aria-hidden="true">
                    {item.checked && <IconCheck size={12} color="currentColor" />}
                  </span>
                )}
                <span className="sv-ctx-copy">
                  <span className="sv-ctx-label">{item.label}</span>
                  {item.sublabel && <span className="sv-ctx-sublabel">{item.sublabel}</span>}
                </span>
              </span>
              {item.shortcut && <kbd className="sv-ctx-shortcut">{item.shortcut}</kbd>}
            </button>
          </React.Fragment>
        );
      })}
    </div>,
    document.body
  );
}
