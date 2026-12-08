/**
 * klatt-lf-synth v0.6.8 — Complete TypeScript Declarations for the Single-File Synchronous WASM Package
 */

export type VoiceGender = 'female' | 'male';

export type PhoneticsVoice =
  | 'female'
  | 'female_warm'
  | 'female_bright'
  | 'male'
  | 'male_bright'
  | 'male_deep';

export type PhoneticsLanguage = 'zh' | 'ja' | 'en' | 'ipa';
export type SingingLanguage = 'zh' | 'ja' | 'en' | 'ipa';
export type SingingStyle = 'pop' | 'ballad' | 'classical';
export type MandarinSingingToneMode = 'neutral' | 'ornamental';
export type SingingPresetCategory = 'folk' | 'classical' | 'ballad' | 'pop';

export type IpaInputFormat = 'ipa' | 'xsampa';
export type ToneDiacriticMode = 'ipa' | 'pinyin';
export type ToneNumberMode = 'chao' | 'mandarin';
export type ConcaveCircumflexMode = 'auto' | 'dipping' | 'rising_falling';
export type IpaSandhiMode = 'none' | 'auto' | 'explicit';

export declare const SUPPORTED_VOICES: readonly [
  'female',
  'female_warm',
  'female_bright',
  'male',
  'male_bright',
  'male_deep',
];
export declare const SUPPORTED_LANGUAGES: readonly ['zh', 'ja', 'en'];
export declare const ALL_PHONETICS_LANGUAGES: readonly ['zh', 'ja', 'en', 'ipa'];
export declare const MAX_SPEECH_DURATION_SEC: 600.0;
export declare const MAX_SING_DURATION_SEC: 600.0;
export declare const MAX_SYNTH_DURATION_SEC: 25.0;
export declare const VOICE_PRINT_BASE_SR: 24000;
export declare const VOICE_PRINT_RESIDUAL_LEN: 256;
export declare const VOICE_PRINT_FIR_TAPS: 64;
export declare const VOICE_PRINT_GCI_PHASE: 0.6;

export interface VoiceProfile {
  readonly id: PhoneticsVoice;
  readonly gender: VoiceGender;
  readonly labelZh: string;
  readonly labelEn: string;
  readonly f0Scale: number;
  readonly f0SpanMul: number;
  readonly formantScale: [number, number, number, number];
  readonly highFormantScale: number;
  readonly bwScale: [number, number, number, number];
  readonly rdOffset: number;
  readonly chestBodyMul: number;
  readonly presenceDbOffset: number;
  readonly larynxCoupling: number;
}

export interface VoicePrint {
  readonly id: string;
  readonly sampleRate: number;
  readonly f0MedianHz: number;
  readonly glottalResidual256: Float32Array;
  readonly cavityFir64: Float32Array;
  readonly residualMix: number;
  readonly cavityMix: number;
  readonly flutterCents: number;
}

export interface VoiceSliceInput {
  pcm: Float32Array | Float64Array | ArrayLike<number>;
  sampleRate: number;
}

export interface ExtractVoicePrintOptions {
  id?: string;
  targetSampleRate?: number;
  f0MinHz?: number;
  f0MaxHz?: number;
  residualMix?: number;
  cavityMix?: number;
  flutterCents?: number;
  airShelfDb?: number;
  useCache?: boolean;
}

export interface PhoneticsPrinciples {
  openPhaseBreath: boolean;
  fastLandmarks: boolean;
  piriformNotch: boolean;
  unvoicedPostMix: boolean;
  eddyFlutter: boolean;
  allPassPhase: boolean;
  studioVoicePrint: boolean;
}

export interface VowelFormantShift {
  f1Scale?: number;
  f2Scale?: number;
  f3Scale?: number;
}

export interface SpanProsodyContext {
  isClauseInitial: boolean;
  isClauseFinal: boolean;
  declinationOffsetSt: number;
  inQuestion: boolean;
  isWhQuestion: boolean;
}

