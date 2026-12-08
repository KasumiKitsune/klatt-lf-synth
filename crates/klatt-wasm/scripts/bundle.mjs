#!/usr/bin/env node
/**
 * Build & bundle `klatt-wasm` into a zero-dependency single-file synchronous ESM package:
 *   1) `cargo build --profile wasm-release --target wasm32-unknown-unknown -p klatt-wasm`
 *   2) `wasm-bindgen --target web --out-dir <temp_dir> <wasm_path>`
 *   3) `wasm-opt -Oz --enable-bulk-memory --enable-reference-types --strip-debug <bg_wasm> -o dist/klatt_lf_synth.wasm`
 *   4) Inline Base64 `.wasm` + lazy synchronous `ensureInit()` (`initSync`) -> `dist/index.js`
 *   5) Copy TypeScript declarations `src/index.d.ts` -> `dist/index.d.ts`
 *   6) Sync `README.md` / `LICENSE` and run `npm pack --pack-destination <repo_root>/dist_npm`
 */

import { execFileSync } from 'node:child_process';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const CRATE_DIR = path.resolve(__dirname, '..');
const REPO_ROOT = path.resolve(CRATE_DIR, '../..');
const DIST_DIR = path.join(CRATE_DIR, 'dist');
const SRC_DTS_PATH = path.join(CRATE_DIR, 'src', 'index.d.ts');
const SRC_BROWSER_JS_PATH = path.join(CRATE_DIR, 'src', 'browser.js');
const SRC_BROWSER_DTS_PATH = path.join(CRATE_DIR, 'src', 'browser.d.ts');

function parseCliArgs(argv) {
  const out = {
    manifestPath: path.join(REPO_ROOT, 'Cargo.toml'),
    packageName: 'klatt-wasm',
    wasmStem: 'klatt_wasm',
    packDest: path.join(REPO_ROOT, 'dist_npm'),
    distDir: DIST_DIR,
    skipPack: false,
    cargoExtraArgs: [],
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--manifest-path' && argv[i + 1]) {
      out.manifestPath = path.resolve(argv[++i]);
    } else if (arg === '--pack-destination' && argv[i + 1]) {
      out.packDest = path.resolve(argv[++i]);
    } else if (arg === '--dist-dir' && argv[i + 1]) {
      out.distDir = path.resolve(argv[++i]);
    } else if (arg === '--no-pack') {
      out.skipPack = true;
    } else if (arg === '--offline') {
      out.cargoExtraArgs.push('--offline');
    }
  }
  return out;
}

function buildEnv() {
  const env = { ...process.env };
  const cargoBin = '/usr/local/cargo/bin';
  if (existsSync(cargoBin) && !(env.PATH || '').split(path.delimiter).includes(cargoBin)) {
    env.PATH = `${cargoBin}${path.delimiter}${env.PATH || ''}`;
  }
  if (!env.CARGO_TARGET_DIR) {
    env.CARGO_TARGET_DIR = path.join(os.homedir(), 'cargo_target_wasm');
  }
  return env;
}

function formatBytes(bytes) {
  return `${(bytes / 1024).toFixed(2)} KiB (${bytes.toLocaleString('en-US')} B)`;
}

function gzip9Size(buf) {
  return gzipSync(buf, { level: 9 }).byteLength;
}

