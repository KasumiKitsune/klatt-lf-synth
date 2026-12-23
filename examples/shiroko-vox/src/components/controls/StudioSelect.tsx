import React, { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { IconCheck, IconChevronDown } from '../icons/StudioIcons';
import './controls.css';

export interface StudioSelectOption<T extends string> {
  value: T;
  label: string;
  sublabel?: string;
  group?: string;
  swatch?: string;
}

export interface StudioSelectProps<T extends string> {
  options: Array<StudioSelectOption<T>>;
  value: T;
  placeholder?: string;
  size?: 'sm' | 'md';
  width?: number | string;
  disabled?: boolean;
  onChange: (value: T) => void;
}

interface GroupedEntry<T extends string> {
  group: string | undefined;
  items: Array<{ option: StudioSelectOption<T>; flatIndex: number }>;
}

const VIEWPORT_PAD = 8;
const MAX_POPOVER_H = 280;

export function StudioSelect<T extends string>({
  options,
  value,
  placeholder = '请选择…',
  size = 'md',
  width,
  disabled = false,
  onChange,
}: StudioSelectProps<T>) {
  const listId = useId();
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const popoverRef = useRef<HTMLDivElement | null>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const [open, setOpen] = useState(false);
  const [highlightIdx, setHighlightIdx] = useState(0);
  const [box, setBox] = useState<{ left: number; top: number; minWidth: number; maxHeight: number }>({
    left: -9999,
    top: -9999,
    minWidth: 120,
    maxHeight: MAX_POPOVER_H,
  });

  const { groups, flatOptions } = useMemo(() => {
    const groupMap = new Map<string, GroupedEntry<T>>();
    const ordered: Array<GroupedEntry<T>> = [];
    const hasAnyGroup = options.some((o) => Boolean(o.group));

    if (!hasAnyGroup) {
      const entry: GroupedEntry<T> = {
        group: undefined,
        items: options.map((option, flatIndex) => ({ option, flatIndex })),
      };
      return { groups: [entry], flatOptions: options };
    }

    for (const opt of options) {
      const key = opt.group ?? '';
      let bucket = groupMap.get(key);
      if (!bucket) {
        bucket = { group: opt.group, items: [] };
        groupMap.set(key, bucket);
        ordered.push(bucket);
      }
      bucket.items.push({ option: opt, flatIndex: -1 });
    }

    const flat: Array<StudioSelectOption<T>> = [];
    for (const g of ordered) {
      for (const item of g.items) {
        item.flatIndex = flat.length;
        flat.push(item.option);
      }
    }
    return { groups: ordered, flatOptions: flat };
  }, [options]);

  const selected = useMemo(() => flatOptions.find((o) => o.value === value), [flatOptions, value]);

  const updatePosition = useCallback(() => {
    const trigger = triggerRef.current;
    const pop = popoverRef.current;
    if (!trigger) return;

    const rect = trigger.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const spaceBelow = Math.max(80, vh - rect.bottom - VIEWPORT_PAD - 4);
    const spaceAbove = Math.max(80, rect.top - VIEWPORT_PAD - 4);
    const naturalH = pop ? Math.min(pop.scrollHeight + 2, MAX_POPOVER_H) : MAX_POPOVER_H;

    const openUp = spaceBelow < naturalH && spaceAbove > spaceBelow;
    const maxHeight = Math.min(MAX_POPOVER_H, openUp ? spaceAbove : spaceBelow);
    const renderedH = Math.min(naturalH, maxHeight);
    const top = openUp
      ? Math.max(VIEWPORT_PAD, rect.top - renderedH - 4)
      : Math.min(vh - renderedH - VIEWPORT_PAD, rect.bottom + 4);

    const minWidth = Math.max(rect.width, 112);
    const popW = pop ? Math.max(pop.offsetWidth, minWidth) : minWidth;
    const left = Math.max(VIEWPORT_PAD, Math.min(rect.left, vw - popW - VIEWPORT_PAD));

    setBox({
      left: Math.round(left),
      top: Math.round(top),
      minWidth: Math.round(minWidth),
      maxHeight: Math.round(maxHeight),
    });
  }, []);

  const openMenu = useCallback(() => {
    if (disabled || flatOptions.length === 0) return;
    const cur = flatOptions.findIndex((o) => o.value === value);
    setHighlightIdx(cur >= 0 ? cur : 0);
    setOpen(true);
  }, [disabled, flatOptions, value]);

  const closeMenu = useCallback((restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) {
      triggerRef.current?.focus();
    }
  }, []);

  const commitIndex = useCallback(
    (idx: number) => {
      const target = flatOptions[idx];
      if (!target) return;
      onChange(target.value);
      closeMenu(true);
    },
    [flatOptions, onChange, closeMenu]
  );

  useLayoutEffect(() => {
    if (!open) return;
    updatePosition();
  }, [open, updatePosition, flatOptions.length]);

  useEffect(() => {
    if (!open) return;
    const activeEl = itemRefs.current[highlightIdx];
    activeEl?.scrollIntoView({ block: 'nearest' });
  }, [open, highlightIdx]);

  useEffect(() => {
    if (!open) return;

    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (triggerRef.current?.contains(target) || popoverRef.current?.contains(target)) {
        return;
      }
      setOpen(false);
    };

    const onScroll = (e: Event) => {
      if (popoverRef.current && e.target instanceof Node && popoverRef.current.contains(e.target)) {
        return;
      }
      updatePosition();
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        closeMenu(true);
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        setHighlightIdx((i) => (i + 1) % flatOptions.length);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        setHighlightIdx((i) => (i - 1 + flatOptions.length) % flatOptions.length);
      } else if (e.key === 'Home') {
        e.preventDefault();
        setHighlightIdx(0);
      } else if (e.key === 'End') {
        e.preventDefault();
        setHighlightIdx(flatOptions.length - 1);
      } else if (e.key === 'Enter') {
        e.preventDefault();
        commitIndex(highlightIdx);
      } else if (e.key === 'Tab') {
        setOpen(false);
      }
    };

    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('scroll', onScroll, true);
    window.addEventListener('resize', updatePosition);
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('scroll', onScroll, true);
      window.removeEventListener('resize', updatePosition);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, [open, flatOptions.length, highlightIdx, commitIndex, closeMenu, updatePosition]);

  const handleTriggerKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>) => {
    if (disabled) return;
    if (!open && (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Enter' || e.key === ' ')) {
      e.preventDefault();
      openMenu();
    }
  };

  const triggerCls = [
    'sv-select-trigger',
    size === 'sm' ? 'sv-select-sm' : '',
    open ? 'sv-select-open' : '',
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        role="combobox"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        disabled={disabled}
        className={triggerCls}
        style={width !== undefined ? { width } : undefined}
        onClick={() => (open ? closeMenu(false) : openMenu())}
        onKeyDown={handleTriggerKeyDown}
      >
        <span className="sv-select-value">
          {selected?.swatch && (
            <span className="sv-select-swatch" style={{ backgroundColor: selected.swatch }} aria-hidden="true" />
          )}
          <span className={`sv-select-label${!selected ? ' sv-select-placeholder' : ''}`}>
            {selected ? selected.label : placeholder}
          </span>
        </span>
        <IconChevronDown size={size === 'sm' ? 12 : 13} className="sv-select-chevron" />
      </button>

      {open &&
        createPortal(
          <div
            ref={popoverRef}
            id={listId}
            role="listbox"
            className="sv-select-popover"
            style={{
              left: box.left,
              top: box.top,
              minWidth: box.minWidth,
              maxHeight: box.maxHeight,
            }}
          >
            {groups.map((grp, gi) => (
              <React.Fragment key={grp.group ?? `ungrouped-${gi}`}>
                {grp.group && <div className="sv-select-group">{grp.group}</div>}
                {grp.items.map(({ option, flatIndex }) => {
                  const isSelected = option.value === value;
                  const isHi = flatIndex === highlightIdx;
                  const cls = [
                    'sv-select-option',
                    isSelected ? 'sv-select-option-selected' : '',
                    isHi && !isSelected ? 'sv-select-option-hi' : '',
                  ]
                    .filter(Boolean)
                    .join(' ');
                  return (
                    <button
                      key={option.value}
                      ref={(el) => {
                        itemRefs.current[flatIndex] = el;
                      }}
                      type="button"
                      role="option"
                      aria-selected={isSelected}
                      className={cls}
                      onMouseEnter={() => setHighlightIdx(flatIndex)}
                      onClick={() => commitIndex(flatIndex)}
                    >
                      <span className="sv-select-option-main">
                        {option.swatch && (
                          <span
                            className="sv-select-swatch"
                            style={{ backgroundColor: option.swatch }}
                            aria-hidden="true"
                          />
                        )}
                        <span className="sv-select-option-copy">
                          <span className="sv-select-option-label">{option.label}</span>
                          {option.sublabel && <span className="sv-select-option-sub">{option.sublabel}</span>}
                        </span>
                      </span>
                      {isSelected && <IconCheck size={13} color="var(--accent-primary)" />}
                    </button>
                  );
                })}
              </React.Fragment>
            ))}
          </div>,
          document.body
        )}
    </>
  );
}
