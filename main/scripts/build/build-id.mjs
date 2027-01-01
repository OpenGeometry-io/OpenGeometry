import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

export const BUILD_ID_PLACEHOLDER = 'BUILD_TIME_KERNEL_BUILD_ID';

export function kernelBuildId(wasmBytes) {
  return createHash('sha256').update(wasmBytes).digest('hex');
}

export function stampBuildId(code, buildId) {
  if (!/^[0-9a-f]{64}$/.test(buildId)) throw new Error(`${buildId} is not a lowercase SHA-256`);
  const parts = code.split(BUILD_ID_PLACEHOLDER);
  if (parts.length !== 2) {
    throw new Error(`expected ${BUILD_ID_PLACEHOLDER} once, found it ${String(parts.length - 1)} times`);
  }
  return parts.join(JSON.stringify(buildId));
}

export function kernelBuildIdPlugin({ wasmFile, moduleFile }) {
  let buildId = '';
  let stamped = false;
  return {
    name: 'kernel-build-id',
    buildStart() {
      buildId = kernelBuildId(readFileSync(wasmFile));
      stamped = false;
      this.addWatchFile(wasmFile);
    },
    transform(code, id) {
      if (id !== moduleFile) return null;
      stamped = true;
      return { code: stampBuildId(code, buildId), map: null };
    },
    buildEnd(error) {
      if (!error && !stamped) this.error(`${moduleFile} was not in the build, so KERNEL_BUILD_ID is unset`);
    },
  };
}