function transformGlueToSyncSingleFileEsm(rawGlueJs, wasmBase64) {
  let code = rawGlueJs;

  // 1) Replace any external URL/fetch reference to `klatt_wasm_bg.wasm` inside `__wbg_init`
  //    so bundlers (Vite, Next.js, Webpack, Rollup, esbuild) never try to resolve external assets.
  code = code.replace(
    /if\s*\(\s*typeof\s+module_or_path\s*===\s*'undefined'\s*\)\s*\{\s*module_or_path\s*=\s*new\s+URL\([^)]+\);\s*\}/g,
    "if (typeof module_or_path === 'undefined') {\n        module_or_path = decodeBase64(WASM_B64);\n    }"
  );

  // 2) Automatically call `ensureInit();` on the first line of every exported WASM binding function
  //    (excluding `initSync` and `ensureInit`).
  code = code.replace(
    /export function ([A-Za-z0-9_]+)\(([^)]*)\)\s*\{/g,
    (match, fnName, params) => {
      if (fnName === 'initSync' || fnName === 'ensureInit') {
        return match;
      }
      return `export function ${fnName}(${params}) {\n    ensureInit();`;
    }
  );

  const headerBanner = [
    '/**',
    ' * klatt-lf-synth v0.6.8 — Single-File Zero-Dependency Synchronous WebAssembly Bundle',
    ' *',
    ' * Powered by unified pure-Rust klatt-core (4x-oversampled Fant LF glottal source,',
    ' * normal-form Klatt vocal tract, Mandarin/Japanese/English/Universal Tonal IPA frontends,',
    ' * physical Singing Voice Synthesis, and <5ms realtime VoicePrint acoustic inversion).',
    ' *',
    ' * Works out-of-the-box with synchronous imports in Node.js, Browsers, Vite, Next.js, Deno & Bun.',
    ' */',
  ].join('\n');

  const syncRuntimeBlock = `
const WASM_B64 = ${JSON.stringify(wasmBase64)};

function decodeBase64(b64) {
    if (typeof Buffer !== 'undefined' && typeof Buffer.from === 'function') {
        const buf = Buffer.from(b64, 'base64');
        return new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
    }
    const bin = atob(b64);
    const len = bin.length;
    const out = new Uint8Array(len);
    for (let i = 0; i < len; i++) {
        out[i] = bin.charCodeAt(i);
    }
    return out;
}

/**
 * Lazily compile & instantiate the embedded WebAssembly module synchronously on first call.
 * Safe and idempotent to call multiple times.
 */
export function ensureInit() {
    if (wasm === undefined) {
        initSync({ module: decodeBase64(WASM_B64) });
    }
    return wasm;
}

export { __wbg_init as init };

export const SUPPORTED_VOICES = Object.freeze([
    'female',
    'female_warm',
    'female_bright',
    'male',
    'male_bright',
    'male_deep',
]);

export const SUPPORTED_LANGUAGES = Object.freeze(['zh', 'ja', 'en']);
export const ALL_PHONETICS_LANGUAGES = Object.freeze(['zh', 'ja', 'en', 'ipa']);
export const MAX_SPEECH_DURATION_SEC = 600.0;
export const MAX_SING_DURATION_SEC = 600.0;
export const MAX_SYNTH_DURATION_SEC = 25.0;
export const VOICE_PRINT_BASE_SR = 24000;
export const VOICE_PRINT_RESIDUAL_LEN = 256;
export const VOICE_PRINT_FIR_TAPS = 64;
export const VOICE_PRINT_GCI_PHASE = 0.6;
`;

  return `${headerBanner}\n\n${code}\n${syncRuntimeBlock}`;
}

