import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as THREE from 'three';
import { OpenGeometry, Solid, OG_PRIMITIVE_SPHERE, OG_TRANSFORM_TRANSLATE } from '../../../dist/index.js';
import * as TESTING from '../../../dist/testing.js';
import { boot, cuboid } from './support.mjs';

const RENDERER = { info: { render: { frame: 1 } }, getDrawingBufferSize: (target) => target.set(1000, 1000) };

async function fresh() {
  await boot();
  OpenGeometry.reset();
}

function camera(target) {
  const view = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 1000);
  view.zoom = 1 / (1000 * target);
  view.updateProjectionMatrix();
  view.updateMatrixWorld();
  return view;
}

async function detailedSphere(ogId) {
  await fresh();
  const scene = new THREE.Scene();
  const sphere = new Solid(OG_PRIMITIVE_SPHERE, { radius: 1 }, { ogId });
  scene.add(sphere);
  scene.updateMatrixWorld(true);
  Reflect.apply(OpenGeometry.observeCamera, OpenGeometry, [RENDERER, camera(2 ** -10)]);
  await OpenGeometry.settled();
  return { scene, sphere };
}

function addCopies(scene, sphere, prefix) {
  const copies = [];
  for (let index = 0; index < 128; index++) {
    const copy = sphere.instance({ ogId: `${prefix}-${String(index)}` });
    copies.push(copy);
    scene.add(copy);
  }
  return copies;
}

test('shared instances have a bounded preview before the first overview draw', async () => {
  const { scene, sphere } = await detailedSphere('preview-sphere');
  const detailed = sphere.record;
  assert(detailed && detailed.triangles > 10000);
  const copies = addCopies(scene, sphere, 'preview-copy');
  try {
    scene.updateMatrixWorld(true);
    RENDERER.info.render.frame++;
    Reflect.apply(scene.onBeforeRender, scene, [RENDERER, scene, camera(0.05)]);
    assert(sphere.record && sphere.record.bucket > detailed.bucket);
    assert(sphere.record.triangles * (copies.length + 1) <= 1_000_000);
    assert(copies.every((copy) => copy.record === sphere.record));
  } finally {
    for (const copy of copies) copy.dispose();
    sphere.dispose();
  }
});

test('an explicit deflection keeps its detailed record during a shared overview', async () => {
  const { scene, sphere } = await detailedSphere('override-preview');
  const detailed = sphere.record;
  assert(detailed);
  const copies = addCopies(scene, sphere, 'override-copy');
  try {
    const { shapeId, shapeRevision } = sphere.lastInfo;
    assert(shapeId && shapeRevision !== null);
    const preview = TESTING.runtime().records.coarsest(shapeId, shapeRevision);
    assert(preview && preview.bucket > detailed.bucket);
    sphere.setAppearance({ deflection: detailed.bucket });
    scene.updateMatrixWorld(true);
    RENDERER.info.render.frame++;
    Reflect.apply(scene.onBeforeRender, scene, [RENDERER, scene, camera(0.05)]);
    assert.equal(sphere.record, detailed);
    assert(copies.every((copy) => copy.record === detailed));
  } finally {
    for (const copy of copies) copy.dispose();
    sphere.dispose();
  }
});

test('the last shared body restores the scene render callback on disposal', async () => {
  const { scene, sphere } = await detailedSphere('hook-sphere');
  let calls = 0;
  const original = () => { calls++; };
  scene.onBeforeRender = original;
  const copies = addCopies(scene, sphere, 'hook-copy');
  const disposed = new Set();
  let sphereDisposed = false;
  try {
    scene.updateMatrixWorld(true);
    assert.notEqual(scene.onBeforeRender, original);
    Reflect.apply(scene.onBeforeRender, scene, [RENDERER, scene, camera(0.05)]);
    assert.equal(calls, 1);
    for (const copy of copies) { copy.dispose(); disposed.add(copy); }
    assert.notEqual(scene.onBeforeRender, original);
    sphere.dispose();
    sphereDisposed = true;
    assert.equal(scene.onBeforeRender, original);
  } finally {
    for (const copy of copies) if (!disposed.has(copy)) copy.dispose();
    if (!sphereDisposed) sphere.dispose();
  }
});

