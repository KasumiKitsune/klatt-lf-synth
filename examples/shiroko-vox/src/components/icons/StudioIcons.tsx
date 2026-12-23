import React from 'react';

export interface IconProps {
  size?: number;
  className?: string;
  color?: string;
  accent?: string;
  style?: React.CSSProperties;
}

const DEFAULT_ACCENT = 'var(--accent-primary)';

function accentAttrs(accent: string) {
  return {
    stroke: accent,
    'data-icon-accent': accent === DEFAULT_ACCENT ? 'default' : 'custom',
  } as const;
}

function IconBase({
  size = 16,
  className,
  color = 'currentColor',
  style,
  children,
}: {
  size?: number;
  className?: string;
  color?: string;
  style?: React.CSSProperties;
  children: React.ReactNode;
}) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke={color}
      strokeWidth={1.75}
      strokeLinecap="square"
      strokeLinejoin="miter"
      aria-hidden="true"
      className={className}
      style={{ flexShrink: 0, ...style }}
    >
      {children}
    </svg>
  );
}

/** Shiroko Vox 应用图标（晴空靛蓝纯平白狐标识） */
export function FoxLogo({ size = 24, className, style }: IconProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 1024 1024"
      width={size}
      height={size}
      role="img"
      aria-label="Shiroko Vox — curled white fox app icon"
      className={className}
      style={{ flexShrink: 0, ...style }}
    >
      <path
        fill="#255C99"
        d="M 512,64 C 153.6,64 64,153.6 64,512 C 64,870.4 153.6,960 512,960 C 870.4,960 960,870.4 960,512 C 960,153.6 870.4,64 512,64 Z"
      />
      <path
        fill="#FFFFFF"
        d="
    M 420,278
    C 435,222 468,180 503,166
    C 513,162 523,169 524,180
    C 526,222 515,270 492,310
    C 487,319 475,321 467,315
    C 453,305 439,296 425,289
    C 420,287 418,283 420,278 Z
  "
      />
      <path
        fill="#FFFFFF"
        fillRule="evenodd"
        d="
    M 278,184
    C 282,172 295,168 305,176
    C 347,208 381,250 403,294
    C 441,304 477,325 509,356
    C 537,384 562,418 594,447
    C 605,457 600,476 585,482
    C 536,502 475,512 414,506
    C 372,502 341,492 320,478
    C 305,468 294,478 290,496
    C 282,530 286,568 302,602
    C 324,658 382,698 454,704
    C 536,711 612,674 656,612
    C 665,599 685,603 688,619
    C 699,683 672,750 612,794
    C 562,830 496,846 426,838
    C 281,821 178,694 184,544
    C 187,461 218,386 263,328
    C 256,278 261,229 278,184 Z

    M 297,228
    C 288,263 288,299 298,330
    C 302,341 315,344 324,335
    C 339,320 345,298 339,274
    C 333,251 320,235 308,223
    C 304,219 299,222 297,228 Z

    M 374,400
    C 380,394 389,395 395,401
    C 415,421 446,425 473,410
    C 480,406 489,411 490,419
    C 491,426 486,433 479,436
    C 440,454 397,444 373,416
    C 369,411 369,404 374,400 Z
  "
      />
      <path
        fill="#FFFFFF"
        d="
    M 632,812
    C 758,765 842,642 838,498
    C 834,352 732,232 598,216
    C 583,214 576,232 588,242
    C 650,295 688,370 688,456
    C 688,486 684,515 677,542
    C 674,554 680,564 690,572
    C 712,588 724,612 724,642
    C 722,704 686,764 628,801
    C 621,806 624,815 632,812 Z
  "
      />
    </svg>
  );
}

