import type { PitchOrnament, SingingNote, TempoEvent, VocalScore } from 'klatt-lf-synth';

const SHARP_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'] as const;

const LETTER_TO_SEMITONE: Record<string, number> = {
  C: 0,
  D: 2,
  E: 4,
  F: 5,
  G: 7,
  A: 9,
  B: 11,
};

const DEGREE_TO_SEMITONE = [0, 0, 2, 4, 5, 7, 9, 11] as const;
const MAJOR_SCALE_SET = new Set<number>([0, 2, 4, 5, 7, 9, 11]);

const JIANPU_TABLE: ReadonlyArray<{ degree: string; accidental: string; diatonic: boolean }> = [
  { degree: '1', accidental: '', diatonic: true },
  { degree: '1', accidental: '#', diatonic: false },
  { degree: '2', accidental: '', diatonic: true },
  { degree: '3', accidental: 'b', diatonic: false },
  { degree: '3', accidental: '', diatonic: true },
  { degree: '4', accidental: '', diatonic: true },
  { degree: '4', accidental: '#', diatonic: false },
  { degree: '5', accidental: '', diatonic: true },
  { degree: '5', accidental: '#', diatonic: false },
  { degree: '6', accidental: '', diatonic: true },
  { degree: '7', accidental: 'b', diatonic: false },
  { degree: '7', accidental: '', diatonic: true },
];

const EPS = 1e-4;
const MIN_BEAT = 0.0625;
const MIN_BPM = 10;

export interface PositionedNote {
  index: number;
  note: SingingNote;
  startBeat: number;
  beats: number;
  midi: number | null;
  isRest: boolean;
}

function roundBeat(value: number): number {
  const rounded = Math.round(value * 10000) / 10000;
  return Math.abs(rounded) < 1e-6 ? 0 : rounded;
}

function fmtNum(value: number): string {
  if (!Number.isFinite(value)) return '0';
  const rounded = Math.round(value * 1000) / 1000;
  return Object.is(rounded, -0) ? '0' : String(rounded);
}

function safeBpm(bpm: number): number {
  return Number.isFinite(bpm) && bpm >= MIN_BPM ? bpm : 120;
}

function getNoteBeats(note: SingingNote, bpm = 120): number {
  if (typeof note.beats === 'number' && Number.isFinite(note.beats) && note.beats > 0) {
    return roundBeat(note.beats);
  }
  if (typeof note.durationSec === 'number' && Number.isFinite(note.durationSec) && note.durationSec > 0) {
    return roundBeat((note.durationSec * safeBpm(bpm)) / 60);
  }
  return 1;
}

function cloneNote(note: SingingNote): SingingNote {
  return {
    ...note,
    ornaments: note.ornaments ? note.ornaments.map((o) => ({ ...o })) : undefined,
    vibrato:
      note.vibrato && typeof note.vibrato === 'object' ? { ...note.vibrato } : note.vibrato,
  };
}

function makePlainRest(beats: number): SingingNote {
  return {
    pitch: null,
    beats: roundBeat(beats),
    lyric: '',
    breath: false,
  };
}

function isPlainRestNote(note: SingingNote, keyBaseMidi = 60): boolean {
  return noteNameToMidi(note.pitch, keyBaseMidi) === null && !note.breath;
}

function isTrailingOrnament(orn: PitchOrnament): boolean {
  return orn.kind === 'fallOff' || orn.kind === 'doit';
}

export function midiToNoteName(midi: number): string {
  const m = Math.round(Number.isFinite(midi) ? midi : 60);
  const pc = ((m % 12) + 12) % 12;
  const octave = Math.floor(m / 12) - 1;
  return `${SHARP_NAMES[pc]}${octave}`;
}

