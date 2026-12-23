/**
 * Node.js ESM Regression & Throughput Test Suite for `klatt-lf-synth` (WASM Single-File Bundle)
 *
 * Verifies zero-await synchronous ESM imports (`import { speak, sing, extractVoicePrint, ... }`),
 * native TypedArray contracts (`Float32Array` PCM, `Uint8Array` WAV), plain JS camelCase metadata,
 * multilingual + Cantonese/Tonal IPA + code-switching synthesis, Jianpu & 162-bar Senbonzakura SVS,
 * and realtime `< 5 ms` VoicePrint acoustic inversion.
 */

import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import test from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';

import {
  ALL_PHONETICS_LANGUAGES,
  MAX_SING_DURATION_SEC,
  MAX_SPEECH_DURATION_SEC,
  MAX_SYNTH_DURATION_SEC,
  SUPPORTED_LANGUAGES,
  SUPPORTED_VOICES,
  VOICE_PRINT_BASE_SR,
  VOICE_PRINT_FIR_TAPS,
  VOICE_PRINT_GCI_PHASE,
  VOICE_PRINT_RESIDUAL_LEN,
  clearJapaneseDict,
  clearJapaneseLexicon,
  compileIpaUtterance,
  compileMultilingualUtterance,
  compileSinging,
  compileSingingScore,
  decodeWav,
  detectLanguage,
  detectSingingLanguage,
  encodeWav,
  encodeWavStereo,
  extractPresetDisplaySub,
  extractPresetInput,
  extractVoicePrint,
  getLanguagePresets,
  getPresets,
  getSingingPresetById,
  getSingingPresetGroups,
  getSingingPresets,
  getStudioVoicePrint,
  getStudioVoicePrints,
  getSupportedVoices,
  getVoiceProfiles,
  groundTruthToTextGrid,
  groundTruthToTsv,
  hanziToPinyin,
  hasJapaneseDict,
  hasJapaneseLexicon,
  hzToMidi,
  importMidiVocal,
  initJapaneseDictionary,
  isJpreprocessEnabled,
  isUniversalIpaString,
  loadJapaneseDictBytes,
  midiToHz,
  normalizeLanguageCode,
  parsePitchStrToMidi,
  parseSingingDsl,
  registerJapaneseLexicon,
  resolveVoiceProfile,
  segmentCodeSwitchedUtterance,
  sing,
  singAutoDoubleTrack,
  singEnsemble,
  singToWav,
  singingGroundTruthToAss,
  singingGroundTruthToLrc,
  speak,
  speakToWav,
  synthesize,
  synthesizeFromPlan,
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
  assert.equal(version(), '0.7.4');
  assert.equal(MAX_SPEECH_DURATION_SEC, 600.0);
  assert.equal(MAX_SING_DURATION_SEC, 600.0);
  assert.equal(MAX_SYNTH_DURATION_SEC, 25.0);
  assert.deepEqual([...SUPPORTED_LANGUAGES], ['zh', 'ja', 'en', 'ko']);
  assert.deepEqual([...ALL_PHONETICS_LANGUAGES], ['zh', 'ja', 'en', 'ko', 'ipa']);
  assert.equal(VOICE_PRINT_BASE_SR, 24000);
  assert.equal(VOICE_PRINT_RESIDUAL_LEN, 256);
  assert.equal(VOICE_PRINT_FIR_TAPS, 64);
  assert.equal(VOICE_PRINT_GCI_PHASE, 0.6);

  // B1: default WASM build has ja-jpreprocess feature OFF while keeping exports intact
  assert.equal(isJpreprocessEnabled(), false);
  assert.equal(hasJapaneseDict(), false);
  assert.throws(
    () => initJapaneseDictionary(new Uint8Array([1, 2, 3, 4])),
    /ja-jpreprocess/i
  );
  assert.throws(
    () => loadJapaneseDictBytes(new Uint8Array([1, 2, 3, 4])),
    /ja-jpreprocess/i
  );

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
  assert.ok(allPresets.zh && allPresets.ja && allPresets.en && allPresets.ko && allPresets.ipa);

  const singingPresets = getSingingPresets();
  assert.equal(singingPresets.length, 11);
  assert.equal(getSingingPresets('ko').length, 1);
  assert.equal(getSingingPresets('zh').length, 3);
  assert.equal(getSingingPresets('ja').length, 3);
  assert.equal(getSingingPresets('en').length, 3);
  assert.equal(getSingingPresets('yue').length, 1);
  assert.equal(getSingingPresets('ipa').length, 1);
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

  const ipaDirect = synthesizeIpa('p_h a_T_T t_h a_F', { format: 'xsampa', sampleRate: 24000 });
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
  assert.equal(browserMod.version(), '0.7.4');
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
    './wasm',
    './browser',
    './browser-wasm',
    './klatt_lf_synth.wasm',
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
  assert.equal(pkgJson.version, '0.7.4');
  assert.equal(pkgJson.exports['./wasm'].default, './dist/wasm.js');
  assert.equal(pkgJson.exports['./wasm'].types, './dist/wasm.d.ts');
  assert.equal(pkgJson.exports['./browser'].default, './dist/browser.js');
  assert.equal(pkgJson.exports['./browser'].types, './dist/browser.d.ts');
  assert.equal(pkgJson.exports['./browser-wasm'].default, './dist/browser-wasm.js');
  assert.equal(pkgJson.exports['./browser-wasm'].types, './dist/browser-wasm.d.ts');
  assert.equal(pkgJson.exports['./klatt_lf_synth.wasm'], './dist/klatt_lf_synth.wasm');
  for (const fileEntry of [
    'dist/index.js',
    'dist/index.d.ts',
    'dist/types.d.ts',
    'dist/wasm.js',
    'dist/wasm.d.ts',
    'dist/klatt_lf_synth.wasm',
    'dist/browser.js',
    'dist/browser.d.ts',
    'dist/browser-runtime.js',
    'dist/browser-wasm.js',
    'dist/browser-wasm.d.ts',
  ]) {
    assert.ok(pkgJson.files.includes(fileEntry), `Missing files entry: ${fileEntry}`);
  }
  assert.ok(existsSync(path.resolve(__dirname, '../dist/types.d.ts')), 'Missing dist/types.d.ts');
  assert.ok(
    existsSync(path.resolve(__dirname, '../dist/browser-runtime.js')),
    'Missing dist/browser-runtime.js'
  );

  const indexDts = readFileSync(path.resolve(__dirname, '../src/index.d.ts'), 'utf8');
  const wasmDts = readFileSync(path.resolve(__dirname, '../src/wasm.d.ts'), 'utf8');
  assert.ok(indexDts.includes("export * from './types.js';"), 'index.d.ts must re-export ./types.js');
  assert.ok(wasmDts.includes("export * from './types.js';"), 'wasm.d.ts must re-export ./types.js');
  assert.ok(!indexDts.includes('export interface '), 'index.d.ts must not duplicate interfaces');
  assert.ok(!wasmDts.includes('export interface '), 'wasm.d.ts must not duplicate interfaces');
});

