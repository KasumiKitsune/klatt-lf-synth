import { create } from 'zustand';
import type {
  AutoDoubleTrackOptions,
  EnsembleOptions,
  PhoneticsPrinciples,
  SingingNote,
  SynthesisPlan,
  VocalScore,
  VoicePrint,
} from 'klatt-lf-synth';
import type {
  AudioBufferSnapshot,
  CatalogData,
  ChoirTrack,
  CodeExportTarget,
  ContextMenuItem,
  ContextMenuState,
  CustomVoicePrintRecord,
  DisclosureMode,
  RuntimeConcaveCircumflexMode,
  RuntimeIpaSandhiMode,
  IpaState,
  JapaneseLexiconRow,
  KvoxProjectFile,
  PlanLabState,
  SingingState,
  SpeechState,
  StudioTab,
  ToastItem,
  VoicePrintAssignment,
} from '../types/studio';
import {
  DEFAULT_ADT,
  DEFAULT_ENSEMBLE,
  DEFAULT_IPA_INPUT,
  DEFAULT_PRINCIPLES,
  DEFAULT_SINGING_DSL,
  DEFAULT_SPEECH_TEXT,
} from '../utils/constants';

interface UndoSnapshot {
  speech: SpeechState;
  ipa: IpaState;
  singingTracks: ChoirTrack[];
  singingActiveTrackId: string;
  plan: SynthesisPlan | null;
}

const makeInitialScore = (): VocalScore => ({
  bpm: 86,
  lang: 'zh',
  voice: 'female',
  style: 'ballad',
  toneMode: 'ornamental',
  leadSilenceSec: 0,
  tailSilenceSec: 0.25,
  f1Tracking: true,
  autoDynamics: true,
  notes: [
    { pitch: 'F#4', beats: 1, lyric: '好', ornaments: [{ kind: 'shakuri', depthCents: 180, durMs: 85 }] },
    { pitch: 'F#4', beats: 0.5, lyric: '一' },
    { pitch: 'A4', beats: 0.5, lyric: '朵' },
    { pitch: 'B4', beats: 0.5, lyric: '美' },
    { pitch: 'D5', beats: 0.5, lyric: '丽' },
    { pitch: 'D5', beats: 0.5, lyric: '的' },
    { pitch: 'B4', beats: 0.5, lyric: '-' },
    { pitch: 'A4', beats: 1, lyric: '茉' },
    { pitch: 'A4', beats: 0.5, lyric: '莉' },
    { pitch: 'B4', beats: 0.5, lyric: '-' },
    { pitch: 'A4', beats: 2, lyric: '花', ornaments: [{ kind: 'fallOff', depthCents: 220, durMs: 130 }] },
  ],
});

const INITIAL_TRACK: ChoirTrack = {
  id: 'track-lead',
  name: '主唱 Lead',
  colorIndex: 0,
  voice: 'female',
  style: 'ballad',
  gainDb: 0,
  pan: 0,
  timingJitterMs: 0,
  pitchDetuneCents: 0,
  vtScaleJitter: 0,
  seedOffset: 0,
  mute: false,
  solo: false,
  visibleGhost: true,
  voicePrintId: 'studio',
  clearNoiseFloor: true,
  key: 'D4',
  dsl: DEFAULT_SINGING_DSL,
  score: makeInitialScore(),
  parseError: null,
  compiledGt: null,
};

export const INITIAL_SPEECH: SpeechState = {
  text: DEFAULT_SPEECH_TEXT,
  useStructured: false,
  structured: {
    text: '',
    pinyin: '',
    kana: '',
    romaji: '',
    ipa: '',
    xsampa: '',
    arpabet: '',
  },
  lang: 'auto',
  voice: 'female_warm',
  f0: null,
  f0Scale: 1,
  f0Span: 1,
  rdBias: 0,
  vtScale: 1,
  speed: 1,
  votBiasMs: 0,
  nasalBias: 0,
  f1Scale: 1,
  f2Scale: 1,
  f3Scale: 1,
  toneSandhi: true,
  lexicalNeutralTone: true,
  devoicing: true,
  declination: true,
  toneRangeSt: 6,
  format: 'ipa',
  toneDiacriticMode: 'ipa',
  toneNumberMode: 'chao',
  concaveCircumflexMode: 'sinological',
  sandhiMode: 'auto',
  noiseFloorDb: null,
  seed: 42,
  voicePrintId: 'studio',
  spans: [],
  targetGuide: null,
  pinyinPreview: '',
  showAcousticPanel: false,
};