test('near copies keep detail while far shared copies use the first-view preview', async () => {
  const { scene, sphere } = await detailedSphere('near-far-preview');
  const detailed = sphere.record;
  assert(detailed);
  const copies = addCopies(scene, sphere, 'far-copy');
  try {
    for (const copy of copies) copy.transform(OG_TRANSFORM_TRANSLATE, { offset: [0, 0, -200] });
    OpenGeometry.flush();
    scene.updateMatrixWorld(true);
    const view = new THREE.PerspectiveCamera(60, 1, 0.1, 500);
    view.position.set(0, 0, 3);
    view.lookAt(0, 0, 0);
    view.updateMatrixWorld();
    RENDERER.info.render.frame++;
    Reflect.apply(scene.onBeforeRender, scene, [RENDERER, scene, view]);
    assert.equal(sphere.record, detailed);
    assert(copies.every((copy) => copy.record && copy.record.bucket > detailed.bucket));
    await OpenGeometry.settled();
    assert(copies.every((copy) => copy.record === sphere.record));
  } finally {
    for (const copy of copies) copy.dispose();
    sphere.dispose();
  }
});

test('registration during a render pass primes the next view after the pass', async () => {
  const { scene, sphere } = await detailedSphere('deferred-preview');
  scene.updateMatrixWorld(true);
  const copies = addCopies(scene, sphere, 'deferred-copy');
  try {
    await Promise.resolve();
    const shapeId = sphere.lastInfo.shapeId;
    assert(shapeId && TESTING.runtime().lod.previewGenerations.has(shapeId));
    scene.updateMatrixWorld(true);
    RENDERER.info.render.frame++;
    Reflect.apply(scene.onBeforeRender, scene, [RENDERER, scene, camera(0.05)]);
    assert(sphere.record && sphere.record.bucket > 2 ** -10);
  } finally {
    for (const copy of copies) copy.dispose();
    sphere.dispose();
  }
});

test('two scenes sharing a shape each receive and release their preview', async () => {
  const { scene: first, sphere } = await detailedSphere('two-scenes');
  const second = new THREE.Scene();
  const originalSecond = second.onBeforeRender;
  const copies = [];
  const disposed = new Set();
  let sphereDisposed = false;
  try {
    for (let index = 0; index < 64; index++) {
      const copy = sphere.instance({ ogId: `second-scene-copy-${String(index)}` });
      copies.push(copy);
      (index < 32 ? first : second).add(copy);
    }
    first.updateMatrixWorld(true);
    second.updateMatrixWorld(true);
    RENDERER.info.render.frame++;
    Reflect.apply(first.onBeforeRender, first, [RENDERER, first, camera(0.05)]);
    assert(sphere.record && sphere.record.bucket > 2 ** -10);
    RENDERER.info.render.frame++;
    Reflect.apply(second.onBeforeRender, second, [RENDERER, second, camera(0.05)]);
    assert(copies.slice(32).every((copy) => copy.record?.bucket === sphere.record?.bucket));
    for (const copy of copies.slice(0, 32)) { copy.dispose(); disposed.add(copy); }
    sphere.dispose();
    sphereDisposed = true;
    assert.notEqual(second.onBeforeRender, originalSecond);
    for (const copy of copies.slice(32)) { copy.dispose(); disposed.add(copy); }
    assert.equal(second.onBeforeRender, originalSecond);
  } finally {
    for (const copy of copies) if (!disposed.has(copy)) copy.dispose();
    if (!sphereDisposed) sphere.dispose();
  }
});

test('a scene with a nonwritable render callback remains usable', async () => {
  await fresh();
  const scene = new THREE.Scene();
  const original = scene.onBeforeRender;
  Object.defineProperty(scene, 'onBeforeRender', { value: original, writable: false });
  const body = cuboid('frozen-scene');
  try {
    scene.add(body);
    scene.updateMatrixWorld(true);
    assert.equal(scene.onBeforeRender, original);
  } finally {
    body.dispose();
  }
});