test('/wasm external .wasm entry point: zero Base64, explicit init()/initSync() & parity with index.js', async () => {
  const wasmJsPath = path.resolve(__dirname, '../dist/wasm.js');
  const wasmBinPath = path.resolve(__dirname, '../dist/klatt_lf_synth.wasm');
  const wasmJsSrc = readFileSync(wasmJsPath, 'utf8');

  // Verify ZERO Base64 blob & small JS glue footprint (< 100 KiB)
  assert.ok(
    Buffer.byteLength(wasmJsSrc, 'utf8') < 100 * 1024,
    `Expected dist/wasm.js < 100 KiB, got ${Buffer.byteLength(wasmJsSrc, 'utf8')} bytes`
  );
  assert.ok(!wasmJsSrc.includes('WASM_B64'), 'dist/wasm.js must not contain WASM_B64');
  assert.ok(!wasmJsSrc.includes('decodeBase64'), 'dist/wasm.js must not contain decodeBase64');
  assert.ok(
    wasmJsSrc.includes("new URL('./klatt_lf_synth.wasm', import.meta.url)"),
    'dist/wasm.js must resolve ./klatt_lf_synth.wasm via import.meta.url'
  );

  const wasmMod = await import('../dist/wasm.js');
  assert.equal(wasmMod.isInitialized(), false);
  assert.throws(
    () => wasmMod.version(),
    /klatt-lf-synth\/wasm is not initialized/
  );
  assert.throws(
    () => wasmMod.speak('你好'),
    /klatt-lf-synth\/wasm is not initialized/
  );

  // Shared constants are accessible even before init()
  assert.deepEqual([...wasmMod.SUPPORTED_VOICES], [...SUPPORTED_VOICES]);
  assert.deepEqual([...wasmMod.SUPPORTED_LANGUAGES], [...SUPPORTED_LANGUAGES]);
  assert.deepEqual([...wasmMod.ALL_PHONETICS_LANGUAGES], [...ALL_PHONETICS_LANGUAGES]);
  assert.equal(wasmMod.MAX_SPEECH_DURATION_SEC, MAX_SPEECH_DURATION_SEC);
  assert.equal(wasmMod.MAX_SING_DURATION_SEC, MAX_SING_DURATION_SEC);
  assert.equal(wasmMod.MAX_SYNTH_DURATION_SEC, MAX_SYNTH_DURATION_SEC);
  assert.equal(wasmMod.VOICE_PRINT_BASE_SR, VOICE_PRINT_BASE_SR);
  assert.equal(wasmMod.VOICE_PRINT_RESIDUAL_LEN, VOICE_PRINT_RESIDUAL_LEN);
  assert.equal(wasmMod.VOICE_PRINT_FIR_TAPS, VOICE_PRINT_FIR_TAPS);
  assert.equal(wasmMod.VOICE_PRINT_GCI_PHASE, VOICE_PRINT_GCI_PHASE);

  // Initialize via raw bytes from disk
  const wasmBytes = readFileSync(wasmBinPath);
  await wasmMod.init(wasmBytes);
  assert.equal(wasmMod.isInitialized(), true);
  assert.equal(wasmMod.version(), version());
  assert.equal(wasmMod.version(), '0.7.4');
  assert.equal(wasmMod.isJpreprocessEnabled(), false);
  assert.equal(wasmMod.hasJapaneseDict(), false);

  // Exact bit-for-bit parity with dist/index.js on speech & singing
  const refSpeech = speak('你好世界，Hello world!', { voice: 'female', sampleRate: 24000, seed: 42 });
  const extSpeech = wasmMod.speak('你好世界，Hello world!', { voice: 'female', sampleRate: 24000, seed: 42 });
  assert.ok(extSpeech.pcm instanceof Float32Array);
  assert.equal(extSpeech.pcm.length, refSpeech.pcm.length);
  assert.deepEqual(extSpeech.pcm, refSpeech.pcm);

  const dsl = '@bpm 96 @lang en @style pop\nC4/1 Hello G4/1 world';
  const refSing = sing(dsl, { voice: 'female', sampleRate: 24000, seed: 7 });
  const extSing = wasmMod.sing(dsl, { voice: 'female', sampleRate: 24000, seed: 7 });
  assert.ok(extSing.pcm instanceof Float32Array);
  assert.equal(extSing.pcm.length, refSing.pcm.length);
  assert.deepEqual(extSing.pcm, refSing.pcm);

  // Also verify initSync({ module: bytes }) on a fresh ESM module instance
  const freshWasmMod = await import('../dist/wasm.js?initSyncCheck=1');
  assert.equal(freshWasmMod.isInitialized(), false);
  freshWasmMod.initSync({ module: wasmBytes });
  assert.equal(freshWasmMod.isInitialized(), true);
  assert.equal(freshWasmMod.version(), '0.7.4');
});

test('/browser-wasm external-WASM WebAudio runtime & async schedulers without touching dist/index.js', async () => {
  const browserWasmSrc = readFileSync(
    path.resolve(__dirname, '../dist/browser-wasm.js'),
    'utf8'
  );
  const browserRuntimeSrc = readFileSync(
    path.resolve(__dirname, '../dist/browser-runtime.js'),
    'utf8'
  );
  assert.ok(
    browserWasmSrc.includes("from './wasm.js'"),
    'dist/browser-wasm.js must import from ./wasm.js'
  );
  assert.ok(
    browserWasmSrc.includes("from './browser-runtime.js'"),
    'dist/browser-wasm.js must import from ./browser-runtime.js'
  );
  assert.ok(
    !browserWasmSrc.includes('./index.js'),
    'dist/browser-wasm.js must NEVER import ./index.js'
  );
  assert.ok(
    !browserRuntimeSrc.includes('./index.js'),
    'dist/browser-runtime.js must NEVER import ./index.js'
  );

  const browserWasmMod = await import('../dist/browser-wasm.js');
  const wasmBinPath = path.resolve(__dirname, '../dist/klatt_lf_synth.wasm');
  if (!browserWasmMod.isInitialized()) {
    await browserWasmMod.init(readFileSync(wasmBinPath));
  }
  assert.equal(browserWasmMod.isInitialized(), true);
  assert.equal(browserWasmMod.default, browserWasmMod.init);
  assert.equal(browserWasmMod.version(), '0.7.4');

  // Verify WebAudio exports exist & basic state controls work
  assert.equal(typeof browserWasmMod.playPcm, 'function');
  assert.equal(typeof browserWasmMod.stop, 'function');
  assert.equal(typeof browserWasmMod.isPlaying, 'function');
  assert.equal(typeof browserWasmMod.getPlayGeneration, 'function');
  assert.equal(typeof browserWasmMod.activateAudioRuntime, 'function');
  assert.equal(typeof browserWasmMod.disposeAudioRuntime, 'function');
  assert.equal(typeof browserWasmMod.disposeAudio, 'function');
  assert.equal(typeof browserWasmMod.synthesizeMultilingualAsync, 'function');
  assert.equal(typeof browserWasmMod.synthesizeIpaAsync, 'function');
  assert.equal(typeof browserWasmMod.singToWavAsync, 'function');
  assert.equal(typeof browserWasmMod.singEnsembleAsync, 'function');
  assert.equal(typeof browserWasmMod.singAutoDoubleTrackAsync, 'function');

  browserWasmMod.activateAudioRuntime();
  assert.equal(browserWasmMod.isPlaying(), false);
  const genBefore = browserWasmMod.getPlayGeneration();
  browserWasmMod.stop();
  assert.equal(browserWasmMod.getPlayGeneration(), genBefore + 1);

  // Verify async schedulers run cleanly through ./wasm.js
  const speechAsync = await browserWasmMod.synthesizeAsync('你好世界', {
    voice: 'female',
    sampleRate: 24000,
  });
  assert.ok(speechAsync.pcm instanceof Float32Array);
  assert.equal(speechAsync.meta.lang, 'zh');
  assert.ok(computeRms(speechAsync.pcm) > 0.02);

  const singAsyncRes = await browserWasmMod.singAsync(
    '@bpm 96 @lang en @style pop\nC4/1 Hello G4/1 world',
    { voice: 'female', sampleRate: 24000 }
  );
  assert.ok(singAsyncRes.pcm instanceof Float32Array);
  assert.ok(computeRms(singAsyncRes.pcm) > 0.015);

  const adtRes = await browserWasmMod.singAutoDoubleTrackAsync(
    '@bpm 96 @lang en @style pop\nC4/1 Hello G4/1 world',
    { voice: 'female', sampleRate: 24000 },
    { copies: 1 }
  );
  assert.ok(adtRes.pcmLeft instanceof Float32Array);
  assert.ok(adtRes.pcmRight instanceof Float32Array);
});

