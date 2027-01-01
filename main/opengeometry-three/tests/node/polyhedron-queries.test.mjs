import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  OpenGeometry, Solid, Wire, OG_OPERATION_EXTRUDE, OG_OPERATION_SUBTRACT, OG_PRIMITIVE_CUBOID,
  OG_PRIMITIVE_CYLINDER, OG_PRIMITIVE_PARAMS_POLYHEDRON, OG_PRIMITIVE_POLYHEDRON, OG_PRIMITIVE_RECTANGLE,
  OG_TRANSFORM_TRANSLATE,
} from '../../../dist/index.js';
import { boot, failsWith } from './support.mjs';

const PLAN = [[0, 0], [4, 0], [4, 4], [0, 4]];
const YARD = [[1, 1], [3, 1], [3, 3], [1, 3]];
const BOX_FACES = [[0, 1, 2, 3], [7, 6, 5, 4], [4, 5, 1, 0], [5, 6, 2, 1], [6, 7, 3, 2], [7, 4, 0, 3]];
const YARD_FACES = [[8, 9, 13, 12], [9, 10, 14, 13], [10, 11, 15, 14], [11, 8, 12, 15]];

function level(corners, height) {
  return corners.map(([x, z]) => [x, height, z]);
}

function boxParams(top = PLAN) {
  return OG_PRIMITIVE_PARAMS_POLYHEDRON({ points: [...level(PLAN, 0), ...level(top, 3)], faces: BOX_FACES });
}

function taperParams() {
  return boxParams(YARD);
}

function courtyardParams() {
  return OG_PRIMITIVE_PARAMS_POLYHEDRON({
    points: [...level(PLAN, 0), ...level(PLAN, 3), ...level(YARD, 0), ...level(YARD, 3)],
    faces: [...BOX_FACES, ...YARD_FACES],
    holes: [[[11, 10, 9, 8]], [[12, 13, 14, 15]], [], [], [], [], [], [], [], []],
    faceIds: [20, 21, 22, 23, 24, 25, 26, 27, 28, 29],
    cornerIds: Array.from({ length: 16 }, (_, index) => 100 + index),
  });
}

function gableParams() {
  return OG_PRIMITIVE_PARAMS_POLYHEDRON({
    points: [...level(PLAN, 0), ...level(PLAN, 3), [0, 5, 2], [4, 5, 2]],
    faces: [
      [0, 1, 2, 3], [8, 9, 5, 4], [7, 6, 9, 8], [4, 5, 1, 0], [5, 9, 6, 2, 1], [6, 7, 3, 2], [7, 8, 4, 0, 3],
    ],
  });
}

function polyhedron(ogId, params) {
  return new Solid(OG_PRIMITIVE_POLYHEDRON, params, { ogId });
}

function answers(solid, height) {
  return {
    section: solid.sectionAtHeight(height),
    outline: solid.planOutline(),
    heights: solid.heightBounds(),
    volume: solid.planarVolume(),
    faces: solid.polyhedronFaces(),
  };
}

function plainAnswers(shape, height) {
  return {
    section: OpenGeometry.polyhedronSectionAtHeight(shape, height),
    outline: OpenGeometry.polyhedronPlanOutline(shape),
    heights: OpenGeometry.polyhedronHeightBounds(shape),
    volume: OpenGeometry.polyhedronVolume(shape),
    faces: OpenGeometry.polyhedronFaces(shape),
  };
}

function twiceArea(ring) {
  return ring.reduce((sum, [x, z], index) => {
    const [nextX, nextZ] = ring[(index + 1) % ring.length];
    return sum + x * nextZ - nextX * z;
  }, 0);
}

function sorted(ring) {
  return ring.toSorted(([ax, az], [bx, bz]) => ax - bx || az - bz);
}

function assertCorners(ring, expected) {
  assert.equal(ring.length, expected.length);
  const wanted = sorted(expected);
  for (const [index, [x, z]] of sorted(ring).entries()) {
    assert.equal(Math.hypot(x - wanted[index][0], z - wanted[index][1]) < 1e-9, true, JSON.stringify(ring));
  }
}

test('a polyhedron gives its stored shape with ring-order ids when none are given', async () => {
  await boot();
  const params = boxParams();
  const shape = polyhedron('shape-box', params).getPolyhedron();
  assert.deepEqual(shape, { ...params, faceIds: [0, 1, 2, 3, 4, 5], cornerIds: [0, 1, 2, 3, 4, 5, 6, 7] });
});

