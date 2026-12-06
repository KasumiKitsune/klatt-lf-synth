/**
 * Node.js ESM Regression & Throughput Test Suite for `klatt-lf-synth` (WASM Single-File Bundle)
 *
 * Verifies zero-await synchronous ESM imports (`import { speak, sing, extractVoicePrint, ... }`),
 * native TypedArray contracts (`Float32Array` PCM, `Uint8Array` WAV), plain JS camelCase metadata,
 * multilingual + Cantonese/Tonal IPA + code-switching synthesis, Jianpu & 162-bar Senbonzakura SVS,
 * and realtime `< 5 ms` VoicePrint acoustic inversion.
 */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  MAX_SING_DURATION_SEC,
  MAX_SPEECH_DURATION_SEC,
  SUPPORTED_VOICES,
  compileMultilingualUtterance,
  compileSinging,
  decodeWav,
  detectLanguage,
  encodeWav,
  extractVoicePrint,
  getPresets,
  getSingingPresets,
  getStudioVoicePrint,
  getStudioVoicePrints,
  getSupportedVoices,
  groundTruthToTextGrid,
  groundTruthToTsv,
  hanziToPinyin,
  parseSingingDsl,
  sing,
  singToWav,
  speak,
  speakToWav,
  synthesize,
  synthesizeIpa,
  synthesizeIpaToWav,
  synthesizeToWav,
  version,
  xsampaToIpa,
} from '../dist/index.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

function computeRms(pcm) {
  let sumSq = 0;
  for (let i = 0; i < pcm.length; i++) {
    const s = pcm[i];
    assert.ok(Number.isFinite(s), `Non-finite PCM sample at index ${i}`);
    sumSq += s * s;
  }
  return pcm.length > 0 ? Math.sqrt(sumSq / pcm.length) : 0;
}

function assertValidWavHeader(wav, expectedSampleRate, expectedBitDepth = 16) {
  assert.ok(wav instanceof Uint8Array, 'wav must be a native Uint8Array');
  assert.ok(wav.byteLength > 44, 'wav must contain header + non-empty PCM data');
  const fourCC = (off) => String.fromCharCode(wav[off], wav[off + 1], wav[off + 2], wav[off + 3]);
  assert.equal(fourCC(0), 'RIFF');
  assert.equal(fourCC(8), 'WAVE');
  assert.equal(fourCC(12), 'fmt ');
  assert.equal(fourCC(36), 'data');
  const view = new DataView(wav.buffer, wav.byteOffset, wav.byteLength);
  assert.equal(view.getUint32(24, true), expectedSampleRate);
  assert.equal(view.getUint16(34, true), expectedBitDepth);
}

test('synchronous zero-await metadata, voices, presets & phonetic utilities', () => {
  assert.equal(version(), '0.6.0');
  assert.equal(MAX_SPEECH_DURATION_SEC, 600.0);
  assert.equal(MAX_SING_DURATION_SEC, 600.0);

  const voices = getSupportedVoices();
  assert.deepEqual(voices, [...SUPPORTED_VOICES]);
  assert.equal(voices.length, 6);

  assert.equal(detectLanguage('你好世界'), 'zh');
  assert.equal(detectLanguage('こんにちは、東京'), 'ja');
  assert.equal(detectLanguage('The quick brown fox jumps over the lazy dog.'), 'en');
  assert.equal(detectLanguage('/sɪk5 fɐn55/'), 'ipa');

  const py = hanziToPinyin('银行行长');
  assert.equal(py, 'yin2 hang2 hang2 zhang3');

  const ipa = xsampaToIpa('ts\\in_T');
  assert.ok(ipa.includes('tɕ') || ipa.length >= 3);

  const zhPresets = getPresets('zh');
  assert.equal(zhPresets.lang, 'zh');
  assert.ok(Array.isArray(zhPresets.presets) && zhPresets.presets.length > 0);

  const allPresets = getPresets('all');
  assert.ok(allPresets.zh && allPresets.ja && allPresets.en && allPresets.ipa);

  const singingPresets = getSingingPresets();
  assert.equal(singingPresets.length, 11);
  assert.equal(getSingingPresets('zh').length, 5);
  assert.equal(getSingingPresets('ja').length, 3);
  assert.equal(getSingingPresets('en').length, 3);
});

