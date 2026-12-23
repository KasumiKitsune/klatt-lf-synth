/**
 * Cross-target binding defaults parity tests for `klatt-lf-synth` (WASM).
 *
 * Verifies alignment with `klatt-core` and `klatt-py` v0.7.4:
 * 1. `encodeWav` defaults to 44100 Hz while `encodeWavStereo` remains 24000 Hz.
 * 2. `{ noiseFloorDb: null }` clears style/score noise floors unless `clearNoiseFloor: false`.
 * 3. `getPresets()` returns the default `'zh'` pack, while `'all'` and `'*'` return the 4-language map.
 * 4. `compileIpaUtterance` throws on empty or non-syllabic IPA input.
 */

import assert from 'node:assert/strict';
import test from 'node:test';

import {
  compileIpaUtterance,
  compileSinging,
  decodeWav,
  encodeWav,
  encodeWavStereo,
  getPresets,
  speak,
  version,
} from '../dist/index.js';

test('v0.7.4 binding defaults parity: version, encodeWav, getPresets, noiseFloorDb, compileIpaUtterance', () => {
  assert.equal(version(), '0.7.4');

  // 1. Default encodeWav uses 44100 Hz matching default speak(); encodeWavStereo stays 24000 Hz
  const speech = speak('hello');
  assert.equal(speech.sampleRate, 44100);
  const wav = encodeWav(speech.pcm);
  const decoded = decodeWav(wav);
  assert.equal(decoded.sampleRate, 44100);
  assert.equal(decoded.pcm.length, speech.pcm.length);

  const stereoWav = encodeWavStereo(new Float32Array(128), new Float32Array(128));
  const stereoView = new DataView(stereoWav.buffer, stereoWav.byteOffset, stereoWav.byteLength);
  assert.equal(stereoView.getUint32(24, true), 24000);

  // 2. Singing explicit null noiseFloorDb clears noise floor; explicit clearNoiseFloor: false preserves it
  const score = {
    bpm: 100,
    lang: 'en',
    noiseFloorDb: -48.0,
    notes: [{ pitch: 'C4', beats: 1.0, lyric: 'la' }],
  };
  const kept = compileSinging(score);
  assert.equal(kept.plan.noiseFloorDb, -48.0);

  const cleared = compileSinging(score, { noiseFloorDb: null });
  assert.equal(cleared.plan.noiseFloorDb ?? null, null);

  const preserved = compileSinging(score, { noiseFloorDb: null, clearNoiseFloor: false });
  assert.equal(preserved.plan.noiseFloorDb, -48.0);

  // 3. getPresets() defaults to 'zh'; 'all' and '*' return all 4 languages
  const defaultPack = getPresets();
  assert.equal(defaultPack.lang, 'zh');
  assert.ok(Array.isArray(defaultPack.presets) && defaultPack.presets.length >= 1);

  const allPack = getPresets('all');
  assert.deepEqual(Object.keys(allPack).sort(), ['en', 'ipa', 'ja', 'ko', 'zh']);
  const starPack = getPresets('*');
  assert.deepEqual(Object.keys(starPack).sort(), ['en', 'ipa', 'ja', 'ko', 'zh']);

  // 4. compileIpaUtterance rejects empty and non-syllabic input with an Error
  assert.throws(() => compileIpaUtterance(''));
  assert.throws(() => compileIpaUtterance('   '));
  assert.throws(() => compileIpaUtterance('...'));
  assert.throws(() => compileIpaUtterance('//'));

  const validIpa = compileIpaUtterance('/tɕʰi˥˥/');
  assert.equal(validIpa.meta.lang, 'ipa');
  assert.ok(validIpa.plan.duration > 0);
});
