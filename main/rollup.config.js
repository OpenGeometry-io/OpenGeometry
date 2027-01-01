import { nodeResolve } from '@rollup/plugin-node-resolve';
import typescript from '@rollup/plugin-typescript';
import { fileURLToPath } from 'node:url';
import { kernelBuildIdPlugin } from './scripts/build/build-id.mjs';

const BUILD_ID = {
  wasmFile: fileURLToPath(new URL('./opengeometry/pkg/opengeometry_bg.wasm', import.meta.url)),
  moduleFile: fileURLToPath(new URL('./opengeometry-three/src/build-id.ts', import.meta.url)),
};

export default [
  {
    input: {
      index: 'opengeometry-three/index.ts',
      testing: 'opengeometry-three/src/testing/internals.ts',
      'build-id': 'opengeometry-three/src/build-id.ts',
    },
    external: ['three', /^three\//],
    output: { dir: 'dist', format: 'esm', sourcemap: true, entryFileNames: '[name].js' },
    plugins: [nodeResolve(), typescript({ tsconfig: './tsconfig.json' }), kernelBuildIdPlugin(BUILD_ID)],
  },
  {
    input: 'opengeometry-three/src/rendering/tessellation-worker.ts',
    output: { file: 'dist/tessellation-worker.js', format: 'esm', sourcemap: true },
    plugins: [nodeResolve(), typescript({ tsconfig: './tsconfig.worker.json' })],
  },
];
