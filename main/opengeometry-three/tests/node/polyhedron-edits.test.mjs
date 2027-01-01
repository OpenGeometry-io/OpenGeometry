import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  OGError, OpenGeometry, Solid, OG_OPERATION_SUBTRACT, OG_PRIMITIVE_CUBOID, OG_PRIMITIVE_PARAMS_POLYHEDRON,
  OG_PRIMITIVE_POLYHEDRON,
} from '../../../dist/index.js';
import { ensureGeometry } from '../../../dist/testing.js';
import { boot, failsWith } from './support.mjs';

const TOP = 11;
const EMPTY = { created: [], removed: [], merged: [], folded: [] };
const SPLIT = edit('splitFace', {
  face: TOP,
  from: { edge: { corners: [27, 24], distance: 2 } },
  to: { edge: { corners: [25, 26], distance: 2 } },
});
const THROUGH_THE_FLOOR = edit('moveCorner', { corner: 26, offset: [-3, -4, -3] });

function edit(name, fields) {
  return JSON.parse(JSON.stringify({ [name]: fields }));
}

function boxShape() {
  return OG_PRIMITIVE_PARAMS_POLYHEDRON({
    points: [[0, 0, 0], [4, 0, 0], [4, 0, 4], [0, 0, 4], [0, 3, 0], [4, 3, 0], [4, 3, 4], [0, 3, 4]],
    faces: [[0, 1, 2, 3], [7, 6, 5, 4], [4, 5, 1, 0], [5, 6, 2, 1], [6, 7, 3, 2], [7, 4, 0, 3]],
    faceIds: [10, TOP, 12, 13, 14, 15],
    cornerIds: [20, 21, 22, 23, 24, 25, 26, 27],
  });
}

function box(ogId) {
  return new Solid(OG_PRIMITIVE_POLYHEDRON, boxShape(), { ogId });
}

function state(solid) {
  return {
    shape: solid.getPolyhedron(), brep: solid.getBrep(), volume: solid.planarVolume(),
  };
}

function refusal(block) {
  try {
    block();
  } catch (error) {
    if (!(error instanceof OGError)) throw error;
    return JSON.parse(JSON.stringify({ code: error.code, message: error.message, details: error.details }));
  }
  throw new Error('the edit was not refused');
}

function prism(sides) {
  const low = Array.from({ length: sides }, (_, index) => index);
  const ring = (height) => low.map((index) => {
    const angle = 2 * Math.PI * index / sides;
    return [10 * Math.cos(angle), height, 10 * Math.sin(angle)];
  });
  const walls = low.map((index) => {
    const next = (index + 1) % sides;
    return [index, sides + index, sides + next, next];
  });
  return { points: [...ring(0), ...ring(3)], faces: [low, low.map((index) => sides + index).reverse(), ...walls] };
}

function meshHeight(solid) {
  ensureGeometry(solid, true);
  const { geometry } = solid.surface;
  geometry.computeBoundingBox();
  const bounds = geometry.boundingBox;
  return bounds && bounds.max.y - bounds.min.y;
}

function assertVolume(actual, expected) {
  assert.equal(Math.abs(actual - expected) < 1e-9, true, `${actual} is not ${expected}`);
}

test('each edit gives the same shape and report on a live solid and on a plain shape', async () => {
  await boot();
  const cases = [
    { change: edit('moveFace', { face: TOP, distance: 1 }), volume: 64, faces: 6 },
    { change: edit('extrudeFace', { face: TOP, distance: 1 }), volume: 64, faces: 6 },
    { change: edit('moveEdge', { edge: [25, 24], offset: [0, 0, 1] }), volume: 42, faces: 6 },
    { change: edit('moveCorner', { corner: 26, offset: [-0.5, -0.5, -0.5] }), volume: 134 / 3, faces: 9 },
    { change: SPLIT, volume: 48, faces: 7 },
  ];
  for (const [index, { change, volume, faces }] of cases.entries()) {
    const solid = box(`edit-${String(index)}`);
    const before = boxShape();
    const live = solid.editPolyhedron(change);
    assert.deepEqual(OpenGeometry.editPolyhedron(before, change), live);
    assert.deepEqual(before, boxShape());
    assert.deepEqual(solid.getPolyhedron(), live.shape);
    assert.equal(live.shape.faces.length, faces);
    assertVolume(solid.planarVolume(), volume);
    assertVolume(OpenGeometry.polyhedronVolume(live.shape), volume);
  }
});

test('a report names the faces that an edit creates, folds, merges and removes', async () => {
  await boot();
  const solid = box('reports');
  assert.deepEqual(solid.editPolyhedron(SPLIT).report, { ...EMPTY, created: [16] });
  const step = solid.editPolyhedron(edit('extrudeFace', { face: 16, distance: 1 }));
  assert.deepEqual(step.report, { ...EMPTY, created: [17] });
  assertVolume(solid.planarVolume(), 56);
  const back = solid.editPolyhedron(edit('extrudeFace', { face: 16, distance: -1 }));
  assert.deepEqual(back.report, { ...EMPTY, removed: [16, 17], merged: [[TOP, 16]] });
  assert.deepEqual(back.shape.faceIds, boxShape().faceIds);
  assertVolume(solid.planarVolume(), 48);
  const { folded } = solid.editPolyhedron(edit('moveCorner', { corner: 26, offset: [-0.5, -0.5, -0.5] })).report;
  assert.deepEqual(folded.map(([face]) => face), [TOP, 13, 14]);
});