export interface SynthesisKnot {
  t: number;
  f0?: number;
  av?: number;
  rd?: number;
  ah?: number;
  breathyAh?: number;
  tiltDb?: number;
  wNas?: number;
  nasZeroHz?: number;
  nasPoleHz?: number;
  nasZeroBw?: number;
  nasPole2Hz?: number;
  nasZero2Hz?: number;
  nasZeroDirect?: boolean;
  wLat?: number;
  latZeroHz?: number;
  latPoleHz?: number;
  voicedStop?: number;
  creak?: number;
  creakIrregularity?: number;
  subharmonicMix?: number;
  oqOverride?: number;
  f1?: number;
  f2?: number;
  f3?: number;
  f4?: number;
  f5?: number;
  bw1?: number;
  bw2?: number;
  bw3?: number;
  bw4?: number;
  bw5?: number;
}

export interface StopClosureInterval {
  start: number;
  end: number;
  fadeInMs?: number;
  fadeOutMs?: number;
  attenDb?: number;
}

export interface ConsonantDescriptor {
  kind?: string;
  manner?: string;
  transientMode?: string;
  start: number;
  end: number;
  attackMs?: number;
  releaseMs?: number;
  decayFrac?: number;
  stepMix?: number;
  burstPeakMul?: number;
  useJetModel?: boolean;
  bpLow?: number;
  bpHigh?: number;
  hpStages?: number;
  lpStages?: number;
  zeroHz?: number;
  zeroDepthDb?: number;
  zeroQ?: number;
  zeroBw?: number;
  peak1?: number;
  peak2?: number;
  peak3?: number;
  peak1End?: number;
  peak2End?: number;
  bw1?: number;
  bw2?: number;
  bw3?: number;
  glideStart?: number;
  jetLow?: number;
  jetHigh?: number;
  tiltDbPerOct?: number;
  jetShelfDb?: number;
  w1?: number;
  w2?: number;
  w3?: number;
  jetMix?: number;
  peak2Mix?: number;
  earDipDb?: number;
  earDipHz?: number;
  softLpHz?: number;
  holdFrac?: number;
  endFloor?: number;
  crestFrac?: number;
  ampRel?: number;
  voiceMod?: number;
  trillModHz?: number;
  trillModDepth?: number;
  implosiveCrescendoDb?: number;
}

export interface SynthesisPlan {
  duration: number;
  voice: PhoneticsVoice;
  f0Ref: number;
  vtScale: number;
  seed: number;
  noiseFloorDb: number | null;
  knots: SynthesisKnot[];
  landmarks: number[];
  stopClosures: StopClosureInterval[];
  consonants: ConsonantDescriptor[];
  pitchSmoothSec?: number;
  disableLarynxCoupling?: boolean;
  voicePrint?: VoicePrint | false | null;
  voiceSlice?: VoiceSliceInput | null;
  isSinging?: boolean;
}

export interface SynthesisCurves {
  times: number[];
  f0: number[];
  f1: number[];
  f2: number[];
  f3: number[];
}

export interface SynthesisOutput {
  pcm: Float32Array;
  sampleRate: number;
  duration: number;
  curves: SynthesisCurves;
}

export interface SynthesizePlanOptions {
  sampleRate?: number;
  oversample?: number;
  principles?: Partial<PhoneticsPrinciples>;
  maxDurationSec?: number;
  voicePrint?: VoicePrint | false | null;
  voiceSlice?: VoiceSliceInput | null;
  isSinging?: boolean;
}

export interface GroundTruthSyllable {
  xmin: number;
  xmax: number;
  text: string;
  pinyin: string;
  tone: number;
  surfaceTone?: number;
  rawPinyin?: string;
  phonetic?: string;
  romaji?: string;
  pitch?: string;
  accented?: boolean;
  moraCount?: number;
  devoiced?: boolean;
  stress?: number;
  word?: string;
  wordInitial?: boolean;
  wordFinal?: boolean;
  ipa?: string;
  arpabet?: string;
}

export interface GroundTruthPhone {
  xmin: number;
  xmax: number;
  text: string;
  role: string;
}

export interface GroundTruthEvent {
  t: number;
  kind: string;
  label: string;
}