test('given holes, face ids and corner ids are stored and a rebuild from the shape keeps them', async () => {
  await boot();
  const params = courtyardParams();
  const solid = polyhedron('shape-yard', params);
  assert.deepEqual(solid.getPolyhedron(), params);
  solid.rebuild(OG_PRIMITIVE_POLYHEDRON, { ...params, points: params.points.map(([x, y, z]) => [x, y * 2, z]) });
  assert.deepEqual(solid.getPolyhedron()?.faceIds, params.faceIds);
  assert.equal(Math.abs(solid.planarVolume() - 72) < 1e-9, true);
});

test('the live solid and the plain shape give equal answers', async () => {
  await boot();
  const cases = { taper: taperParams(), courtyard: courtyardParams(), gable: gableParams() };
  for (const [name, params] of Object.entries(cases)) {
    const solid = polyhedron(`equal-${name}`, params);
    const shape = solid.getPolyhedron();
    for (const height of [0, 1.5, 3, 9]) assert.deepEqual(plainAnswers(shape, height), answers(solid, height));
    assert.deepEqual(plainAnswers(params, 1.5), answers(solid, 1.5));
  }
});

test('a taper section at mid height is a three metre square and its volume is 28', async () => {
  await boot();
  const { section, outline, heights, volume } = answers(polyhedron('taper', taperParams()), 1.5);
  assert.equal(section.length, 1);
  assertCorners(section[0].outer, [[0.5, 0.5], [3.5, 0.5], [3.5, 3.5], [0.5, 3.5]]);
  assertCorners(outline[0].outer, PLAN);
  assert.deepEqual(heights, { lo: 0, hi: 3 });
  assert.equal(Math.abs(volume - 28) < 1e-9, true);
});

test('a courtyard answers with one hole and its face list carries the given ids', async () => {
  await boot();
  const { section, outline, volume, faces } = answers(polyhedron('courtyard', courtyardParams()), 1.5);
  for (const regions of [section, outline]) {
    assert.equal(regions.length, 1);
    assert.equal(regions[0].holes.length, 1);
    assert.equal(Math.abs(twiceArea(regions[0].outer) + 32) < 1e-9, true);
    assert.equal(Math.abs(twiceArea(regions[0].holes[0]) - 8) < 1e-9, true);
  }
  assert.equal(Math.abs(volume - 36) < 1e-9, true);
  assert.deepEqual(faces.map((face) => face.id), courtyardParams().faceIds);
  const top = faces[1];
  assert.equal(Math.abs(top.normal[1] - 1) < 1e-12, true);
  assert.equal(Math.abs(top.area - 12) < 1e-9, true);
  assert.deepEqual(top.corners, [107, 106, 105, 104]);
  assert.deepEqual(top.holes, [[112, 113, 114, 115]]);
});

test('a section and a plan outline go into the region boolean as they are', async () => {
  await boot();
  const lifted = (ring) => ring.map(([x, z]) => ({ x, y: 0, z }));
  const regions = (list) => list.map(({ outer, holes }) => ({ outer: lifted(outer), holes: holes.map(lifted) }));
  const area = (list) => list.flatMap(({ outer, holes }) => [outer, ...holes])
    .reduce((sum, ring) => sum - twiceArea(ring.map(({ x, z }) => [x, z])) / 2, 0);
  const courtyard = regions(OpenGeometry.polyhedronPlanOutline(courtyardParams()));
  const taper = regions(OpenGeometry.polyhedronSectionAtHeight(taperParams(), 1.5));
  assert.equal(Math.abs(area(OpenGeometry.booleanRegions2D(courtyard, taper, 'intersection')) - 5) < 1e-9, true);
  assert.equal(Math.abs(area(OpenGeometry.booleanRegions2D(courtyard, taper, 'subtraction')) - 7) < 1e-9, true);
});

test('holes are one list for each face or left out', async () => {
  await boot();
  const params = boxParams();
  const listed = { ...params, holes: params.faces.map(() => []) };
  assert.equal(OpenGeometry.polyhedronVolume(params), OpenGeometry.polyhedronVolume(listed));
  assert.deepEqual(polyhedron('listed', listed).getPolyhedron(), polyhedron('left-out', params).getPolyhedron());
  assert.throws(() => OpenGeometry.polyhedronVolume({ ...params, holes: [] }), failsWith('InvalidParameter'));
});