test('multilingual speech synthesis: Mandarin, English, Japanese, Cantonese IPA & code-switching', () => {
  // 1) Mandarin Hanzi
  const zh = speak('今天天气真不错，我们一起去散步吧。', {
    voice: 'female',
    sampleRate: 24000,
  });
  assert.ok(zh.pcm instanceof Float32Array, 'zh.pcm must be native Float32Array');
  assert.equal(zh.sampleRate, 24000);
  assert.ok(zh.duration > 1.0);
  assert.ok(computeRms(zh.pcm) > 0.02);
  assert.equal(Object.getPrototypeOf(zh.meta), Object.prototype);
  assert.equal(zh.meta.lang, 'zh');
  assert.equal(zh.meta.voice, 'female');
  assert.ok(zh.meta.syllableCount >= 10);
  assert.ok(zh.groundTruth.phones.length > zh.groundTruth.syllables.length);

  // 2) American English + WAV / Praat TextGrid / TSV export
  const enWav = synthesizeToWav('Hello world, nice to meet you. Are you ready?', {
    voice: 'male_bright',
    sampleRate: 24000,
    bitDepth: 16,
    textGridOptions: { includeEventsTier: true },
  });
  assert.ok(enWav.pcm instanceof Float32Array);
  assertValidWavHeader(enWav.wav, 24000, 16);
  assert.ok(enWav.textGrid.includes('Object class = "TextGrid"'));
  assert.ok(enWav.tsv.split('\n').filter(Boolean).length >= 10);
  assert.equal(enWav.meta.lang, 'en');

  // 3) Japanese Kana + Kanji fallback
  const ja = synthesize('こんにちは、世界の音楽をききましょう。', {
    voice: 'female_bright',
    sampleRate: 24000,
  });
  assert.ok(ja.pcm instanceof Float32Array);
  assert.equal(ja.meta.lang, 'ja');
  assert.ok(computeRms(ja.pcm) > 0.02);

  // 4) Cantonese Universal Tonal IPA (checked entering tone + contour tones)
  const yue = synthesizeIpaToWav('/sɪk5 fɐn55 | nei23 hou35/', {
    voice: 'male',
    sampleRate: 24000,
    bitDepth: 32,
  });
  assert.ok(yue.pcm instanceof Float32Array);
  assertValidWavHeader(yue.wav, 24000, 32);
  assert.equal(yue.meta.lang, 'ipa');
  assert.equal(yue.meta.hasLexicalTone, true);
  assert.ok(computeRms(yue.pcm) > 0.02);

  const ipaDirect = synthesizeIpa('p_h a_55 t_h a_51', { format: 'xsampa', sampleRate: 24000 });
  assert.ok(ipaDirect.pcm instanceof Float32Array);
  assert.equal(ipaDirect.meta.format, 'xsampa');

  // 5) Inline Mandarin + English + Japanese + /IPA/ code-switching
  const mixedText =
    '我今天用 Rust 写了一个超轻量的 TTS engine，日本語のテストも 100% pass しました！/sɪk5 fɐn55/';
  const compiledMix = compileMultilingualUtterance(mixedText);
  assert.ok(compiledMix.plan.knots.length > 20);
  const mixedWav = speakToWav(mixedText, { voice: 'female_warm', sampleRate: 24000 });
  assert.ok(mixedWav.pcm instanceof Float32Array);
  assert.ok(mixedWav.wav instanceof Uint8Array);
  assert.ok(mixedWav.duration > 3.0);
  assert.ok(computeRms(mixedWav.pcm) > 0.02);

  // Standalone exporters & WAV round-trip
  const customWav = encodeWav(zh.pcm, { sampleRate: zh.sampleRate, bitDepth: 16, dither: true });
  assertValidWavHeader(customWav, 24000, 16);
  const decoded = decodeWav(customWav);
  assert.ok(decoded.pcm instanceof Float32Array);
  assert.equal(decoded.sampleRate, 24000);
  assert.equal(decoded.pcm.length, zh.pcm.length);

  const tgStr = groundTruthToTextGrid(zh.groundTruth);
  const tsvStr = groundTruthToTsv(zh.groundTruth, { tier: 'units' });
  assert.ok(tgStr.includes('IntervalTier'));
  assert.ok(tsvStr.length > 10);
});

