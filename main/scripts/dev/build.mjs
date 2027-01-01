import { createHash } from 'node:crypto';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const OUTPUTS = [
  'opengeometry.js', 'opengeometry.d.ts', 'opengeometry_bg.wasm',
  'opengeometry_bg.wasm.d.ts', 'package.json',
];
const INPUTS = ['Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml'];
const TOOL_ENV = /^(CARGO|RUST|WASM|SOURCE_DATE_EPOCH|SDKROOT|MACOSX_DEPLOYMENT_TARGET)/;
const NATIVE_ENV = /^(BINDGEN_|PKG_CONFIG|CPATH$|LIBRARY_PATH$)/;
const COMPILER_ENV = /^(?:(?:HOST_|TARGET_)?(?:CC|CXX|AR|LD|AS|OBJCOPY|CFLAGS|CXXFLAGS|LDFLAGS))(?:_|$)/;

function filesUnder(directory) {
  if (!existsSync(directory)) return [];
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(directory, entry.name);
    return entry.isDirectory() ? filesUnder(file) : [file];
  });
}

function fingerprint(root, files, extra) {
  const hash = createHash('sha256');
  hash.update(JSON.stringify(extra));
  for (const file of files.sort()) {
    hash.update(path.relative(root, file));
    hash.update(readFileSync(file));
  }
  return hash.digest('hex');
}

function inputFingerprint(root, versions, environment) {
  const crate = path.join(root, 'opengeometry');
  const paths = [path.join(root, 'package.json'), ...INPUTS.map((name) => path.join(crate, name))];
  const sources = filesUnder(path.join(crate, 'src'));
  const support = filesUnder(path.join(crate, 'test-support', 'src'));
  const optional = [
    'build.rs', 'test-support/Cargo.toml', 'test-support/Cargo.lock',
    '.cargo/config', '.cargo/config.toml',
  ].map((name) => path.join(crate, name));
  const parentConfigs = ['.cargo/config', '.cargo/config.toml']
    .flatMap((name) => [path.join(root, name), path.join(root, '..', name)]);
  const cargoHome = path.resolve(root, environment.CARGO_HOME ?? path.join(os.homedir(), '.cargo'));
  const homeConfigs = ['config', 'config.toml'].map((name) => path.join(cargoHome, name));
  const files = [...paths, ...sources, ...support, ...optional, ...parentConfigs, ...homeConfigs]
    .filter((file) => existsSync(file));
  const flags = Object.fromEntries(Object.entries(environment)
    .filter(([name]) => TOOL_ENV.test(name) || NATIVE_ENV.test(name) || COMPILER_ENV.test(name))
    .sort(([left], [right]) => left.localeCompare(right)));
  return fingerprint(root, files, { versions, flags });
}

function outputFingerprint(pkg) {
  if (OUTPUTS.some((name) => !existsSync(path.join(pkg, name)))) return null;
  return fingerprint(pkg, OUTPUTS.map((name) => path.join(pkg, name)), null);
}

export function buildDevelopment(root, run, versions, environment) {
  const pkg = path.join(root, 'opengeometry', 'pkg');
  const marker = path.join(pkg, '.dev-build-cache.json');
  const lock = path.join(root, 'opengeometry', 'target', '.dev-build-lock');
  mkdirSync(pkg, { recursive: true });
  mkdirSync(path.dirname(lock), { recursive: true });
  try {
    mkdirSync(lock);
  } catch (error) {
    if (error instanceof Error && 'code' in error && error.code === 'EEXIST') {
      throw new Error(`development build lock exists at ${lock}`);
    }
    throw error;
  }
  try {
    const inputs = inputFingerprint(root, versions, environment);
    let previous = null;
    try {
      previous = JSON.parse(readFileSync(marker, 'utf8'));
    } catch {
      previous = null;
    }
    if (previous?.inputs !== inputs || previous?.outputs !== outputFingerprint(pkg)) {
      rmSync(marker, { force: true });
      run('core');
      const outputs = outputFingerprint(pkg);
      if (!outputs) throw new Error('wasm-pack did not produce the required kernel files');
      const staged = `${marker}.tmp`;
      writeFileSync(staged, `${JSON.stringify({ inputs, outputs })}\n`);
      renameSync(staged, marker);
    }
    for (const stage of ['clean', 'rollup', 'package']) run(stage);
  } finally {
    rmSync(lock, { recursive: true, force: true });
  }
}

function runCommand(command, args, root) {
  const result = spawnSync(command, args, { cwd: root, stdio: 'inherit', env: process.env });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${command} exited with ${String(result.status)}`);
}

function main() {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
  const crate = path.join(root, 'opengeometry');
  const versions = [
    execFileSync('rustc', ['--version', '--verbose'], { cwd: crate, encoding: 'utf8' }),
    execFileSync('cargo', ['--version'], { cwd: crate, encoding: 'utf8' }),
    execFileSync('wasm-pack', ['--version'], { cwd: crate, encoding: 'utf8' }),
  ].join('\n');
  const commands = {
    core: ['npm', ['run', 'build-core']],
    clean: ['node', ['scripts/build/clean-dist.mjs']],
    rollup: [path.join(root, 'node_modules', '.bin', 'rollup'), ['-c']],
    package: ['node', ['scripts/build/prepare-dist.mjs']],
  };
  buildDevelopment(root, (stage) => runCommand(...commands[stage], root), versions, process.env);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