test('the answers stay in the coordinates of the solid when it is moved', async () => {
  await boot();
  const solid = polyhedron('moved', taperParams());
  const before = answers(solid, 1.5);
  solid.transform(OG_TRANSFORM_TRANSLATE, { offset: [10, 20, 30] });
  assert.deepEqual(answers(solid, 1.5), before);
});

test('an extrusion and a cut solid answer every query but the one that needs face ids', async () => {
  await boot();
  const profile = new Wire(OG_PRIMITIVE_RECTANGLE, { width: 4, breadth: 4 }, { ogId: 'extrusion-profile' });
  const extrusion = new Solid(OG_OPERATION_EXTRUDE, { profile, distance: 3 }, { ogId: 'extrusion' });
  const cut = polyhedron('cut', boxParams());
  assert.notEqual(cut.getPolyhedron(), null);
  const tool = new Solid(OG_PRIMITIVE_CUBOID, { width: 2, height: 9, depth: 2 }, { ogId: 'cut-tool' });
  tool.transform(OG_TRANSFORM_TRANSLATE, { offset: [2, -1, 2] });
  cut.operate(OG_OPERATION_SUBTRACT, { tools: [tool] });
  for (const { solid, volume } of [{ solid: extrusion, volume: 48 }, { solid: cut, volume: 36 }]) {
    assert.equal(solid.getPolyhedron(), null);
    assert.equal(solid.sectionAtHeight(1).length, 1);
    assert.equal(solid.planOutline().length, 1);
    assert.deepEqual(solid.heightBounds(), { lo: 0, hi: 3 });
    assert.equal(Math.abs(solid.planarVolume() - volume) < 1e-9, true);
    assert.throws(() => solid.polyhedronFaces(), failsWith('InvalidOperand'));
  }
});

test('every query refuses a curved solid as UnsupportedGeometry', async () => {
  await boot();
  const round = new Solid(OG_PRIMITIVE_CYLINDER, { radius: 1, height: 2 }, { ogId: 'round' });
  const queries = [
    () => round.sectionAtHeight(1), () => round.planOutline(), () => round.heightBounds(),
    () => round.planarVolume(), () => round.polyhedronFaces(),
  ];
  for (const query of queries) assert.throws(query, failsWith('UnsupportedGeometry'));
});

test('ids up to the largest safe whole number are kept and any other id is refused', async () => {
  await boot();
  const largest = 9007199254740991;
  const params = boxParams();
  const kept = {
    ...params, faceIds: [largest, 1, 2, 3, 4, 5], cornerIds: [0, 1, 2, 3, 4, 5, 6, largest],
  };
  const solid = polyhedron('safe-ids', kept);
  assert.deepEqual(solid.getPolyhedron(), kept);
  assert.equal(solid.polyhedronFaces()[0]?.id, largest);
  for (const id of [largest + 1, 2 ** 60, -1, 0.5, Number.NaN]) {
    for (const wrong of [
      { ...kept, faceIds: [id, 1, 2, 3, 4, 5] }, { ...kept, cornerIds: [id, 1, 2, 3, 4, 5, 6, 7] },
    ]) {
      assert.throws(() => polyhedron('wrong-ids', wrong), failsWith('InvalidParameter'));
      assert.throws(() => solid.rebuild(OG_PRIMITIVE_POLYHEDRON, wrong), failsWith('InvalidParameter'));
      assert.throws(() => OpenGeometry.polyhedronVolume(wrong), failsWith('InvalidParameter'));
    }
  }
  assert.deepEqual(solid.getPolyhedron(), kept);
});

test('a height that is not a number and a bad shape are refused', async () => {
  await boot();
  const solid = polyhedron('refusals', boxParams());
  for (const height of [Number.NaN, Number.POSITIVE_INFINITY]) {
    assert.throws(() => solid.sectionAtHeight(height), failsWith('InvalidParameter'));
    assert.throws(() => OpenGeometry.polyhedronSectionAtHeight(boxParams(), height), failsWith('InvalidParameter'));
  }
  const repeatedId = JSON.stringify({ ...boxParams(), faceIds: [0, 0, 1, 2, 3, 4] });
  for (const shape of ['null', '[]', '{"points":[]}', repeatedId]) {
    assert.throws(() => OpenGeometry.polyhedronVolume(JSON.parse(shape)), failsWith('InvalidParameter'));
  }
});