export const INITIAL_IPA: IpaState = {
  input: DEFAULT_IPA_INPUT,
  format: 'ipa',
  xsampaScratch: '"h@loU "w3:ld | s@."ku.4a',
  isValidUniversalIpa: true,
  convertedIpaPreview: '',
  hanziScratch: '一点儿花儿 展览馆',
  hanziPinyinResult: '',
  voice: 'male',
  f0: null,
  vtScale: 1,
  speed: 1,
  rdBias: 0,
  toneDiacriticMode: 'ipa',
  toneNumberMode: 'chao',
  concaveCircumflexMode: 'sinological',
  toneRangeSt: 6,
  declination: true,
  sandhiMode: 'auto',
  f1Scale: 1,
  f2Scale: 1,
  f3Scale: 1,
  noiseFloorDb: null,
  seed: 42,
  voicePrintId: 'studio',
  showKeyboard: true,
  targetGuide: null,
  tokens: [],
};

export function sanitizeConcaveMode(value: unknown): RuntimeConcaveCircumflexMode {
  if (value === 'strict-ipa' || value === 'strict_ipa') return 'strict-ipa';
  return 'sinological';
}

export function sanitizeSandhiMode(value: unknown): RuntimeIpaSandhiMode {
  return value === 'none' ? 'none' : 'auto';
}

const loadDisclosure = (): DisclosureMode => {
  try {
    const v = localStorage.getItem('shiroko-vox.disclosure');
    if (v === 'friendly' || v === 'bilingual' || v === 'expert') return v;
  } catch {
    // Ignore storage failures
  }
  return 'friendly';
};

