import type {
  AutoDoubleTrackOptions,
  CodeSwitchSpan,
  EnsembleOptions,
  ExternalPitchCurve,
  GroundTruth,
  IpaInputFormat,
  JapaneseLexiconEntry,
  LanguagePresetPack,
  MandarinSingingToneMode,
  MidiImportOptions,
  PhoneticsLanguage,
  PhoneticsPrinciples,
  PhoneticsVoice,
  SingingGroundTruth,
  SingingLanguage,
  SingingPresetGroup,
  SingingStyle,
  SynthesisCurves,
  SynthesisPlan,
  TargetGuide,
  ToneDiacriticMode,
  ToneNumberMode,
  VocalAutomation,
  VocalScore,
  VoicePrint,
  VoiceProfile,
} from 'klatt-lf-synth';

export type StudioTab = 'speech' | 'singing' | 'ipa' | 'voiceprint' | 'plan';

export type DisclosureMode = 'friendly' | 'bilingual' | 'expert';

/** klatt-lf-synth v0.7.2 WASM 运行时实际接受的抑扬符释义（上游 .d.ts 定义滞后） */
export type RuntimeConcaveCircumflexMode = 'sinological' | 'strict-ipa';

/** klatt-lf-synth v0.7.2 WASM 运行时实际接受的 IPA 变调策略（上游 .d.ts 中的 explicit 会被拒绝） */
export type RuntimeIpaSandhiMode = 'auto' | 'none';

export type SingingEditorMode = 'visual' | 'split' | 'source';

export type SingingSourceFormat = 'dsl' | 'json';

export type PitchAxisMode = 'piano' | 'jianpu';

export type PianoToolMode = 'select' | 'pencil';

export type AutomationLaneKey = keyof VocalAutomation;

export type CodeExportTarget = 'python' | 'ts-esm' | 'browser-wasm' | 'json' | 'dsl';

export type VoicePrintAssignment = 'studio' | 'none' | string;

export interface AudioBufferSnapshot {
  sourceTab: StudioTab;
  title: string;
  isStereo: boolean;
  sampleRate: number;
  duration: number;
  pcmMono: Float32Array;
  pcmLeft?: Float32Array;
  pcmRight?: Float32Array;
  curves?: SynthesisCurves;
  groundTruth?: GroundTruth | SingingGroundTruth;
  isSingingGt?: boolean;
  plan?: SynthesisPlan;
  synthMs: number;
  bpm?: number;
  stems?: Array<{
    trackId: string;
    name: string;
    pcm: Float32Array;
    sampleRate: number;
    groundTruth: SingingGroundTruth;
  }>;
}

export interface SpeechState {
  text: string;
  useStructured: boolean;
  structured: {
    text: string;
    pinyin: string;
    kana: string;
    romaji: string;
    ipa: string;
    xsampa: string;
    arpabet: string;
  };
  lang: PhoneticsLanguage | 'auto' | 'mix';
  voice: PhoneticsVoice;
  f0: number | null;
  f0Scale: number;
  f0Span: number;
  rdBias: number;
  vtScale: number;
  speed: number;
  votBiasMs: number;
  nasalBias: number;
  f1Scale: number;
  f2Scale: number;
  f3Scale: number;
  toneSandhi: boolean;
  lexicalNeutralTone: boolean;
  devoicing: boolean;
  declination: boolean;
  toneRangeSt: number;
  format: IpaInputFormat;
  toneDiacriticMode: ToneDiacriticMode;
  toneNumberMode: ToneNumberMode;
  concaveCircumflexMode: RuntimeConcaveCircumflexMode;
  sandhiMode: RuntimeIpaSandhiMode;
  noiseFloorDb: number | null;
  seed: number;
  voicePrintId: VoicePrintAssignment;
  spans: CodeSwitchSpan[];
  targetGuide: TargetGuide | null;
  pinyinPreview: string;
  showAcousticPanel: boolean;
}

export interface IpaState {
  input: string;
  format: IpaInputFormat;
  xsampaScratch: string;
  isValidUniversalIpa: boolean;
  convertedIpaPreview: string;
  hanziScratch: string;
  hanziPinyinResult: string;
  voice: PhoneticsVoice;
  f0: number | null;
  vtScale: number;
  speed: number;
  rdBias: number;
  toneDiacriticMode: ToneDiacriticMode;
  toneNumberMode: ToneNumberMode;
  concaveCircumflexMode: RuntimeConcaveCircumflexMode;
  toneRangeSt: number;
  declination: boolean;
  sandhiMode: RuntimeIpaSandhiMode;
  f1Scale: number;
  f2Scale: number;
  f3Scale: number;
  noiseFloorDb: number | null;
  seed: number;
  voicePrintId: VoicePrintAssignment;
  showKeyboard: boolean;
  targetGuide: TargetGuide | null;
  tokens: Array<Record<string, unknown>>;
}

