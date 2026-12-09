import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  OpenGeometry, Solid, Wire, OG_OPERATION_EXTRUDE, OG_PRIMITIVE_CIRCLE, OG_PRIMITIVE_POLYLINE,
  OG_PRIMITIVE_RECTANGLE, OG_TRANSFORM_TRANSLATE,
} from '../../../dist/index.js';
import { boot, failsWith } from './support.mjs';

const OUTER_POINTS = [[-5, 0, 4], [-5, 0, -4], [5, 0, -4], [5, 0, 4]];
const HOLE_POINTS = [[1, 0, 1], [3, 0, 1], [3, 0, -1], [1, 0, -1]];
function wire(ogId, points) {
  return new Wire(OG_PRIMITIVE_POLYLINE, { points, closed: true }, { ogId });
}

function create(profile, holes = []) {
  return Solid.createExtrusionWithReceipt({ profile, holes, distance: -3 }, { ogId: 'solid' });
}

function assertCap(topology, id, y) {
  const uses = topology.halfedges.filter((use) => use.face === id);
  assert(uses.length > 0);
  assert(uses.every((use) => Math.abs(topology.vertices[use.from].position[1] - y) < 1e-9));
}

function assertRing(ring, source, topology) {
  const input = source.getBrep().topology;
  assert.equal(ring.ogId, source.ogId);
  assert.equal(ring.shapeId, source.lastInfo.shapeId);
  assert.equal(ring.shapeRevision, source.lastInfo.shapeRevision);
  assert.equal(ring.wireId, input.wires[0].id);
  let cursor = input.wires[0].start_halfedge;
  assert.equal(ring.uses.length, input.halfedges.length);
  for (const [index, use] of ring.uses.entries()) {
    const declared = input.halfedges[cursor];
    assert.equal(use.halfedgeId, declared.id);
    assert.equal(use.edgeId, declared.edge);
    if (ring.sides.kind === 'Declared') {
      const face = ring.sides.faces[index];
      assert.equal(topology.faces[face].id, face);
      const endpoints = [declared.from, declared.to].map((v) => input.vertices[v].position);
      assert(topology.halfedges.some((side) => {
        if (side.face !== face) return false;
        const points = [side.from, side.to].map((v) => topology.vertices[v].position);
        return JSON.stringify(points) === JSON.stringify(endpoints)
          || JSON.stringify(points.reverse()) === JSON.stringify(endpoints);
      }));
    }
    cursor = declared.next;
  }
}

test('the extrusion receipt describes exact native caps, ordered source uses and sides', async () => {
  await boot();
  const outer = wire('outer', OUTER_POINTS);
  const before = outer.lastInfo.shapeRevision;
  outer.rebuild(OG_PRIMITIVE_POLYLINE, { points: OUTER_POINTS, closed: true });
  if (before === null) throw new Error('expected a shape revision before rebuild');
  assert.equal(outer.lastInfo.shapeRevision, before + 1);
  const circle = new Wire(OG_PRIMITIVE_CIRCLE, { radius: 0.75 }, { ogId: 'circle', plane: { origin: [-2, 0, 0] } });
  const hole = wire('hole', HOLE_POINTS);
  const { solid, receipt } = create(outer, [circle, hole]);
  assert.equal(receipt.shapeId, solid.lastInfo.shapeId);
  assert.equal(receipt.shapeRevision, solid.lastInfo.shapeRevision);
  assert.equal(receipt.isCurrent(), true);
  const { topology } = solid.getBrep();
  assert.notEqual(receipt.startCap, receipt.endCap);
  assertCap(topology, receipt.startCap, 0);
  assertCap(topology, receipt.endCap, -3);
  assert.deepEqual(receipt.rings.map((ring) => ring.ogId), ['outer', 'circle', 'hole']);
  assert.deepEqual(receipt.rings.map((ring) => ring.sides.kind), ['Declared', 'CircleUnavailable', 'Declared']);
  const [outerRing, , holeRing] = receipt.rings;
  if (outerRing?.sides.kind !== 'Declared' || holeRing?.sides.kind !== 'Declared') {
    throw new Error('expected declared outer and hole sides');
  }
  assert.equal(outerRing.sides.direction, 'Reversed');
  assert.equal(holeRing.sides.direction, 'Reversed');
  for (const [index, source] of [outer, circle, hole].entries()) assertRing(receipt.rings[index], source, topology);
  const ids = [receipt.startCap, receipt.endCap, ...outerRing.sides.faces, ...holeRing.sides.faces];
  assert.equal(new Set(ids).size, 10);
  assert.throws(() => create(outer, [circle, hole]), failsWith('DuplicateNode'));
  OpenGeometry.reset();
});