export interface TargetGuideSegment {
  label: string;
  pinyinPart: string;
  role: string;
  hint: string;
}

export interface TargetGuide {
  segments: TargetGuideSegment[];
  segmentCount?: number;
  boundaryCount: number;
  summary: string;
  ruleSummary: string;
}

export interface GroundTruth {
  duration: number;
  syllables: GroundTruthSyllable[];
  phones: GroundTruthPhone[];
  events: GroundTruthEvent[];
  targetGuide: TargetGuide;
}

export interface GroundTruthIntervalLike {
  xmin?: number;
  xmax?: number;
  start?: number;
  end?: number;
  text?: string;
  label?: string;
  phonetic?: string;
  pinyin?: string;
  kana?: string;
  romaji?: string;
  word?: string;
  role?: string;
}

export interface GroundTruthEventLike {
  t?: number;
  time?: number;
  number?: number;
  label?: string;
  mark?: string;
  text?: string;
  kind?: string;
}

export interface GroundTruthLike {
  duration?: number;
  xmin?: number;
  xmax?: number;
  syllables?: readonly GroundTruthIntervalLike[];
  moras?: readonly GroundTruthIntervalLike[];
  words?: readonly GroundTruthIntervalLike[];
  phones?: readonly GroundTruthIntervalLike[];
  events?: readonly GroundTruthEventLike[];
}

export interface WavEncodeOptions {
  sampleRate?: number;
  bitDepth?: 16 | 32;
  dither?: boolean;
}

export interface TextGridExportOptions {
  xmin?: number;
  xmax?: number;
  includeEventsTier?: boolean;
  syllableTierName?: string;
  phoneTierName?: string;
  eventTierName?: string;
}

export interface TsvExportOptions {
  tier?: 'phones' | 'units';
  includeEmpty?: boolean;
}

export interface MultilingualStructuredInput {
  id?: string;
  title?: string;
  lang?: string;
  input?: string;
  text?: string;
  pinyin?: string;
  kana?: string;
  romaji?: string;
  ipa?: string;
  xsampa?: string;
  arpabet?: string;
}

export type MultilingualCompileInput = string | MultilingualStructuredInput;

export interface MultilingualCompileOverrides {
  lang?: PhoneticsLanguage | 'auto' | 'mix' | string;
  voice?: PhoneticsVoice;
  f0?: number;
  f0Scale?: number;
  f0Span?: number;
  rdBias?: number;
  vtScale?: number;
  speed?: number;
  votBiasMs?: number;
  nasalBias?: number;
  vowelFormantShift?: VowelFormantShift;
  formantShift?: VowelFormantShift;
  toneSandhi?: boolean;
  lexicalNeutralTone?: boolean;
  devoicing?: boolean;
  format?: IpaInputFormat;
  toneDiacriticMode?: ToneDiacriticMode;
  toneNumberMode?: ToneNumberMode;
  concaveCircumflexMode?: ConcaveCircumflexMode;
  toneRangeSt?: number;
  declination?: boolean;
  sandhiMode?: IpaSandhiMode;
  noiseFloorDb?: number;
  seed?: number;
}

export interface CompileMultilingualMeta {
  lang: PhoneticsLanguage;
  voice: PhoneticsVoice;
  f0Ref: number;
  vtScale: number;
  speed: number;
  syllableCount: number;
  toneSandhi?: boolean;
  lexicalNeutralTone?: boolean;
  devoicing?: boolean;
  moraCount?: number;
  hasLexicalTone?: boolean;
  format?: IpaInputFormat;
}

export interface CompileMultilingualResult {
  plan: SynthesisPlan;
  groundTruth: GroundTruth;
  tokens: Array<Record<string, unknown>>;
  meta: CompileMultilingualMeta;
}

export interface SynthesizeOptions
  extends MultilingualCompileOverrides,
    SynthesizePlanOptions {}

export interface SynthesizeResult
  extends SynthesisOutput,
    CompileMultilingualResult {}

