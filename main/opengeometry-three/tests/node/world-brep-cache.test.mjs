import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  OpenGeometry, Solid, SystemAssembly, OG_OPERATION_SUBTRACT, OG_PRIMITIVE_CUBOID, OG_TRANSFORM_ROTATE,
  OG_TRANSFORM_TRANSLATE,
} from '../../../dist/index.js';
import { graph, runtime } from '../../../dist/testing.js';
import { boot, cuboid } from './support.mjs';

const CACHE_CHARS = 16 * 1024 * 1024;

function countKernelReads() {
  const kernel = graph();
  const read = Object.getPrototypeOf(kernel).worldBrep;
  const counter = { reads: 0, kernel: (ogId) => JSON.parse(Reflect.apply(read, kernel, [ogId])) };
  kernel.worldBrep = (ogId) => {
    counter.reads += 1;
    return Reflect.apply(read, kernel, [ogId]);
  };
  counter.stop = () => { Reflect.deleteProperty(kernel, 'worldBrep'); };
  return counter;
}

function placedBox(ogId, parent) {
  const body = new Solid(OG_PRIMITIVE_CUBOID, { width: 2, height: 1, depth: 1 }, { ogId, parent });
  body.transform(OG_TRANSFORM_ROTATE, { axis: [0.2, 1, 0.3], degrees: 25 });
  return body;
}

test('a second getWorldBrep of an unchanged body does not read the kernel again and equals the first', async () => {
  await boot();
  const body = placedBox('cache-twice');
  const counter = countKernelReads();
  try {
    const first = body.getWorldBrep();
    const second = body.getWorldBrep();
    assert.equal(counter.reads, 1);
    assert.deepEqual(second, first);
    assert.deepEqual(second, counter.kernel(body.ogId));
  } finally {
    counter.stop();
    OpenGeometry.reset();
  }
});

test('an edit elsewhere keeps the read, and a move of the body or of its assembly reads the new BRep', async () => {
  await boot();
  const site = new SystemAssembly({ ogId: 'cache-site' });
  const body = placedBox('cache-moved', site);
  const other = cuboid('cache-other');
  const counter = countKernelReads();
  try {
    const first = body.getWorldBrep();
    other.transform(OG_TRANSFORM_TRANSLATE, { offset: [0, 5, 0] });
    assert.deepEqual(body.getWorldBrep(), first);
    assert.equal(counter.reads, 1);
    site.transform(OG_TRANSFORM_TRANSLATE, { offset: [3, 0, 0] });
    const afterSite = body.getWorldBrep();
    assert.equal(counter.reads, 2);
    assert.notEqual(JSON.stringify(afterSite), JSON.stringify(first));
    assert.deepEqual(afterSite, counter.kernel(body.ogId));
    body.transform(OG_TRANSFORM_TRANSLATE, { offset: [0, 0, 1] });
    assert.deepEqual(body.getWorldBrep(), counter.kernel(body.ogId));
    assert.equal(counter.reads, 3);
  } finally {
    counter.stop();
    OpenGeometry.reset();
  }
});

test('a boolean, a rebuild and a rollback each give the kernel\'s current world BRep', async () => {
  await boot();
  const body = placedBox('cache-edited');
  const tool = cuboid('cache-tool', 0.5);
  const counter = countKernelReads();
  try {
    const original = body.getWorldBrep();
    const mark = OpenGeometry.mark();
    body.operate(OG_OPERATION_SUBTRACT, { tools: [tool] });
    assert.deepEqual(body.getWorldBrep(), counter.kernel(body.ogId));
    body.rebuild(OG_PRIMITIVE_CUBOID, { width: 3, height: 1, depth: 1 });
    const rebuilt = body.getWorldBrep();
    assert.deepEqual(rebuilt, counter.kernel(body.ogId));
    assert.notEqual(JSON.stringify(rebuilt), JSON.stringify(original));
    mark.rollback();
    assert.deepEqual(body.getWorldBrep(), original);
    assert.deepEqual(body.getWorldBrep(), counter.kernel(body.ogId));
  } finally {
    counter.stop();
    OpenGeometry.reset();
  }
});

test('each read is a fresh object, so changing one result does not change the next', async () => {
  await boot();
  const body = placedBox('cache-fresh');
  const counter = countKernelReads();
  try {
    const first = body.getWorldBrep();
    const position = first.topology.vertices[0]?.position;
    assert(position);
    position[0] = 1e6;
    first.topology.faces.length = 0;
    const second = body.getWorldBrep();
    assert.notEqual(second, first);
    assert.deepEqual(second, counter.kernel(body.ogId));
    assert.equal(counter.reads, 1);
  } finally {
    counter.stop();
    OpenGeometry.reset();
  }
});

function cachedChars() {
  return [...runtime().worldBreps.entries.values()].reduce((sum, entry) => sum + entry.text.length, 0);
}

test('a disposed body leaves no cached BRep and the cache never holds more than its character budget', async () => {
  await boot();
  try {
    const kept = placedBox('cache-kept');
    kept.getWorldBrep();
    const disposed = placedBox('cache-disposed');
    disposed.getWorldBrep();
    disposed.dispose();
    assert.equal(runtime().worldBreps.entries.has('cache-disposed'), false);
    assert.equal(runtime().worldBreps.chars, cachedChars());
    const bodies = Array.from({ length: 1500 }, (_, index) => cuboid(`cache-many-${String(index)}`));
    for (const body of bodies) body.getWorldBrep();
    assert(cachedChars() <= CACHE_CHARS);
    assert.equal(runtime().worldBreps.chars, cachedChars());
    assert(runtime().worldBreps.entries.has('cache-many-1499'));
    assert.equal(runtime().worldBreps.entries.has('cache-kept'), false);
  } finally {
    OpenGeometry.reset();
  }
});
