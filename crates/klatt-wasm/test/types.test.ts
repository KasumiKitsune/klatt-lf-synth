/**
 * Compile-time TypeScript declaration parity fixtures for `klatt-lf-synth`.
 * Verified via `tsc --noEmit -p crates/klatt-wasm/test/tsconfig.json`.
 */

import * as singleFile from '../dist/index.js';
import * as externalWasm from '../dist/wasm.js';
import * as browserEntry from '../dist/browser.js';
import * as browserWasmEntry from '../dist/browser-wasm.js';

import type {
  ConcaveCircumflexMode,
  IpaCompileOverrides,
  IpaInputFormat,
  IpaSandhiMode,
  MultilingualCompileOverrides,
  SpanProsodyContext,
  SynthesizeIpaOptions,
  SynthesizeIpaToWavOptions,
  SynthesizeOptions,
  SynthesizeToWavOptions,
  TsvExportOptions,
} from '../dist/index.js';

import type {
  ConcaveCircumflexMode as WasmConcaveCircumflexMode,
  InitInput,
  IpaCompileOverrides as WasmIpaCompileOverrides,
  IpaInputFormat as WasmIpaInputFormat,
  IpaSandhiMode as WasmIpaSandhiMode,
  MultilingualCompileOverrides as WasmMultilingualCompileOverrides,
  TsvExportOptions as WasmTsvExportOptions,
} from '../dist/wasm.js';

// 1. Valid IPA enum unions across both index.d.ts and wasm.d.ts
const validFormats: IpaInputFormat[] = ['auto', 'ipa', 'xsampa'];
const validWasmFormats: WasmIpaInputFormat[] = validFormats;

const validConcaveModes: ConcaveCircumflexMode[] = ['sinological', 'strict-ipa', 'strict_ipa'];
const validWasmConcaveModes: WasmConcaveCircumflexMode[] = validConcaveModes;

const validSandhiModes: IpaSandhiMode[] = ['none', 'auto'];
const validWasmSandhiModes: WasmIpaSandhiMode[] = validSandhiModes;

// 2. Reject formerly mismatched enum literals
// @ts-expect-error 'auto' is not a valid ConcaveCircumflexMode
const invalidConcaveAuto: ConcaveCircumflexMode = 'auto';
// @ts-expect-error 'dipping' is not a valid ConcaveCircumflexMode
const invalidConcaveDipping: ConcaveCircumflexMode = 'dipping';
// @ts-expect-error 'rising_falling' is not a valid ConcaveCircumflexMode
const invalidConcaveRisingFalling: ConcaveCircumflexMode = 'rising_falling';
// @ts-expect-error 'explicit' is not a valid IpaSandhiMode
const invalidSandhiExplicit: IpaSandhiMode = 'explicit';
// @ts-expect-error 'invalid' is not a valid IpaInputFormat
const invalidFormat: IpaInputFormat = 'invalid';

// 3. Valid prosodyContext on MultilingualCompileOverrides and IpaCompileOverrides
const prosodyCtx: SpanProsodyContext = {
  isClauseInitial: true,
  isClauseFinal: false,
  declinationOffsetSt: -1.5,
  inQuestion: true,
  isWhQuestion: false,
};

const multilingualOverrides: MultilingualCompileOverrides = {
  lang: 'ipa',
  format: 'auto',
  concaveCircumflexMode: 'strict-ipa',
  sandhiMode: 'auto',
  prosodyContext: prosodyCtx,
};
const wasmMultilingualOverrides: WasmMultilingualCompileOverrides = multilingualOverrides;

const ipaOverrides: IpaCompileOverrides = {
  format: 'auto',
  concaveCircumflexMode: 'strict_ipa',
  sandhiMode: 'none',
  prosodyContext: prosodyCtx,
};
const wasmIpaOverrides: WasmIpaCompileOverrides = ipaOverrides;

// 4. Valid TsvExportOptions.tier aliases
const validTiers: NonNullable<TsvExportOptions['tier']>[] = [
  'phones',
  'units',
  'syllables',
  'notes',
  'moras',
  'words',
];
const validWasmTiers: NonNullable<WasmTsvExportOptions['tier']>[] = validTiers;

const invalidTsvTier: TsvExportOptions = {
  // @ts-expect-error 'sentences' is not a valid TsvExportOptions.tier
  tier: 'sentences',
};

// 5. Verify entry-point functions & browser re-exports
function checkEntryPoints(initInput: InitInput): void {
  singleFile.ensureInit();
  void singleFile.init();
  singleFile.compileIpaUtterance('/sɪk5 fɐn55/', ipaOverrides);
  singleFile.compileMultilingualUtterance('/sɪk5 fɐn55/', multilingualOverrides);

  const synthOpts: SynthesizeOptions = { ...multilingualOverrides, sampleRate: 24000 };
  const synthWavOpts: SynthesizeToWavOptions = {
    ...synthOpts,
    tsvOptions: { tier: 'syllables', includeEmpty: false },
  };
  const ipaOpts: SynthesizeIpaOptions = { ...ipaOverrides, sampleRate: 24000 };
  const ipaWavOpts: SynthesizeIpaToWavOptions = {
    ...ipaOpts,
    tsvOptions: { tier: 'moras' },
  };

  const res = singleFile.synthesizeToWav('/sɪk5 fɐn55/', synthWavOpts);
  singleFile.groundTruthToTsv(res.groundTruth, { tier: 'words' });
  singleFile.synthesizeIpaToWav('/sɪk5 fɐn55/', ipaWavOpts);

  if (!externalWasm.isInitialized()) {
    void externalWasm.init(initInput);
  }
  externalWasm.compileIpaUtterance('/sɪk5 fɐn55/', wasmIpaOverrides);
  externalWasm.compileMultilingualUtterance('/sɪk5 fɐn55/', wasmMultilingualOverrides);

  void browserEntry.speakAsync('/sɪk5 fɐn55/', synthOpts);
  void browserEntry.synthesizeAsync('/sɪk5 fɐn55/', synthOpts);
  void browserEntry.synthesizeToWavAsync('/sɪk5 fɐn55/', synthWavOpts);
  void browserEntry.synthesizeIpaAsync('/sɪk5 fɐn55/', ipaOpts);
  void browserEntry.playStereoPcm(new Float32Array(4), new Float32Array(4), 24000);
  void browserEntry.playPcm({ pcmLeft: new Float32Array(4), pcmRight: new Float32Array(4) }, 24000);
  void browserWasmEntry.init(initInput);
  void browserWasmEntry.speakAsync('/sɪk5 fɐn55/', synthOpts);
  void browserWasmEntry.synthesizeAsync('/sɪk5 fɐn55/', synthOpts);
  void browserWasmEntry.synthesizeToWavAsync('/sɪk5 fɐn55/', synthWavOpts);
  void browserWasmEntry.synthesizeIpaAsync('/sɪk5 fɐn55/', ipaOpts);
  void browserWasmEntry.playStereoPcm(new Float32Array(4), new Float32Array(4), 24000);
  void browserWasmEntry.playPcm({ pcmLeft: new Float32Array(4), pcmRight: new Float32Array(4) }, 24000);

  // Silence unused variable warnings
  void validWasmFormats;
  void validWasmConcaveModes;
  void validWasmSandhiModes;
  void invalidConcaveAuto;
  void invalidConcaveDipping;
  void invalidConcaveRisingFalling;
  void invalidSandhiExplicit;
  void invalidFormat;
  void validWasmTiers;
  void invalidTsvTier;
}

void checkEntryPoints;