test('receipts expire with exact input and output revisions and stay scoped to the creating runtime', async () => {
  await boot();
  const profile = new Wire(OG_PRIMITIVE_RECTANGLE, { width: 4, breadth: 3 }, { ogId: 'profile' });
  const { solid, receipt } = create(profile);
  const [ring] = receipt.rings;
  if (ring?.sides.kind !== 'Declared') throw new Error('expected declared rectangle sides');
  assert.equal(ring.sides.direction, 'AsDeclared');
  profile.transform(OG_TRANSFORM_TRANSLATE, { offset: [2, 0, 0] });
  assert.equal(receipt.isCurrent(), true);
  profile.rebuild(OG_PRIMITIVE_RECTANGLE, { width: 5, breadth: 3 });
  assert.equal(profile.lastInfo.shapeId, ring.shapeId);
  assert.notEqual(profile.lastInfo.shapeRevision, ring.shapeRevision);
  assert.equal(receipt.isCurrent(), false);
  const next = Solid.createExtrusionWithReceipt({ profile, distance: -3 }, { ogId: 'next' });
  assert.equal(next.receipt.isCurrent(), true);
  next.solid.rebuild(OG_OPERATION_EXTRUDE, { profile, distance: -4 });
  assert.equal(next.solid.lastInfo.shapeId, next.receipt.shapeId);
  assert.notEqual(next.solid.lastInfo.shapeRevision, next.receipt.shapeRevision);
  assert.equal(next.receipt.isCurrent(), false);
  assert.equal(solid.ogId, 'solid');
  OpenGeometry.reset();
  await boot();
  const newProfile = new Wire(OG_PRIMITIVE_RECTANGLE, { width: 4, breadth: 3 }, { ogId: 'profile' });
  assert.throws(() => create(profile), failsWith('Disposed'));
  const replacement = create(newProfile);
  assert.equal(replacement.receipt.shapeId, receipt.shapeId);
  assert.equal(replacement.receipt.shapeRevision, receipt.shapeRevision);
  assert.equal(replacement.receipt.isCurrent(), true);
  assert.equal(receipt.isCurrent(), false);
  OpenGeometry.reset();
});

for (const occurrence of ['profile', 'hole', 'solid']) {
  test(`reusing the ${occurrence} ID and shape does not revive a receipt`, async (t) => {
    await boot();
    t.after(() => OpenGeometry.reset());
    const profile = wire('outer', OUTER_POINTS);
    const hole = wire('hole', HOLE_POINTS);
    const { solid, receipt } = create(profile, [hole]);
    const original = { profile, hole, solid }[occurrence];
    const sibling = original.instance();

    original.transform(OG_TRANSFORM_TRANSLATE, { offset: [2, 0, 0] });
    assert.equal(receipt.isCurrent(), true);
    original.dispose();
    assert.equal(receipt.isCurrent(), false);

    const replacement = sibling.instance({ ogId: original.ogId });
    assert.equal(replacement.ogId, original.ogId);
    assert.equal(replacement.lastInfo.shapeId, original.lastInfo.shapeId);
    assert.equal(replacement.lastInfo.shapeRevision, original.lastInfo.shapeRevision);
    assert(replacement.handle !== original.handle || replacement.generation !== original.generation);
    assert.equal(receipt.isCurrent(), false);
  });
}
