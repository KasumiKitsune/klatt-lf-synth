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
  synthesize,
  synthesizeIpa,
} from './wasm.js';

export * from './wasm.js';
export { default } from './wasm.js';

// ---------------------------------------------------------------------------
// 1. WebAudio Audition Player
// ---------------------------------------------------------------------------

const STOP_FADE_SEC = 0.004;
const STOP_HALT_SEC = 0.005;
const MIN_AUDIO_SR = 8000;
const MAX_AUDIO_SR = 96000;

let sharedAudioCtx = null;
let activeSource = null;
let activeGain = null;
let activeStateCb = null;
let activeFinish = null;
let playingFlag = false;
let playGen = 0;
let disposed = false;

function getAudioContext() {
  if (disposed) return null;
  const g = typeof window !== 'undefined' ? window : typeof globalThis !== 'undefined' ? globalThis : null;
  if (!g) return null;
  const Ctor = g.AudioContext || g.webkitAudioContext;
  if (!Ctor) return null;
  if (!sharedAudioCtx || sharedAudioCtx.state === 'closed') {
    sharedAudioCtx = new Ctor();
  }
  return sharedAudioCtx;
}

function disconnectNodesSafely(src, gain) {
  if (src) {
    try {
      src.disconnect();
    } catch {
      // Ignore disconnect errors
    }
  }
  if (gain) {
    try {
      gain.disconnect();
    } catch {
      // Ignore disconnect errors
    }
  }
}

function cleanupCurrentNodes(notify = true, immediate = false) {
  const prevSource = activeSource;
  const prevGain = activeGain;
  const prevCb = activeStateCb;
  const prevFinish = activeFinish;
  activeSource = null;
  activeGain = null;
  activeStateCb = null;
  activeFinish = null;
  const wasPlaying = playingFlag;
  playingFlag = false;

  if (prevSource) {
    const ctx = sharedAudioCtx;
    const canRamp =
      !immediate &&
      ctx !== null &&
      ctx.state !== 'closed' &&
      typeof ctx.currentTime === 'number' &&
      prevGain !== null &&
      Boolean(prevGain.gain) &&
      typeof prevGain.gain.linearRampToValueAtTime === 'function';

    if (canRamp && ctx && prevGain) {
      const now = ctx.currentTime;
      try {
        if (typeof prevGain.gain.cancelScheduledValues === 'function') {
          prevGain.gain.cancelScheduledValues(now);
        }
        const curVal =
          typeof prevGain.gain.value === 'number' && Number.isFinite(prevGain.gain.value)
            ? Math.max(0.0001, prevGain.gain.value)
            : 0.96;
        if (typeof prevGain.gain.setValueAtTime === 'function') {
          prevGain.gain.setValueAtTime(curVal, now);
        }
        prevGain.gain.linearRampToValueAtTime(0.0001, now + STOP_FADE_SEC);
      } catch {
        // Fallback to direct stop if AudioParam scheduling fails
      }

      let cleaned = false;
      const finalizeDisconnect = () => {
        if (cleaned) return;
        cleaned = true;
        prevSource.onended = null;
        disconnectNodesSafely(prevSource, prevGain);
      };
      prevSource.onended = finalizeDisconnect;
      try {
        prevSource.stop(now + STOP_HALT_SEC);
        const timer = setTimeout(finalizeDisconnect, 25);
        if (timer && typeof timer.unref === 'function') {
          timer.unref();
        }
      } catch {
        finalizeDisconnect();
      }
    } else {
      try {
        prevSource.onended = null;
        prevSource.stop();
      } catch {
        // Ignore already stopped source
      }
      disconnectNodesSafely(prevSource, prevGain);
    }
  } else if (prevGain) {
    disconnectNodesSafely(null, prevGain);
  }

  let notified = false;
  if (notify && wasPlaying && typeof prevCb === 'function') {
    notified = true;
    try {
      prevCb(false);
    } catch {
      // Never let listener errors break cleanup
    }
  }
  if (typeof prevFinish === 'function') {
    try {
      prevFinish(false, notified);
    } catch {
      // Ignore settle errors
    }
  }
}

export function isPlaying() {
  return playingFlag;
}

export function getPlayGeneration() {
  return playGen;
}

export function activateAudioRuntime() {
  disposed = false;
}

export function stop() {
  playGen++;
  cleanupCurrentNodes(true, false);
}

/**
 * Play mono audio samples via WebAudio with automatic AudioContext resume.
 *
 * Resolves to `true` when playback finishes naturally, or `false` if interrupted/failed.
 */