test('a refused edit carries its code and the two face ids and changes nothing', async () => {
  await boot();
  const solid = box('refused');
  const before = state(solid);
  const live = refusal(() => solid.editPolyhedron(THROUGH_THE_FLOOR));
  assert.equal(live.code, 'SelfIntersection');
  assert.deepEqual(live.details, { faces: [10, TOP] });
  assert.deepEqual(refusal(() => OpenGeometry.editPolyhedron(boxShape(), THROUGH_THE_FLOOR)), live);
  const others = [
    { change: edit('moveFace', { face: 99, distance: 1 }), code: 'InvalidParameter' },
    { change: edit('moveFace', { face: TOP, distance: Number.NaN }), code: 'InvalidParameter' },
    { change: edit('moveFace', { face: TOP, distance: 1, side: 2 }), code: 'InvalidParameter' },
    { change: edit('moveCorner', { corner: 2 ** 53, offset: [0, 1, 0] }), code: 'InvalidParameter' },
    { change: edit('turnFace', { face: TOP }), code: 'InvalidParameter' },
    { change: null, code: 'InvalidParameter' },
    { change: edit('moveFace', { face: TOP, distance: -4 }), code: 'InvalidTopology' },
  ];
  for (const { change, code } of others) {
    assert.throws(() => solid.editPolyhedron(change), failsWith(code));
    assert.throws(() => OpenGeometry.editPolyhedron(boxShape(), change), failsWith(code));
  }
  assert.deepEqual(state(solid), before);
});

test('a move by zero keeps the shape and reports nothing', async () => {
  await boot();
  const solid = box('zero');
  const before = solid.getPolyhedron();
  const { shapeRevision } = solid.lastInfo;
  for (const change of [
    edit('moveFace', { face: TOP, distance: 0 }), edit('extrudeFace', { face: TOP, distance: 0 }),
    edit('moveEdge', { edge: [24, 25], offset: [0, 0, 0] }), edit('moveCorner', { corner: 26, offset: [0, 0, 0] }),
  ]) {
    assert.deepEqual(solid.editPolyhedron(change), { shape: before, report: EMPTY });
    assert.equal(solid.lastInfo.shapeRevision, shapeRevision);
    assert.deepEqual(OpenGeometry.editPolyhedron(boxShape(), change), { shape: before, report: EMPTY });
  }
  assert.deepEqual(solid.getPolyhedron(), before);
});

test('an edit of a shared shape needs all instances and a cut solid has no shape to edit', async () => {
  await boot();
  const solid = box('shared');
  const twin = solid.instance({ ogId: 'shared-twin' });
  const raise = edit('moveFace', { face: TOP, distance: 1 });
  assert.throws(() => solid.editPolyhedron(raise), failsWith('SharedShape'));
  solid.editPolyhedron(raise, { instances: 'all' });
  assertVolume(twin.planarVolume(), 64);
  const cut = box('cut-edit');
  cut.operate(OG_OPERATION_SUBTRACT, {
    tools: [new Solid(OG_PRIMITIVE_CUBOID, { width: 1, height: 1, depth: 1 }, { ogId: 'cut-edit-tool' })],
  });
  assert.throws(() => cut.editPolyhedron(raise), failsWith('InvalidOperand'));
});

test('the mesh follows an edit and stays the same after a refused one', async () => {
  await boot();
  const solid = box('mesh');
  assert.equal(meshHeight(solid), 3);
  solid.editPolyhedron(edit('moveFace', { face: TOP, distance: 1 }));
  assert.equal(meshHeight(solid), 4);
  const { geometry } = solid.surface;
  const inward = edit('moveFace', { face: TOP, distance: -5 });
  assert.throws(() => solid.editPolyhedron(inward), failsWith('InvalidTopology'));
  assert.equal(meshHeight(solid), 4);
  assert.equal(solid.surface.geometry, geometry);
});

test('a refusal is the same error on a live solid and on a plain shape', async () => {
  await boot();
  const largest = 9007199254740991;
  const shape = { ...boxShape(), faceIds: [10, TOP, 12, 13, 14, largest] };
  const cases = [
    { from: shape, change: SPLIT, code: 'InvalidParameter' },
    { from: boxShape(), change: edit('moveFace', { face: 99, distance: 1 }), code: 'InvalidParameter' },
    { from: boxShape(), change: edit('moveFace', { face: TOP, distance: -4 }), code: 'InvalidTopology' },
    { from: boxShape(), change: THROUGH_THE_FLOOR, code: 'SelfIntersection' },
  ];
  for (const [index, { from, change, code }] of cases.entries()) {
    const solid = new Solid(OG_PRIMITIVE_POLYHEDRON, from, { ogId: `same-${String(index)}` });
    const live = refusal(() => solid.editPolyhedron(change));
    assert.equal(live.code, code);
    assert.deepEqual(refusal(() => OpenGeometry.editPolyhedron(from, change)), live);
  }
});

test('a live solid has the size limit of the world graph and a plain shape does not', async () => {
  await boot();
  const far = edit('moveFace', { face: TOP, distance: 1e300 });
  const solid = box('far');
  assert.equal(refusal(() => solid.editPolyhedron(far)).code, 'LimitExceeded');
  assert.deepEqual(solid.getPolyhedron(), boxShape());
  assert.equal(OpenGeometry.editPolyhedron(boxShape(), far).shape.points[4]?.[1], 1e300);
});

test('a saved shape above the parameter limit is refused and a mark restores the solid', async () => {
  await boot();
  const solid = new Solid(OG_PRIMITIVE_POLYHEDRON, prism(600), { ogId: 'many-sides' });
  const saved = solid.getPolyhedron();
  assert(saved);
  const mark = OpenGeometry.mark();
  solid.editPolyhedron(edit('moveFace', { face: 1, distance: 1 }));
  assert.throws(() => solid.rebuild(OG_PRIMITIVE_POLYHEDRON, saved), failsWith('LimitExceeded'));
  mark.rollback();
  mark.release();
  assert.deepEqual(solid.getPolyhedron(), saved);
});
