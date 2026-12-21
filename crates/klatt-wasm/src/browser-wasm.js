/**
 * klatt-lf-synth — External-WASM Browser WebAudio Playback Runtime & Async Synthesis Scheduler
 *
 * Lightweight `/browser-wasm` entry point that NEVER imports the Base64-inlined `dist/index.js`:
 *  - Re-exports `init`, `initSync`, `isInitialized`, default `init`, and all WASM synthesis,
 *    singing, IPA, VoicePrint & export APIs from `./wasm.js`
 *  - Call `await init(...)` (or `initSync({ module: bytes })`) once before calling synthesis APIs
 *  - Lightweight WebAudio audition manager: `playPcm`, `stop`, `isPlaying`,
 *    `getPlayGeneration`, `activateAudioRuntime`, `disposeAudioRuntime`, `disposeAudio`
 *  - Click-free 4 ms linear fade-out on stop with monotonic `playGen` / `disposed` guards
 *  - Non-blocking async speech & singing schedulers: `synthesizeAsync`,
 *    `synthesizeMultilingualAsync`, `synthesizeIpaAsync`, `singAsync`,
 *    `singToWavAsync`, `singEnsembleAsync`, `singAutoDoubleTrackAsync`
 */

import {
  sing,
  singAutoDoubleTrack,
  singEnsemble,
  singToWav,
  speak,
  synthesize,
  synthesizeIpa,
  synthesizeToWav,
} from './wasm.js';
import { createBrowserAudioRuntime } from './browser-runtime.js';

export * from './wasm.js';
export { default } from './wasm.js';

const runtime = createBrowserAudioRuntime({
  sing,
  singAutoDoubleTrack,
  singEnsemble,
  singToWav,
  speak,
  synthesize,
  synthesizeIpa,
  synthesizeToWav,
});

export const {
  isPlaying,
  getPlayGeneration,
  activateAudioRuntime,
  stop,
  playPcm,
  playStereoPcm,
  disposeAudioRuntime,
  disposeAudio,
  speakAsync,
  synthesizeAsync,
  synthesizeToWavAsync,
  synthesizeMultilingualAsync,
  synthesizeIpaAsync,
  singAsync,
  singToWavAsync,
  singEnsembleAsync,
  singAutoDoubleTrackAsync,
} = runtime;
