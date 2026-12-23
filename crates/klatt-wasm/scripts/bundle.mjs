#!/usr/bin/env node
/**
 * Build & bundle `klatt-wasm` into a dual-delivery zero-dependency ESM package:
 *   1) `cargo build --profile wasm-release --target wasm32-unknown-unknown -p klatt-wasm`
 *   2) `wasm-bindgen --target web --out-dir <temp_dir> <wasm_path>`
 *   3) `wasm-opt -Oz --enable-bulk-memory --enable-reference-types --strip-debug <bg_wasm> -o dist/klatt_lf_synth.wasm`
 *   4) Emit BOTH:
 *        - `dist/index.js`: Base64-inlined single-file synchronous ESM (lazy `ensureInit()`)
 *        - `dist/wasm.js`: External `.wasm` ESM (zero Base64, loads `./klatt_lf_synth.wasm` via `await init()` or `initSync()`)
 *   5) Copy TypeScript declarations (`types.d.ts`, `index.d.ts`, `wasm.d.ts`) and `/browser` + `/browser-wasm` WebAudio runtimes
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
const PKG_JSON_PATH = path.join(CRATE_DIR, 'package.json');
const SRC_TYPES_DTS_PATH = path.join(CRATE_DIR, 'src', 'types.d.ts');
const SRC_DTS_PATH = path.join(CRATE_DIR, 'src', 'index.d.ts');
const SRC_WASM_DTS_PATH = path.join(CRATE_DIR, 'src', 'wasm.d.ts');
const SRC_BROWSER_JS_PATH = path.join(CRATE_DIR, 'src', 'browser.js');
const SRC_BROWSER_DTS_PATH = path.join(CRATE_DIR, 'src', 'browser.d.ts');
const SRC_BROWSER_RUNTIME_JS_PATH = path.join(CRATE_DIR, 'src', 'browser-runtime.js');
const SRC_BROWSER_WASM_JS_PATH = path.join(CRATE_DIR, 'src', 'browser-wasm.js');
const SRC_BROWSER_WASM_DTS_PATH = path.join(CRATE_DIR, 'src', 'browser-wasm.d.ts');

const DEFAULT_URL_LOOKUP_RE =
  /if\s*\(\s*typeof\s+module_or_path\s*===\s*'undefined'\s*\)\s*\{\s*module_or_path\s*=\s*new\s+URL\([^)]+\);\s*\}/g;

const SHARED_CONSTANTS_BLOCK = `
export const SUPPORTED_VOICES = Object.freeze([
    'female',
    'female_warm',
    'female_bright',
    'male',
    'male_bright',
    'male_deep',
]);

export const SUPPORTED_LANGUAGES = Object.freeze(['zh', 'ja', 'en', 'ko']);
export const ALL_PHONETICS_LANGUAGES = Object.freeze(['zh', 'ja', 'en', 'ko', 'ipa']);
export const MAX_SPEECH_DURATION_SEC = 600.0;
export const MAX_SING_DURATION_SEC = 600.0;
export const MAX_SYNTH_DURATION_SEC = 25.0;
export const VOICE_PRINT_BASE_SR = 24000;
export const VOICE_PRINT_RESIDUAL_LEN = 256;
export const VOICE_PRINT_FIR_TAPS = 64;
export const VOICE_PRINT_GCI_PHASE = 0.6;
`;

const GITHUB_RAW_BASE = 'https://raw.githubusercontent.com/KasumiKitsune/klatt-lf-synth/main';
const GITHUB_BLOB_BASE = 'https://github.com/KasumiKitsune/klatt-lf-synth/blob/main';
const GITHUB_TREE_BASE = 'https://github.com/KasumiKitsune/klatt-lf-synth/tree/main';
const ASSET_EXT_RE = /\.(svg|png|jpe?g|gif|webp|ico|avif|bmp|mp3|wav|ogg)$/i;

function resolveRelativeTarget(rawTarget, repoRoot, { isAsset = false } = {}) {
  if (!rawTarget.startsWith('./')) {
    return rawTarget;
  }
  const suffixIdx = rawTarget.search(/[?#]/);
  const pathPart = suffixIdx === -1 ? rawTarget : rawTarget.slice(0, suffixIdx);
  const suffix = suffixIdx === -1 ? '' : rawTarget.slice(suffixIdx);
  const relPath = pathPart.slice(2);
  if (!relPath) {
    return rawTarget;
  }
  if (isAsset || ASSET_EXT_RE.test(relPath)) {
    return `${GITHUB_RAW_BASE}/${relPath}${suffix}`;
  }
  const fsPath = path.resolve(repoRoot, relPath.replace(/\/+$/, ''));
  if (relPath.endsWith('/') || (existsSync(fsPath) && statSync(fsPath).isDirectory())) {
    return `${GITHUB_TREE_BASE}/${relPath}${suffix}`;
  }
  return `${GITHUB_BLOB_BASE}/${relPath}${suffix}`;
}

function rewriteNonCodeSegment(segment, repoRoot) {
  let out = segment.replace(/\b(srcset\s*=\s*)(["'])([^"']+)\2/gi, (match, prefix, quote, value) => {
    const rewritten = value
      .split(',')
      .map((candidate) =>
        candidate.replace(/^(\s*)(\.\/\S+)/, (_, ws, url) => `${ws}${resolveRelativeTarget(url, repoRoot, { isAsset: true })}`)
      )
      .join(',');
    return `${prefix}${quote}${rewritten}${quote}`;
  });

  out = out.replace(
    /\b(src|href)(\s*=\s*)(["'])(\.\/[^"']+)\3/gi,
    (match, attr, eq, quote, target) =>
      `${attr}${eq}${quote}${resolveRelativeTarget(target, repoRoot, { isAsset: attr.toLowerCase() === 'src' })}${quote}`
  );

  out = out.replace(
    /(!\[[^\]]*\]\(\s*)(\.\/[^)\s]+)([^)]*\))/g,
    (match, open, target, close) => `${open}${resolveRelativeTarget(target, repoRoot, { isAsset: true })}${close}`
  );

  out = out.replace(
    /(\]\(\s*)(\.\/[^)\s]+)([^)]*\))/g,
    (match, open, target, close) => `${open}${resolveRelativeTarget(target, repoRoot, { isAsset: false })}${close}`
  );

  return out;
}

function rewriteLineOutsideInlineCode(line, repoRoot) {
  const tokens = line.split(/(`+[^`]*`+)/);
  for (let i = 0; i < tokens.length; i += 2) {
    tokens[i] = rewriteNonCodeSegment(tokens[i], repoRoot);
  }
  return tokens.join('');
}

export function rewriteReadmeRelativeUrls(markdown, repoRoot = REPO_ROOT) {
  const parts = markdown.split(/(\r?\n)/);
  let fenceChar = null;
  let fenceLen = 0;

  for (let i = 0; i < parts.length; i += 2) {
    const line = parts[i];
    if (fenceChar === null) {
      const btMatch = line.match(/^\s{0,3}(`{3,})[^`]*$/);
      const tildeMatch = !btMatch ? line.match(/^\s{0,3}(~{3,}).*$/) : null;
      const openMatch = btMatch || tildeMatch;
      if (openMatch) {
        fenceChar = openMatch[1][0];
        fenceLen = openMatch[1].length;
        continue;
      }
      parts[i] = rewriteLineOutsideInlineCode(line, repoRoot);
    } else {
      const closeRe = new RegExp(`^\\s{0,3}${fenceChar}{${fenceLen},}\\s*$`);
      if (closeRe.test(line)) {
        fenceChar = null;
        fenceLen = 0;
      }
    }
  }

  return parts.join('');
}

export function syncNpmReadme(repoRoot = REPO_ROOT, crateDir = CRATE_DIR) {
  const rootReadme = path.join(repoRoot, 'README.md');
  if (!existsSync(rootReadme)) {
    return null;
  }
  const readmeText = rewriteReadmeRelativeUrls(readFileSync(rootReadme, 'utf8'), repoRoot);
  const outPath = path.join(crateDir, 'README.md');
  writeFileSync(outPath, readmeText, 'utf8');
  return outPath;
}

function readPackageVersion() {
  try {
    const pkg = JSON.parse(readFileSync(PKG_JSON_PATH, 'utf8'));
    if (typeof pkg.version === 'string' && pkg.version.trim()) {
      return pkg.version.trim();
    }
  } catch {
    // Fallback below
  }
  return '0.7.4';
}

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
    } else if (arg === '--features' && argv[i + 1]) {
      out.cargoExtraArgs.push('--features', argv[++i]);
    } else if (arg === '--offline') {
      out.cargoExtraArgs.push('--offline');
    }
  }
  return out;
}

function buildEnv() {
  const env = { ...process.env };
  const pathDirs = (env.PATH || '').split(path.delimiter).filter(Boolean);
  const extraToolDirs = [
    path.join(REPO_ROOT, 'target', 'tools'),
    '/usr/local/cargo/bin',
  ];
  for (const dir of extraToolDirs) {
    if (existsSync(dir) && !pathDirs.includes(dir)) {
      pathDirs.unshift(dir);
    }
  }
  env.PATH = pathDirs.join(path.delimiter);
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

function transformGlueToSyncSingleFileEsm(rawGlueJs, wasmBase64, pkgVersion) {
  let code = rawGlueJs;

  // 1) Replace any external URL/fetch reference to `klatt_wasm_bg.wasm` inside `__wbg_init`
  //    so bundlers (Vite, Next.js, Webpack, Rollup, esbuild) never try to resolve external assets.
  if (!DEFAULT_URL_LOOKUP_RE.test(code)) {
    throw new Error('Could not locate wasm-bindgen default URL lookup in __wbg_init');
  }
  DEFAULT_URL_LOOKUP_RE.lastIndex = 0;
  code = code.replace(
    DEFAULT_URL_LOOKUP_RE,
    "if (typeof module_or_path === 'undefined') {\n        module_or_path = decodeBase64(WASM_B64);\n    }"
  );

  // 2) Release embedded Base64 payload after successful instantiation via initSync or __wbg_init
  //    while keeping WASM_B64 intact if instantiation throws so callers can retry.
  const finalizeReturnRe = /return __wbg_finalize_init\(instance, module\);/g;
  if (!finalizeReturnRe.test(code)) {
    throw new Error('Could not locate __wbg_finalize_init return in wasm-bindgen glue');
  }
  finalizeReturnRe.lastIndex = 0;
  code = code.replace(
    finalizeReturnRe,
    "const result = __wbg_finalize_init(instance, module);\n    WASM_B64 = '';\n    return result;"
  );

  // 3) Automatically call `ensureInit();` on the first line of every exported WASM binding function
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
    ` * klatt-lf-synth v${pkgVersion} — Single-File Zero-Dependency Synchronous WebAssembly Bundle`,
    ' *',
    ' * Powered by unified pure-Rust klatt-core (4x-oversampled Fant LF glottal source,',
    ' * normal-form Klatt vocal tract, Mandarin/Japanese/English/Universal Tonal IPA frontends,',
    ' * physical Singing Voice Synthesis, and <5ms realtime VoicePrint acoustic inversion).',
    ' *',
    ' * Works out-of-the-box with synchronous imports in Node.js, Browsers, Vite, Next.js, Deno & Bun.',
    ' */',
  ].join('\n');

  const syncRuntimeBlock = `
let WASM_B64 = ${JSON.stringify(wasmBase64)};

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
        WASM_B64 = '';
    }
    return wasm;
}

export { __wbg_init as init };
${SHARED_CONSTANTS_BLOCK}`;

  return `${headerBanner}\n\n${code}\n${syncRuntimeBlock}`;
}