/** 核心继承自方案 A：Play */
export function IconPlay({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 6,11.25 L 6,17.85 A 1.75,1.75 0 0 0 8.66,19.34 L 18.68,13.42 A 1.65,1.65 0 0 0 18.68,10.58 L 8.66,4.66 A 1.75,1.75 0 0 0 6,6.15 L 6,6.5" />
      <line x1="10.25" y1="9.75" x2="10.25" y2="14.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconPause({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 5.75,10.75 L 5.75,17.75 A 1.25,1.25 0 0 0 7,19 L 8.75,19 A 1.25,1.25 0 0 0 10,17.75 L 10,6.25 A 1.25,1.25 0 0 0 8.75,5 L 7,5 A 1.25,1.25 0 0 0 5.75,6.25 L 5.75,6.5" />
      <path
        d="M 18.25,13.25 L 18.25,6.25 A 1.25,1.25 0 0 0 17,5 L 15.25,5 A 1.25,1.25 0 0 0 14,6.25 L 14,17.75 A 1.25,1.25 0 0 0 15.25,19 L 17,19 A 1.25,1.25 0 0 0 18.25,17.75 L 18.25,17.5"
        {...accentAttrs(accent)}
      />
    </IconBase>
  );
}

export function IconStop({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 5.25,11.25 L 5.25,17 A 1.75,1.75 0 0 0 7,18.75 L 17,18.75 A 1.75,1.75 0 0 0 18.75,17 L 18.75,7 A 1.75,1.75 0 0 0 17,5.25 L 7,5.25 A 1.75,1.75 0 0 0 5.25,7 L 5.25,7.1" />
      <line x1="9.75" y1="12" x2="14.25" y2="12" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconLoop({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 4.25,10.25 L 4.25,8.5 A 2,2 0 0 1 6.25,6.5 L 18.25,6.5" />
      <path d="M 16,4 L 18.75,6.5 L 16,9" {...accentAttrs(accent)} />
      <path d="M 19.75,13.75 L 19.75,15.5 A 2,2 0 0 1 17.75,17.5 L 5.75,17.5" />
      <path d="M 8,15 L 5.25,17.5 L 8,20" />
    </IconBase>
  );
}

/** 核心继承自方案 A：SingPitch */
export function IconSingPitch({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <rect x="3.5" y="14.75" width="5.75" height="4.5" rx="2" />
      <path d="M 9.25,16.25 L 9.25,6.5 A 1.75,1.75 0 0 1 11,4.75 L 13.25,4.75" />
      <line x1="17.5" y1="4.75" x2="17.5" y2="6.5" />
      <line x1="17.5" y1="14.25" x2="17.5" y2="19.25" />
      <line x1="14.75" y1="10.35" x2="20.25" y2="10.35" {...accentAttrs(accent)} />
    </IconBase>
  );
}

/** 核心继承自方案 A：ExportCode */
export function IconExportCode({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 6.0,8.75 L 2.75,12.0 L 6.0,15.25" />
      <path d="M 18.0,8.75 L 21.25,12.0 L 18.0,15.25" />
      <line x1="8.75" y1="19.25" x2="15.25" y2="19.25" />
      <line x1="12.0" y1="14.75" x2="12.0" y2="6.05" {...accentAttrs(accent)} />
      <path d="M 9.35,7.8 L 12.0,5.15 L 14.65,7.8" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconSpeech({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 20.25,11.75 L 20.25,14.5 A 2,2 0 0 1 18.25,16.5 L 9.5,16.5 L 5.25,19.75 L 5.25,16.5 A 1.5,1.5 0 0 1 3.75,15 L 3.75,6.5 A 2,2 0 0 1 5.75,4.5 L 18.25,4.5 A 2,2 0 0 1 20.25,6.5 L 20.25,7.5" />
      <line x1="8.25" y1="9.25" x2="8.25" y2="11.75" />
      <line x1="12" y1="7.75" x2="12" y2="13.25" {...accentAttrs(accent)} />
      <line x1="15.75" y1="9.25" x2="15.75" y2="11.75" />
    </IconBase>
  );
}

export function IconIpa({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 7.25,4.75 L 4.25,4.75 L 4.25,19.25 L 7.25,19.25" />
      <path d="M 16.75,4.75 L 19.75,4.75 L 19.75,19.25 L 16.75,19.25" />
      <path
        d="M 14.25,11.85 L 9.15,11.85 C 9.15,14.25 10.4,15.65 12.15,15.65 C 13.75,15.65 14.85,14.4 14.85,12.1 C 14.85,9.7 13.75,8.35 12,8.35 C 10.75,8.35 9.85,8.95 9.45,9.7"
        {...accentAttrs(accent)}
      />
    </IconBase>
  );
}

export function IconVoicePrint({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 4,14.25 L 4,11.75 A 8,8 0 0 1 12,3.75 A 8,8 0 0 1 17.65,6.1" />
      <path d="M 20,10.25 L 20,14.5 A 6.5,6.5 0 0 1 18.8,18.25" />
      <path d="M 7.5,18.25 A 5.5,5.5 0 0 1 7.25,16.5 L 7.25,11.75 A 4.75,4.75 0 0 1 16.75,11.75 L 16.75,14.75 A 4.75,4.75 0 0 1 14.6,18.75" />
      <path d="M 12,9.75 L 12,15.25 A 2.5,2.5 0 0 1 10.75,17.45" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconPlanLab({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 4,4.5 L 4,14.75" />
      <path d="M 4,19.25 L 4,19.5 L 20,19.5" />
      <path d="M 6.75,15.5 L 9.5,11" />
      <path d="M 12.25,10.75 L 15,13.5" />
      <path d="M 16.75,12.5 L 19.75,6.75" />
      <rect x="9.25" y="7.5" width="3.5" height="3.5" rx="0.5" {...accentAttrs(accent)} />
      <rect x="14.75" y="12.75" width="3" height="3" rx="0.5" />
    </IconBase>
  );
}

export function IconUndo({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 5.75,9 L 15,9 A 4.75,4.75 0 0 1 19.75,13.75 A 4.75,4.75 0 0 1 15,18.5 L 10.5,18.5" />
      <path d="M 8.75,5.5 L 5.15,9 L 8.75,12.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconRedo({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 18.25,9 L 9,9 A 4.75,4.75 0 0 0 4.25,13.75 A 4.75,4.75 0 0 0 9,18.5 L 13.5,18.5" />
      <path d="M 15.25,5.5 L 18.85,9 L 15.25,12.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconFolderOpen({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 3.75,15.5 L 3.75,6.75 A 1.75,1.75 0 0 1 5.5,5 L 9.5,5 L 11.4,7.25 L 17.5,7.25 A 1.5,1.5 0 0 1 19,8.75" />
      <path d="M 4.25,19 L 18,19 L 20.5,11.25 L 7,11.25 L 5.65,15.4" />
      <line x1="10.25" y1="15" x2="14.75" y2="15" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconSave({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 4.5,11.5 L 4.5,17.75 A 1.75,1.75 0 0 0 6.25,19.5 L 17.75,19.5 A 1.75,1.75 0 0 0 19.5,17.75 L 19.5,8.25 L 15.75,4.5 L 6.25,4.5 A 1.75,1.75 0 0 0 4.5,6.25 L 4.5,7" />
      <path d="M 8.5,4.75 L 8.5,9.25 L 14.5,9.25" />
      <line x1="8.75" y1="15.25" x2="15.25" y2="15.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconDownload({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 4.25,15.25 L 4.25,17.5 A 1.75,1.75 0 0 0 6,19.25 L 18,19.25 A 1.75,1.75 0 0 0 19.75,17.5 L 19.75,15.25" />
      <line x1="12" y1="4.75" x2="12" y2="13.8" {...accentAttrs(accent)} />
      <path d="M 8.5,11.25 L 12,14.75 L 15.5,11.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconUpload({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 4.25,15.25 L 4.25,17.5 A 1.75,1.75 0 0 0 6,19.25 L 18,19.25 A 1.75,1.75 0 0 0 19.75,17.5 L 19.75,15.25" />
      <line x1="12" y1="14.75" x2="12" y2="5.7" {...accentAttrs(accent)} />
      <path d="M 8.5,8.25 L 12,4.75 L 15.5,8.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconCopy({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 5.25,15 L 4.5,15 L 4.5,6.25 A 1.75,1.75 0 0 1 6.25,4.5 L 14.5,4.5" />
      <path d="M 9,14 L 9,17.75 A 1.75,1.75 0 0 0 10.75,19.5 L 17.75,19.5 A 1.75,1.75 0 0 0 19.5,17.75 L 19.5,10.75 A 1.75,1.75 0 0 0 17.75,9 L 10.75,9 A 1.75,1.75 0 0 0 9,10.75" />
      <line x1="12.75" y1="14.25" x2="15.75" y2="14.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconCheck({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 4.75,12.5 L 9.5,17.25 L 19.25,7.25" />
    </IconBase>
  );
}

export function IconPlus({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="12" y1="5.25" x2="12" y2="18.75" />
      <line x1="5.25" y1="12" x2="18.75" y2="12" />
    </IconBase>
  );
}

export function IconMinus({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="5.25" y1="12" x2="18.75" y2="12" />
    </IconBase>
  );
}

export function IconTrash({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="4.5" y1="6.75" x2="19.5" y2="6.75" />
      <path d="M 9.25,6.25 L 9.25,4.25 L 14.75,4.25 L 14.75,6.25" />
      <path d="M 6.5,11 L 7.1,17.85 A 1.65,1.65 0 0 0 8.75,19.35 L 15.25,19.35 A 1.65,1.65 0 0 0 16.9,17.85 L 17.5,11" />
      <line x1="10.25" y1="11.5" x2="10.25" y2="15.5" />
      <line x1="13.75" y1="11.5" x2="13.75" y2="15.5" />
    </IconBase>
  );
}

export function IconDuplicate({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 5.25,15 L 4.5,15 L 4.5,6.25 A 1.75,1.75 0 0 1 6.25,4.5 L 14.5,4.5" />
      <rect x="8.75" y="8.75" width="10.75" height="10.75" rx="1.75" />
      <line x1="14.12" y1="11.9" x2="14.12" y2="16.35" {...accentAttrs(accent)} />
      <line x1="11.9" y1="14.12" x2="16.35" y2="14.12" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconSettings({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 16.4,5.75 L 18.25,7.6 L 18.25,16.4 L 16.4,18.25 L 7.6,18.25 L 5.75,16.4 L 5.75,7.6 L 7.6,5.75 L 12.25,5.75" />
      <line x1="12" y1="3.25" x2="12" y2="4.25" />
      <line x1="12" y1="19.75" x2="12" y2="20.75" />
      <line x1="3.25" y1="12" x2="4.25" y2="12" />
      <line x1="19.75" y1="12" x2="20.75" y2="12" />
      <circle cx="12" cy="12" r="2.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconSliders({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="4" y1="6.25" x2="5.25" y2="6.25" />
      <line x1="12.75" y1="6.25" x2="20" y2="6.25" />
      <line x1="9" y1="4.25" x2="9" y2="8.25" />

      <line x1="4" y1="12" x2="11.25" y2="12" />
      <line x1="18.75" y1="12" x2="20" y2="12" />
      <line x1="15" y1="10" x2="15" y2="14" {...accentAttrs(accent)} />

      <line x1="4" y1="17.75" x2="7" y2="17.75" />
      <line x1="14.5" y1="17.75" x2="20" y2="17.75" />
      <line x1="10.75" y1="15.75" x2="10.75" y2="19.75" />
    </IconBase>
  );
}

export function IconChevronDown({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 6.25,9.25 L 12,15 L 17.75,9.25" />
    </IconBase>
  );
}

export function IconChevronRight({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 9.25,6.25 L 15,12 L 9.25,17.75" />
    </IconBase>
  );
}

export function IconChevronLeft({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 14.75,6.25 L 9,12 L 14.75,17.75" />
    </IconBase>
  );
}

export function IconClose({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="6.25" y1="6.25" x2="17.75" y2="17.75" />
      <line x1="17.75" y1="6.25" x2="6.25" y2="17.75" />
    </IconBase>
  );
}

export function IconMinimize({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="5.25" y1="12" x2="18.75" y2="12" />
    </IconBase>
  );
}

export function IconMaximize({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <rect x="5.5" y="5.5" width="13" height="13" rx="1.25" />
    </IconBase>
  );
}

export function IconRestore({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <rect x="5.25" y="8.25" width="10.5" height="10.5" rx="1" />
      <path d="M 8.75,5.25 L 17.75,5.25 A 1,1 0 0 1 18.75,6.25 L 18.75,15.25" />
    </IconBase>
  );
}

export function IconPiano({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 3.75,11.75 L 3.75,17.25 A 1.75,1.75 0 0 0 5.5,19 L 18.5,19 A 1.75,1.75 0 0 0 20.25,17.25 L 20.25,6.75 A 1.75,1.75 0 0 0 18.5,5 L 5.5,5 A 1.75,1.75 0 0 0 3.75,6.75 L 3.75,7.25" />
      <line x1="8.75" y1="5.25" x2="8.75" y2="11.75" {...accentAttrs(accent)} />
      <line x1="8.75" y1="16" x2="8.75" y2="18.5" />
      <line x1="12" y1="5.25" x2="12" y2="18.5" />
      <line x1="15.25" y1="5.25" x2="15.25" y2="11.75" />
      <line x1="15.25" y1="16" x2="15.25" y2="18.5" />
    </IconBase>
  );
}

export function IconJianpu({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <circle cx="9" cy="4.75" r="0.65" strokeWidth={1.5} {...accentAttrs(accent)} />
      <path d="M 6.5,9.75 L 9,8 L 9,16.25" />
      <line x1="6.25" y1="16.25" x2="11.75" y2="16.25" />
      <line x1="15" y1="12.25" x2="19.25" y2="12.25" {...accentAttrs(accent)} />
      <line x1="6.25" y1="19.25" x2="18.75" y2="19.25" />
    </IconBase>
  );
}

export function IconVisualView({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 3.75,11.75 L 3.75,17.25 A 1.75,1.75 0 0 0 5.5,19 L 18.5,19 A 1.75,1.75 0 0 0 20.25,17.25 L 20.25,6.75 A 1.75,1.75 0 0 0 18.5,5 L 5.5,5 A 1.75,1.75 0 0 0 3.75,6.75 L 3.75,7.25" />
      <line x1="7.25" y1="8.8" x2="11.75" y2="8.8" />
      <line x1="10.25" y1="12" x2="16.75" y2="12" {...accentAttrs(accent)} />
      <line x1="7.25" y1="15.2" x2="12.75" y2="15.2" />
    </IconBase>
  );
}

export function IconSplitView({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <rect x="3.75" y="5" width="16.5" height="14" rx="1.75" />
      <line x1="12" y1="8.25" x2="12" y2="15.75" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconCodeView({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 7.25,7.75 L 3,12 L 7.25,16.25" />
      <path d="M 16.75,7.75 L 21,12 L 16.75,16.25" />
      <line x1="13.6" y1="6.5" x2="10.4" y2="17.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconCursor({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 5.5,9.25 L 5.5,4.75 L 17.75,10.75 L 12,12.25 L 9.5,18.25 L 7.15,13" />
      <line x1="14.5" y1="14.75" x2="18.25" y2="18.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconPencil({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 13.75,6.75 L 15.85,4.65 A 1.25,1.25 0 0 1 17.6,4.65 L 19.35,6.4 A 1.25,1.25 0 0 1 19.35,8.15 L 8.9,18.6 L 4.5,19.5 L 5.4,15.1 L 10.6,9.9" />
      <line x1="13.5" y1="7" x2="17" y2="10.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconMidi({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 9.25,19.75 A 8.25,8.25 0 1 1 14.75,19.75" />
      <line x1="12" y1="7.5" x2="12" y2="7.7" {...accentAttrs(accent)} />
      <line x1="8.75" y1="9" x2="8.75" y2="9.2" />
      <line x1="15.25" y1="9" x2="15.25" y2="9.2" />
      <line x1="7.25" y1="12.5" x2="7.25" y2="12.7" />
      <line x1="16.75" y1="12.5" x2="16.75" y2="12.7" />
    </IconBase>
  );
}

export function IconMic({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <rect x="8.75" y="3.75" width="6.5" height="10" rx="3.25" />
      <line x1="11.25" y1="8.75" x2="12.75" y2="8.75" {...accentAttrs(accent)} />
      <path d="M 5.75,11.25 A 6.25,6.25 0 0 0 18.25,11.25" />
      <line x1="12" y1="17.75" x2="12" y2="20.25" />
      <line x1="8.5" y1="20.25" x2="15.5" y2="20.25" />
    </IconBase>
  );
}

export function IconWaveform({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="3.5" y1="10.25" x2="3.5" y2="13.75" />
      <line x1="7" y1="7.5" x2="7" y2="16.5" />
      <line x1="10.5" y1="4.75" x2="10.5" y2="19.25" {...accentAttrs(accent)} />
      <line x1="14" y1="6.75" x2="14" y2="17.25" {...accentAttrs(accent)} />
      <line x1="17.5" y1="9" x2="17.5" y2="15" />
      <line x1="20.75" y1="11" x2="20.75" y2="13" />
    </IconBase>
  );
}

export function IconZoomIn({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 6.1,15.1 A 6.5,6.5 0 1 0 4.35,10.75" />
      <line x1="15.6" y1="15.6" x2="19.75" y2="19.75" />
      <line x1="10.75" y1="8.25" x2="10.75" y2="13.25" {...accentAttrs(accent)} />
      <line x1="8.25" y1="10.75" x2="13.25" y2="10.75" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconZoomOut({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 6.1,15.1 A 6.5,6.5 0 1 0 4.35,10.75" />
      <line x1="15.6" y1="15.6" x2="19.75" y2="19.75" />
      <line x1="8.25" y1="10.75" x2="13.25" y2="10.75" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconSparkle({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 11.25,4 L 13,9.5 L 18.5,11.25 L 13,13 L 11.25,18.5 L 9.5,13 L 4,11.25 L 6.75,10.4" />
      <line x1="18.25" y1="4.25" x2="18.25" y2="6.75" {...accentAttrs(accent)} />
      <line x1="17" y1="5.5" x2="19.5" y2="5.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconRefresh({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 19.25,12.5 A 7.25,7.25 0 1 1 16.9,6.65" />
      <path d="M 17.75,3.75 L 17.75,7.5 L 14,7.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconSearch({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 6.1,15.1 A 6.5,6.5 0 1 0 4.35,10.75" />
      <line x1="15.6" y1="15.6" x2="19.75" y2="19.75" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconInfo({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 15.25,4.25 L 6,4.25 A 1.75,1.75 0 0 0 4.25,6 L 4.25,18 A 1.75,1.75 0 0 0 6,19.75 L 18,19.75 A 1.75,1.75 0 0 0 19.75,18 L 19.75,8.75" />
      <line x1="12" y1="8" x2="12" y2="8.15" {...accentAttrs(accent)} />
      <line x1="12" y1="11.75" x2="12" y2="16" />
    </IconBase>
  );
}

export function IconWarning({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 6.25,13.6 L 4,17.5 A 1.5,1.5 0 0 0 5.3,19.75 L 18.7,19.75 A 1.5,1.5 0 0 0 20,17.5 L 13.3,5.5 A 1.5,1.5 0 0 0 10.7,5.5 L 8.5,9.5" />
      <line x1="12" y1="9.75" x2="12" y2="13.25" {...accentAttrs(accent)} />
      <line x1="12" y1="16.5" x2="12" y2="16.65" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconVolume({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 4,11.75 L 4,14.5 L 7.5,14.5 L 11.75,18.25 L 11.75,5.75 L 7.5,9.5 L 4,9.5" />
      <path d="M 15.25,9.25 A 4.25,4.25 0 0 1 15.25,14.75" {...accentAttrs(accent)} />
      <path d="M 18.25,6.75 A 7.75,7.75 0 0 1 18.25,17.25" />
    </IconBase>
  );
}

export function IconMute({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 4,11.75 L 4,14.5 L 7.5,14.5 L 11.75,18.25 L 11.75,5.75 L 7.5,9.5 L 4,9.5" />
      <line x1="15.5" y1="9.75" x2="20" y2="14.25" {...accentAttrs(accent)} />
      <line x1="20" y1="9.75" x2="15.5" y2="14.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconBook({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 10,6.25 A 3,3 0 0 0 7.25,5 L 3.75,5 L 3.75,17.75 L 8.25,17.75 A 3,3 0 0 1 11.25,19.25" />
      <path d="M 14,6.25 A 3,3 0 0 1 16.75,5 L 20.25,5 L 20.25,17.75 L 15.75,17.75 A 3,3 0 0 0 12.75,19.25" />
      <line x1="12" y1="8.75" x2="12" y2="16.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconSendToLab({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 12.75,5 L 5.75,5 A 1.75,1.75 0 0 0 4,6.75 L 4,17.25 A 1.75,1.75 0 0 0 5.75,19 L 12.75,19" />
      <line x1="9.25" y1="12" x2="18.75" y2="12" {...accentAttrs(accent)} />
      <path d="M 15.5,8.5 L 19.1,12 L 15.5,15.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconEye({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 3,12 C 5.6,7.5 8.6,5.85 12,5.85 C 15.4,5.85 18.4,7.5 21,12 C 18.4,16.5 15.4,18.15 12,18.15 C 10.25,18.15 8.6,17.7 7.1,16.8" />
      <circle cx="12" cy="12" r="2.4" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconEyeOff({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 3,12 C 4.2,9.9 5.55,8.45 7,7.5" />
      <path d="M 10.85,5.95 C 14.7,5.55 18.1,7.35 21,12 C 19.75,14.15 18.35,15.65 16.85,16.6" />
      <path d="M 13.1,18.05 C 9.25,18.45 5.9,16.65 3,12" />
      <line x1="4.5" y1="4.5" x2="19.5" y2="19.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconArrowUp({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="12" y1="18.75" x2="12" y2="6.25" />
      <path d="M 7.25,10 L 12,5.25 L 16.75,10" />
    </IconBase>
  );
}

export function IconArrowDown({ size = 16, className, color = 'currentColor', style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="12" y1="5.25" x2="12" y2="17.75" />
      <path d="M 7.25,14 L 12,18.75 L 16.75,14" />
    </IconBase>
  );
}

export function IconScissors({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <circle cx="6.75" cy="7.25" r="2.45" />
      <circle cx="6.75" cy="16.75" r="2.45" />
      <line x1="8.9" y1="8.7" x2="19.75" y2="16.25" />
      <line x1="8.9" y1="15.3" x2="12.2" y2="13" />
      <line x1="15.7" y1="10.6" x2="19.75" y2="7.75" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconMerge({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <line x1="3.5" y1="12" x2="8.25" y2="12" />
      <path d="M 6.25,9.5 L 8.75,12 L 6.25,14.5" />
      <line x1="20.5" y1="12" x2="15.75" y2="12" />
      <path d="M 17.75,9.5 L 15.25,12 L 17.75,14.5" />
      <line x1="12" y1="5.5" x2="12" y2="18.5" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconKeyboard({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 3.25,12.5 L 3.25,16.25 A 1.75,1.75 0 0 0 5,18 L 19,18 A 1.75,1.75 0 0 0 20.75,16.25 L 20.75,7.75 A 1.75,1.75 0 0 0 19,6 L 5,6 A 1.75,1.75 0 0 0 3.25,7.75 L 3.25,8.25" />
      <line x1="6.75" y1="10" x2="7.25" y2="10" />
      <line x1="10.25" y1="10" x2="10.75" y2="10" />
      <line x1="13.75" y1="10" x2="14.25" y2="10" />
      <line x1="16.75" y1="10" x2="17.25" y2="10" />
      <line x1="8.75" y1="14.25" x2="15.25" y2="14.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconTempo({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 16.35,14.25 L 17.75,19.5 L 6.25,19.5 L 9.85,4.75 L 14.15,4.75 L 15.2,9" />
      <line x1="7.85" y1="16" x2="16.15" y2="16" />
      <line x1="12" y1="15.25" x2="17.75" y2="6.25" {...accentAttrs(accent)} />
    </IconBase>
  );
}

export function IconAutomation({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 6.25,17.25 C 9.25,17.25 9.25,9 11.25,8" />
      <path d="M 15.25,8.25 C 16.8,9 17.2,12 18.25,12" />
      <rect x="3.5" y="15.75" width="2.75" height="2.75" rx="0.5" />
      <rect x="11.5" y="6.25" width="3.5" height="3.5" rx="0.5" {...accentAttrs(accent)} />
      <rect x="17.75" y="10.75" width="2.75" height="2.75" rx="0.5" />
    </IconBase>
  );
}

export function IconFollowPlayhead({ size = 16, className, color = 'currentColor', accent = DEFAULT_ACCENT, style }: IconProps) {
  return (
    <IconBase size={size} className={className} color={color} style={style}>
      <path d="M 14.25,5 L 18.25,5 A 1.75,1.75 0 0 1 20,6.75 L 20,13.25" />
      <path d="M 20,17 L 20,17.25 A 1.75,1.75 0 0 1 18.25,19 L 14.25,19" />
      <line x1="6.75" y1="5" x2="6.75" y2="19" {...accentAttrs(accent)} />
      <line x1="4.5" y1="5" x2="9" y2="5" {...accentAttrs(accent)} />
      <line x1="10.75" y1="12" x2="16" y2="12" />
      <path d="M 13.35,9 L 16.35,12 L 13.35,15" />
    </IconBase>
  );
}
