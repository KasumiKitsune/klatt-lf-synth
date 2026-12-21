/**
 * klatt-lf-synth — Shared Browser WebAudio Playback Runtime & Async Scheduler Factory
 *
 * Holds a single shared WebAudio playback controller across `/browser` and `/browser-wasm`
 * without importing the Base64-inlined `dist/index.js` bundle, preserving zero-Base64 isolation
 * for `/browser-wasm`.
 */

// ---------------------------------------------------------------------------
// 1. Shared WebAudio Audition Player Singleton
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

function isContextClosedOrClosing(ctx) {
  return ctx.state === 'closed' || ctx.state === 'closing';
}

function getAudioContext() {
  if (disposed) return null;
  const g = typeof window !== 'undefined' ? window : typeof globalThis !== 'undefined' ? globalThis : null;
  if (!g) return null;
  const Ctor = g.AudioContext || g.webkitAudioContext;
  if (!Ctor) return null;
  if (!sharedAudioCtx || isContextClosedOrClosing(sharedAudioCtx)) {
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
      !isContextClosedOrClosing(ctx) &&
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
      let fallbackTimer = null;
      const finalizeDisconnect = () => {
        if (cleaned) return;
        cleaned = true;
        if (fallbackTimer !== null) {
          clearTimeout(fallbackTimer);
          fallbackTimer = null;
        }
        prevSource.onended = null;
        disconnectNodesSafely(prevSource, prevGain);
      };
      prevSource.onended = finalizeDisconnect;
      try {
        prevSource.stop(now + STOP_HALT_SEC);
        if (!cleaned) {
          fallbackTimer = setTimeout(finalizeDisconnect, 25);
          if (fallbackTimer && typeof fallbackTimer.unref === 'function') {
            fallbackTimer.unref();
          }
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

function isArrayLikePcm(x) {
  return (
    x != null &&
    typeof x === 'object' &&
    typeof x.length === 'number' &&
    Number.isFinite(x.length) &&
    x.length >= 0
  );
}

function isStereoChannelSequence(x) {
  return ArrayBuffer.isView(x) || Array.isArray(x);
}

/**
 * Internal mono/stereo WebAudio playback engine shared by `playPcm` and `playStereoPcm`.
 * Preserves `stop()`, `playGen`, fade-out, re-entrancy, and `disposeAudioRuntime()` invariants.
 */
async function playAudioChannels(channels, sampleRate = 24000, onStateChange = null) {
  const safeNotifyFalse = () => {
    if (typeof onStateChange === 'function') {
      try {
        onStateChange(false);
      } catch {
        // Ignore callback error
      }
    }
  };

  if (disposed || !Array.isArray(channels) || channels.length === 0) {
    safeNotifyFalse();
    return false;
  }

  let frameCount = 0;
  for (let i = 0; i < channels.length; i++) {
    const ch = channels[i];
    if (!isArrayLikePcm(ch)) {
      safeNotifyFalse();
      return false;
    }
    if (ch.length > frameCount) {
      frameCount = ch.length;
    }
  }

  if (frameCount === 0) {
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
    audioBuf = ctx.createBuffer(channels.length, frameCount, sr);
    for (let c = 0; c < channels.length; c++) {
      const dest = audioBuf.getChannelData(c);
      dest.set(channels[c]);
    }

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
  const stateCb = typeof onStateChange === 'function' ? onStateChange : null;
  activeSource = startedSource;
  activeGain = gain;
  activeStateCb = stateCb;
  playingFlag = true;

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

    if (stateCb) {
      try {
        stateCb(true);
      } catch {
        // Ignore callback error
      }
    }

    if (disposed || myGen !== playGen || activeSource !== startedSource) {
      finish(false);
      return;
    }

    try {
      startedSource.start(0);
    } catch {
      finish(false);
    }
  });
}

/**
 * Play mono or stereo PCM audio samples via WebAudio with automatic AudioContext resume.
 *
 * Accepts:
 *  - Mono `Float32Array | ArrayLike<number>` (allocates a 1-channel `AudioBuffer`)
 *  - Stereo `{ pcmLeft, pcmRight }` (e.g. `StereoSingResult`) or `[pcmLeft, pcmRight]`
 *    (allocates a 2-channel `AudioBuffer`)
 *
 * Resolves to `true` when playback finishes naturally, or `false` if interrupted/failed.
 */
export async function playPcm(pcm, sampleRate = 24000, onStateChange = null) {
  if (
    pcm &&
    typeof pcm === 'object' &&
    !ArrayBuffer.isView(pcm) &&
    'pcmLeft' in pcm &&
    'pcmRight' in pcm
  ) {
    return playAudioChannels([pcm.pcmLeft, pcm.pcmRight], sampleRate, onStateChange);
  }
  if (
    Array.isArray(pcm) &&
    pcm.length === 2 &&
    isStereoChannelSequence(pcm[0]) &&
    isStereoChannelSequence(pcm[1])
  ) {
    return playAudioChannels([pcm[0], pcm[1]], sampleRate, onStateChange);
  }
  return playAudioChannels(pcm ? [pcm] : [], sampleRate, onStateChange);
}

/**
 * Play stereo left/right PCM audio channels via WebAudio (allocating a 2-channel `AudioBuffer`).
 *
 * Resolves to `true` when playback finishes naturally, or `false` if interrupted/failed.
 */
export async function playStereoPcm(pcmLeft, pcmRight, sampleRate = 24000, onStateChange = null) {
  return playAudioChannels([pcmLeft, pcmRight], sampleRate, onStateChange);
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
    const ctxToClose = sharedAudioCtx;
    sharedAudioCtx = null;
    try {
      if (!isContextClosedOrClosing(ctxToClose)) {
        const closePromise = ctxToClose.close();
        if (closePromise && typeof closePromise.catch === 'function') {
          closePromise.catch(() => {
            // Ignore asynchronous close errors
          });
        }
      }
    } catch {
      // Ignore synchronous close errors
    }
  }
}

/** Alias for `disposeAudioRuntime()`. */
export const disposeAudio = disposeAudioRuntime;

// ---------------------------------------------------------------------------
// 2. Main-Thread Async Synthesis Scheduler Factory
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
 * Bind async speech & singing schedulers to a synthesis backend while sharing
 * the unified WebAudio playback controller across entry points.
 */
export function createBrowserAudioRuntime(backend) {
  const {
    sing,
    singAutoDoubleTrack,
    singEnsemble,
    singToWav,
    speak,
    synthesize,
    synthesizeIpa,
    synthesizeToWav,
  } = backend;

  function speakAsync(input, overrides, options) {
    const merged = mergeOptions(overrides, options);
    return yieldAndRun(() => (speak || synthesize)(input, merged));
  }

  function synthesizeAsync(input, overrides, options) {
    const merged = mergeOptions(overrides, options);
    return yieldAndRun(() => synthesize(input, merged));
  }

  function synthesizeToWavAsync(input, overrides, options) {
    const merged = mergeOptions(overrides, options);
    return yieldAndRun(() => synthesizeToWav(input, merged));
  }

  function synthesizeMultilingualAsync(lang, input, overrides, options) {
    const merged = {
      ...(mergeOptions(overrides, options) || {}),
      lang,
    };
    return yieldAndRun(() => synthesize(input, merged));
  }

  function synthesizeIpaAsync(input, optionsOrOverrides, planOptions) {
    const merged = mergeOptions(optionsOrOverrides, planOptions);
    return yieldAndRun(() => synthesizeIpa(input, merged));
  }

  function singAsync(score, overrides, options) {
    const merged = mergeOptions(overrides, options);
    return yieldAndRun(() => sing(score, merged));
  }

  function singToWavAsync(score, overrides, options) {
    const merged = mergeOptions(overrides, options);
    return yieldAndRun(() => singToWav(score, merged));
  }

  function singEnsembleAsync(parts, options) {
    return yieldAndRun(() => singEnsemble(parts, options));
  }

  function singAutoDoubleTrackAsync(score, baseOptions, adtOptions) {
    return yieldAndRun(() => singAutoDoubleTrack(score, baseOptions, adtOptions));
  }

  return {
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
  };
}