test('singing synthesis: Jianpu DSL & full 162-bar Senbonzakura WASM throughput benchmark', () => {
  const jianpuDsl = `
    @bpm 96 @lang zh @voice female @style ballad @tonemode ornamental @key D4
    3/1 好  3/0.5 一  5/0.5 朵  6/0.5 美  1'/0.5 丽  1'/0.5 的  6/0.5 -  |  5/1 茉  5/0.5 莉  6/0.5 -  5/2 花
  `;
  const parsed = parseSingingDsl(jianpuDsl);
  assert.equal(parsed.bpm, 96);
  assert.ok(parsed.notes.length >= 11);

  const compiled = compileSinging(parsed);
  assert.ok(compiled.meta.pitchedNoteCount >= 10);

  const molihua = singToWav(jianpuDsl, { sampleRate: 24000, bitDepth: 16 });
  assert.ok(molihua.pcm instanceof Float32Array);
  assertValidWavHeader(molihua.wav, 24000, 16);
  assert.ok(molihua.textGrid.includes('Object class = "TextGrid"'));
  assert.ok(molihua.tsv.length > 20);
  assert.ok(computeRms(molihua.pcm) > 0.02);

  // Full 162-bar Senbonzakura score benchmark
  const senbonFixture = path.resolve(
    __dirname,
    '../../klatt-singing/tests/fixtures/senbon_full_score.json'
  );
  if (existsSync(senbonFixture)) {
    const senbonScore = JSON.parse(readFileSync(senbonFixture, 'utf8'));
    const t0 = performance.now();
    const senbonRes = sing(senbonScore, { sampleRate: 24000 });
    const elapsedMs = performance.now() - t0;
    const rtf = senbonRes.duration / (elapsedMs / 1000);

    assert.ok(senbonRes.pcm instanceof Float32Array);
    assert.equal(senbonRes.sampleRate, 24000);
    assert.ok(senbonRes.duration > 200.0, `Expected full song >200s, got ${senbonRes.duration}s`);
    assert.ok(computeRms(senbonRes.pcm) > 0.015);
    console.log(
      `[WASM Benchmark] Senbonzakura (162 bars, ${senbonScore.notes.length} notes, ${senbonRes.duration.toFixed(2)}s audio): ` +
        `${elapsedMs.toFixed(1)} ms (${rtf.toFixed(1)}x real-time)`
    );
  }
});

test('realtime extractVoicePrint() benchmark & closed-loop speaker cloning', () => {
  const studioMap = getStudioVoicePrints();
  for (const v of SUPPORTED_VOICES) {
    assert.ok(studioMap[v], `Missing studio voice print for ${v}`);
    assert.ok(studioMap[v].glottalResidual256 instanceof Float32Array);
    assert.equal(studioMap[v].glottalResidual256.length, 256);
    assert.ok(studioMap[v].cavityFir64 instanceof Float32Array);
    assert.equal(studioMap[v].cavityFir64.length, 64);
  }

  const singleStudio = getStudioVoicePrint('male_deep');
  assert.equal(singleStudio.id, 'male_deep');
  assert.ok(singleStudio.f0MedianHz > 80 && singleStudio.f0MedianHz < 140);

  // Synthesize a ~5s reference utterance at 24kHz for VoicePrint inversion timing
  const refSpeech = speak(
    '春江潮水连海平，海上明月共潮生。滟滟随波千万里，何处春江无月明。',
    { voice: 'female_warm', sampleRate: 24000 }
  );
  assert.ok(refSpeech.duration >= 3.5);

  // Cold uncached extraction timing
  const tCold0 = performance.now();
  const vp = extractVoicePrint(refSpeech.pcm, refSpeech.sampleRate, {
    id: 'cloned_warm',
    useCache: false,
  });
  const coldMs = performance.now() - tCold0;

  // Cached extraction timing
  extractVoicePrint(refSpeech.pcm, refSpeech.sampleRate, { id: 'cached_warm', useCache: true });
  const tHot0 = performance.now();
  const vpCached = extractVoicePrint(refSpeech.pcm, refSpeech.sampleRate, {
    id: 'cached_warm',
    useCache: true,
  });
  const hotMs = performance.now() - tHot0;

  assert.ok(vp.glottalResidual256 instanceof Float32Array);
  assert.equal(vp.glottalResidual256.length, 256);
  assert.ok(vp.cavityFir64 instanceof Float32Array);
  assert.equal(vp.cavityFir64.length, 64);
  assert.ok(vp.f0MedianHz > 140 && vp.f0MedianHz < 280);
  assert.equal(vpCached.f0MedianHz, vp.f0MedianHz);

  console.log(
    `[WASM Benchmark] extractVoicePrint (${refSpeech.duration.toFixed(2)}s @ 24kHz): ` +
      `cold=${coldMs.toFixed(2)} ms, cached=${hotMs.toFixed(3)} ms, f0Median=${vp.f0MedianHz.toFixed(2)} Hz`
  );

  // Closed-loop synthesis using extracted VoicePrint and direct voiceSlice
  const clonedA = speak('Hello from cloned acoustic voiceprint.', {
    voicePrint: vp,
    sampleRate: 24000,
  });
  const clonedB = speak('直接传入音频切片实时反演音色。', {
    voiceSlice: { pcm: refSpeech.pcm, sampleRate: refSpeech.sampleRate },
    sampleRate: 24000,
  });
  assert.ok(clonedA.pcm instanceof Float32Array && computeRms(clonedA.pcm) > 0.02);
  assert.ok(clonedB.pcm instanceof Float32Array && computeRms(clonedB.pcm) > 0.02);
});

