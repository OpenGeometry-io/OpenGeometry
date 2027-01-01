import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { buildDevelopment } from './build.mjs';

const VERSION = 'rustc 1.88.0\nwasm-pack 0.13.1';
const ASSETS = [
  'opengeometry.js', 'opengeometry.d.ts', 'opengeometry_bg.wasm',
  'opengeometry_bg.wasm.d.ts', 'package.json',
];

function fixture() {
  const root = mkdtempSync(path.join(os.tmpdir(), 'og-build-dev-'));
  const crate = path.join(root, 'opengeometry');
  mkdirSync(path.join(crate, 'src'), { recursive: true });
  writeFileSync(path.join(crate, 'src', 'lib.rs'), 'pub fn one() {}\n');
  for (const name of ['Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml']) {
    writeFileSync(path.join(crate, name), `${name}\n`);
  }
  writeFileSync(path.join(root, 'package.json'), JSON.stringify({ scripts: { 'build-core': 'wasm-pack build' } }));
  return { root, crate, pkg: path.join(crate, 'pkg') };
}

function runner(fixture) {
  const calls = [];
  return {
    calls,
    run(name) {
      calls.push(name);
      if (name !== 'core') return;
      mkdirSync(fixture.pkg, { recursive: true });
      for (const asset of ASSETS) writeFileSync(path.join(fixture.pkg, asset), asset);
    },
  };
}

test('unchanged inputs reuse the kernel but rebuild the distribution', async () => {
  const files = fixture();
  try {
    const work = runner(files);
    await buildDevelopment(files.root, work.run, VERSION, {});
    await buildDevelopment(files.root, work.run, VERSION, {});
    assert.deepEqual(work.calls, [
      'core', 'clean', 'rollup', 'package', 'clean', 'rollup', 'package',
    ]);
  } finally {
    rmSync(files.root, { recursive: true, force: true });
  }
});

test('Rust source, lock, manifest, toolchain and flags invalidate the kernel', async () => {
  const files = fixture();
  try {
    const work = runner(files);
    await buildDevelopment(files.root, work.run, VERSION, {});
    for (const relative of ['src/lib.rs', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml']) {
      const file = path.join(files.crate, relative);
      writeFileSync(file, `${readFileSync(file, 'utf8')}changed\n`);
      await buildDevelopment(files.root, work.run, VERSION, {});
    }
    const flags = Object.fromEntries([['RUSTFLAGS', '-C target-cpu=native']]);
    await buildDevelopment(files.root, work.run, VERSION, flags);
    await buildDevelopment(files.root, work.run, `${VERSION}\nchanged`, flags);
    writeFileSync(path.join(files.root, 'package.json'), JSON.stringify({
      scripts: { 'build-core': 'wasm-pack build --release' },
    }));
    await buildDevelopment(files.root, work.run, `${VERSION}\nchanged`, flags);
    assert.equal(work.calls.filter((name) => name === 'core').length, 8);
  } finally {
    rmSync(files.root, { recursive: true, force: true });
  }
});

test('new Rust inputs, missing outputs and tampering invalidate the kernel', async () => {
  const files = fixture();
  try {
    const work = runner(files);
    await buildDevelopment(files.root, work.run, VERSION, {});
    writeFileSync(path.join(files.crate, 'src', 'new.rs'), 'pub fn two() {}\n');
    await buildDevelopment(files.root, work.run, VERSION, {});
    rmSync(path.join(files.crate, 'src', 'new.rs'));
    await buildDevelopment(files.root, work.run, VERSION, {});
    rmSync(path.join(files.pkg, 'opengeometry.js'));
    await buildDevelopment(files.root, work.run, VERSION, {});
    writeFileSync(path.join(files.pkg, 'opengeometry_bg.wasm'), 'tampered');
    await buildDevelopment(files.root, work.run, VERSION, {});
    assert.equal(work.calls.filter((name) => name === 'core').length, 5);
  } finally {
    rmSync(files.root, { recursive: true, force: true });
  }
});

test('a failed core build leaves no reusable marker', async () => {
  const files = fixture();
  try {
    const work = runner(files);
    await buildDevelopment(files.root, work.run, VERSION, {});
    writeFileSync(path.join(files.crate, 'src', 'lib.rs'), 'pub fn changed() {}\n');
    assert.throws(() => buildDevelopment(files.root, () => { throw new Error('interrupted'); }, VERSION, {}));
    await buildDevelopment(files.root, work.run, VERSION, {});
    assert.equal(work.calls.filter((name) => name === 'core').length, 2);
  } finally {
    rmSync(files.root, { recursive: true, force: true });
  }
});

test('a concurrent build cannot enter the same kernel output directory', async () => {
  const files = fixture();
  try {
    mkdirSync(path.join(files.crate, 'target', '.dev-build-lock'), { recursive: true });
    assert.throws(() => buildDevelopment(files.root, () => {
      throw new Error('should not run');
    }, VERSION, {}), (error) => error instanceof Error && error.message.includes('development build lock'));
  } finally {
    rmSync(files.root, { recursive: true, force: true });
  }
});

test('target compiler flags and Cargo home configuration invalidate the kernel', async () => {
  const files = fixture();
  try {
    const work = runner(files);
    const cargoHome = path.join(files.root, 'cargo-home');
    mkdirSync(cargoHome);
    const environment = Object.fromEntries([['CARGO_HOME', cargoHome]]);
    await buildDevelopment(files.root, work.run, VERSION, environment);
    environment['CC_aarch64_apple_darwin'] = 'clang-new';
    await buildDevelopment(files.root, work.run, VERSION, environment);
    environment['CXXFLAGS_aarch64_apple_darwin'] = '-O2';
    await buildDevelopment(files.root, work.run, VERSION, environment);
    const config = path.join(cargoHome, 'config.toml');
    writeFileSync(config, '[build]\nrustflags = []\n');
    await buildDevelopment(files.root, work.run, VERSION, environment);
    writeFileSync(config, '[build]\nrustflags = ["-C", "target-cpu=generic"]\n');
    await buildDevelopment(files.root, work.run, VERSION, environment);
    rmSync(config);
    await buildDevelopment(files.root, work.run, VERSION, environment);
    assert.equal(work.calls.filter((name) => name === 'core').length, 6);
  } finally {
    rmSync(files.root, { recursive: true, force: true });
  }
});
