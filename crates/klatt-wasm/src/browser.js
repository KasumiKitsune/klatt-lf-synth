/**
 * klatt-lf-synth — Browser WebAudio Playback Runtime & Async Synthesis Scheduler
 *
 * Backwards-compatible `/browser` entry point for v0.5.x & v0.6.x consumers:
 *  - Re-exports all synchronous WASM synthesis, singing, IPA, VoicePrint & export APIs from `./index.js`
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
} from './index.js';
import { createBrowserAudioRuntime } from './browser-runtime.js';

export * from './index.js';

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