export interface SynthesizeToWavOptions
  extends SynthesizeOptions,
    WavEncodeOptions {
  textGridOptions?: TextGridExportOptions;
  tsvOptions?: TsvExportOptions;
}

export interface SynthesizeToWavResult extends SynthesizeResult {
  wav: Uint8Array;
  textGrid: string;
  tsv: string;
}

export interface IpaCompileOverrides {
  format?: IpaInputFormat;
  toneDiacriticMode?: ToneDiacriticMode;
  toneNumberMode?: ToneNumberMode;
  concaveCircumflexMode?: ConcaveCircumflexMode;
  voice?: PhoneticsVoice;
  f0?: number;
  vtScale?: number;
  speed?: number;
  rdBias?: number;
  seed?: number;
  noiseFloorDb?: number;
  toneRangeSt?: number;
  declination?: boolean;
  sandhiMode?: IpaSandhiMode;
  formantShift?: VowelFormantShift;
}

export interface CompileIpaMeta {
  lang: 'ipa';
  format: IpaInputFormat;
  voice: PhoneticsVoice;
  f0Ref: number;
  vtScale: number;
  speed: number;
  syllableCount: number;
  hasLexicalTone: boolean;
}

export interface CompileIpaResult {
  plan: SynthesisPlan;
  groundTruth: GroundTruth;
  tokens: Array<Record<string, unknown>>;
  meta: CompileIpaMeta;
}

export interface SynthesizeIpaOptions
  extends IpaCompileOverrides,
    SynthesizePlanOptions {}

export interface SynthesizeIpaResult
  extends SynthesisOutput,
    CompileIpaResult {}

export interface SynthesizeIpaToWavOptions
  extends SynthesizeIpaOptions,
    WavEncodeOptions {
  textGridOptions?: TextGridExportOptions;
  tsvOptions?: TsvExportOptions;
}

export interface SynthesizeIpaToWavResult extends SynthesizeIpaResult {
  wav: Uint8Array;
  textGrid: string;
  tsv: string;
}

export interface CodeSwitchSpan {
  lang: PhoneticsLanguage;
  text: string;
  pauseAfterSec: number;
}

export interface VibratoConfig {
  enabled: boolean;
  rateHz: number;
  depthCents: number;
  delaySec: number;
  fadeInSec: number;
  fadeOutSec: number;
}

export type VibratoOverride = boolean | Partial<VibratoConfig>;

export interface SingingNote {
  pitch: string | number | null;
  beats?: number;
  durationSec?: number;
  lyric?: string;
  dynamics?: number;
  legato?: boolean;
  portamento?: boolean;
  breath?: boolean;
  ornament?: boolean;
  sigh?: boolean;
  vibrato?: VibratoOverride;
  consonantVelocity?: number;
}

export interface VocalScore {
  bpm?: number;
  lang?: SingingLanguage | 'auto' | string;
  voice?: PhoneticsVoice;
  style?: SingingStyle;
  toneMode?: MandarinSingingToneMode;
  f1Tracking?: boolean;
  autoDynamics?: boolean;
  transposeSemitones?: number;
  vibrato?: VibratoOverride;
  vtScale?: number;
  rdBias?: number;
  noiseFloorDb?: number | null;
  seed?: number;
  leadSilenceSec?: number;
  tailSilenceSec?: number;
  notes: SingingNote[];
}

export type SingingScoreInput = string | VocalScore;

export interface SingingNoteGroundTruth {
  index: number;
  xmin: number;
  beatTime: number;
  xmax: number;
  text: string;
  phonetic: string;
  midi: number | null;
  f0Hz: number;
  preUtteranceSec: number;
  isMelisma: boolean;
  isRest: boolean;
}

export interface SingingGroundTruth {
  duration: number;
  syllables: SingingNoteGroundTruth[];
  phones: GroundTruthPhone[];
  events: GroundTruthEvent[];
}

export interface CompileSingingMeta {
  lang: SingingLanguage;
  voice: PhoneticsVoice;
  style: SingingStyle;
  bpm: number;
  f0Ref: number;
  f1Tracking: boolean;
  noteCount: number;
  pitchedNoteCount: number;
  toneMode?: MandarinSingingToneMode;
}

