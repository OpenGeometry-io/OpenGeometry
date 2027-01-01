import assert from 'node:assert/strict';
import { test } from 'node:test';
import { checkStoreyWork } from './storey-work.mjs';

const VALID = {
  walls: 200, uniqueWalls: 200, instances: 1000, openingsPerWall: { min: 4, max: 4 },
  failed: 0, backend: 'worker', renderFlushes: 1, geometryCount: 204,
  firstSubmission: { triangles: 1000000, calls: 1212 },
  secondSubmission: { triangles: 91992, calls: 1212 },
  renderMs: 10, buildAndRenderMs: 80, settlementMs: 100, buildAndSecondSubmitMs: 200,
  representativePick: { ogId: 'storey-wall-0', shapeRevision: 1, faceId: 25 },
};

test('storey work accepts populated bounded submissions', () => {
  assert.equal(checkStoreyWork(VALID, 'worker'), undefined);
});

for (const { name, change } of [
  { name: 'missing measurement', change: { firstSubmission: undefined } },
  { name: 'missing settled measurement', change: { secondSubmission: undefined } },
  { name: 'blank first view', change: { firstSubmission: { triangles: 0, calls: 1212 } } },
  { name: 'nearly empty first view', change: { firstSubmission: { triangles: 1, calls: 1212 } } },
  { name: 'missing first timing', change: { buildAndRenderMs: undefined } },
  { name: 'original detailed spike', change: { firstSubmission: { triangles: 92979692, calls: 1212 } } },
  { name: 'excessive first to settled ratio', change: { firstSubmission: { triangles: 1500000, calls: 1212 } } },
  { name: 'lost bodies', change: { secondSubmission: { triangles: 0, calls: 0 } } },
  { name: 'silent fallback', change: { backend: 'inline' } },
  { name: 'changed picking', change: { representativePick: undefined } },
]) {
  test(`storey work rejects ${name}`, () => {
    assert.throws(() => checkStoreyWork({ ...VALID, ...change }, 'worker'));
  });
}