test('WASM FFI hardening: allocation bounds prevent traps and keep module reusable', () => {
  const sparsePcm = [];
  sparsePcm.length = 1_000_000_000;

  const hugeArrayLike = { length: 1_000_000_000 };
  const fractionalArrayLike = { length: 1.5 };
  const negativeArrayLike = { length: -1 };
  const infiniteArrayLike = { length: Infinity };

  const smallPcm = new Float32Array([0.0, 0.25, -0.25, 0.0]);

  // encodeWav rejects sparse arrays and huge/invalid array-like objects
  for (const badBuf of [
    sparsePcm,
    hugeArrayLike,
    fractionalArrayLike,
    negativeArrayLike,
    infiniteArrayLike,
  ]) {
    assert.throws(() => encodeWav(badBuf, 24000), RangeError);
  }

  // encodeWavStereo rejects sparse arrays and huge/invalid array-like objects on either channel
  for (const badBuf of [sparsePcm, hugeArrayLike, fractionalArrayLike, negativeArrayLike]) {
    assert.throws(() => encodeWavStereo(badBuf, smallPcm, 24000), RangeError);
    assert.throws(() => encodeWavStereo(smallPcm, badBuf, 24000), RangeError);
  }

  // extractVoicePrint rejects sparse arrays and huge/invalid array-like objects
  for (const badBuf of [sparsePcm, hugeArrayLike, fractionalArrayLike, negativeArrayLike]) {
    assert.throws(() => extractVoicePrint(badBuf, 24000), RangeError);
  }

  // singEnsemble rejects sparse/oversized parts arrays
  const sparseParts = [];
  sparseParts.length = 1_000_000_000;
  assert.throws(() => singEnsemble(sparseParts), RangeError);

  const oversizedParts = [];
  oversizedParts.length = 1000;
  assert.throws(() => singEnsemble(oversizedParts), RangeError);

  // Float64Array and normal arrays still convert cleanly
  const f64Wav = encodeWav(new Float64Array([0.0, 0.1, -0.1, 0.0]), 24000);
  assertValidWavHeader(f64Wav, 24000, 16);
  const stereoWav = encodeWavStereo(smallPcm, smallPcm, null);
  assertValidWavHeader(stereoWav, 24000, 16);

  // Module must NOT be trapped/poisoned after adversarial calls
  const recovery = speak('Hello world', { voice: 'female', sampleRate: 24000 });
  assert.ok(recovery.pcm instanceof Float32Array);
  assert.ok(computeRms(recovery.pcm) > 0.02);
});

test('WASM FFI hardening: sampleRate validation, synthesizeFromPlan guards & VoicePrint validation', () => {
  const pcm = new Float32Array([0.0, 0.1, -0.1, 0.0]);
  const invalidSampleRates = [-1, -24000, 0, 0.4, NaN, Infinity, -Infinity, 0x1_0000_0000, 5e9, '24000'];

  for (const sr of invalidSampleRates) {
    assert.throws(() => encodeWav(pcm, sr), RangeError, `encodeWav(pcm, ${String(sr)}) must throw RangeError`);
    assert.throws(
      () => encodeWav(pcm, { sampleRate: sr }),
      RangeError,
      `encodeWav(pcm, { sampleRate: ${String(sr)} }) must throw RangeError`
    );
    assert.throws(
      () => encodeWavStereo(pcm, pcm, sr),
      RangeError,
      `encodeWavStereo(pcm, pcm, ${String(sr)}) must throw RangeError`
    );
    assert.throws(
      () => extractVoicePrint(pcm, sr),
      RangeError,
      `extractVoicePrint(pcm, ${String(sr)}) must throw RangeError`
    );
  }

  // synthesizeFromPlan rejects null, undefined, primitives, and arrays
  for (const badPlan of [null, undefined, 42, 'plan', []]) {
    assert.throws(
      () => synthesizeFromPlan(badPlan),
      /SynthesisPlan/i,
      `synthesizeFromPlan(${String(badPlan)}) must throw`
    );
  }

  // Valid compiled plan still synthesizes cleanly with optional options omitted
  const compiled = compileMultilingualUtterance('Hello', { lang: 'en', voice: 'female' });
  const fromPlan = synthesizeFromPlan(compiled.plan);
  assert.ok(fromPlan.pcm instanceof Float32Array);
  assert.ok(computeRms(fromPlan.pcm) > 0.02);

  // VoicePrint validation: reject empty, missing, wrong-length, invalid sampleRate, and non-finite fields
  const validVp = getStudioVoicePrint('female');
  const malformedVoicePrints = [
    {},
    { glottalResidual256: new Float32Array(256) },
    { cavityFir64: new Float32Array(64) },
    { glottalResidual256: new Float32Array(128), cavityFir64: new Float32Array(64) },
    { glottalResidual256: new Float32Array(256), cavityFir64: new Float32Array(32) },
    { ...validVp, sampleRate: -1 },
    { ...validVp, sampleRate: 0 },
    { ...validVp, sampleRate: NaN },
    { ...validVp, sampleRate: Infinity },
    { ...validVp, sampleRate: 5e9 },
    { ...validVp, sampleRate: null },
    { ...validVp, f0MedianHz: NaN },
    { ...validVp, f0MedianHz: Infinity },
    { ...validVp, residualMix: NaN },
    { ...validVp, cavityMix: -Infinity },
    { ...validVp, flutterCents: NaN },
    [],
  ];

  for (const badVp of malformedVoicePrints) {
    assert.throws(
      () => speak('Hello', { lang: 'en', voicePrint: badVp, sampleRate: 24000 }),
      /voicePrint/i
    );
  }

  // Preserve voicePrint: null, undefined, true, false semantics
  for (const vpSetting of [null, undefined, true, false]) {
    const res = speak('Hello', { lang: 'en', voicePrint: vpSetting, sampleRate: 24000 });
    assert.ok(res.pcm instanceof Float32Array);
    assert.ok(computeRms(res.pcm) > 0.02);
  }

  // voiceSlice rejects invalid sampleRate
  assert.throws(
    () => speak('Hello', { lang: 'en', voiceSlice: { pcm, sampleRate: 5e9 }, sampleRate: 24000 }),
    RangeError
  );
});