export interface CompileSingingResult {
  plan: SynthesisPlan;
  groundTruth: SingingGroundTruth;
  score: VocalScore;
  meta: CompileSingingMeta;
}

export interface SingOptions extends SynthesizePlanOptions {
  voice?: PhoneticsVoice;
  style?: SingingStyle;
  bpm?: number;
  lang?: SingingLanguage | 'auto' | string;
  f1Tracking?: boolean;
  autoDynamics?: boolean;
  transposeSemitones?: number;
  toneMode?: MandarinSingingToneMode;
  vibrato?: VibratoOverride;
  vtScale?: number;
  rdBias?: number;
  noiseFloorDb?: number | null;
  seed?: number;
  leadSilenceSec?: number;
  tailSilenceSec?: number;
}

export interface SingResult extends SynthesisOutput, CompileSingingResult {}

export interface SingToWavOptions extends SingOptions, WavEncodeOptions {
  textGridOptions?: TextGridExportOptions;
  tsvOptions?: TsvExportOptions;
}

export interface SingToWavResult extends SingResult {
  wav: Uint8Array;
  textGrid: string;
  tsv: string;
}

export interface NormalizedPresetGroup {
  group: string;
  desc: string;
  description: string;
  items: MultilingualStructuredInput[];
}

export interface LanguagePresetPack {
  lang: PhoneticsLanguage;
  name: string;
  shortLabel: string;
  presets: NormalizedPresetGroup[];
}

export interface SingingPresetItem {
  id: string;
  lang: SingingLanguage;
  title: string;
  subtitle: string;
  category: SingingPresetCategory;
  voice: PhoneticsVoice;
  style: SingingStyle;
  bpm: number;
  key?: string;
  toneMode?: MandarinSingingToneMode;
  highlights: string[];
  description: string;
  lyricsPreview: string;
  dsl: string;
}

export interface SingingPresetGroup {
  lang: SingingLanguage;
  group: string;
  description: string;
  items: SingingPresetItem[];
}

export interface DecodedWavAudio {
  pcm: Float32Array;
  sampleRate: number;
}

/** Lazily initialize the embedded WebAssembly module synchronously (called automatically by all APIs). */
export declare function ensureInit(): unknown;
/** Optional synchronous initializer (wasm-bindgen compatibility). */
export declare function initSync(
  module?: { module?: BufferSource | WebAssembly.Module } | BufferSource | WebAssembly.Module
): unknown;
/** Optional async initializer (wasm-bindgen compatibility; not required for synchronous usage). */
export declare function init(moduleOrPath?: unknown): Promise<unknown>;
export default init;

export declare function version(): string;
export declare function getSupportedVoices(): PhoneticsVoice[];
export declare function getVoiceProfiles(): VoiceProfile[];
export declare function resolveVoiceProfile(voice?: PhoneticsVoice | string | null): VoiceProfile;

export declare function synthesize(
  input: MultilingualCompileInput,
  options?: SynthesizeOptions | null
): SynthesizeResult;

export declare function speak(
  input: MultilingualCompileInput,
  options?: SynthesizeOptions | null
): SynthesizeResult;

export declare function synthesizeToWav(
  input: MultilingualCompileInput,
  options?: SynthesizeToWavOptions | null
): SynthesizeToWavResult;

export declare function speakToWav(
  input: MultilingualCompileInput,
  options?: SynthesizeToWavOptions | null
): SynthesizeToWavResult;

export declare function synthesizeIpa(
  input: MultilingualCompileInput,
  options?: SynthesizeIpaOptions | null
): SynthesizeIpaResult;

export declare function synthesizeIpaToWav(
  input: MultilingualCompileInput,
  options?: SynthesizeIpaToWavOptions | null
): SynthesizeIpaToWavResult;

export declare function synthesizeFromPlan(
  plan: SynthesisPlan,
  options?: SynthesizePlanOptions | null
): SynthesisOutput;

export declare function compileMultilingualUtterance(
  input: MultilingualCompileInput,
  overrides?: MultilingualCompileOverrides | null
): CompileMultilingualResult;