export interface ChoirTrack {
  id: string;
  name: string;
  colorIndex: number;
  voice: PhoneticsVoice;
  style: SingingStyle;
  gainDb: number;
  pan: number;
  timingJitterMs: number;
  pitchDetuneCents: number;
  vtScaleJitter: number;
  seedOffset: number;
  mute: boolean;
  solo: boolean;
  visibleGhost: boolean;
  voicePrintId: VoicePrintAssignment;
  clearNoiseFloor: boolean;
  key: string;
  dsl: string;
  score: VocalScore;
  parseError: string | null;
  compiledGt: SingingGroundTruth | null;
}

export interface SingingState {
  tracks: ChoirTrack[];
  activeTrackId: string;
  selectedNoteIndices: number[];
  editorMode: SingingEditorMode;
  sourceFormat: SingingSourceFormat;
  pitchAxis: PitchAxisMode;
  tool: PianoToolMode;
  gridBeats: number;
  pxPerBeat: number;
  rowHeight: number;
  showGhosts: boolean;
  showTempoMap: boolean;
  showAutomation: boolean;
  followPlayhead: boolean;
  activeAutomationLane: AutomationLaneKey;
  adtEnabled: boolean;
  adt: Required<AutoDoubleTrackOptions>;
  ensemble: Required<EnsembleOptions>;
  activePresetId: string | null;
  inspectorTab: 'score' | 'note' | 'choir' | 'humanize';
  inspectorOpen: boolean;
  arrangerExpanded: boolean;
  midiImportDefaults: Required<Pick<MidiImportOptions, 'defaultLang' | 'pitchBendRangeCents' | 'overlapPolicy' | 'defaultVoice' | 'defaultStyle'>> & {
    track?: number;
    channel?: number;
  };
}

export interface CustomVoicePrintRecord {
  id: string;
  label: string;
  source: 'wav' | 'mic' | 'json';
  createdAt: string;
  data: VoicePrint;
  extractParams: {
    targetSampleRate: number;
    f0MinHz: number;
    f0MaxHz: number;
    residualMix: number;
    cavityMix: number;
    flutterCents: number;
    airShelfDb: number;
  };
  rawPcm?: Float32Array;
  rawSampleRate?: number;
}

export interface JapaneseLexiconRow {
  id: string;
  surface: string;
  kana: string;
  accent: number | null;
}

export interface PlanLabState {
  plan: SynthesisPlan | null;
  sourceLabel: string;
  activeParam:
    | 'f0'
    | 'f1'
    | 'f2'
    | 'f3'
    | 'av'
    | 'rd'
    | 'ah'
    | 'breathyAh'
    | 'tiltDb'
    | 'wNas'
    | 'creak'
    | 'subharmonicMix';
  viewMode: 'visual' | 'table' | 'json';
  selectedKnotIndex: number | null;
  jsonDraft: string;
  jsonError: string | null;
  voicePrintId: VoicePrintAssignment;
}

export interface ContextMenuItem {
  id: string;
  label: string;
  sublabel?: string;
  shortcut?: string;
  danger?: boolean;
  disabled?: boolean;
  checked?: boolean;
  dividerBefore?: boolean;
  onSelect: () => void;
}

export interface ContextMenuState {
  x: number;
  y: number;
  items: ContextMenuItem[];
}

export interface ToastItem {
  id: string;
  tone: 'info' | 'success' | 'warn' | 'error';
  message: string;
}

export interface CatalogData {
  version: string;
  voiceProfiles: VoiceProfile[];
  speechPresets: Record<PhoneticsLanguage, LanguagePresetPack>;
  singingPresetGroups: SingingPresetGroup[];
  studioVoicePrints: Record<PhoneticsVoice, VoicePrint>;
  jpreprocessEnabled: boolean;
  hasJapaneseDict: boolean;
  hasJapaneseLexicon: boolean;
}

export interface SerializedVoicePrint {
  id: string;
  sampleRate: number;
  f0MedianHz: number;
  glottalResidual256: number[];
  cavityFir64: number[];
  residualMix: number;
  cavityMix: number;
  flutterCents: number;
}