function main() {
  const args = parseCliArgs(process.argv.slice(2));
  const env = buildEnv();
  const targetDir = env.CARGO_TARGET_DIR;
  const distDir = args.distDir;

  console.log('[1/6] Building klatt-wasm (wasm32-unknown-unknown, profile=wasm-release)...');
  const cargoArgs = [
    'build',
    '--manifest-path',
    args.manifestPath,
    '--profile',
    'wasm-release',
    '--target',
    'wasm32-unknown-unknown',
    '-p',
    args.packageName,
    ...args.cargoExtraArgs,
  ];
  execFileSync('cargo', cargoArgs, { stdio: 'inherit', env });

  const rawWasmPath = path.join(
    targetDir,
    'wasm32-unknown-unknown',
    'wasm-release',
    `${args.wasmStem}.wasm`
  );
  if (!existsSync(rawWasmPath)) {
    throw new Error(`Expected compiled WASM not found at ${rawWasmPath}`);
  }

  const tmpBgDir = mkdtempSync(path.join(os.tmpdir(), 'klatt-wasm-bg-'));
  try {
    console.log('[2/6] Generating JS glue via wasm-bindgen --target web...');
    execFileSync(
      'wasm-bindgen',
      ['--target', 'web', '--out-dir', tmpBgDir, rawWasmPath],
      { stdio: 'inherit', env }
    );

    mkdirSync(distDir, { recursive: true });
    const bgWasmPath = path.join(tmpBgDir, `${args.wasmStem}_bg.wasm`);
    const bgJsPath = path.join(tmpBgDir, `${args.wasmStem}.js`);
    const optWasmPath = path.join(distDir, 'klatt_lf_synth.wasm');

    console.log('[3/6] Optimizing WASM binary via wasm-opt -Oz...');
    execFileSync(
      'wasm-opt',
      [
        '-Oz',
        '--enable-bulk-memory',
        '--enable-nontrapping-float-to-int',
        '--enable-sign-ext',
        '--enable-mutable-globals',
        '--enable-multivalue',
        '--enable-reference-types',
        '--strip-debug',
        '--strip-producers',
        bgWasmPath,
        '-o',
        optWasmPath,
      ],
      { stdio: 'inherit', env }
    );

    console.log('[4/6] Emitting single-file synchronous ESM dist/index.js...');
    const optWasmBuf = readFileSync(optWasmPath);
    const wasmB64 = optWasmBuf.toString('base64');
    const rawGlueJs = readFileSync(bgJsPath, 'utf8');
    const singleFileJs = transformGlueToSyncSingleFileEsm(rawGlueJs, wasmB64);
    const indexJsPath = path.join(distDir, 'index.js');
    writeFileSync(indexJsPath, singleFileJs, 'utf8');

    console.log('[5/6] Emitting TypeScript declarations & /browser WebAudio runtime...');
    const dtsPath = path.join(distDir, 'index.d.ts');
    const browserJsPath = path.join(distDir, 'browser.js');
    const browserDtsPath = path.join(distDir, 'browser.d.ts');
    copyFileSync(SRC_DTS_PATH, dtsPath);
    copyFileSync(SRC_BROWSER_JS_PATH, browserJsPath);
    copyFileSync(SRC_BROWSER_DTS_PATH, browserDtsPath);

    const rootReadme = path.join(REPO_ROOT, 'README.md');
    const rootLicense = path.join(REPO_ROOT, 'LICENSE');
    if (existsSync(rootReadme)) {
      copyFileSync(rootReadme, path.join(CRATE_DIR, 'README.md'));
    }
    if (existsSync(rootLicense)) {
      copyFileSync(rootLicense, path.join(CRATE_DIR, 'LICENSE'));
    }

    let tgzPath = null;
    if (!args.skipPack) {
      console.log(`[6/6] Packing npm tarball into ${args.packDest}...`);
      mkdirSync(args.packDest, { recursive: true });
      const packStdout = execFileSync(
        'npm',
        ['pack', '--pack-destination', args.packDest],
        { cwd: CRATE_DIR, env, encoding: 'utf8' }
      );
      const tgzName = packStdout
        .trim()
        .split(/\r?\n/)
        .map((s) => s.trim())
        .filter((s) => s.endsWith('.tgz'))
        .pop();
      if (tgzName) {
        tgzPath = path.join(args.packDest, tgzName);
      }
    }

    const rawWasmBytes = statSync(rawWasmPath).size;
    const bgWasmBytes = statSync(bgWasmPath).size;
    const optWasmBytes = optWasmBuf.byteLength;
    const optWasmGzip = gzip9Size(optWasmBuf);
    const jsBuf = Buffer.from(singleFileJs, 'utf8');
    const jsBytes = jsBuf.byteLength;
    const jsGzip = gzip9Size(jsBuf);
    const dtsBytes = statSync(dtsPath).size;
    const browserJsBytes = statSync(browserJsPath).size;
    const browserDtsBytes = statSync(browserDtsPath).size;

    console.log('\n=== klatt-lf-synth WASM Build Artifact Summary ===');
    console.log(`  Raw cargo .wasm          : ${formatBytes(rawWasmBytes)}`);
    console.log(`  wasm-bindgen _bg.wasm    : ${formatBytes(bgWasmBytes)}`);
    console.log(`  wasm-opt -Oz .wasm       : ${formatBytes(optWasmBytes)} | gzip -9: ${formatBytes(optWasmGzip)}`);
    console.log(`  Single-file dist/index.js: ${formatBytes(jsBytes)} | gzip -9: ${formatBytes(jsGzip)}`);
    console.log(`  TypeScript dist/index.d.ts: ${formatBytes(dtsBytes)}`);
    console.log(`  Browser dist/browser.js  : ${formatBytes(browserJsBytes)}`);
    console.log(`  Browser dist/browser.d.ts: ${formatBytes(browserDtsBytes)}`);
    if (tgzPath && existsSync(tgzPath)) {
      console.log(`  npm tarball (.tgz)       : ${formatBytes(statSync(tgzPath).size)} -> ${tgzPath}`);
    }
  } finally {
    rmSync(tmpBgDir, { recursive: true, force: true });
  }
}

main();