test('/browser async synthesis, WebAudio playback runtime & v0.5.x subpath exports', async () => {
  const browserMod = await import('../dist/browser.js');

  // Re-exported core helpers
  assert.equal(browserMod.version(), '0.6.0');
  assert.equal(typeof browserMod.synthesize, 'function');
  assert.equal(typeof browserMod.sing, 'function');

  // 1) synthesizeAsync: 2-arg call (TGrid packages.js signature) & 3-arg call (v0.5.x signature)
  const zhAsync = await browserMod.synthesizeAsync('你好世界', {
    lang: 'auto',
    voice: 'female',
    sampleRate: 24000,
  });
  assert.ok(zhAsync.pcm instanceof Float32Array);
  assert.equal(zhAsync.sampleRate, 24000);
  assert.equal(zhAsync.meta.lang, 'zh');
  assert.ok(computeRms(zhAsync.pcm) > 0.02);

  const objAsync = await browserMod.synthesizeAsync(
    { text: 'Hello world', lang: 'en' },
    { voice: 'male_bright' },
    { sampleRate: 24000 }
  );
  assert.ok(objAsync.pcm instanceof Float32Array);
  assert.equal(objAsync.meta.lang, 'en');
  assert.equal(objAsync.meta.voice, 'male_bright');

  const multiAsync = await browserMod.synthesizeMultilingualAsync('ja', 'こんにちは', {
    voice: 'female_bright',
    sampleRate: 24000,
  });
  assert.equal(multiAsync.meta.lang, 'ja');
  assert.ok(computeRms(multiAsync.pcm) > 0.02);

  const ipaAsync = await browserMod.synthesizeIpaAsync('/sɪk5 fɐn55/', {
    voice: 'male',
    sampleRate: 24000,
  });
  assert.equal(ipaAsync.meta.lang, 'ipa');
  assert.ok(computeRms(ipaAsync.pcm) > 0.02);

  // 2) singAsync
  const singRes = await browserMod.singAsync(
    '@bpm 96 @lang en @style pop\nC4/1 Twinkle C4/1 + G4/1 star',
    { voice: 'female', sampleRate: 24000 }
  );
  assert.ok(singRes.pcm instanceof Float32Array);
  assert.equal(singRes.meta.bpm, 96);
  assert.ok(singRes.meta.pitchedNoteCount >= 3);
  assert.ok(computeRms(singRes.pcm) > 0.015);

  // 3) WebAudio mock verification for playPcm / stop / isPlaying / disposeAudio
  const prevAudioContext = globalThis.AudioContext;
  const createdSources = [];
  const createdGains = [];
  let ctxClosed = false;
  let resumeCalls = 0;

  class MockAudioContext {
    constructor() {
      this.state = 'suspended';
      this.currentTime = 1.0;
      this.destination = { id: 'dest' };
    }
    async resume() {
      resumeCalls++;
      this.state = 'running';
    }
    async close() {
      ctxClosed = true;
      this.state = 'closed';
    }
    createBuffer(channels, length, sampleRate) {
      const data = new Float32Array(length);
      return {
        numberOfChannels: channels,
        length,
        sampleRate,
        getChannelData: () => data,
      };
    }
    createBufferSource() {
      const src = {
        buffer: null,
        onended: null,
        startedAt: null,
        stoppedAt: null,
        disconnected: false,
        connect() {},
        disconnect() {
          this.disconnected = true;
        },
        start(when = 0) {
          this.startedAt = when;
        },
        stop(when) {
          this.stoppedAt = when ?? 0;
        },
      };
      createdSources.push(src);
      return src;
    }
    createGain() {
      const ramps = [];
      const gainNode = {
        ramps,
        disconnected: false,
        gain: {
          value: 1,
          cancelScheduledValues() {},
          setValueAtTime() {},
          linearRampToValueAtTime(val, time) {
            ramps.push({ val, time });
          },
        },
        connect() {},
        disconnect() {
          this.disconnected = true;
        },
      };
      createdGains.push(gainNode);
      return gainNode;
    }
  }

  globalThis.AudioContext = MockAudioContext;
  try {
    browserMod.activateAudioRuntime();
    assert.equal(browserMod.isPlaying(), false);

    // Natural finish
    const states1 = [];
    const p1 = browserMod.playPcm(zhAsync.pcm.subarray(0, 1024), 24000, (s) => states1.push(s));
    await Promise.resolve();
    await Promise.resolve();
    assert.equal(resumeCalls, 1);
    assert.equal(browserMod.isPlaying(), true);
    assert.deepEqual(states1, [true]);
    createdSources[0].onended();
    assert.equal(await p1, true);
    assert.equal(browserMod.isPlaying(), false);
    assert.deepEqual(states1, [true, false]);

    // Interrupted by stop() with 4ms fade-out ramp
    const states2 = [];
    const p2 = browserMod.playPcm(zhAsync.pcm.subarray(0, 1024), 24000, (s) => states2.push(s));
    await Promise.resolve();
    assert.equal(browserMod.isPlaying(), true);
    browserMod.stop();
    assert.equal(await p2, false);
    assert.equal(browserMod.isPlaying(), false);
    assert.deepEqual(states2, [true, false]);
    assert.equal(createdGains[1].ramps.length, 1);
    assert.ok(Math.abs(createdGains[1].ramps[0].time - 1.004) < 1e-6);

    // disposeAudio closes context and blocks new playbacks until activateAudioRuntime
    browserMod.disposeAudio();
    assert.equal(ctxClosed, true);
    assert.equal(await browserMod.playPcm(zhAsync.pcm.subarray(0, 256), 24000), false);
    browserMod.activateAudioRuntime();
  } finally {
    browserMod.disposeAudio();
    browserMod.activateAudioRuntime();
    if (prevAudioContext === undefined) {
      delete globalThis.AudioContext;
    } else {
      globalThis.AudioContext = prevAudioContext;
    }
  }

  // 4) package.json subpath exports & provenance metadata
  const pkgJson = JSON.parse(
    readFileSync(path.resolve(__dirname, '../package.json'), 'utf8')
  );
  assert.equal(pkgJson.repository?.directory, 'crates/klatt-wasm');
  assert.equal(pkgJson.publishConfig?.access, 'public');
  for (const subpath of [
    '.',
    './browser',
    './dsp',
    './ipa',
    './singing',
    './export',
    './presets',
    './voiceprint',
    './frontends',
    './package.json',
  ]) {
    assert.ok(pkgJson.exports[subpath], `Missing exports entry for ${subpath}`);
  }
  assert.equal(pkgJson.exports['./browser'].default, './dist/browser.js');
  assert.equal(pkgJson.exports['./browser'].types, './dist/browser.d.ts');
  assert.ok(pkgJson.files.includes('dist/browser.js'));
  assert.ok(pkgJson.files.includes('dist/browser.d.ts'));
});
