import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { REPOSITORY_ROOT } from '../lib/paths.mjs';
import { BUILD_ID_PLACEHOLDER, kernelBuildId, kernelBuildIdPlugin, stampBuildId } from './build-id.mjs';

const DIST = path.join(REPOSITORY_ROOT, 'dist');
const SHIPPED_WASM = ['opengeometry_bg.wasm', path.join('opengeometry', 'pkg', 'opengeometry_bg.wasm')];
const SOURCE = `const KERNEL_BUILD_ID = ${BUILD_ID_PLACEHOLDER};\nexport { KERNEL_BUILD_ID };\n`;

function failsWith(pattern) {
  return (error) => error instanceof Error && pattern.test(error.message);
}

function sha256(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

test('the build id is the lowercase SHA-256 of the bytes, and one changed byte changes it', () => {
  const bytes = Uint8Array.from([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
  const changed = Uint8Array.from(bytes);
  changed[7] = 0x01;
  assert.equal(kernelBuildId(bytes), sha256(bytes));
  assert.equal(kernelBuildId(Uint8Array.from(bytes)), kernelBuildId(bytes));
  assert.equal(/^[0-9a-f]{64}$/.test(kernelBuildId(bytes)), true);
  assert.notEqual(kernelBuildId(changed), kernelBuildId(bytes));
});

test('stamping writes the id as a string literal in place of the placeholder', () => {
  const id = 'a'.repeat(64);
  assert.equal(stampBuildId(SOURCE, id), `const KERNEL_BUILD_ID = "${id}";\nexport { KERNEL_BUILD_ID };\n`);
});

test('stamping refuses a module without exactly one placeholder, and an id that is not a SHA-256', () => {
  const id = 'b'.repeat(64);
  assert.throws(() => stampBuildId('export const KERNEL_BUILD_ID = "";\n', id), failsWith(/found it 0 times/));
  assert.throws(() => stampBuildId(`${SOURCE}${BUILD_ID_PLACEHOLDER};\n`, id), failsWith(/found it 2 times/));
  assert.throws(() => stampBuildId(SOURCE, 'B'.repeat(64)), failsWith(/not a lowercase SHA-256/));
  assert.throws(() => stampBuildId(SOURCE, 'b'.repeat(63)), failsWith(/not a lowercase SHA-256/));
});

test('the plugin stamps only its module, and fails a build that never reached it', () => {
  const wasmFile = path.join(DIST, 'opengeometry_bg.wasm');
  const moduleFile = '/sdk/src/build-id.ts';
  const watched = [];
  const context = {
    addWatchFile(file) { watched.push(file); }, error(message) { throw new Error(message); },
  };
  const plugin = kernelBuildIdPlugin({ wasmFile, moduleFile });
  plugin.buildStart.call(context);
  assert.deepEqual(watched, [wasmFile]);
  assert.equal(plugin.transform.call(context, SOURCE, '/sdk/src/other.ts'), null);
  assert.throws(() => plugin.buildEnd.call(context), failsWith(/was not in the build/));
  const stamped = plugin.transform.call(context, SOURCE, moduleFile);
  assert(stamped);
  assert.equal(stamped.code.includes(JSON.stringify(sha256(readFileSync(wasmFile)))), true);
  plugin.buildEnd.call(context);
  plugin.buildStart.call(context);
  plugin.buildEnd.call(context, new Error('an earlier failure'));
});

test('the built package exports the SHA-256 of the WebAssembly it ships', async () => {
  const shipped = SHIPPED_WASM.map((file) => sha256(readFileSync(path.join(DIST, file))));
  assert.equal(shipped[1], shipped[0]);
  const subpath = await import(pathToFileURL(path.join(DIST, 'build-id.js')).href);
  const entry = await import(pathToFileURL(path.join(DIST, 'index.js')).href);
  assert.equal(subpath.KERNEL_BUILD_ID, shipped[0]);
  assert.equal(entry.KERNEL_BUILD_ID, shipped[0]);
  assert.equal(readFileSync(path.join(DIST, 'build-id.js'), 'utf8').includes(BUILD_ID_PLACEHOLDER), false);
});

test('the build-id entry loads no other module', () => {
  const text = readFileSync(path.join(DIST, 'build-id.js'), 'utf8');
  assert.equal(/\bimport\b/.test(text.replace(/\/\/# sourceMappingURL=.*$/m, '')), false);
});