export function parseKeyTonicMidi(key?: string): number {
  if (!key || typeof key !== 'string') return 60;
  const match = key.trim().match(/^([A-Ga-g])\s*([#♯b♭]?)\s*(-?\d+)?/);
  if (!match) return 60;
  const base = LETTER_TO_SEMITONE[match[1].toUpperCase()];
  if (base === undefined) return 60;
  const accChar = match[2];
  const acc = accChar === '#' || accChar === '♯' ? 1 : accChar === 'b' || accChar === '♭' ? -1 : 0;
  const octave = match[3] !== undefined && match[3] !== '' ? Number.parseInt(match[3], 10) : 4;
  if (!Number.isFinite(octave)) return 60;
  return (octave + 1) * 12 + base + acc;
}

export function noteNameToMidi(
  pitch: string | number | null | undefined,
  keyBaseMidi = 60
): number | null {
  if (pitch === null || pitch === undefined) return null;
  if (typeof pitch === 'number') {
    return Number.isFinite(pitch) && pitch > 0 ? pitch : null;
  }

  let s = pitch.trim();
  if (!s) return null;

  // Strip optional trailing cent bend offset such as "E4-30c" or "3+25c".
  s = s.replace(/[+-]\d+(?:\.\d+)?c$/i, '').trim();
  if (!s) return null;

  const lower = s.toLowerCase();
  if (s === '0' || lower === 'r' || lower === 'rest' || s === '-' || s === '_') {
    return null;
  }

  // Scientific pitch notation: C4, F#4, Db3, Bb2, C##5
  const sci = s.match(/^([A-Ga-g])([#♯b♭x𝄪]{0,2})(-?\d+)$/);
  if (sci) {
    const base = LETTER_TO_SEMITONE[sci[1].toUpperCase()];
    const accStr = sci[2];
    let acc = 0;
    for (const ch of accStr) {
      if (ch === '#' || ch === '♯') acc += 1;
      else if (ch === 'b' || ch === '♭') acc -= 1;
      else if (ch === 'x' || ch === '𝄪') acc += 2;
    }
    const octave = Number.parseInt(sci[3], 10);
    if (base !== undefined && Number.isFinite(octave)) {
      return (octave + 1) * 12 + base + acc;
    }
  }

  // Jianpu movable-Do notation: 1..7 with optional #/b and octave marks (' up, , down)
  const jianpu = s.match(/^([#♯b♭]?)([1-7])(['’^,，#♯b♭]*)$/);
  if (jianpu) {
    const leadAcc = jianpu[1];
    const degree = Number.parseInt(jianpu[2], 10);
    const tail = jianpu[3];
    let acc = 0;
    let octaveShift = 0;
    if (leadAcc === '#' || leadAcc === '♯') acc += 1;
    else if (leadAcc === 'b' || leadAcc === '♭') acc -= 1;
    for (const ch of tail) {
      if (ch === '#' || ch === '♯') acc += 1;
      else if (ch === 'b' || ch === '♭') acc -= 1;
      else if (ch === "'" || ch === '’' || ch === '^') octaveShift += 12;
      else if (ch === ',' || ch === '，') octaveShift -= 12;
    }
    const baseMidi = Number.isFinite(keyBaseMidi) ? Math.round(keyBaseMidi) : 60;
    return baseMidi + DEGREE_TO_SEMITONE[degree] + acc + octaveShift;
  }

  // Raw numeric MIDI literal stored as string
  if (/^\d+(?:\.\d+)?$/.test(s)) {
    const num = Number.parseFloat(s);
    return Number.isFinite(num) && num > 0 ? num : null;
  }

  return null;
}

export function isDiatonicInMajorKey(midi: number, keyBaseMidi: number): boolean {
  const rel = (((Math.round(midi) - Math.round(keyBaseMidi)) % 12) + 12) % 12;
  return MAJOR_SCALE_SET.has(rel);
}

export function midiToJianpu(
  midi: number,
  keyBaseMidi: number
): { degree: string; accidental: string; octaveOffset: number; diatonic: boolean; label: string } {
  const diff = Math.round(midi) - Math.round(keyBaseMidi);
  const octaveOffset = Math.floor(diff / 12);
  const rel = diff - octaveOffset * 12;
  const entry = JIANPU_TABLE[rel] ?? JIANPU_TABLE[0];
  const marks =
    octaveOffset > 0
      ? "'".repeat(octaveOffset)
      : octaveOffset < 0
        ? ','.repeat(-octaveOffset)
        : '';
  return {
    degree: entry.degree,
    accidental: entry.accidental,
    octaveOffset,
    diatonic: entry.diatonic,
    label: `${entry.accidental}${entry.degree}${marks}`,
  };
}

export function computePositionedNotes(
  notes: SingingNote[],
  keyBaseMidi = 60,
  bpm = 120
): { items: PositionedNote[]; totalBeats: number } {
  const safe = safeBpm(bpm);
  const items: PositionedNote[] = [];
  let cursor = 0;

  for (let index = 0; index < notes.length; index++) {
    const note = notes[index];
    const beats = getNoteBeats(note, safe);
    const midi = noteNameToMidi(note.pitch, keyBaseMidi);
    items.push({
      index,
      note,
      startBeat: cursor,
      beats,
      midi,
      isRest: midi === null,
    });
    cursor = roundBeat(cursor + beats);
  }

  return { items, totalBeats: cursor };
}

function integrateLinearTempo(deltaBeats: number, b1: number, b2: number): number {
  if (deltaBeats <= 0) return 0;
  const v1 = safeBpm(b1);
  const v2 = safeBpm(b2);
  if (Math.abs(v2 - v1) < 1e-6) {
    return (60 * deltaBeats) / v1;
  }
  return (60 * deltaBeats * Math.log(v2 / v1)) / (v2 - v1);
}

function normalizeTempoEvents(tempoMap?: TempoEvent[]): TempoEvent[] {
  if (!tempoMap || tempoMap.length === 0) return [];
  return tempoMap
    .map((ev, idx) => ({ ev, idx }))
    .filter(({ ev }) => Number.isFinite(ev.beat) && ev.beat >= 0 && Number.isFinite(ev.bpm) && ev.bpm > 0)
    .sort((a, b) => (a.ev.beat !== b.ev.beat ? a.ev.beat - b.ev.beat : a.idx - b.idx))
    .map(({ ev }) => ({
      beat: ev.beat,
      bpm: safeBpm(ev.bpm),
      curve: ev.curve === 'linear' ? 'linear' : 'step',
    }));
}

/**
 * Integrates musical beat position into elapsed seconds, matching Rust `TempoMapResolver`
 * logarithmic ramp timing: dt = 60 * db * ln(b2 / b1) / (b2 - b1).
 */
export function beatToSec(beat: number, bpm: number, tempoMap?: TempoEvent[]): number {
  const target = Number.isFinite(beat) ? Math.max(0, beat) : 0;
  const base = safeBpm(bpm);
  if (target <= 0) return 0;

  const events = normalizeTempoEvents(tempoMap);
  if (events.length === 0) {
    return (60 * target) / base;
  }

  let curBeat = 0;
  let curBpm = base;
  let curCurve: 'step' | 'linear' = 'step';
  let elapsed = 0;

  for (let i = 0; i < events.length; i++) {
    const ev = events[i];
    if (ev.beat <= curBeat) {
      curBpm = ev.bpm;
      curCurve = ev.curve;
      continue;
    }

    if (target <= ev.beat) {
      const segLen = ev.beat - curBeat;
      const part = target - curBeat;
      if (curCurve === 'linear' && segLen > 0) {
        const endBpm = curBpm + ((ev.bpm - curBpm) * part) / segLen;
        elapsed += integrateLinearTempo(part, curBpm, endBpm);
      } else {
        elapsed += (60 * part) / curBpm;
      }
      return elapsed;
    }

    const segLen = ev.beat - curBeat;
    if (curCurve === 'linear') {
      elapsed += integrateLinearTempo(segLen, curBpm, ev.bpm);
    } else {
      elapsed += (60 * segLen) / curBpm;
    }
    curBeat = ev.beat;
    curBpm = ev.bpm;
    curCurve = ev.curve;
  }

  if (target > curBeat) {
    elapsed += (60 * (target - curBeat)) / curBpm;
  }
  return elapsed;
}

export function secToBeat(sec: number, bpm: number, tempoMap?: TempoEvent[]): number {
  const target = Number.isFinite(sec) ? Math.max(0, sec) : 0;
  const base = safeBpm(bpm);
  if (target <= 0) return 0;

  const events = normalizeTempoEvents(tempoMap);
  if (events.length === 0) {
    return (target * base) / 60;
  }

  let lo = 0;
  let hi = Math.max(4, (target * base) / 60);
  while (beatToSec(hi, base, events) < target && hi < 1e7) {
    hi *= 2;
  }

  for (let iter = 0; iter < 56; iter++) {
    const mid = 0.5 * (lo + hi);
    if (beatToSec(mid, base, events) < target) {
      lo = mid;
    } else {
      hi = mid;
    }
  }
  return 0.5 * (lo + hi);
}

export function extractKeyFromDsl(dsl: string, fallback = 'C4'): string {
  const match = dsl.match(/@key\s+([A-Ga-g])([#♯b♭]?)(-?\d)?/i);
  if (!match) return fallback;
  const letter = match[1].toUpperCase();
  const acc = match[2] === '♯' ? '#' : match[2] === '♭' ? 'b' : match[2] || '';
  const octave = match[3] ?? '4';
  return `${letter}${acc}${octave}`;
}

function parseBeatsPerBar(timeSig?: string, override?: number): number {
  if (typeof override === 'number' && Number.isFinite(override) && override > 0) {
    return override;
  }
  if (timeSig) {
    const m = timeSig.trim().match(/^(\d+)\s*\/\s*(\d+)$/);
    if (m) {
      const num = Number.parseInt(m[1], 10);
      const den = Number.parseInt(m[2], 10);
      if (num > 0 && den > 0) {
        return (num * 4) / den;
      }
    }
  }
  return 4;
}

function buildTempoDirectives(
  baseBpm: number,
  tempoMap?: TempoEvent[]
): Array<{ beat: number; line: string }> {
  const events = normalizeTempoEvents(tempoMap);
  if (events.length === 0) return [];
  const consumed = new Set<number>();
  const out: Array<{ beat: number; line: string }> = [];

  for (let i = 0; i < events.length; i++) {
    if (consumed.has(i)) continue;
    const ev = events[i];
    const next = events[i + 1];
    if (ev.curve === 'linear' && next && next.beat > ev.beat + EPS && Math.abs(next.bpm - ev.bpm) > EPS) {
      const dur = roundBeat(next.beat - ev.beat);
      const tag = next.bpm < ev.bpm ? '@rit' : '@accel';
      out.push({
        beat: roundBeat(ev.beat),
        line: `${tag} ${fmtNum(ev.bpm)}->${fmtNum(next.bpm)} /${fmtNum(dur)}`,
      });
      const afterNext = events[i + 2];
      const startsChainedRamp =
        next.curve === 'linear' &&
        afterNext !== undefined &&
        afterNext.beat > next.beat + EPS &&
        Math.abs(afterNext.bpm - next.bpm) > EPS;
      if (!startsChainedRamp) {
        consumed.add(i + 1);
      }
      continue;
    }

    if (ev.beat <= EPS && Math.abs(ev.bpm - baseBpm) <= EPS) {
      continue;
    }
    out.push({
      beat: roundBeat(ev.beat),
      line: `@bpm ${fmtNum(ev.bpm)}`,
    });
  }

  return out;
}

function formatNoteToken(item: PositionedNote, scoreLang?: string): string {
  const { note, beats, midi, isRest } = item;
  const durStr = fmtNum(beats);

  if (isRest || midi === null) {
    return note.breath ? `0/${durStr} br` : `0/${durStr}`;
  }

  let gracePrefix = '';
  let bendSuffix = '';
  const attrs: string[] = [];
  const addedFlags = new Set<string>();
  const pushFlag = (flag: string) => {
    if (!addedFlags.has(flag)) {
      addedFlags.add(flag);
      attrs.push(flag);
    }
  };

  if (note.ornaments && note.ornaments.length > 0) {
    for (const orn of note.ornaments) {
      switch (orn.kind) {
        case 'graceNote':
          if (!gracePrefix && Number.isFinite(orn.midi)) {
            gracePrefix = `(${midiToNoteName(orn.midi)})`;
          }
          break;
        case 'blueNoteBend':
          if (!bendSuffix && Number.isFinite(orn.cents) && Math.abs(orn.cents) > EPS) {
            const sign = orn.cents >= 0 ? '+' : '';
            bendSuffix = `${sign}${fmtNum(orn.cents)}c`;
          }
          break;
        case 'shakuri':
          pushFlag('shakuri');
          break;
        case 'scoop':
          pushFlag('scoop');
          break;
        case 'kobushi':
          pushFlag('kobushi');
          break;
        case 'fallOff':
          pushFlag('falloff');
          break;
        case 'doit':
          pushFlag('doit');
          break;
      }
    }
  }

  if (
    typeof note.pitchBendCents === 'number' &&
    Number.isFinite(note.pitchBendCents) &&
    Math.abs(note.pitchBendCents) > EPS
  ) {
    attrs.push(`bend=${fmtNum(note.pitchBendCents)}`);
  }
  if (typeof note.dynamics === 'number' && Number.isFinite(note.dynamics)) {
    attrs.push(`dyn=${fmtNum(note.dynamics)}`);
  }
  if (note.lang && note.lang !== scoreLang) {
    attrs.push(`lang=${note.lang}`);
  }
  if (note.register && note.register.trim()) {
    attrs.push(`register=${note.register.trim()}`);
  }
  if (
    typeof note.breathiness === 'number' &&
    Number.isFinite(note.breathiness) &&
    Math.abs(note.breathiness) > EPS
  ) {
    attrs.push(`breathiness=${fmtNum(note.breathiness)}`);
  }
  if (
    typeof note.tension === 'number' &&
    Number.isFinite(note.tension) &&
    Math.abs(note.tension) > EPS
  ) {
    attrs.push(`tension=${fmtNum(note.tension)}`);
  }
  if (
    typeof note.growl === 'number' &&
    Number.isFinite(note.growl) &&
    Math.abs(note.growl) > EPS
  ) {
    attrs.push(`growl=${fmtNum(note.growl)}`);
  }
  if (note.portamento === true) pushFlag('portamento');
  if (note.legato === true) pushFlag('legato');
  if (note.legato === false) pushFlag('staccato');
  if (note.sigh === true) pushFlag('sigh');

  const bracket = attrs.length > 0 ? `[${attrs.join(',')}]` : '';
  const lyric = (note.lyric ?? '').trim() || '-';
  return `${gracePrefix}${midiToNoteName(midi)}${bendSuffix}/${durStr}${bracket} ${lyric}`;
}

export function vocalScoreToDsl(
  score: VocalScore,
  options?: { key?: string; beatsPerBar?: number }
): string {
  const bpm = safeBpm(score.bpm ?? 100);
  const lang = score.lang ?? 'zh';
  const voice = score.voice ?? 'female';
  const style = score.style ?? 'pop';
  const key = options?.key?.trim() || 'C4';
  const keyBaseMidi = parseKeyTonicMidi(key);
  const beatsPerBar = parseBeatsPerBar(score.timeSig, options?.beatsPerBar);

  const headerParts: string[] = [
    `@bpm ${fmtNum(bpm)}`,
    `@lang ${lang}`,
    `@voice ${voice}`,
    `@style ${style}`,
    `@key ${key}`,
  ];
  if (score.toneMode) {
    headerParts.push(`@tonemode ${score.toneMode}`);
  }
  if (typeof score.leadSilenceSec === 'number' && Number.isFinite(score.leadSilenceSec)) {
    headerParts.push(`@leadsilence ${fmtNum(score.leadSilenceSec)}`);
  }
  if (typeof score.tailSilenceSec === 'number' && Number.isFinite(score.tailSilenceSec)) {
    headerParts.push(`@tailsilence ${fmtNum(score.tailSilenceSec)}`);
  }

  const lines: string[] = [headerParts.join(' ')];
  const { items } = computePositionedNotes(score.notes ?? [], keyBaseMidi, bpm);
  const tempoQueue = buildTempoDirectives(bpm, score.tempoMap);
  let tempoIdx = 0;

  let currentLineTokens: string[] = [];
  let currentBar = 0;
  let barsOnCurrentLine = 0;

  const flushLine = () => {
    if (currentLineTokens.length > 0) {
      lines.push(currentLineTokens.join('  '));
      currentLineTokens = [];
      barsOnCurrentLine = 0;
    }
  };

  for (const item of items) {
    let emittedDirective = false;
    while (tempoIdx < tempoQueue.length && tempoQueue[tempoIdx].beat <= item.startBeat + EPS) {
      flushLine();
      lines.push(tempoQueue[tempoIdx].line);
      tempoIdx++;
      emittedDirective = true;
    }

    const noteBar = Math.floor((item.startBeat + EPS) / beatsPerBar);
    if (emittedDirective) {
      currentBar = noteBar;
    } else if (currentLineTokens.length > 0 && noteBar > currentBar) {
      barsOnCurrentLine += noteBar - currentBar;
      currentBar = noteBar;
      if (barsOnCurrentLine >= 4) {
        flushLine();
      } else {
        currentLineTokens.push('|');
      }
    }

    currentLineTokens.push(formatNoteToken(item, typeof lang === 'string' ? lang : undefined));
  }

  flushLine();

  while (tempoIdx < tempoQueue.length) {
    lines.push(tempoQueue[tempoIdx].line);
    tempoIdx++;
  }

  return lines.join('\n');
}

interface TimelineEntry {
  start: number;
  beats: number;
  note: SingingNote;
  isBreathRest: boolean;
  isTarget: boolean;
  origOrder: number;
}

function rebuildMonophonicTimeline(entries: TimelineEntry[]): {
  notes: SingingNote[];
  newIndex: number;
} {
  const sorted = [...entries].sort((a, b) => {
    if (Math.abs(a.start - b.start) > EPS) return a.start - b.start;
    if (a.isTarget !== b.isTarget) return a.isTarget ? -1 : 1;
    if (a.isBreathRest !== b.isBreathRest) return a.isBreathRest ? 1 : -1;
    return a.origOrder - b.origOrder;
  });

  const target = sorted.find((e) => e.isTarget) ?? null;

  // Drop or trim ambient breath rests directly overwritten by the placed/inserted pitched note.
  const filtered = sorted.filter((entry) => {
    if (!target || target.isBreathRest || entry === target || !entry.isBreathRest) return true;
    const entryEnd = entry.start + entry.beats;
    const targetEnd = target.start + target.beats;
    const overlaps = entry.start < targetEnd - EPS && entryEnd > target.start + EPS;
    return !overlaps;
  });

  const resolved: TimelineEntry[] = [];
  for (const cur of filtered) {
    const item = { ...cur };
    const prev = resolved[resolved.length - 1];
    if (prev) {
      const prevEnd = roundBeat(prev.start + prev.beats);
      if (item.start < prevEnd - EPS) {
        if (item.isTarget && item.start > prev.start + MIN_BEAT - EPS) {
          // Gently shorten the preceding note so the dragged/inserted note lands exactly on targetBeat.
          prev.beats = roundBeat(item.start - prev.start);
        } else if (prev.isBreathRest && !item.isBreathRest) {
          const trimmed = roundBeat(item.start - prev.start);
          if (trimmed >= MIN_BEAT) {
            prev.beats = trimmed;
          } else {
            resolved.pop();
          }
        } else {
          // Push overlapping subsequent notes softly forward so nothing is silently discarded.
          item.start = prevEnd;
        }
      }
    }
    resolved.push(item);
  }

  const out: SingingNote[] = [];
  let cursor = 0;
  let newIndex = -1;

  for (const ev of resolved) {
    const gap = roundBeat(ev.start - cursor);
    if (gap > EPS) {
      out.push(makePlainRest(gap));
    }
    const nextNote = cloneNote(ev.note);
    nextNote.beats = roundBeat(Math.max(MIN_BEAT, ev.beats));
    delete nextNote.durationSec;
    if (ev.isTarget) {
      newIndex = out.length;
    }
    out.push(nextNote);
    cursor = roundBeat(ev.start + nextNote.beats);
  }

  return { notes: out, newIndex };
}

function coalescePlainRests(notes: SingingNote[], keyBaseMidi = 60, bpm = 120): SingingNote[] {
  const out: SingingNote[] = [];
  for (const raw of notes) {
    const note = cloneNote(raw);
    const beats = getNoteBeats(note, bpm);
    note.beats = beats;
    delete note.durationSec;

    if (isPlainRestNote(note, keyBaseMidi)) {
      const prev = out[out.length - 1];
      if (prev && isPlainRestNote(prev, keyBaseMidi)) {
        prev.beats = roundBeat((prev.beats ?? 0) + beats);
        continue;
      }
      out.push(makePlainRest(beats));
    } else {
      out.push(note);
    }
  }
  return out;
}

export function placeNoteAtBeat(
  notes: SingingNote[],
  noteIndex: number,
  targetBeat: number,
  newBeats: number,
  newMidi: number | null,
  keyBaseMidi: number
): { notes: SingingNote[]; newIndex: number } {
  if (noteIndex < 0 || noteIndex >= notes.length) {
    return { notes: notes.map(cloneNote), newIndex: -1 };
  }

  const { items } = computePositionedNotes(notes, keyBaseMidi);
  const start = roundBeat(Math.max(0, Number.isFinite(targetBeat) ? targetBeat : 0));
  const dur = roundBeat(Math.max(MIN_BEAT, Number.isFinite(newBeats) ? newBeats : MIN_BEAT));
  const orig = items[noteIndex].note;

  if (newMidi === null && !orig.breath) {
    const copy = notes.map(cloneNote);
    copy[noteIndex] = makePlainRest(dur);
    return { notes: coalescePlainRests(copy, keyBaseMidi), newIndex: -1 };
  }

  const moved = cloneNote(orig);
  moved.beats = dur;
  delete moved.durationSec;
  if (newMidi === null) {
    moved.pitch = null;
  } else {
    moved.pitch = midiToNoteName(newMidi);
    moved.breath = undefined;
  }

  const entries: TimelineEntry[] = [];
  for (const item of items) {
    if (item.index === noteIndex) continue;
    if (item.isRest && !item.note.breath) continue;
    entries.push({
      start: item.startBeat,
      beats: item.beats,
      note: item.note,
      isBreathRest: item.isRest,
      isTarget: false,
      origOrder: item.index,
    });
  }

  entries.push({
    start,
    beats: dur,
    note: moved,
    isBreathRest: newMidi === null,
    isTarget: true,
    origOrder: noteIndex,
  });

  return rebuildMonophonicTimeline(entries);
}

export function insertNoteAtBeat(
  notes: SingingNote[],
  targetBeat: number,
  beats: number,
  midi: number,
  lyric: string,
  keyBaseMidi: number
): { notes: SingingNote[]; newIndex: number } {
  const { items } = computePositionedNotes(notes, keyBaseMidi);
  const start = roundBeat(Math.max(0, Number.isFinite(targetBeat) ? targetBeat : 0));
  const dur = roundBeat(Math.max(MIN_BEAT, Number.isFinite(beats) ? beats : 0.5));

  const created: SingingNote = {
    pitch: midiToNoteName(midi),
    beats: dur,
    lyric,
  };

  const entries: TimelineEntry[] = [];
  for (const item of items) {
    if (item.isRest && !item.note.breath) continue;
    entries.push({
      start: item.startBeat,
      beats: item.beats,
      note: item.note,
      isBreathRest: item.isRest,
      isTarget: false,
      origOrder: item.index,
    });
  }

  entries.push({
    start,
    beats: dur,
    note: created,
    isBreathRest: false,
    isTarget: true,
    origOrder: items.length,
  });

  return rebuildMonophonicTimeline(entries);
}

export function deleteNotesKeepingTime(
  notes: SingingNote[],
  indices: number[],
  bpm = 120,
  keyBaseMidi = 60
): SingingNote[] {
  if (indices.length === 0) return notes.map(cloneNote);
  const toDelete = new Set(indices);
  const replaced = notes.map((note, idx) =>
    toDelete.has(idx) ? makePlainRest(getNoteBeats(note, bpm)) : cloneNote(note)
  );
  return coalescePlainRests(replaced, keyBaseMidi, bpm);
}

export function splitNoteAtOffset(
  notes: SingingNote[],
  noteIndex: number,
  offsetBeats: number
): SingingNote[] {
  if (noteIndex < 0 || noteIndex >= notes.length) {
    return notes.map(cloneNote);
  }
  const orig = notes[noteIndex];
  const total = getNoteBeats(orig);
  const firstBeats = roundBeat(offsetBeats);
  const secondBeats = roundBeat(total - firstBeats);
  if (firstBeats < MIN_BEAT - EPS || secondBeats < MIN_BEAT - EPS) {
    return notes.map(cloneNote);
  }

  const out = notes.map(cloneNote);
  const isRest = noteNameToMidi(orig.pitch) === null;

  if (isRest) {
    const first = cloneNote(orig);
    first.beats = firstBeats;
    delete first.durationSec;
    out.splice(noteIndex, 1, first, makePlainRest(secondBeats));
    return out;
  }

  const leadOrnaments = (orig.ornaments ?? []).filter((o) => !isTrailingOrnament(o)).map((o) => ({ ...o }));
  const tailOrnaments = (orig.ornaments ?? []).filter(isTrailingOrnament).map((o) => ({ ...o }));

  const first = cloneNote(orig);
  first.beats = firstBeats;
  delete first.durationSec;
  first.ornaments = leadOrnaments.length > 0 ? leadOrnaments : undefined;
  first.sigh = undefined;

  const second: SingingNote = {
    pitch: orig.pitch,
    beats: secondBeats,
    lyric: '-',
    dynamics: orig.dynamics,
    legato: orig.legato,
    vibrato:
      orig.vibrato && typeof orig.vibrato === 'object' ? { ...orig.vibrato } : orig.vibrato,
    lang: orig.lang,
    register: orig.register,
    breathiness: orig.breathiness,
    tension: orig.tension,
    growl: orig.growl,
    sigh: orig.sigh,
    ornaments: tailOrnaments.length > 0 ? tailOrnaments : undefined,
  };

  out.splice(noteIndex, 1, first, second);
  return out;
}

export function mergeAdjacentNotes(notes: SingingNote[], indices: number[]): SingingNote[] {
  const unique = Array.from(
    new Set(indices.filter((i) => Number.isInteger(i) && i >= 0 && i < notes.length))
  ).sort((a, b) => a - b);

  if (unique.length < 2) {
    return notes.map(cloneNote);
  }

  const selected = new Set(unique);
  const out: SingingNote[] = [];
  let i = 0;

  while (i < notes.length) {
    if (!selected.has(i) || !selected.has(i + 1)) {
      out.push(cloneNote(notes[i]));
      i++;
      continue;
    }

    const runStart = i;
    let totalBeats = getNoteBeats(notes[i]);
    while (i + 1 < notes.length && selected.has(i + 1)) {
      i++;
      totalBeats += getNoteBeats(notes[i]);
    }
    const first = cloneNote(notes[runStart]);
    const last = notes[i];
    first.beats = roundBeat(totalBeats);
    delete first.durationSec;

    const existingKinds = new Set((first.ornaments ?? []).map((o) => o.kind));
    const tailOrns = (last.ornaments ?? [])
      .filter((o) => isTrailingOrnament(o) && !existingKinds.has(o.kind))
      .map((o) => ({ ...o }));
    if (tailOrns.length > 0) {
      first.ornaments = [...(first.ornaments ?? []), ...tailOrns];
    }
    if (last.sigh) {
      first.sigh = true;
    }

    out.push(first);
    i++;
  }

  return out;
}