test('TypeScript-declared IPA enums, prosodyContext, and TSV tier aliases deserialize cleanly in WASM', () => {
  const prosodyContext = {
    isClauseInitial: true,
    isClauseFinal: false,
    declinationOffsetSt: -1.2,
    inQuestion: true,
    isWhQuestion: false,
  };

  for (const format of ['auto', 'ipa', 'xsampa']) {
    const sample = format === 'xsampa' ? 'p_h a_T_T t_h a_F' : '/sɪk5 fɐn55/';
    const compiled = compileIpaUtterance(sample, {
      format,
      prosodyContext,
    });
    assert.equal(compiled.meta.lang, 'ipa');
    assert.ok(compiled.plan.knots.length > 0);

    const synth = synthesizeIpa(sample, {
      format,
      prosodyContext,
      sampleRate: 24000,
    });
    assert.ok(synth.pcm instanceof Float32Array && synth.pcm.length > 0);

    const multi = compileMultilingualUtterance(sample, {
      lang: 'ipa',
      format,
      prosodyContext,
    });
    assert.equal(multi.meta.lang, 'ipa');
    assert.ok(multi.plan.knots.length > 0);
  }

  for (const toneDiacriticMode of ['ipa', 'pinyin']) {
    const compiled = compileIpaUtterance('/ma55/', { toneDiacriticMode });
    assert.ok(compiled.plan.knots.length > 0);
  }

  for (const toneNumberMode of ['chao', 'mandarin']) {
    const compiled = compileIpaUtterance('/ma55/', { toneNumberMode });
    assert.ok(compiled.plan.knots.length > 0);
  }

  for (const concaveCircumflexMode of ['sinological', 'strict-ipa', 'strict_ipa']) {
    const ipaCompiled = compileIpaUtterance('/mâ/', {
      format: 'auto',
      concaveCircumflexMode,
      prosodyContext,
    });
    assert.ok(ipaCompiled.plan.knots.length > 0);

    const multiCompiled = compileMultilingualUtterance('/mâ/', {
      lang: 'ipa',
      format: 'auto',
      concaveCircumflexMode,
      prosodyContext,
    });
    assert.ok(multiCompiled.plan.knots.length > 0);
  }

  for (const sandhiMode of ['none', 'auto']) {
    const ipaCompiled = compileIpaUtterance('/ni214 xau214/', {
      format: 'auto',
      sandhiMode,
      prosodyContext,
    });
    assert.ok(ipaCompiled.plan.knots.length > 0);

    const multiSynth = synthesize('/ni214 xau214/', {
      lang: 'ipa',
      format: 'auto',
      sandhiMode,
      prosodyContext,
      sampleRate: 24000,
    });
    assert.ok(multiSynth.pcm instanceof Float32Array && multiSynth.pcm.length > 0);
  }

  // Formerly-mismatched enum values must fail serde-wasm-bindgen deserialization
  for (const badConcave of ['auto', 'dipping', 'rising_falling']) {
    assert.throws(() => compileIpaUtterance('/mâ/', { concaveCircumflexMode: badConcave }));
  }
  assert.throws(() => compileIpaUtterance('/ni214 xau214/', { sandhiMode: 'explicit' }));

  // All 6 documented TsvExportOptions.tier aliases
  const baseWav = synthesizeIpaToWav('/sɪk5 fɐn55/', {
    format: 'auto',
    sampleRate: 24000,
    tsvOptions: { tier: 'syllables' },
  });
  assert.ok(baseWav.tsv.trim().length > 0);

  const unitsTsv = groundTruthToTsv(baseWav.groundTruth, { tier: 'units' });
  const phonesTsv = groundTruthToTsv(baseWav.groundTruth, { tier: 'phones' });
  assert.ok(unitsTsv.trim().length > 0);
  assert.ok(phonesTsv.trim().length > 0);

  for (const tier of ['units', 'syllables', 'notes', 'moras', 'words']) {
    const tsv = groundTruthToTsv(baseWav.groundTruth, { tier });
    assert.equal(tsv, unitsTsv, `Expected TSV tier '${tier}' to match 'units'`);
  }
});