export interface KvoxProjectFile {
  schema: 'shiroko-vox.project.v1';
  appVersion: string;
  savedAt: string;
  projectName: string;
  activeTab: StudioTab;
  sampleRate: number;
  oversample: number;
  principles: PhoneticsPrinciples;
  speech: Omit<SpeechState, 'spans' | 'targetGuide' | 'pinyinPreview'>;
  ipa: Omit<IpaState, 'isValidUniversalIpa' | 'convertedIpaPreview' | 'hanziPinyinResult' | 'targetGuide' | 'tokens'>;
  singing: {
    tracks: Array<Omit<ChoirTrack, 'parseError' | 'compiledGt'>>;
    activeTrackId: string;
    adtEnabled: boolean;
    adt: Required<AutoDoubleTrackOptions>;
    ensemble: Required<EnsembleOptions>;
    activePresetId: string | null;
  };
  customVoicePrints: Array<{
    id: string;
    label: string;
    source: 'wav' | 'mic' | 'json';
    createdAt: string;
    data: SerializedVoicePrint;
    extractParams: CustomVoicePrintRecord['extractParams'];
  }>;
  japaneseLexicon: JapaneseLexiconRow[];
  plan: SynthesisPlan | null;
  externalPitchNote?: ExternalPitchCurve | null;
}

export type WorkerRequest =
  | { id: number; type: 'init' }
  | { id: number; type: 'segmentCodeSwitch'; text: string }
  | { id: number; type: 'hanziToPinyin'; text: string }
  | { id: number; type: 'checkIpa'; input: string; xsampa: string }
  | {
      id: number;
      type: 'synthesizeSpeech';
      input: string | Record<string, string | undefined>;
      options: Record<string, unknown>;
    }
  | {
      id: number;
      type: 'synthesizeIpa';
      input: string;
      options: Record<string, unknown>;
    }
  | {
      id: number;
      type: 'parseSingingDsl';
      dsl: string;
      defaultBpm?: number;
      defaultLang?: string;
    }
  | {
      id: number;
      type: 'compileSinging';
      score: VocalScore | string;
      options?: Record<string, unknown>;
    }
  | {
      id: number;
      type: 'singSolo';
      score: VocalScore;
      options: Record<string, unknown>;
    }
  | {
      id: number;
      type: 'singAdt';
      score: VocalScore;
      baseOptions: Record<string, unknown>;
      adtOptions: AutoDoubleTrackOptions;
    }
  | {
      id: number;
      type: 'singEnsemble';
      parts: Array<{
        score: VocalScore;
        voice: PhoneticsVoice;
        style: SingingStyle;
        gainDb: number;
        pan: number;
        timingJitterMs: number;
        pitchDetuneCents: number;
        vtScaleJitter: number;
        seedOffset: number;
        options: Record<string, unknown>;
      }>;
      options: EnsembleOptions;
    }
  | {
      id: number;
      type: 'importMidiVocal';
      smfBytes: Uint8Array;
      options: MidiImportOptions;
    }
  | {
      id: number;
      type: 'synthesizeFromPlan';
      plan: SynthesisPlan;
      options: Record<string, unknown>;
    }
  | { id: number; type: 'decodeWav'; wavBytes: Uint8Array }
  | {
      id: number;
      type: 'extractVoicePrint';
      pcm: Float32Array;
      sampleRate: number;
      options: Record<string, unknown>;
    }
  | {
      id: number;
      type: 'syncJapaneseLexicon';
      entries: Record<string, JapaneseLexiconEntry>;
    }
  | { id: number; type: 'loadJapaneseDict'; dictBytes: Uint8Array }
  | { id: number; type: 'clearJapaneseDict' }
  | {
      id: number;
      type: 'exportWav';
      pcm: Float32Array;
      sampleRate: number;
      bitDepth: 16 | 32;
      dither: boolean;
    }
  | {
      id: number;
      type: 'exportWavStereo';
      left: Float32Array;
      right: Float32Array;
      sampleRate: number;
      dither: boolean;
    }
  | {
      id: number;
      type: 'exportAnnotations';
      kind: 'textgrid' | 'tsv' | 'lrc' | 'ass';
      groundTruth: GroundTruth | SingingGroundTruth;
      options: Record<string, unknown>;
    };

export interface WorkerResponse {
  id: number;
  ok: boolean;
  data?: unknown;
  error?: string;
}

export type MandarinToneOption = MandarinSingingToneMode;
export type SingingLangOption = SingingLanguage | 'auto';