export declare function compileIpaUtterance(
  input: MultilingualCompileInput,
  overrides?: IpaCompileOverrides | null
): CompileIpaResult;

export declare function normalizeLanguageCode(lang?: string | null): PhoneticsLanguage | null;
export declare function detectLanguage(
  input: MultilingualCompileInput | null | undefined,
  hint?: string | null
): PhoneticsLanguage;
export declare function segmentCodeSwitchedUtterance(text: string): CodeSwitchSpan[];
export declare function hanziToPinyin(text: string): string;
export declare function xsampaToIpa(xsampa: string): string;
export declare function isUniversalIpaString(text: string): boolean;

export interface JapaneseLexiconEntry {
  kana: string;
  accent?: number | null;
}

export declare function registerJapaneseLexicon(
  entries: Record<string, string | JapaneseLexiconEntry>
): void;
export declare function clearJapaneseLexicon(): void;
export declare function hasJapaneseLexicon(): boolean;
export declare function initJapaneseDictionary(dictBytes: Uint8Array): void;
export declare function clearJapaneseDict(): void;
export declare function hasJapaneseDict(): boolean;
export declare function isJpreprocessEnabled(): boolean;

export declare function sing(
  scoreInput: SingingScoreInput,
  options?: SingOptions | null
): SingResult;

export declare function singToWav(
  scoreInput: SingingScoreInput,
  options?: SingToWavOptions | null
): SingToWavResult;

export declare function compileSinging(
  scoreInput: SingingScoreInput,
  options?: SingOptions | null
): CompileSingingResult;

export declare function compileSingingScore(
  scoreInput: SingingScoreInput,
  options?: SingOptions | null
): CompileSingingResult;

export declare function parseSingingDsl(
  dsl: string,
  defaultBpm?: number | null,
  defaultLang?: string | null
): VocalScore;

export declare function extractVoicePrint(
  pcm: Float32Array | Float64Array | ArrayLike<number>,
  sampleRateOrOptions?: number | ExtractVoicePrintOptions | null,
  options?: ExtractVoicePrintOptions | null
): VoicePrint;

export declare function getStudioVoicePrint(voice?: PhoneticsVoice | string | null): VoicePrint;
export declare function getStudioVoicePrints(): Record<PhoneticsVoice, VoicePrint>;

export declare function encodeWav(
  pcm: Float32Array | Float64Array | ArrayLike<number>,
  optionsOrSampleRate?: WavEncodeOptions | number | null,
  maybeOptions?: Omit<WavEncodeOptions, 'sampleRate'> | null
): Uint8Array;

export declare function decodeWav(wavBytes: Uint8Array): DecodedWavAudio;

export declare function groundTruthToTextGrid(
  gt: GroundTruth | SingingGroundTruth | GroundTruthLike,
  options?: TextGridExportOptions | null
): string;

export declare function groundTruthToTsv(
  gt: GroundTruth | SingingGroundTruth | GroundTruthLike,
  options?: TsvExportOptions | null
): string;

export declare function getPresets(lang: 'all' | '*'): Record<PhoneticsLanguage, LanguagePresetPack>;
export declare function getPresets(lang?: PhoneticsLanguage | string | null): LanguagePresetPack;
export declare function getLanguagePresets(
  lang: 'all' | '*'
): Record<PhoneticsLanguage, LanguagePresetPack>;
export declare function getLanguagePresets(
  lang?: PhoneticsLanguage | string | null
): LanguagePresetPack;
export declare function extractPresetInput(
  item: string | MultilingualStructuredInput | null | undefined,
  lang?: string | null
): string;
export declare function extractPresetDisplaySub(
  item: MultilingualStructuredInput | null | undefined,
  lang?: string | null
): string;

export declare function getSingingPresets(
  lang?: SingingLanguage | 'all' | string | null
): SingingPresetItem[];
export declare function getSingingPresetById(id: string): SingingPresetItem | null;
export declare function getSingingPresetGroups(): SingingPresetGroup[];