test('shared browser audio runtime: re-entrancy, closing recovery, close() rejection, timer cleanup & cross-entry coordination', async () => {
  const browserMod = await import('../dist/browser.js');
  const browserWasmMod = await import('../dist/browser-wasm.js');

  // Both entry points must share one unified WebAudio playback controller
  assert.equal(browserMod.playPcm, browserWasmMod.playPcm);
  assert.equal(browserMod.stop, browserWasmMod.stop);
  assert.equal(browserMod.isPlaying, browserWasmMod.isPlaying);
  assert.equal(browserMod.getPlayGeneration, browserWasmMod.getPlayGeneration);
  assert.equal(browserMod.activateAudioRuntime, browserWasmMod.activateAudioRuntime);
  assert.equal(browserMod.disposeAudioRuntime, browserWasmMod.disposeAudioRuntime);

  const prevAudioContext = globalThis.AudioContext;
  const prevSetTimeout = globalThis.setTimeout;
  const prevClearTimeout = globalThis.clearTimeout;
  const samplePcm = new Float32Array([0.1, -0.1, 0.2, -0.2]);

  const contexts = [];
  const createdSources = [];
  const createdGains = [];
  let rejectNextClose = false;

  class LifecycleMockAudioContext {
    constructor() {
      this.state = 'running';
      this.currentTime = 2.0;
      this.destination = { id: 'dest' };
      this.closeCalls = 0;
      contexts.push(this);
    }
    async resume() {
      this.state = 'running';
    }
    close() {
      this.closeCalls++;
      if (rejectNextClose) {
        rejectNextClose = false;
        return Promise.reject(new Error('Simulated AudioContext.close() failure'));
      }
      this.state = 'closed';
      return Promise.resolve();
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

  globalThis.AudioContext = LifecycleMockAudioContext;
  const unhandledRejections = [];
  const onUnhandledRejection = (reason) => {
    unhandledRejections.push(reason);
  };
  process.on('unhandledRejection', onUnhandledRejection);

  try {
    browserMod.activateAudioRuntime();

    // 1) Cross-entry coordination: start via /browser, observe & stop via /browser-wasm
    const pCross = browserMod.playPcm(samplePcm, 24000);
    assert.equal(browserWasmMod.isPlaying(), true);
    const genDuringCross = browserMod.getPlayGeneration();
    assert.equal(browserWasmMod.getPlayGeneration(), genDuringCross);
    browserWasmMod.stop();
    assert.equal(await pCross, false);
    assert.equal(browserMod.isPlaying(), false);
    assert.equal(browserWasmMod.isPlaying(), false);
    createdSources[createdSources.length - 1].onended?.();

    // 2) Re-entrant onStateChange(true) calling stop()
    const stopStates = [];
    const srcIdxBeforeStop = createdSources.length;
    const pReentrantStop = browserMod.playPcm(samplePcm, 24000, (playing) => {
      stopStates.push(playing);
      if (playing) {
        browserMod.stop();
      }
    });
    assert.equal(await pReentrantStop, false);
    assert.equal(createdSources[srcIdxBeforeStop].startedAt, null, 'stopped source must never call start(0)');
    assert.equal(browserMod.isPlaying(), false);
    assert.deepEqual(stopStates, [true, false]);
    createdSources[srcIdxBeforeStop].onended?.();

    // 3) Re-entrant onStateChange(true) calling disposeAudioRuntime()
    const disposeStates = [];
    const srcIdxBeforeDispose = createdSources.length;
    const pReentrantDispose = browserMod.playPcm(samplePcm, 24000, (playing) => {
      disposeStates.push(playing);
      if (playing) {
        browserMod.disposeAudioRuntime();
      }
    });
    assert.equal(await pReentrantDispose, false);
    assert.equal(createdSources[srcIdxBeforeDispose].startedAt, null, 'disposed source must never call start(0)');
    assert.equal(browserMod.isPlaying(), false);
    assert.deepEqual(disposeStates, [true, false]);
    browserMod.activateAudioRuntime();

    // 4) Re-entrant onStateChange(true) calling nested playPcm()
    const outerStates = [];
    const innerStates = [];
    let pInner = null;
    const srcIdxBeforeNested = createdSources.length;
    const pOuter = browserMod.playPcm(samplePcm, 24000, (playing) => {
      outerStates.push(playing);
      if (playing) {
        pInner = browserMod.playPcm(samplePcm, 24000, (s) => innerStates.push(s));
      }
    });
    assert.equal(await pOuter, false);
    assert.ok(pInner !== null);
    assert.equal(
      createdSources[srcIdxBeforeNested].startedAt,
      null,
      'superseded outer source must never call start(0)'
    );
    const innerSource = createdSources[srcIdxBeforeNested + 1];
    assert.equal(innerSource.startedAt, 0, 'inner nested source must call start(0)');
    assert.equal(browserMod.isPlaying(), true);
    assert.deepEqual(outerStates, [true, false]);
    assert.deepEqual(innerStates, [true]);
    innerSource.onended();
    assert.equal(await pInner, true);
    assert.equal(browserMod.isPlaying(), false);
    assert.deepEqual(innerStates, [true, false]);

    // 5) Rejecting AudioContext.close() inside disposeAudioRuntime() produces zero unhandled rejections
    const pBeforeRejectClose = browserMod.playPcm(samplePcm, 24000);
    rejectNextClose = true;
    const ctxBeforeRejectClose = contexts[contexts.length - 1];
    browserMod.disposeAudioRuntime();
    assert.equal(await pBeforeRejectClose, false);
    assert.equal(ctxBeforeRejectClose.closeCalls, 1);
    await new Promise((resolve) => prevSetTimeout(resolve, 15));
    assert.equal(unhandledRejections.length, 0, 'rejecting close() must not cause unhandledRejection');
    browserMod.activateAudioRuntime();

    // 6) state === 'closing' recovery: cleanup skips ramp, dispose skips close(), getAudioContext allocates a fresh context
    const pClosing = browserMod.playPcm(samplePcm, 24000);
    const closingCtx = contexts[contexts.length - 1];
    const closingGain = createdGains[createdGains.length - 1];
    const contextsBeforeRecovery = contexts.length;
    closingCtx.state = 'closing';

    browserMod.stop();
    assert.equal(await pClosing, false);
    assert.equal(closingGain.ramps.length, 0, 'cleanupCurrentNodes must not ramp on a closing context');

    const pRecovered = browserMod.playPcm(samplePcm, 24000);
    assert.equal(
      contexts.length,
      contextsBeforeRecovery + 1,
      'getAudioContext must allocate a fresh AudioContext when previous state is closing'
    );
    const recoveredCtx = contexts[contexts.length - 1];
    assert.notEqual(recoveredCtx, closingCtx);
    createdSources[createdSources.length - 1].onended();
    assert.equal(await pRecovered, true);

    // disposeAudioRuntime skips close() when context is already 'closing'
    recoveredCtx.state = 'closing';
    const closeCallsBeforeDispose = recoveredCtx.closeCalls;
    browserMod.disposeAudioRuntime();
    assert.equal(recoveredCtx.closeCalls, closeCallsBeforeDispose);
    browserMod.activateAudioRuntime();

    // 7) Firing prevSource.onended before 25 ms clears the fallback setTimeout handle
    const scheduled25ms = [];
    const clearedHandles = [];
    globalThis.setTimeout = (fn, delay, ...rest) => {
      const handle = prevSetTimeout(fn, delay, ...rest);
      if (delay === 25) {
        scheduled25ms.push(handle);
      }
      return handle;
    };
    globalThis.clearTimeout = (handle) => {
      clearedHandles.push(handle);
      return prevClearTimeout(handle);
    };

    try {
      const pTimer = browserMod.playPcm(samplePcm, 24000);
      const timerSource = createdSources[createdSources.length - 1];
      const timerGain = createdGains[createdGains.length - 1];
      browserMod.stop();
      assert.equal(await pTimer, false);
      assert.equal(scheduled25ms.length, 1, 'stop() fade-out must schedule one 25 ms fallback timer');
      assert.equal(typeof timerSource.onended, 'function');

      // Fire onended before 25 ms elapses
      timerSource.onended();
      assert.ok(
        clearedHandles.includes(scheduled25ms[0]),
        'finalizeDisconnect must call clearTimeout on the 25 ms fallback timer'
      );
      assert.equal(timerSource.disconnected, true);
      assert.equal(timerGain.disconnected, true);
    } finally {
      globalThis.setTimeout = prevSetTimeout;
      globalThis.clearTimeout = prevClearTimeout;
    }
  } finally {
    process.off('unhandledRejection', onUnhandledRejection);
    browserMod.disposeAudioRuntime();
    browserMod.activateAudioRuntime();
    globalThis.setTimeout = prevSetTimeout;
    globalThis.clearTimeout = prevClearTimeout;
    if (prevAudioContext === undefined) {
      delete globalThis.AudioContext;
    } else {
      globalThis.AudioContext = prevAudioContext;
    }
  }
});

test('dist/index.js releases WASM_B64 after ensureInit() / init() succeeds and retains it on failure for retry', async () => {
  const indexJsPath = path.resolve(__dirname, '../dist/index.js');
  const indexJsSrc = readFileSync(indexJsPath, 'utf8');

  assert.ok(indexJsSrc.includes('let WASM_B64 = '), 'dist/index.js must declare let WASM_B64');
  assert.ok(!indexJsSrc.includes('const WASM_B64 = '), 'dist/index.js must not declare const WASM_B64');
  assert.ok(indexJsSrc.includes("WASM_B64 = '';"), 'dist/index.js must clear WASM_B64 after instantiation');

  const tmpDir = mkdtempSync(path.join(os.tmpdir(), 'klatt-wasm-b64-test-'));
  try {
    const instrumentedPath = path.join(tmpDir, 'index-instrumented.mjs');
    writeFileSync(
      instrumentedPath,
      `${indexJsSrc}\nexport function __getWasmB64ForTest() { return WASM_B64; }\n`,
      'utf8'
    );

    // 1) Synchronous ensureInit(): retain WASM_B64 if instantiation throws, clear after retry succeeds
    const syncMod = await import(`${pathToFileURL(instrumentedPath).href}?case=sync`);
    assert.ok(syncMod.__getWasmB64ForTest().length > 1000, 'WASM_B64 must be populated before init');

    const OrigWasmModule = WebAssembly.Module;
    let shouldFailOnce = true;
    WebAssembly.Module = function FailingModuleOnce(...args) {
      if (shouldFailOnce) {
        shouldFailOnce = false;
        throw new Error('Simulated WebAssembly.Module failure');
      }
      return new OrigWasmModule(...args);
    };
    try {
      assert.throws(() => syncMod.ensureInit(), /Simulated WebAssembly\.Module failure/);
      assert.ok(
        syncMod.__getWasmB64ForTest().length > 1000,
        'WASM_B64 must remain intact when instantiation throws so callers can retry'
      );
    } finally {
      WebAssembly.Module = OrigWasmModule;
    }

    syncMod.ensureInit();
    assert.equal(syncMod.__getWasmB64ForTest(), '', 'WASM_B64 must be cleared after ensureInit() succeeds');
    assert.equal(syncMod.version(), '0.7.4');

    // 2) Async init() (__wbg_init): clears WASM_B64 after instantiation succeeds
    const asyncMod = await import(`${pathToFileURL(instrumentedPath).href}?case=async`);
    assert.ok(asyncMod.__getWasmB64ForTest().length > 1000);
    await asyncMod.init();
    assert.equal(asyncMod.__getWasmB64ForTest(), '', 'WASM_B64 must be cleared after init() succeeds');
    assert.equal(asyncMod.version(), '0.7.4');
  } finally {
    rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('canonical-exports.json parity across index.js, wasm.js, browser.js, and browser-wasm.js', async () => {
  const manifestPath = path.resolve(__dirname, '../../../canonical-exports.json');
  assert.ok(existsSync(manifestPath), `Missing canonical export manifest at ${manifestPath}`);
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));

  const indexMod = await import('../dist/index.js');
  const wasmMod = await import('../dist/wasm.js');
  const browserMod = await import('../dist/browser.js');
  const browserWasmMod = await import('../dist/browser-wasm.js');

  for (const [label, mod] of [
    ['dist/index.js', indexMod],
    ['dist/wasm.js', wasmMod],
  ]) {
    const missingFuncs = manifest.functions
      .map((entry) => entry.wasm)
      .filter((name) => typeof mod[name] !== 'function');
    assert.deepEqual(missingFuncs, [], `${label} missing canonical functions: ${missingFuncs}`);

    for (const c of manifest.constants) {
      assert.ok(c.name in mod, `${label} missing canonical constant: ${c.name}`);
      if (c.type === 'sequence') {
        assert.ok(Object.isFrozen(mod[c.name]), `${label}.${c.name} must be frozen`);
        assert.deepEqual([...mod[c.name]], c.value, `${label}.${c.name} value mismatch`);
      } else {
        assert.equal(mod[c.name], c.value, `${label}.${c.name} value mismatch`);
      }
    }
  }

  for (const [label, mod] of [
    ['dist/browser.js', browserMod],
    ['dist/browser-wasm.js', browserWasmMod],
  ]) {
    const missingBrowser = manifest.browser.filter((name) => typeof mod[name] !== 'function');
    assert.deepEqual(missingBrowser, [], `${label} missing browser exports: ${missingBrowser}`);
  }

  // Ensure browser-wasm.js never imports Base64-inlined dist/index.js
  const browserWasmSrc = readFileSync(path.resolve(__dirname, '../dist/browser-wasm.js'), 'utf8');
  assert.ok(
    !browserWasmSrc.includes('./index.js'),
    'dist/browser-wasm.js must remain isolated from Base64-inlined dist/index.js'
  );
});

test('browser async speech (speakAsync, synthesizeToWavAsync) and stereo WebAudio playback', async () => {
  const browserMod = await import('../dist/browser.js');
  const browserWasmMod = await import('../dist/browser-wasm.js');

  // Shared stereo playback reference across /browser and /browser-wasm
  assert.equal(browserMod.playStereoPcm, browserWasmMod.playStereoPcm);

  // 1) speakAsync & synthesizeToWavAsync on /browser
  const speechRes = await browserMod.speakAsync('Hello world', { lang: 'en', sampleRate: 24000 });
  assert.ok(speechRes.pcm instanceof Float32Array && speechRes.pcm.length > 0);
  assert.equal(speechRes.sampleRate, 24000);

  const wavRes = await browserMod.synthesizeToWavAsync('你好世界', {
    lang: 'zh',
    sampleRate: 24000,
    bitDepth: 16,
  });
  assert.ok(wavRes.pcm instanceof Float32Array && wavRes.pcm.length > 0);
  assertValidWavHeader(wavRes.wav, 24000, 16);
  assert.ok(wavRes.textGrid.includes('Object class = "TextGrid"'));
  assert.ok(wavRes.tsv.trim().length > 0);

  // 2) speakAsync & synthesizeToWavAsync on /browser-wasm (initialized with external .wasm)
  const wasmBytes = readFileSync(path.resolve(__dirname, '../dist/klatt_lf_synth.wasm'));
  browserWasmMod.initSync({ module: wasmBytes });

  const wasmSpeechRes = await browserWasmMod.speakAsync('Hello world', {
    lang: 'en',
    sampleRate: 24000,
  });
  assert.ok(wasmSpeechRes.pcm instanceof Float32Array && wasmSpeechRes.pcm.length > 0);

  const wasmWavRes = await browserWasmMod.synthesizeToWavAsync('你好世界', {
    lang: 'zh',
    sampleRate: 24000,
    bitDepth: 16,
  });
  assertValidWavHeader(wasmWavRes.wav, 24000, 16);

  // 3) Stereo WebAudio playback: 2-channel AudioBuffer, channel data, stop(), playGen, disposeAudioRuntime()
  const prevAudioContext = globalThis.AudioContext;
  const createdBuffers = [];
  const createdSources = [];

  class StereoMockAudioContext {
    constructor() {
      this.state = 'running';
      this.currentTime = 1.0;
      this.destination = { id: 'dest' };
    }
    async resume() {
      this.state = 'running';
    }
    close() {
      this.state = 'closed';
      return Promise.resolve();
    }
    createBuffer(channels, length, sampleRate) {
      const channelData = Array.from({ length: channels }, () => new Float32Array(length));
      const buf = {
        numberOfChannels: channels,
        length,
        sampleRate,
        channelData,
        getChannelData(ch) {
          return channelData[ch];
        },
      };
      createdBuffers.push(buf);
      return buf;
    }
    createBufferSource() {
      const src = {
        buffer: null,
        onended: null,
        startedAt: null,
        stoppedAt: null,
        connect() {},
        disconnect() {},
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
      return {
        gain: {
          value: 1,
          cancelScheduledValues() {},
          setValueAtTime() {},
          linearRampToValueAtTime() {},
        },
        connect() {},
        disconnect() {},
      };
    }
  }

  globalThis.AudioContext = StereoMockAudioContext;

  try {
    browserMod.activateAudioRuntime();

    const left = new Float32Array([0.25, -0.25, 0.5, -0.5]);
    const right = new Float32Array([-0.1, 0.2, -0.3, 0.4]);

    // playStereoPcm allocates a 2-channel AudioBuffer and copies L/R channels accurately
    const genBefore = browserMod.getPlayGeneration();
    const states = [];
    const pStereo = browserMod.playStereoPcm(left, right, 24000, (s) => states.push(s));
    assert.equal(browserMod.isPlaying(), true);
    assert.equal(browserMod.getPlayGeneration(), genBefore + 1);

    const stereoBuf = createdBuffers[createdBuffers.length - 1];
    assert.equal(stereoBuf.numberOfChannels, 2);
    assert.equal(stereoBuf.length, 4);
    assert.equal(stereoBuf.sampleRate, 24000);
    assert.deepEqual([...stereoBuf.getChannelData(0)], [...left]);
    assert.deepEqual([...stereoBuf.getChannelData(1)], [...right]);

    createdSources[createdSources.length - 1].onended();
    assert.equal(await pStereo, true);
    assert.equal(browserMod.isPlaying(), false);
    assert.deepEqual(states, [true, false]);

    // playPcm({ pcmLeft, pcmRight }) also allocates a 2-channel AudioBuffer and respects stop()
    const pObjStereo = browserMod.playPcm({ pcmLeft: left, pcmRight: right }, 24000);
    assert.equal(browserWasmMod.isPlaying(), true);
    assert.equal(createdBuffers[createdBuffers.length - 1].numberOfChannels, 2);
    browserWasmMod.stop();
    assert.equal(await pObjStereo, false);
    assert.equal(browserMod.isPlaying(), false);
    createdSources[createdSources.length - 1].onended?.();

    // Mono playPcm(Float32Array) remains 1-channel backwards compatible
    const pMono = browserMod.playPcm(left, 24000);
    assert.equal(createdBuffers[createdBuffers.length - 1].numberOfChannels, 1);
    createdSources[createdSources.length - 1].onended();
    assert.equal(await pMono, true);

    // Stereo playback respects disposeAudioRuntime()
    const pDispose = browserMod.playStereoPcm(left, right, 24000);
    assert.equal(browserMod.isPlaying(), true);
    browserMod.disposeAudioRuntime();
    assert.equal(await pDispose, false);
    assert.equal(browserMod.isPlaying(), false);
    assert.equal(await browserMod.playStereoPcm(left, right, 24000), false);
    browserMod.activateAudioRuntime();
  } finally {
    browserMod.disposeAudioRuntime();
    browserMod.activateAudioRuntime();
    if (prevAudioContext === undefined) {
      delete globalThis.AudioContext;
    } else {
      globalThis.AudioContext = prevAudioContext;
    }
  }
});

function makeMinimalSmfBytes(midiNote = 60, lyric = 'la') {
  const lyricBytes = Array.from(Buffer.from(lyric, 'utf8'));
  const trackBody = [
    // Set tempo = 500,000 us/beat (120 BPM)
    0x00, 0xff, 0x51, 0x03, 0x07, 0xa1, 0x20,
    // Lyric meta event
    0x00, 0xff, 0x05, lyricBytes.length, ...lyricBytes,
    // Note On (ch 0, vel 100)
    0x00, 0x90, midiNote & 0x7f, 100,
    // Delta 480 ticks (VLQ 0x83 0x60), Note Off
    0x83, 0x60, 0x80, midiNote & 0x7f, 0,
    // End of track
    0x00, 0xff, 0x2f, 0x00,
  ];
  const out = new Uint8Array(14 + 8 + trackBody.length);
  const view = new DataView(out.buffer);
  // MThd
  out.set([0x4d, 0x54, 0x68, 0x64], 0);
  view.setUint32(4, 6, false);
  view.setUint16(8, 0, false);
  view.setUint16(10, 1, false);
  view.setUint16(12, 480, false);
  // MTrk
  out.set([0x4d, 0x54, 0x72, 0x6b], 14);
  view.setUint32(18, trackBody.length, false);
  out.set(trackBody, 22);
  return out;
}

test('100% wasm-bindgen export coverage: profiles, presets, helpers, ensemble, ADT, MIDI, karaoke & lexicon', () => {
  // 1) Voice profiles & preset helpers
  const profiles = getVoiceProfiles();
  assert.ok(Array.isArray(profiles) && profiles.length === 6);
  const resolved = resolveVoiceProfile('female_warm');
  assert.ok(resolved && typeof resolved.f0Scale === 'number');

  const langPresets = getLanguagePresets('ja');
  assert.equal(langPresets.lang, 'ja');
  assert.ok(Array.isArray(langPresets.presets) && langPresets.presets.length > 0);
  assert.equal(extractPresetInput({ text: '你好', pinyin: 'ni3 hao3', lang: 'zh' }), 'ni3 hao3');
  assert.ok(extractPresetDisplaySub({ text: '你好', pinyin: 'ni3 hao3', lang: 'zh' }).includes('nǐ'));

  const groups = getSingingPresetGroups();
  assert.ok(Array.isArray(groups) && groups.length >= 1);
  const firstPresetId = getSingingPresets()[0].id;
  const byId = getSingingPresetById(firstPresetId);
  assert.equal(byId.id, firstPresetId);
  assert.equal(getSingingPresetById('__nonexistent_id__'), null);

  // 2) Language / IPA helpers
  assert.equal(normalizeLanguageCode('zh-CN'), 'zh');
  assert.equal(normalizeLanguageCode('en-US'), 'en');
  assert.equal(normalizeLanguageCode('unknown-lang'), null);
  const spans = segmentCodeSwitchedUtterance('我今天用 Rust 写代码，こんにちは！');
  assert.ok(Array.isArray(spans) && spans.length >= 3);
  assert.equal(isUniversalIpaString('/sɪk5 fɐn55/'), true);
  assert.equal(isUniversalIpaString('Hello world'), false);

  // 3) Singing pitch, compiler alias, language detect, MIDI import, ensemble, ADT & karaoke exporters
  assert.ok(Math.abs(midiToHz(69) - 440.0) < 1e-6);
  assert.ok(Math.abs(hzToMidi(440.0) - 69.0) < 1e-6);
  assert.ok(Math.abs(parsePitchStrToMidi('A4') - 69.0) < 1e-6);

  const dsl = '@bpm 100 @lang en @voice female\nC4/1 hello G4/1 world';
  const parsed = parseSingingDsl(dsl);
  const compiledAlias = compileSingingScore(parsed);
  assert.ok(compiledAlias.plan && compiledAlias.plan.knots.length > 0);
  assert.equal(detectSingingLanguage(dsl), 'en');
  assert.equal(detectSingingLanguage(parsed), 'en');
  assert.equal(detectSingingLanguage(parsed.notes), 'en');

  const smf = makeMinimalSmfBytes(60, 'la');
  const imported = importMidiVocal(smf);
  assert.ok(imported && Array.isArray(imported.notes) && imported.notes.length >= 1);

  const singRes = sing(dsl, { sampleRate: 24000 });
  const lrc = singingGroundTruthToLrc(singRes.groundTruth, { title: 'Test' });
  const ass = singingGroundTruthToAss(singRes.groundTruth, { title: 'Test' });
  assert.ok(lrc.includes('[00:'));
  assert.ok(ass.includes('[Script Info]') && ass.includes('Dialogue:'));

  const ens = singEnsemble(
    [
      { score: dsl, pan: -0.3, options: { voice: 'female', sampleRate: 24000 } },
      { score: dsl, pan: 0.3, options: { voice: 'female_warm', sampleRate: 24000 } },
    ],
    { sampleRate: 24000, includeStems: true }
  );
  assert.ok(ens.pcmLeft instanceof Float32Array && ens.pcmLeft.length > 1000);
  assert.ok(ens.pcmRight instanceof Float32Array && ens.pcmRight.length === ens.pcmLeft.length);
  assert.ok(ens.interleavedStereo instanceof Float32Array && ens.interleavedStereo.length === ens.pcmLeft.length * 2);
  assert.ok(Array.isArray(ens.stems) && ens.stems.length === 2);

  const adt = singAutoDoubleTrack(dsl, { voice: 'female', sampleRate: 24000 }, { copies: 1 });
  assert.ok(adt.pcmLeft instanceof Float32Array && computeRms(adt.pcmLeft) > 0.01);
  assert.ok(adt.pcmRight instanceof Float32Array && computeRms(adt.pcmRight) > 0.01);

  const stereoWav = encodeWavStereo(adt.pcmLeft, adt.pcmRight, 24000, { bitDepth: 16 });
  assertValidWavHeader(stereoWav, 24000, 16);

  // 4) Japanese lexicon & dictionary runtime controls
  clearJapaneseLexicon();
  assert.equal(hasJapaneseLexicon(), false);
  try {
    registerJapaneseLexicon({ 東京: 'とうきょう', 新語: { kana: 'しんご', accent: 1 } });
    assert.equal(hasJapaneseLexicon(), true);
    const jaRes = speak('東京と新語', { lang: 'ja', sampleRate: 24000 });
    assert.ok(jaRes.pcm instanceof Float32Array && computeRms(jaRes.pcm) > 0.01);
  } finally {
    clearJapaneseLexicon();
    assert.equal(hasJapaneseLexicon(), false);
  }
  clearJapaneseDict();
});

test('WASM adversarial & invalid FFI inputs throw cleanly without trapping module', () => {
  assert.throws(() => decodeWav(new Uint8Array([1, 2, 3, 4])));
  assert.throws(() => importMidiVocal(new Uint8Array([1, 2, 3, 4])));
  assert.throws(() => parsePitchStrToMidi('NOT_A_PITCH_XYZ'));
  assert.throws(() => compileIpaUtterance(''));
  assert.throws(() => compileIpaUtterance('   '));
  assert.throws(() => groundTruthToTextGrid({ syllables: 'not-an-array' }));
  assert.throws(() => groundTruthToTsv({ syllables: 'not-an-array' }));
  assert.throws(() => singingGroundTruthToLrc({ syllables: 'not-an-array' }));
  assert.throws(() => singingGroundTruthToAss({ syllables: 'not-an-array' }));
  assert.throws(() => singEnsemble([]));
  assert.throws(() => registerJapaneseLexicon('not-an-object'));
  assert.throws(() => detectSingingLanguage(12345));

  // Verify WASM instance remains healthy after all adversarial calls
  const ok = speak('Recovery check', { lang: 'en', sampleRate: 24000 });
  assert.ok(ok.pcm instanceof Float32Array && computeRms(ok.pcm) > 0.02);
});

test('concurrent playPcm / playStereoPcm / stop races across async AudioContext.resume()', async () => {
  const browserMod = await import('../dist/browser.js');
  const prevAudioContext = globalThis.AudioContext;
  const samplePcm = new Float32Array([0.1, -0.1, 0.2, -0.2]);

  const resumeResolvers = [];
  const createdSources = [];

  class AsyncRaceMockAudioContext {
    constructor() {
      this.state = 'suspended';
      this.currentTime = 1.0;
      this.destination = { id: 'dest' };
    }
    resume() {
      return new Promise((resolve) => {
        resumeResolvers.push(() => {
          this.state = 'running';
          resolve();
        });
      });
    }
    close() {
      this.state = 'closed';
      return Promise.resolve();
    }
    createBuffer(channels, length, sampleRate) {
      const data = Array.from({ length: channels }, () => new Float32Array(length));
      return {
        numberOfChannels: channels,
        length,
        sampleRate,
        getChannelData: (ch) => data[ch],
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
      return {
        disconnected: false,
        gain: {
          value: 1,
          cancelScheduledValues() {},
          setValueAtTime() {},
          linearRampToValueAtTime() {},
        },
        connect() {},
        disconnect() {
          this.disconnected = true;
        },
      };
    }
  }

  globalThis.AudioContext = AsyncRaceMockAudioContext;
  try {
    browserMod.activateAudioRuntime();

    // Race 1: Two concurrent playPcm() calls while ctx.resume() is pending
    const statesA = [];
    const statesB = [];
    const pA = browserMod.playPcm(samplePcm, 24000, (s) => statesA.push(s));
    const pB = browserMod.playPcm(samplePcm, 24000, (s) => statesB.push(s));
    assert.equal(resumeResolvers.length, 2);

    // Resolve both resumes (A first, then B); A's generation is stale so only B should start
    resumeResolvers.shift()();
    resumeResolvers.shift()();
    await Promise.resolve();
    await Promise.resolve();

    assert.equal(await pA, false, 'superseded playPcm A must resolve false');
    assert.deepEqual(statesA, [false]);
    assert.equal(createdSources.length, 1, 'only winning playPcm B may allocate/start a BufferSource');
    assert.equal(createdSources[0].startedAt, 0);
    assert.equal(browserMod.isPlaying(), true);
    assert.deepEqual(statesB, [true]);

    createdSources[0].onended();
    assert.equal(await pB, true);
    assert.equal(browserMod.isPlaying(), false);
    assert.deepEqual(statesB, [true, false]);

    // Race 2: stop() called while ctx.resume() is pending on a freshly recreated suspended context
    browserMod.disposeAudioRuntime();
    browserMod.activateAudioRuntime();
    const statesC = [];
    const srcCountBeforeC = createdSources.length;
    const pC = browserMod.playPcm(samplePcm, 24000, (s) => statesC.push(s));
    browserMod.stop();
    assert.equal(resumeResolvers.length, 1);
    resumeResolvers.shift()();
    assert.equal(await pC, false, 'playPcm interrupted by stop() during resume must resolve false');
    assert.equal(createdSources.length, srcCountBeforeC, 'aborted playPcm must not allocate a BufferSource');
    assert.equal(browserMod.isPlaying(), false);
    assert.deepEqual(statesC, [false]);

    // Race 3: Rapid burst of playPcm / playStereoPcm / stop + stale onended firing late
    const p1 = browserMod.playPcm(samplePcm, 24000);
    const src1 = createdSources[createdSources.length - 1];
    const p2 = browserMod.playStereoPcm(samplePcm, samplePcm, 24000);
    const src2 = createdSources[createdSources.length - 1];
    assert.equal(await p1, false);
    assert.equal(browserMod.isPlaying(), true);

    // Stale onended from src1 must NOT interrupt active src2
    src1.onended?.();
    assert.equal(browserMod.isPlaying(), true);

    src2.onended();
    assert.equal(await p2, true);
    assert.equal(browserMod.isPlaying(), false);
  } finally {
    browserMod.disposeAudioRuntime();
    browserMod.activateAudioRuntime();
    if (prevAudioContext === undefined) {
      delete globalThis.AudioContext;
    } else {
      globalThis.AudioContext = prevAudioContext;
    }
  }
});

test('ja-jpreprocess WASM runtime synthesis & dictionary loader validation in Node', async (t) => {
  const jprepDistDir = process.env.KLATT_WASM_JPREPROCESS_DIST;
  if (!jprepDistDir) {
    t.skip('Set KLATT_WASM_JPREPROCESS_DIST to run the ja-jpreprocess WASM runtime test');
    return;
  }

  const indexUrl = pathToFileURL(path.resolve(jprepDistDir, 'index.js')).href;
  const wasmUrl = pathToFileURL(path.resolve(jprepDistDir, 'wasm.js')).href;
  const wasmBinPath = path.resolve(jprepDistDir, 'klatt_lf_synth.wasm');

  const jpMod = await import(`${indexUrl}?jpreprocess=1`);
  assert.equal(jpMod.isJpreprocessEnabled(), true, 'ja-jpreprocess build must report isJpreprocessEnabled() === true');
  assert.equal(jpMod.hasJapaneseDict(), false, 'no dictionary loaded before initJapaneseDictionary()');

  // With ja-jpreprocess enabled, invalid buffers must reach the real KJPD/tar loader (not feature-disabled error)
  assert.throws(
    () => jpMod.initJapaneseDictionary(new Uint8Array([1, 2, 3, 4])),
    (err) => {
      const msg = String(err);
      assert.ok(!/feature disabled/i.test(msg), `Unexpected feature-disabled error: ${msg}`);
      assert.ok(/too small|KJPD|tar/i.test(msg), `Unexpected loader error: ${msg}`);
      return true;
    }
  );
  assert.throws(
    () => jpMod.loadJapaneseDictBytes(new Uint8Array([0x4b, 0x4a, 0x50, 0x44, 2, 0, 0, 0])),
    /Unsupported KJPD/i
  );

  jpMod.clearJapaneseDict();
  assert.equal(jpMod.hasJapaneseDict(), false);

  // Runtime Japanese synthesis with ja-jpreprocess WASM binary + custom lexicon
  jpMod.clearJapaneseLexicon();
  try {
    jpMod.registerJapaneseLexicon({ 東京: 'とうきょう', 新幹線: 'しんかんせん' });
    const res = jpMod.speak('東京へは新幹線で行きます。', { lang: 'ja', sampleRate: 24000 });
    assert.ok(res.pcm instanceof Float32Array && res.pcm.length > 4800);
    assert.equal(res.meta.lang, 'ja');
    assert.ok(computeRms(res.pcm) > 0.02);
  } finally {
    jpMod.clearJapaneseLexicon();
  }

  // Also verify external /wasm entry point of ja-jpreprocess build loads & runs cleanly
  const jpWasmMod = await import(`${wasmUrl}?jpreprocess=1`);
  await jpWasmMod.init(readFileSync(wasmBinPath));
  assert.equal(jpWasmMod.isJpreprocessEnabled(), true);
  const extRes = jpWasmMod.speak('こんにちは、世界。', { lang: 'ja', sampleRate: 24000 });
  assert.ok(extRes.pcm instanceof Float32Array && computeRms(extRes.pcm) > 0.02);
});