function transformGlueToExternalWasmEsm(rawGlueJs, pkgVersion) {
  let code = rawGlueJs;

  // 1) Rewrite wasm-bindgen's default URL lookup in `__wbg_init` from `klatt_wasm_bg.wasm`
  //    to `new URL('./klatt_lf_synth.wasm', import.meta.url)` so bundlers resolve it cleanly.
  if (!DEFAULT_URL_LOOKUP_RE.test(code)) {
    throw new Error('Could not locate wasm-bindgen default URL lookup in __wbg_init');
  }
  DEFAULT_URL_LOOKUP_RE.lastIndex = 0;
  code = code.replace(
    DEFAULT_URL_LOOKUP_RE,
    "if (typeof module_or_path === 'undefined' || module_or_path === null) {\n        module_or_path = new URL('./klatt_lf_synth.wasm', import.meta.url);\n    }"
  );

  // 2) Cleanly accept direct URL | string | Response | ArrayBuffer | Uint8Array | WebAssembly.Module
  //    as well as `{ module_or_path }` / `{ module }` without noisy wasm-bindgen deprecation warnings.
  code = code.replace(
    /if\s*\(\s*typeof\s+module_or_path\s*!==\s*'undefined'\s*\)\s*\{\s*if\s*\(\s*Object\.getPrototypeOf\(module_or_path\)\s*===\s*Object\.prototype\s*\)\s*\{\s*\(\{module_or_path\}\s*=\s*module_or_path\)\s*\}\s*else\s*\{\s*console\.warn\([^\r\n]+\s*\}\s*\}/g,
    "if (typeof module_or_path !== 'undefined' && module_or_path !== null && Object.getPrototypeOf(module_or_path) === Object.prototype) {\n        module_or_path = module_or_path.module_or_path ?? module_or_path.module;\n    }"
  );
  code = code.replace(
    /if\s*\(\s*typeof\s+module\s*!==\s*'undefined'\s*\)\s*\{\s*if\s*\(\s*Object\.getPrototypeOf\(module\)\s*===\s*Object\.prototype\s*\)\s*\{\s*\(\{module\}\s*=\s*module\)\s*\}\s*else\s*\{\s*console\.warn\([^\r\n]+\s*\}\s*\}/g,
    "if (typeof module !== 'undefined' && module !== null && Object.getPrototypeOf(module) === Object.prototype) {\n        ({ module } = module);\n    }"
  );

  // 3) Guard every exported WASM binding function with `assertInitialized();`
  //    so uninitialized calls fail fast with a clear actionable error message.
  code = code.replace(
    /export function ([A-Za-z0-9_]+)\(([^)]*)\)\s*\{/g,
    (match, fnName, params) => {
      if (
        fnName === 'initSync' ||
        fnName === 'init' ||
        fnName === 'isInitialized' ||
        fnName === 'ensureInit'
      ) {
        return match;
      }
      return `export function ${fnName}(${params}) {\n    assertInitialized();`;
    }
  );

  const headerBanner = [
    '/**',
    ` * klatt-lf-synth v${pkgVersion} — External-WASM Zero-Base64 WebAssembly Entry Point (\`klatt-lf-synth/wasm\`)`,
    ' *',
    ' * Loads the standalone \`klatt_lf_synth.wasm\` binary via \`await init(...)\` (streaming fetch / URL / bytes)',
    ' * or \`initSync({ module })\` with zero embedded Base64 payload in JS.',
    ' */',
  ].join('\n');

  const externalRuntimeBlock = `
function assertInitialized() {
    if (wasm === undefined) {
        throw new Error(
            'klatt-lf-synth/wasm is not initialized. Call await init(...) or initSync(...) first.'
        );
    }
}

/**
 * Return \`true\` if the external WebAssembly module has been initialized via \`init()\` or \`initSync()\`.
 */
export function isInitialized() {
    return wasm !== undefined;
}

export { __wbg_init as init };
${SHARED_CONSTANTS_BLOCK}`;

  return `${headerBanner}\n\n${code}\n${externalRuntimeBlock}`;
}

function main() {
  const args = parseCliArgs(process.argv.slice(2));
  const env = buildEnv();
  const targetDir = env.CARGO_TARGET_DIR;
  const distDir = args.distDir;
  const pkgVersion = readPackageVersion();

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

    console.log('[4/6] Emitting dist/index.js (Base64 sync ESM) & dist/wasm.js (external .wasm ESM)...');
    const optWasmBuf = readFileSync(optWasmPath);
    const wasmB64 = optWasmBuf.toString('base64');
    const rawGlueJs = readFileSync(bgJsPath, 'utf8');

    const singleFileJs = transformGlueToSyncSingleFileEsm(rawGlueJs, wasmB64, pkgVersion);
    const indexJsPath = path.join(distDir, 'index.js');
    writeFileSync(indexJsPath, singleFileJs, 'utf8');

    const externalWasmJs = transformGlueToExternalWasmEsm(rawGlueJs, pkgVersion);
    const wasmJsPath = path.join(distDir, 'wasm.js');
    writeFileSync(wasmJsPath, externalWasmJs, 'utf8');

    console.log('[5/6] Emitting TypeScript declarations & /browser + /browser-wasm WebAudio runtimes...');
    const typesDtsPath = path.join(distDir, 'types.d.ts');
    const dtsPath = path.join(distDir, 'index.d.ts');
    const wasmDtsPath = path.join(distDir, 'wasm.d.ts');
    const browserJsPath = path.join(distDir, 'browser.js');
    const browserDtsPath = path.join(distDir, 'browser.d.ts');
    const browserRuntimeJsPath = path.join(distDir, 'browser-runtime.js');
    const browserWasmJsPath = path.join(distDir, 'browser-wasm.js');
    const browserWasmDtsPath = path.join(distDir, 'browser-wasm.d.ts');
    copyFileSync(SRC_TYPES_DTS_PATH, typesDtsPath);
    copyFileSync(SRC_DTS_PATH, dtsPath);
    copyFileSync(SRC_WASM_DTS_PATH, wasmDtsPath);
    copyFileSync(SRC_BROWSER_JS_PATH, browserJsPath);
    copyFileSync(SRC_BROWSER_DTS_PATH, browserDtsPath);
    copyFileSync(SRC_BROWSER_RUNTIME_JS_PATH, browserRuntimeJsPath);
    copyFileSync(SRC_BROWSER_WASM_JS_PATH, browserWasmJsPath);
    copyFileSync(SRC_BROWSER_WASM_DTS_PATH, browserWasmDtsPath);

    const rootLicense = path.join(REPO_ROOT, 'LICENSE');
    syncNpmReadme(REPO_ROOT, CRATE_DIR);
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
        {
          cwd: CRATE_DIR,
          env,
          encoding: 'utf8',
          shell: process.platform === 'win32',
        }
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
    const wasmJsBuf = Buffer.from(externalWasmJs, 'utf8');
    const wasmJsBytes = wasmJsBuf.byteLength;
    const wasmJsGzip = gzip9Size(wasmJsBuf);
    const dtsBytes = statSync(dtsPath).size;
    const wasmDtsBytes = statSync(wasmDtsPath).size;
    const browserJsBuf = readFileSync(browserJsPath);
    const browserJsBytes = browserJsBuf.byteLength;
    const browserJsGzip = gzip9Size(browserJsBuf);
    const browserDtsBytes = statSync(browserDtsPath).size;
    const browserRuntimeJsBuf = readFileSync(browserRuntimeJsPath);
    const browserRuntimeJsBytes = browserRuntimeJsBuf.byteLength;
    const browserRuntimeJsGzip = gzip9Size(browserRuntimeJsBuf);
    const browserWasmJsBuf = readFileSync(browserWasmJsPath);
    const browserWasmJsBytes = browserWasmJsBuf.byteLength;
    const browserWasmJsGzip = gzip9Size(browserWasmJsBuf);
    const browserWasmDtsBytes = statSync(browserWasmDtsPath).size;

    console.log(`\n=== klatt-lf-synth v${pkgVersion} WASM Build Artifact Summary ===`);
    console.log(`  Raw cargo .wasm               : ${formatBytes(rawWasmBytes)}`);
    console.log(`  wasm-bindgen _bg.wasm         : ${formatBytes(bgWasmBytes)}`);
    console.log(`  wasm-opt -Oz .wasm            : ${formatBytes(optWasmBytes)} | gzip -9: ${formatBytes(optWasmGzip)}`);
    console.log(`  Single-file dist/index.js     : ${formatBytes(jsBytes)} | gzip -9: ${formatBytes(jsGzip)}`);
    console.log(`  External-WASM dist/wasm.js    : ${formatBytes(wasmJsBytes)} | gzip -9: ${formatBytes(wasmJsGzip)}`);
    console.log(`  TypeScript dist/index.d.ts    : ${formatBytes(dtsBytes)}`);
    console.log(`  TypeScript dist/wasm.d.ts     : ${formatBytes(wasmDtsBytes)}`);
    console.log(`  Browser dist/browser.js       : ${formatBytes(browserJsBytes)} | gzip -9: ${formatBytes(browserJsGzip)}`);
    console.log(`  Browser dist/browser.d.ts     : ${formatBytes(browserDtsBytes)}`);
    console.log(`  Browser dist/browser-runtime.js: ${formatBytes(browserRuntimeJsBytes)} | gzip -9: ${formatBytes(browserRuntimeJsGzip)}`);
    console.log(`  Browser-WASM dist/browser-wasm.js  : ${formatBytes(browserWasmJsBytes)} | gzip -9: ${formatBytes(browserWasmJsGzip)}`);
    console.log(`  Browser-WASM dist/browser-wasm.d.ts: ${formatBytes(browserWasmDtsBytes)}`);
    if (tgzPath && existsSync(tgzPath)) {
      console.log(`  npm tarball (.tgz)            : ${formatBytes(statSync(tgzPath).size)} -> ${tgzPath}`);
    }
  } finally {
    rmSync(tmpBgDir, { recursive: true, force: true });
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === __filename) {
  main();
}
