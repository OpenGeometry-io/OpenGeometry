import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import {
  OGError, OpenGeometry, Solid, OG_PRIMITIVE_POLYHEDRON, OG_TRANSFORM_TRANSLATE,
} from '../../../dist/index.js';
import { boot, failsWith } from './support.mjs';

const PROBES = fixture('probe-solids.json');
const SEQUENCES = fixture('edits.json');

function fixture(name) {
  return JSON.parse(readFileSync(
    new URL(`../../../opengeometry/tests/fixtures/polyhedron/${name}`, import.meta.url), 'utf8',
  ));
}

function probeNamed(name) {
  return PROBES.find((probe) => probe.name === name);
}

function live(name, shape) {
  return new Solid(OG_PRIMITIVE_POLYHEDRON, shape, { ogId: name });
}

function liveAnswers(solid, heights) {
  return {
    volume: solid.planarVolume(),
    heights: solid.heightBounds(),
    outline: solid.planOutline(),
    sections: heights.map((height) => solid.sectionAtHeight(height)),
    faces: solid.polyhedronFaces(),
  };
}

function plainAnswers(shape, heights) {
  return {
    volume: OpenGeometry.polyhedronVolume(shape),
    heights: OpenGeometry.polyhedronHeightBounds(shape),
    outline: OpenGeometry.polyhedronPlanOutline(shape),
    sections: heights.map((height) => OpenGeometry.polyhedronSectionAtHeight(shape, height)),
    faces: OpenGeometry.polyhedronFaces(shape),
  };
}

function ringArea(ring) {
  return ring.reduce((sum, [x, z], index) => {
    const [nextX, nextZ] = ring[(index + 1) % ring.length];
    return sum + (x * nextZ - nextX * z) / 2;
  }, 0);
}

function assertNear(actual, expected, name) {
  assert.equal(Math.abs(actual - expected) < 1e-9, true, `${name}: ${actual} is not ${expected}`);
}

function assertRegion(regions, { area, corners, holes }, name) {
  assert.equal(regions.length, 1, name);
  const [region] = regions;
  assert.equal(region.outer.length, corners, name);
  assert.equal(region.holes.length, holes, name);
  assert.equal(ringArea(region.outer) < 0, true, name);
  assert.equal(region.holes.every((hole) => ringArea(hole) > 0), true, name);
  assertNear(-[region.outer, ...region.holes].reduce((sum, ring) => sum + ringArea(ring), 0), area, name);
}

function assertAnswers(answers, probe) {
  assertNear(answers.volume, probe.volume, probe.name);
  assert.deepEqual(answers.heights, { lo: probe.heights[0], hi: probe.heights[1] });
  assertRegion(answers.outline, probe.outline, probe.name);
  for (const [index, section] of answers.sections.entries()) assertRegion(section, probe.sections[index], probe.name);
}

test('every probe solid gives its numbers from the live solid and from the plain shape', async () => {
  await boot();
  for (const probe of PROBES) {
    const heights = probe.sections.map((section) => section.height);
    const answers = liveAnswers(live(`numbers ${probe.name}`, probe.shape), heights);
    assertAnswers(answers, probe);
    assert.deepEqual(plainAnswers(probe.shape, heights), answers);
  }
});

test('the face list names the saved face and corner ids of every probe solid', async () => {
  await boot();
  for (const { name, shape } of PROBES) {
    const idsOf = (ring) => ring.map((corner) => shape.cornerIds[corner]);
    const expected = shape.faces.map((ring, index) => ({
      id: shape.faceIds[index],
      corners: idsOf(ring),
      holes: (shape.holes?.[index] ?? []).map(idsOf),
    }));
    const listed = live(`faces ${name}`, shape).polyhedronFaces();
    assert.deepEqual(listed.map(({ id, corners, holes }) => ({ id, corners, holes })), expected);
  }
});

test('a probe solid that is moved, saved as text and opened again is the same shape', async () => {
  await boot();
  for (const probe of PROBES) {
    const solid = live(`saved ${probe.name}`, probe.shape);
    solid.transform(OG_TRANSFORM_TRANSLATE, { offset: [10, 20, 30] });
    const text = JSON.stringify(solid.getPolyhedron());
    assert.deepEqual(JSON.parse(text), probe.shape);
    assert.deepEqual(live(`opened ${probe.name}`, JSON.parse(text)).getPolyhedron(), probe.shape);
  }
});

test('a mirrored probe solid keeps its ids and answers with the same numbers after a save', async () => {
  await boot();
  for (const probe of PROBES) {
    const solid = live(`mirrored ${probe.name}`, probe.shape);
    solid.mirror({ origin: [2, 0, 0], normal: [1, 0, 0] });
    const shape = JSON.parse(JSON.stringify(solid.getPolyhedron()));
    assert.deepEqual(shape.faceIds, probe.shape.faceIds);
    assert.deepEqual(shape.cornerIds, probe.shape.cornerIds);
    assertAnswers(plainAnswers(shape, probe.sections.map((section) => section.height)), probe);
  }
});

test('edits make each probe solid and report the same on a live solid and on a plain shape', async () => {
  await boot();
  for (const { name, start, steps, result } of SEQUENCES) {
    const solid = live(`edited ${name}`, probeNamed(start).shape);
    let shape = probeNamed(start).shape;
    for (const { edit, report } of steps) {
      const plain = OpenGeometry.editPolyhedron(shape, edit);
      assert.deepEqual(solid.editPolyhedron(edit), plain, name);
      assert.deepEqual(plain.report, report, name);
      shape = plain.shape;
    }
    const probe = probeNamed(result);
    assert.deepEqual(solid.getPolyhedron(), shape);
    assert.equal(shape.faces.length, probe.shape.faces.length, name);
    assertAnswers(liveAnswers(solid, probe.sections.map((section) => section.height)), probe);
  }
});

test('a corner pushed to or through the floor is refused and the solid keeps its shape and volume', async () => {
  await boot();
  const { shape, volume } = probeNamed('box');
  const solid = live('through the floor', shape);
  const before = solid.getBrep();
  for (const { down, crossed } of [{ down: -3, crossed: [100, 121] }, { down: -4, crossed: [100, 107] }]) {
    const edit = JSON.parse(`{"moveCorner":{"corner":882,"offset":[-3,${String(down)},-3]}}`);
    assert.throws(() => solid.editPolyhedron(edit), (error) => {
      if (!(error instanceof OGError)) return false;
      assert.deepEqual(JSON.parse(JSON.stringify(error.details)), { faces: crossed });
      return error.code === 'SelfIntersection';
    });
    assert.throws(() => OpenGeometry.editPolyhedron(shape, edit), failsWith('SelfIntersection'));
  }
  assert.deepEqual(solid.getPolyhedron(), shape);
  assert.deepEqual(solid.getBrep(), before);
  assertNear(solid.planarVolume(), volume, 'box');
});
