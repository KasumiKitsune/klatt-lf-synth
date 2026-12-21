/**
 * Regression tests for package README relative-URL rewriting.
 *
 * Verifies:
 * 1. `rewriteReadmeRelativeUrls` rewrites Markdown links/images and HTML src/srcset/href
 *    attributes targeting `./...` into absolute GitHub URLs (raw for assets, tree for dirs,
 *    blob for files).
 * 2. Relative paths inside fenced code blocks (backticks and tildes) and inline code spans
 *    remain intact.
 * 3. Committed `crates/klatt-wasm/README.md` and `crates/klatt-py/README.md` match root
 *    `README.md` after rewriting, contain zero relative `./` links outside fenced code blocks,
 *    and keep `./klatt_lf_synth.wasm` and `./test/*.test.mjs` inside fenced code blocks.
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

import { rewriteReadmeRelativeUrls } from '../scripts/bundle.mjs';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const CRATE_DIR = path.resolve(__dirname, '..');
const REPO_ROOT = path.resolve(CRATE_DIR, '../..');

function splitByFencedCodeBlocks(markdown) {
  const outside = [];
  const inside = [];
  let fenceChar = null;
  let fenceLen = 0;

  for (const line of markdown.split(/\r?\n/)) {
    if (fenceChar === null) {
      const openMatch = line.match(/^\s{0,3}(`{3,})[^`]*$/) || line.match(/^\s{0,3}(~{3,}).*$/);
      if (openMatch) {
        fenceChar = openMatch[1][0];
        fenceLen = openMatch[1].length;
        inside.push(line);
      } else {
        outside.push(line);
      }
    } else {
      inside.push(line);
      const closeRe = new RegExp(`^\\s{0,3}${fenceChar}{${fenceLen},}\\s*$`);
      if (closeRe.test(line)) {
        fenceChar = null;
        fenceLen = 0;
      }
    }
  }

  return { outside: outside.join('\n'), inside: inside.join('\n') };
}

test('rewriteReadmeRelativeUrls rewrites Markdown and HTML targets while preserving fenced code blocks', () => {
  const sample = [
    '<picture>',
    '  <source srcset="./assets/logo-dark.svg 1x, ./assets/logo.svg 2x" />',
    '  <img src="./assets/logo.svg" />',
    '</picture>',
    '<a href="./LICENSE">MIT</a>',
    '[![Badge](https://img.shields.io/badge/test-ok-blue)](./Cargo.toml)',
    '![Diagram](./assets/logo.svg)',
    'See [`examples/shiroko-vox/`](./examples/shiroko-vox/) and [py](./crates/klatt-py).',
    'Inline code `./keep-inline.wasm` stays.',
    '```ts',
    'await init(); // auto-resolves ./klatt_lf_synth.wasm',
    'const s = \'<img src="./assets/logo.svg" />\';',
    '```',
    '~~~bash',
    'node --test ./test/*.test.mjs',
    '~~~',
  ].join('\n');

  const rewritten = rewriteReadmeRelativeUrls(sample, REPO_ROOT);

  assert.match(
    rewritten,
    /srcset="https:\/\/raw\.githubusercontent\.com\/KasumiKitsune\/klatt-lf-synth\/main\/assets\/logo-dark\.svg 1x, https:\/\/raw\.githubusercontent\.com\/KasumiKitsune\/klatt-lf-synth\/main\/assets\/logo\.svg 2x"/
  );
  assert.match(
    rewritten,
    /src="https:\/\/raw\.githubusercontent\.com\/KasumiKitsune\/klatt-lf-synth\/main\/assets\/logo\.svg"/
  );
  assert.match(
    rewritten,
    /href="https:\/\/github\.com\/KasumiKitsune\/klatt-lf-synth\/blob\/main\/LICENSE"/
  );
  assert.match(
    rewritten,
    /\]\(https:\/\/github\.com\/KasumiKitsune\/klatt-lf-synth\/blob\/main\/Cargo\.toml\)/
  );
  assert.match(
    rewritten,
    /!\[Diagram\]\(https:\/\/raw\.githubusercontent\.com\/KasumiKitsune\/klatt-lf-synth\/main\/assets\/logo\.svg\)/
  );
  assert.match(
    rewritten,
    /\[`examples\/shiroko-vox\/`\]\(https:\/\/github\.com\/KasumiKitsune\/klatt-lf-synth\/tree\/main\/examples\/shiroko-vox\/\)/
  );
  assert.match(
    rewritten,
    /\[py\]\(https:\/\/github\.com\/KasumiKitsune\/klatt-lf-synth\/tree\/main\/crates\/klatt-py\)/
  );

  // Code spans and fenced code blocks must remain untouched
  assert.ok(rewritten.includes('`./keep-inline.wasm`'));
  assert.ok(rewritten.includes('await init(); // auto-resolves ./klatt_lf_synth.wasm'));
  assert.ok(rewritten.includes("const s = '<img src=\"./assets/logo.svg\" />';"));
  assert.ok(rewritten.includes('node --test ./test/*.test.mjs'));
});

test('generated npm and PyPI package READMEs have zero relative ./ links outside fenced code blocks', () => {
  const rootReadme = readFileSync(path.join(REPO_ROOT, 'README.md'), 'utf8');
  const expected = rewriteReadmeRelativeUrls(rootReadme, REPO_ROOT);

  const packageReadmes = [
    path.join(REPO_ROOT, 'crates', 'klatt-wasm', 'README.md'),
    path.join(REPO_ROOT, 'crates', 'klatt-py', 'README.md'),
  ];

  for (const readmePath of packageReadmes) {
    const actual = readFileSync(readmePath, 'utf8');
    assert.equal(actual, expected, `${readmePath} must match rewritten root README.md`);

    const { outside, inside } = splitByFencedCodeBlocks(actual);
    const lingering = [...outside.matchAll(/(?:\]\(\s*|\b(?:src|srcset|href)\s*=\s*["'])(\.\/[^)"'\s]+)/gi)].map(
      (m) => m[1]
    );
    assert.deepEqual(lingering, [], `Found relative ./ links outside fenced blocks in ${readmePath}`);

    assert.ok(inside.includes('./klatt_lf_synth.wasm'), `Expected ./klatt_lf_synth.wasm inside fenced code in ${readmePath}`);
    assert.ok(inside.includes('./test/*.test.mjs'), `Expected ./test/*.test.mjs inside fenced code in ${readmePath}`);
  }
});