const uid = (prefix: string): string => `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;

function cloneTracks(tracks: ChoirTrack[]): ChoirTrack[] {
  return tracks.map((t) => ({
    ...t,
    score: structuredClone(t.score),
  }));
}

export interface StudioStore {
  // Engine & Catalog
  engineReady: boolean;
  engineError: string | null;
  catalog: CatalogData | null;

  // Project metadata & UI chrome
  projectName: string;
  dirty: boolean;
  activeTab: StudioTab;
  disclosure: DisclosureMode;
  sampleRate: 24000 | 44100 | 48000;
  oversample: 1 | 2 | 4;
  principles: PhoneticsPrinciples;
  speechDrawerOpen: boolean;
  ipaDrawerOpen: boolean;
  codeDrawerOpen: boolean;
  codeExportTarget: CodeExportTarget;
  exportPopoverOpen: boolean;
  settingsPopoverOpen: boolean;

  // Audio playback state
  isSynthesizing: boolean;
  synthStatus: string;
  audio: AudioBufferSnapshot | null;
  isPlaying: boolean;
  playheadSec: number;
  loopEnabled: boolean;
  loopStartSec: number | null;
  loopEndSec: number | null;
  masterVolume: number;
  meterLeft: number;
  meterRight: number;

  // Domain states
  speech: SpeechState;
  ipa: IpaState;
  singing: SingingState;
  customVoicePrints: CustomVoicePrintRecord[];
  japaneseLexicon: JapaneseLexiconRow[];
  japaneseDictLoaded: boolean;
  japaneseDictName: string | null;
  planLab: PlanLabState;

  // Overlay UI
  contextMenu: ContextMenuState | null;
  toasts: ToastItem[];
  noteClipboard: SingingNote[];

  // Undo / Redo
  past: UndoSnapshot[];
  future: UndoSnapshot[];

  // Actions
  setEngineReady: (catalog: CatalogData) => void;
  setEngineError: (error: string) => void;
  setProjectName: (name: string) => void;
  markClean: () => void;
  setActiveTab: (tab: StudioTab) => void;
  setDisclosure: (mode: DisclosureMode) => void;
  cycleDisclosure: () => void;
  setSampleRate: (sr: 24000 | 44100 | 48000) => void;
  setOversample: (os: 1 | 2 | 4) => void;
  setPrinciple: (key: keyof PhoneticsPrinciples, value: boolean) => void;
  setSpeechDrawerOpen: (open: boolean) => void;
  setIpaDrawerOpen: (open: boolean) => void;
  setCodeDrawerOpen: (open: boolean) => void;
  setCodeExportTarget: (target: CodeExportTarget) => void;
  setExportPopoverOpen: (open: boolean) => void;
  setSettingsPopoverOpen: (open: boolean) => void;

  setSynthesizing: (busy: boolean, status?: string) => void;
  setAudio: (snapshot: AudioBufferSnapshot | null) => void;
  setPlaybackState: (playing: boolean, playheadSec?: number) => void;
  setPlayheadSec: (sec: number) => void;
  setLoopEnabled: (enabled: boolean) => void;
  setLoopRegion: (startSec: number | null, endSec: number | null) => void;
  setMasterVolume: (vol: number) => void;
  setMeters: (left: number, right: number) => void;

  patchSpeech: (patch: Partial<SpeechState>, recordUndo?: boolean) => void;
  patchSpeechStructured: (patch: Partial<SpeechState['structured']>) => void;
  patchIpa: (patch: Partial<IpaState>, recordUndo?: boolean) => void;

  patchSinging: (patch: Partial<SingingState>) => void;
  patchAdt: (patch: Partial<AutoDoubleTrackOptions>) => void;
  patchEnsemble: (patch: Partial<EnsembleOptions>) => void;
  setTracks: (tracks: ChoirTrack[], activeTrackId?: string, recordUndo?: boolean) => void;
  updateTrack: (trackId: string, updater: (track: ChoirTrack) => ChoirTrack, recordUndo?: boolean) => void;
  addTrack: (base?: Partial<ChoirTrack>) => string;
  duplicateTrack: (trackId: string) => void;
  removeTrack: (trackId: string) => void;
  setNoteClipboard: (notes: SingingNote[]) => void;

  addCustomVoicePrint: (record: CustomVoicePrintRecord) => void;
  updateCustomVoicePrint: (id: string, updater: (rec: CustomVoicePrintRecord) => CustomVoicePrintRecord) => void;
  removeCustomVoicePrint: (id: string) => void;
  resolveVoicePrintArg: (assignment: VoicePrintAssignment) => VoicePrint | false | undefined;

  setJapaneseLexicon: (rows: JapaneseLexiconRow[]) => void;
  setJapaneseDictState: (loaded: boolean, name: string | null) => void;

  patchPlanLab: (patch: Partial<PlanLabState>) => void;
  loadPlanIntoLab: (plan: SynthesisPlan, sourceLabel: string) => void;

  openContextMenu: (x: number, y: number, items: ContextMenuItem[]) => void;
  closeContextMenu: () => void;
  pushToast: (message: string, tone?: ToastItem['tone']) => void;
  dismissToast: (id: string) => void;

  pushUndo: () => void;
  undo: () => void;
  redo: () => void;
  hydrateProject: (proj: KvoxProjectFile) => void;
}

const initialDisclosure = loadDisclosure();

export const useStudioStore = create<StudioStore>((set, get) => ({
  engineReady: false,
  engineError: null,
  catalog: null,

  projectName: '未命名人声工程',
  dirty: false,
  activeTab: 'speech',
  disclosure: initialDisclosure,
  sampleRate: 24000,
  oversample: 4,
  principles: { ...DEFAULT_PRINCIPLES },
  speechDrawerOpen: initialDisclosure === 'expert',
  ipaDrawerOpen: initialDisclosure === 'expert',
  codeDrawerOpen: false,
  codeExportTarget: 'python',
  exportPopoverOpen: false,
  settingsPopoverOpen: false,

  isSynthesizing: false,
  synthStatus: '正在初始化声学引擎…',
  audio: null,
  isPlaying: false,
  playheadSec: 0,
  loopEnabled: false,
  loopStartSec: null,
  loopEndSec: null,
  masterVolume: 0.9,
  meterLeft: 0,
  meterRight: 0,

  speech: structuredClone(INITIAL_SPEECH),
  ipa: structuredClone(INITIAL_IPA),
  singing: {
    tracks: [INITIAL_TRACK],
    activeTrackId: INITIAL_TRACK.id,
    selectedNoteIndices: [],
    editorMode: 'visual',
    sourceFormat: 'dsl',
    pitchAxis: 'jianpu',
    tool: 'select',
    gridBeats: 0.5,
    pxPerBeat: 108,
    rowHeight: 27,
    showGhosts: true,
    showTempoMap: false,
    showAutomation: false,
    followPlayhead: true,
    activeAutomationLane: 'dynamics',
    adtEnabled: false,
    adt: { ...DEFAULT_ADT },
    ensemble: { ...DEFAULT_ENSEMBLE },
    activePresetId: 'zh_molihua',
    inspectorTab: 'score',
    inspectorOpen: true,
    arrangerExpanded: false,
    midiImportDefaults: {
      defaultLang: 'ja',
      pitchBendRangeCents: 200,
      overlapPolicy: 'truncatePrev',
      defaultVoice: 'female_bright',
      defaultStyle: 'pop',
    },
  },
  customVoicePrints: [],
  japaneseLexicon: [],
  japaneseDictLoaded: false,
  japaneseDictName: null,
  planLab: {
    plan: null,
    sourceLabel: '尚未载入',
    activeParam: 'f0',
    viewMode: 'visual',
    selectedKnotIndex: null,
    jsonDraft: '',
    jsonError: null,
    voicePrintId: 'studio',
  },

  contextMenu: null,
  toasts: [],
  noteClipboard: [],
  past: [],
  future: [],

  setEngineReady: (catalog) =>
    set({
      engineReady: true,
      engineError: null,
      catalog,
      japaneseDictLoaded: catalog.hasJapaneseDict,
      synthStatus: '就绪',
    }),
  setEngineError: (engineError) => set({ engineError, synthStatus: '引擎初始化失败' }),
  setProjectName: (projectName) => set({ projectName: projectName.trim() || '未命名人声工程', dirty: true }),
  markClean: () => set({ dirty: false }),
  setActiveTab: (activeTab) =>
    set((s) => ({
      activeTab,
      contextMenu: null,
      synthStatus:
        !s.isSynthesizing && s.synthStatus === '合成失败'
          ? s.engineReady
            ? '就绪'
            : '正在初始化声学引擎…'
          : s.synthStatus,
    })),
  setDisclosure: (mode) => {
    try {
      localStorage.setItem('shiroko-vox.disclosure', mode);
    } catch {
      // ignore
    }
    set((s) => ({
      disclosure: mode,
      speechDrawerOpen: mode === 'expert' ? true : s.speechDrawerOpen,
      ipaDrawerOpen: mode === 'expert' ? true : s.ipaDrawerOpen,
      singing: mode === 'expert' ? { ...s.singing, inspectorOpen: true } : s.singing,
    }));
  },
  cycleDisclosure: () => {
    const order: DisclosureMode[] = ['friendly', 'bilingual', 'expert'];
    const next = order[(order.indexOf(get().disclosure) + 1) % order.length];
    get().setDisclosure(next);
  },
  setSampleRate: (sampleRate) =>
    set((s) => ({
      sampleRate,
      dirty: true,
      singing: { ...s.singing, ensemble: { ...s.singing.ensemble, sampleRate } },
    })),
  setOversample: (oversample) => set({ oversample, dirty: true }),
  setPrinciple: (key, value) =>
    set((s) => ({ principles: { ...s.principles, [key]: value }, dirty: true })),
  setSpeechDrawerOpen: (speechDrawerOpen) => set({ speechDrawerOpen }),
  setIpaDrawerOpen: (ipaDrawerOpen) => set({ ipaDrawerOpen }),
  setCodeDrawerOpen: (codeDrawerOpen) => set({ codeDrawerOpen, exportPopoverOpen: false, settingsPopoverOpen: false }),
  setCodeExportTarget: (codeExportTarget) => set({ codeExportTarget }),
  setExportPopoverOpen: (exportPopoverOpen) =>
    set((s) => ({
      exportPopoverOpen,
      settingsPopoverOpen: false,
      codeDrawerOpen: exportPopoverOpen ? false : s.codeDrawerOpen,
    })),
  setSettingsPopoverOpen: (settingsPopoverOpen) =>
    set((s) => ({
      settingsPopoverOpen,
      exportPopoverOpen: false,
      codeDrawerOpen: settingsPopoverOpen ? false : s.codeDrawerOpen,
    })),

  setSynthesizing: (isSynthesizing, synthStatus) =>
    set((s) => ({ isSynthesizing, synthStatus: synthStatus ?? s.synthStatus })),
  setAudio: (audio) => set({ audio, playheadSec: 0, loopStartSec: null, loopEndSec: null }),
  setPlaybackState: (isPlaying, playheadSec) =>
    set((s) => ({ isPlaying, playheadSec: playheadSec !== undefined ? playheadSec : s.playheadSec })),
  setPlayheadSec: (playheadSec) => set({ playheadSec }),
  setLoopEnabled: (loopEnabled) => set({ loopEnabled }),
  setLoopRegion: (loopStartSec, loopEndSec) => set({ loopStartSec, loopEndSec }),
  setMasterVolume: (masterVolume) => set({ masterVolume }),
  setMeters: (meterLeft, meterRight) => set({ meterLeft, meterRight }),

  patchSpeech: (patch, recordUndo = false) => {
    const cur = get().speech;
    const isContentChange = (Object.keys(patch) as Array<keyof SpeechState>).some(
      (k) =>
        k !== 'spans' &&
        k !== 'targetGuide' &&
        k !== 'pinyinPreview' &&
        k !== 'showAcousticPanel' &&
        patch[k] !== cur[k]
    );
    if (recordUndo && isContentChange) get().pushUndo();
    set((s) => ({
      speech: { ...s.speech, ...patch },
      dirty: isContentChange ? true : s.dirty,
    }));
  },
  patchSpeechStructured: (patch) =>
    set((s) => ({
      speech: { ...s.speech, structured: { ...s.speech.structured, ...patch } },
      dirty: true,
    })),
  patchIpa: (patch, recordUndo = false) => {
    const cur = get().ipa;
    const isContentChange = (Object.keys(patch) as Array<keyof IpaState>).some(
      (k) =>
        k !== 'isValidUniversalIpa' &&
        k !== 'convertedIpaPreview' &&
        k !== 'hanziPinyinResult' &&
        k !== 'targetGuide' &&
        k !== 'tokens' &&
        k !== 'showKeyboard' &&
        patch[k] !== cur[k]
    );
    if (recordUndo && isContentChange) get().pushUndo();
    set((s) => ({
      ipa: { ...s.ipa, ...patch },
      dirty: isContentChange ? true : s.dirty,
    }));
  },

  patchSinging: (patch) =>
    set((s) => {
      const isPersistedChange =
        ('adtEnabled' in patch && patch.adtEnabled !== s.singing.adtEnabled) ||
        ('activePresetId' in patch && patch.activePresetId !== s.singing.activePresetId);
      return {
        singing: { ...s.singing, ...patch },
        dirty: isPersistedChange ? true : s.dirty,
      };
    }),
  patchAdt: (patch) =>
    set((s) => ({
      singing: { ...s.singing, adt: { ...s.singing.adt, ...patch } },
      dirty: true,
    })),
  patchEnsemble: (patch) =>
    set((s) => ({
      singing: { ...s.singing, ensemble: { ...s.singing.ensemble, ...patch } },
      dirty: true,
    })),
  setTracks: (tracks, activeTrackId, recordUndo = true) => {
    if (recordUndo) get().pushUndo();
    set((s) => ({
      singing: {
        ...s.singing,
        tracks,
        activeTrackId: activeTrackId ?? tracks[0]?.id ?? '',
        selectedNoteIndices: [],
        arrangerExpanded: tracks.length > 1 ? true : s.singing.arrangerExpanded,
      },
      dirty: true,
    }));
  },
  updateTrack: (trackId, updater, recordUndo = false) => {
    if (recordUndo) get().pushUndo();
    set((s) => ({
      singing: {
        ...s.singing,
        tracks: s.singing.tracks.map((t) => (t.id === trackId ? updater(t) : t)),
      },
      dirty: true,
    }));
  },
  addTrack: (base) => {
    get().pushUndo();
    const s = get().singing;
    const active = s.tracks.find((t) => t.id === s.activeTrackId) ?? s.tracks[0];
    const nextIdx = s.tracks.length;
    const id = uid('track');
    const bpm = active?.score.bpm ?? 96;
    const lang = active?.score.lang ?? 'zh';
    const key = base?.key ?? active?.key ?? 'C4';
    const voice = base?.voice ?? (nextIdx % 2 === 1 ? 'male_bright' : 'female_warm');
    const style = base?.style ?? (nextIdx >= 1 ? 'choir' : 'pop');
    const defaultPitch = voice.startsWith('male') ? 'C3' : 'E4';
    const defaultLyric = lang === 'ja' ? 'あ' : lang === 'en' ? 'la' : '啦';
    const score: VocalScore = base?.score ?? {
      bpm,
      lang,
      voice,
      style,
      leadSilenceSec: 0,
      tailSilenceSec: 0.25,
      notes: [
        { pitch: defaultPitch, beats: 1, lyric: defaultLyric },
        { pitch: defaultPitch, beats: 1, lyric: '-' },
        { pitch: defaultPitch, beats: 2, lyric: '-' },
      ],
    };
    const panPreset = [0, -0.35, 0.35, -0.55, 0.55, -0.22, 0.22, 0][nextIdx % 8];
    const newTrack: ChoirTrack = {
      id,
      name: base?.name ?? `声部 ${nextIdx + 1}`,
      colorIndex: base?.colorIndex ?? nextIdx,
      voice,
      style,
      gainDb: base?.gainDb ?? -3,
      pan: base?.pan ?? panPreset,
      timingJitterMs: base?.timingJitterMs ?? 7,
      pitchDetuneCents: base?.pitchDetuneCents ?? 4.5,
      vtScaleJitter: base?.vtScaleJitter ?? 0.015,
      seedOffset: base?.seedOffset ?? nextIdx,
      mute: false,
      solo: false,
      visibleGhost: true,
      voicePrintId: 'studio',
      clearNoiseFloor: true,
      key,
      dsl:
        base?.dsl ??
        `@bpm ${bpm} @lang ${lang} @voice ${voice} @style ${style} @key ${key} @leadsilence 0 @tailsilence 0.25\n${defaultPitch}/1 ${defaultLyric}  ${defaultPitch}/1 -  ${defaultPitch}/2 -`,
      score,
      parseError: null,
      compiledGt: null,
    };
    set((state) => ({
      singing: {
        ...state.singing,
        tracks: [...state.singing.tracks, newTrack],
        activeTrackId: id,
        selectedNoteIndices: [],
        arrangerExpanded: true,
      },
      dirty: true,
    }));
    return id;
  },
  duplicateTrack: (trackId) => {
    get().pushUndo();
    const s = get().singing;
    const orig = s.tracks.find((t) => t.id === trackId);
    if (!orig) return;
    const id = uid('track');
    const copy: ChoirTrack = {
      ...orig,
      id,
      name: `${orig.name} 副本`,
      colorIndex: s.tracks.length,
      seedOffset: orig.seedOffset + 1,
      pan: Math.max(-1, Math.min(1, orig.pan === 0 ? 0.32 : -orig.pan)),
      score: structuredClone(orig.score),
    };
    set((state) => ({
      singing: {
        ...state.singing,
        tracks: [...state.singing.tracks, copy],
        activeTrackId: id,
        selectedNoteIndices: [],
        arrangerExpanded: true,
      },
      dirty: true,
    }));
  },
  removeTrack: (trackId) => {
    const s = get().singing;
    if (s.tracks.length <= 1) return;
    get().pushUndo();
    const rest = s.tracks.filter((t) => t.id !== trackId);
    set((state) => ({
      singing: {
        ...state.singing,
        tracks: rest,
        activeTrackId: state.singing.activeTrackId === trackId ? rest[0].id : state.singing.activeTrackId,
        selectedNoteIndices: [],
      },
      dirty: true,
    }));
  },
  setNoteClipboard: (noteClipboard) => set({ noteClipboard }),

  addCustomVoicePrint: (record) =>
    set((s) => ({
      customVoicePrints: [record, ...s.customVoicePrints.filter((r) => r.id !== record.id)],
      dirty: true,
    })),
  updateCustomVoicePrint: (id, updater) =>
    set((s) => ({
      customVoicePrints: s.customVoicePrints.map((r) => (r.id === id ? updater(r) : r)),
      dirty: true,
    })),
  removeCustomVoicePrint: (id) =>
    set((s) => ({
      customVoicePrints: s.customVoicePrints.filter((r) => r.id !== id),
      speech: s.speech.voicePrintId === id ? { ...s.speech, voicePrintId: 'studio' } : s.speech,
      ipa: s.ipa.voicePrintId === id ? { ...s.ipa, voicePrintId: 'studio' } : s.ipa,
      planLab: s.planLab.voicePrintId === id ? { ...s.planLab, voicePrintId: 'studio' } : s.planLab,
      singing: {
        ...s.singing,
        tracks: s.singing.tracks.map((t) => (t.voicePrintId === id ? { ...t, voicePrintId: 'studio' } : t)),
      },
      dirty: true,
    })),
  resolveVoicePrintArg: (assignment) => {
    if (assignment === 'studio') return undefined;
    if (assignment === 'none') return false;
    if (assignment.startsWith('studio:')) {
      const voiceKey = assignment.slice(7) as keyof CatalogData['studioVoicePrints'];
      return get().catalog?.studioVoicePrints[voiceKey];
    }
    return get().customVoicePrints.find((r) => r.id === assignment)?.data;
  },

  setJapaneseLexicon: (japaneseLexicon) => set({ japaneseLexicon, dirty: true }),
  setJapaneseDictState: (japaneseDictLoaded, japaneseDictName) =>
    set({ japaneseDictLoaded, japaneseDictName }),

  patchPlanLab: (patch) =>
    set((s) => {
      const isPersistedChange =
        ('plan' in patch && patch.plan !== s.planLab.plan) ||
        ('voicePrintId' in patch && patch.voicePrintId !== s.planLab.voicePrintId);
      return {
        planLab: { ...s.planLab, ...patch },
        dirty: isPersistedChange ? true : s.dirty,
      };
    }),
  loadPlanIntoLab: (plan, sourceLabel) => {
    const cloned = structuredClone(plan);
    set((s) => ({
      planLab: {
        ...s.planLab,
        plan: cloned,
        sourceLabel,
        selectedKnotIndex: cloned.knots.length > 0 ? 0 : null,
        jsonDraft: '',
        jsonError: null,
      },
      activeTab: 'plan',
      dirty: true,
    }));
  },

  openContextMenu: (x, y, items) => set({ contextMenu: { x, y, items } }),
  closeContextMenu: () => set({ contextMenu: null }),
  pushToast: (message, tone = 'info') => {
    const id = uid('toast');
    set((s) => ({ toasts: [...s.toasts.slice(-3), { id, tone, message }] }));
    window.setTimeout(() => {
      get().dismissToast(id);
    }, 3200);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  pushUndo: () => {
    const s = get();
    const snap: UndoSnapshot = {
      speech: structuredClone(s.speech),
      ipa: structuredClone(s.ipa),
      singingTracks: cloneTracks(s.singing.tracks),
      singingActiveTrackId: s.singing.activeTrackId,
      plan: s.planLab.plan ? structuredClone(s.planLab.plan) : null,
    };
    set({ past: [...s.past.slice(-39), snap], future: [] });
  },
  undo: () => {
    const s = get();
    if (s.past.length === 0) return;
    const prev = s.past[s.past.length - 1];
    const current: UndoSnapshot = {
      speech: structuredClone(s.speech),
      ipa: structuredClone(s.ipa),
      singingTracks: cloneTracks(s.singing.tracks),
      singingActiveTrackId: s.singing.activeTrackId,
      plan: s.planLab.plan ? structuredClone(s.planLab.plan) : null,
    };
    set({
      past: s.past.slice(0, -1),
      future: [current, ...s.future.slice(0, 39)],
      speech: prev.speech,
      ipa: prev.ipa,
      singing: {
        ...s.singing,
        tracks: prev.singingTracks,
        activeTrackId: prev.singingActiveTrackId,
        selectedNoteIndices: [],
      },
      planLab: {
        ...s.planLab,
        plan: prev.plan,
        jsonDraft: prev.plan ? JSON.stringify(prev.plan, null, 2) : '',
        jsonError: null,
      },
      dirty: true,
    });
  },
  redo: () => {
    const s = get();
    if (s.future.length === 0) return;
    const next = s.future[0];
    const current: UndoSnapshot = {
      speech: structuredClone(s.speech),
      ipa: structuredClone(s.ipa),
      singingTracks: cloneTracks(s.singing.tracks),
      singingActiveTrackId: s.singing.activeTrackId,
      plan: s.planLab.plan ? structuredClone(s.planLab.plan) : null,
    };
    set({
      past: [...s.past.slice(-39), current],
      future: s.future.slice(1),
      speech: next.speech,
      ipa: next.ipa,
      singing: {
        ...s.singing,
        tracks: next.singingTracks,
        activeTrackId: next.singingActiveTrackId,
        selectedNoteIndices: [],
      },
      planLab: {
        ...s.planLab,
        plan: next.plan,
        jsonDraft: next.plan ? JSON.stringify(next.plan, null, 2) : '',
        jsonError: null,
      },
      dirty: true,
    });
  },
  hydrateProject: (proj) => {
    const customVoicePrints: CustomVoicePrintRecord[] = (proj.customVoicePrints ?? []).map((r) => ({
      ...r,
      data: {
        ...r.data,
        glottalResidual256: new Float32Array(r.data.glottalResidual256),
        cavityFir64: new Float32Array(r.data.cavityFir64),
      },
    }));
    const validTabs: StudioTab[] = ['speech', 'singing', 'ipa', 'voiceprint', 'plan'];
    const activeTab: StudioTab = validTabs.includes(proj.activeTab) ? proj.activeTab : 'speech';
    const tracks: ChoirTrack[] = (proj.singing.tracks ?? [])
      .filter((t) => t && t.score && Array.isArray(t.score.notes))
      .map((t) => ({
        ...t,
        parseError: null,
        compiledGt: null,
      }));
    const safeTracks = tracks.length > 0 ? tracks : [INITIAL_TRACK];
    const requestedActiveId = proj.singing.activeTrackId;
    const activeTrackId = safeTracks.some((t) => t.id === requestedActiveId)
      ? requestedActiveId
      : safeTracks[0].id;
    const validPlan =
      proj.plan && typeof proj.plan === 'object' && Array.isArray(proj.plan.knots)
        ? proj.plan
        : null;
    const sr = proj.sampleRate === 44100 || proj.sampleRate === 48000 ? proj.sampleRate : 24000;
    const os = proj.oversample === 1 || proj.oversample === 2 ? proj.oversample : 4;
    set((s) => ({
      projectName: proj.projectName || '已导入工程',
      dirty: false,
      activeTab,
      sampleRate: sr,
      oversample: os,
      principles: { ...DEFAULT_PRINCIPLES, ...(proj.principles ?? {}) },
      speech: {
        ...structuredClone(INITIAL_SPEECH),
        ...proj.speech,
        structured: {
          ...INITIAL_SPEECH.structured,
          ...(proj.speech?.structured ?? {}),
        },
        concaveCircumflexMode: sanitizeConcaveMode(proj.speech?.concaveCircumflexMode),
        sandhiMode: sanitizeSandhiMode(proj.speech?.sandhiMode),
      },
      ipa: {
        ...structuredClone(INITIAL_IPA),
        ...proj.ipa,
        concaveCircumflexMode: sanitizeConcaveMode(proj.ipa?.concaveCircumflexMode),
        sandhiMode: sanitizeSandhiMode(proj.ipa?.sandhiMode),
      },
      singing: {
        ...s.singing,
        tracks: safeTracks,
        activeTrackId,
        selectedNoteIndices: [],
        adtEnabled: !!proj.singing.adtEnabled,
        adt: { ...DEFAULT_ADT, ...(proj.singing.adt ?? {}) },
        ensemble: { ...DEFAULT_ENSEMBLE, ...(proj.singing.ensemble ?? {}), sampleRate: sr },
        activePresetId: proj.singing.activePresetId ?? null,
        arrangerExpanded: safeTracks.length > 1,
      },
      customVoicePrints,
      japaneseLexicon: proj.japaneseLexicon ?? [],
      planLab: {
        ...s.planLab,
        plan: validPlan,
        sourceLabel: validPlan ? '来自工程文件' : '尚未载入',
        selectedKnotIndex: validPlan && validPlan.knots.length > 0 ? 0 : null,
        jsonDraft: '',
        jsonError: null,
      },
      past: [],
      future: [],
    }));
  },
}));