export async function playPcm(pcm, sampleRate = 24000, onStateChange = null) {
  const safeNotifyFalse = () => {
    if (typeof onStateChange === 'function') {
      try {
        onStateChange(false);
      } catch {
        // Ignore callback error
      }
    }
  };

  if (disposed || !pcm || pcm.length === 0) {
    safeNotifyFalse();
    return false;
  }

  cleanupCurrentNodes(true, false);
  const myGen = ++playGen;

  const ctx = getAudioContext();
  if (!ctx || disposed) {
    safeNotifyFalse();
    return false;
  }

  try {
    if (ctx.state === 'suspended') {
      await ctx.resume();
    }
  } catch {
    safeNotifyFalse();
    return false;
  }

  if (disposed || myGen !== playGen) {
    safeNotifyFalse();
    return false;
  }

  const rawSr = Number(sampleRate);
  const sr = Math.min(
    MAX_AUDIO_SR,
    Math.max(MIN_AUDIO_SR, Math.round(Number.isFinite(rawSr) && rawSr > 0 ? rawSr : 24000))
  );

  let audioBuf;
  let src;
  let gain;
  try {
    audioBuf = ctx.createBuffer(1, pcm.length, sr);
    const chan = audioBuf.getChannelData(0);
    chan.set(pcm);

    src = ctx.createBufferSource();
    src.buffer = audioBuf;

    gain = ctx.createGain();
    gain.gain.value = 0.96;

    src.connect(gain);
    gain.connect(ctx.destination);
  } catch {
    disconnectNodesSafely(src, gain);
    safeNotifyFalse();
    return false;
  }

  if (disposed || myGen !== playGen) {
    disconnectNodesSafely(src, gain);
    safeNotifyFalse();
    return false;
  }

  const startedSource = src;
  activeSource = startedSource;
  activeGain = gain;
  activeStateCb = typeof onStateChange === 'function' ? onStateChange : null;
  playingFlag = true;

  if (activeStateCb) {
    try {
      activeStateCb(true);
    } catch {
      // Ignore callback error
    }
  }

  return new Promise((resolve) => {
    let settled = false;
    const finish = (natural, alreadyNotified = false) => {
      if (settled) return;
      settled = true;
      if (activeSource === startedSource) {
        cleanupCurrentNodes(true, true);
      } else if (!natural && !alreadyNotified) {
        safeNotifyFalse();
      }
      resolve(natural);
    };

    activeFinish = finish;
    startedSource.onended = () => finish(!disposed && myGen === playGen);
    try {
      startedSource.start(0);
    } catch {
      finish(false);
    }
  });
}

/**
 * Release active playback nodes and close the shared AudioContext.
 * Marks runtime as disposed so in-flight async calls cannot spawn a stray AudioContext.
 */
export function disposeAudioRuntime() {
  disposed = true;
  playGen++;
  cleanupCurrentNodes(true, true);
  if (sharedAudioCtx) {
    try {
      if (sharedAudioCtx.state !== 'closed') {
        void sharedAudioCtx.close();
      }
    } catch {
      // Ignore close errors
    }
    sharedAudioCtx = null;
  }
}

/** Alias for `disposeAudioRuntime()`. */
export const disposeAudio = disposeAudioRuntime;

// ---------------------------------------------------------------------------
// 2. Main-Thread Async Synthesis Schedulers (Multilingual Speech, IPA & Singing)
// ---------------------------------------------------------------------------

function mergeOptions(overrides, options) {
  const hasOverrides = overrides != null && typeof overrides === 'object';
  const hasOptions = options != null && typeof options === 'object';
  if (!hasOverrides && !hasOptions) return undefined;
  return {
    ...(hasOverrides ? overrides : {}),
    ...(hasOptions ? options : {}),
  };
}

function yieldAndRun(fn) {
  return new Promise((resolve, reject) => {
    setTimeout(() => {
      try {
        resolve(fn());
      } catch (err) {
        reject(err);
      }
    }, 0);
  });
}

/**
 * Compile and synthesize an utterance asynchronously (`zh`, `ja`, `en`, `ipa`, or `'auto'`).
 * Accepts either `(input, options)` or v0.5.x `(input, overrides, planOptions)`.
 */
export function synthesizeAsync(input, overrides, options) {
  const merged = mergeOptions(overrides, options);
  return yieldAndRun(() => synthesize(input, merged));
}

/**
 * Explicit language-first async synthesis helper (`'zh' | 'ja' | 'en' | 'ipa' | 'auto'`).
 */
export function synthesizeMultilingualAsync(lang, input, overrides, options) {
  const merged = {
    ...(mergeOptions(overrides, options) || {}),
    lang,
  };
  return yieldAndRun(() => synthesize(input, merged));
}

/**
 * Compile and synthesize universal tonal IPA or X-SAMPA speech asynchronously.
 */
export function synthesizeIpaAsync(input, optionsOrOverrides, planOptions) {
  const merged = mergeOptions(optionsOrOverrides, planOptions);
  return yieldAndRun(() => synthesizeIpa(input, merged));
}

/**
 * Compile and synthesize a singing score asynchronously (`zh`, `ja`, `en`, `ipa`, or `'auto'`).
 * Accepts either `(score, options)` or `(score, overrides, planOptions)`.
 */
export function singAsync(score, overrides, options) {
  const merged = mergeOptions(overrides, options);
  return yieldAndRun(() => sing(score, merged));
}

/**
 * Compile, synthesize, and export RIFF WAVE + Praat `.TextGrid` + `.tsv` for a singing score asynchronously.
 * Accepts either `(score, options)` or `(score, overrides, planOptions)`.
 */
export function singToWavAsync(score, overrides, options) {
  const merged = mergeOptions(overrides, options);
  return yieldAndRun(() => singToWav(score, merged));
}

/**
 * Synthesize a multi-part stereo choir / harmony ensemble asynchronously.
 */
export function singEnsembleAsync(parts, options) {
  return yieldAndRun(() => singEnsemble(parts, options));
}

/**
 * Synthesize a lead singing score with stereo Auto-Double-Tracking (ADT) asynchronously.
 */
export function singAutoDoubleTrackAsync(score, baseOptions, adtOptions) {
  return yieldAndRun(() => singAutoDoubleTrack(score, baseOptions, adtOptions));
}
