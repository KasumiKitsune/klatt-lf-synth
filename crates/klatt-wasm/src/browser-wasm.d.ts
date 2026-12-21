/**
 * klatt-lf-synth v0.8.0 — External-WASM Browser WebAudio Playback Runtime & Async Synthesis Declarations (`klatt-lf-synth/browser-wasm`)
 *
 * Call `await init(...)` or `initSync(...)` before invoking synthesis functions.
 */

export * from './wasm.js';
export { default } from './wasm.js';

import type {
  AutoDoubleTrackOptions,
  ChoirPart,
  EnsembleOptions,
  IpaCompileOverrides,
  MultilingualCompileInput,
  MultilingualCompileOverrides,
  PhoneticsLanguage,
  SingOptions,
  SingResult,
  SingToWavOptions,
  SingToWavResult,
  SingingScoreInput,
  StereoSingResult,
  SynthesizeIpaOptions,
  SynthesizeIpaResult,
  SynthesizeOptions,
  SynthesizePlanOptions,
  SynthesizeResult,
  SynthesizeToWavOptions,
  SynthesizeToWavResult,
} from './wasm.js';

export type AsyncSynthesisResult = SynthesizeResult;
export type AsyncSynthesizeToWavResult = SynthesizeToWavResult;
export type AsyncIpaSynthesisResult = SynthesizeIpaResult;
export type AsyncSingResult = SingResult;
export type AsyncSingToWavResult = SingToWavResult;
export type AsyncStereoSingResult = StereoSingResult;

export interface StereoPcmInput {
  pcmLeft: Float32Array | ArrayLike<number>;
  pcmRight: Float32Array | ArrayLike<number>;
}

/** Whether WebAudio playback is currently active. */
export declare function isPlaying(): boolean;

/** Monotonic playback generation counter incremented on each play/stop/dispose. */
export declare function getPlayGeneration(): number;

/** Re-enable the WebAudio runtime after `disposeAudio()` / `disposeAudioRuntime()`. */
export declare function activateAudioRuntime(): void;

/** Smoothly fade out (4 ms) and stop active WebAudio playback. */
export declare function stop(): void;

/**
 * Play mono or stereo PCM audio via WebAudio with automatic AudioContext resume.
 * Resolves to `true` when playback finishes naturally, or `false` if interrupted/stopped/failed.
 */
export declare function playPcm(
  pcm:
    | Float32Array
    | ArrayLike<number>
    | StereoPcmInput
    | readonly [Float32Array | ArrayLike<number>, Float32Array | ArrayLike<number>],
  sampleRate?: number,
  onStateChange?: ((playing: boolean) => void) | null
): Promise<boolean>;

/**
 * Play stereo left/right PCM audio channels via WebAudio (allocating a 2-channel `AudioBuffer`).
 * Resolves to `true` when playback finishes naturally, or `false` if interrupted/stopped/failed.
 */
export declare function playStereoPcm(
  pcmLeft: Float32Array | ArrayLike<number>,
  pcmRight: Float32Array | ArrayLike<number>,
  sampleRate?: number,
  onStateChange?: ((playing: boolean) => void) | null
): Promise<boolean>;

/**
 * Release active playback nodes and close the shared AudioContext.
 * Marks the runtime as disposed so in-flight async calls cannot spawn a stray AudioContext.
 */
export declare function disposeAudioRuntime(): void;

/** Alias for `disposeAudioRuntime()`. */
export declare function disposeAudio(): void;

/**
 * Compile and synthesize an utterance asynchronously (`zh`, `ja`, `en`, `ipa`, or `'auto'`).
 * Synonym alias for `synthesizeAsync`.
 */
export declare function speakAsync(
  input: MultilingualCompileInput,
  overrides?: SynthesizeOptions | MultilingualCompileOverrides | null,
  options?: SynthesizePlanOptions | null
): Promise<AsyncSynthesisResult>;

/**
 * Compile and synthesize an utterance asynchronously (`zh`, `ja`, `en`, `ipa`, or `'auto'`).
 */
export declare function synthesizeAsync(
  input: MultilingualCompileInput,
  overrides?: SynthesizeOptions | MultilingualCompileOverrides | null,
  options?: SynthesizePlanOptions | null
): Promise<AsyncSynthesisResult>;

/**
 * Compile, synthesize, and export RIFF WAVE + Praat `.TextGrid` + `.tsv` asynchronously.
 */
export declare function synthesizeToWavAsync(
  input: MultilingualCompileInput,
  overrides?: SynthesizeToWavOptions | null,
  options?: SynthesizePlanOptions | null
): Promise<AsyncSynthesizeToWavResult>;

/**
 * Explicit language-first async synthesis helper (`'zh' | 'ja' | 'en' | 'ipa' | 'auto'`).
 */
export declare function synthesizeMultilingualAsync(
  lang: PhoneticsLanguage | 'auto' | 'mix' | string,
  input: MultilingualCompileInput,
  overrides?: SynthesizeOptions | MultilingualCompileOverrides | null,
  options?: SynthesizePlanOptions | null
): Promise<AsyncSynthesisResult>;

/**
 * Compile and synthesize universal tonal IPA or X-SAMPA speech asynchronously.
 */
export declare function synthesizeIpaAsync(
  input: MultilingualCompileInput,
  options?: SynthesizeIpaOptions | null
): Promise<AsyncIpaSynthesisResult>;
export declare function synthesizeIpaAsync(
  input: MultilingualCompileInput,
  overrides?: IpaCompileOverrides | null,
  planOptions?: SynthesizePlanOptions | null
): Promise<AsyncIpaSynthesisResult>;

/**
 * Compile and synthesize a singing score asynchronously (`zh`, `ja`, `en`, `ipa`, or `'auto'`).
 */
export declare function singAsync(
  score: SingingScoreInput,
  overrides?: SingOptions | null,
  options?: SynthesizePlanOptions | null
): Promise<AsyncSingResult>;

/**
 * Compile, synthesize, and export RIFF WAVE + Praat `.TextGrid` + `.tsv` for a singing score asynchronously.
 */
export declare function singToWavAsync(
  score: SingingScoreInput,
  overrides?: SingToWavOptions | null,
  options?: SynthesizePlanOptions | null
): Promise<AsyncSingToWavResult>;

/**
 * Synthesize a multi-part stereo choir / harmony ensemble asynchronously.
 */
export declare function singEnsembleAsync(
  parts: readonly ChoirPart[],
  options?: EnsembleOptions | null
): Promise<AsyncStereoSingResult>;

/**
 * Synthesize a lead singing score with stereo Auto-Double-Tracking (ADT) asynchronously.
 */
export declare function singAutoDoubleTrackAsync(
  score: SingingScoreInput,
  baseOptions?: SingOptions | null,
  adtOptions?: AutoDoubleTrackOptions | null
): Promise<AsyncStereoSingResult>;
