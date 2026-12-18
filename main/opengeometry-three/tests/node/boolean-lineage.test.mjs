import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  OpenGeometry, Solid, Wire, OG_OPERATION_EXTRUDE, OG_OPERATION_INTERSECT, OG_OPERATION_SUBTRACT, OG_PRIMITIVE_CUBOID,
  OG_PRIMITIVE_RECTANGLE, OG_PRIMITIVE_SPHERE, OG_TRANSFORM_ROTATE, OG_TRANSFORM_TRANSLATE,
} from '../../../dist/index.js';
import { boot, failsWith } from './support.mjs';

function wallWithOpenings(shared) {
  const profile = new Wire(OG_PRIMITIVE_RECTANGLE, { width: 10, breadth: 0.3 }, { ogId: 'profile' });
  const wall = new Solid(OG_OPERATION_EXTRUDE, { profile, distance: 3 }, { ogId: 'wall' });
  const place = (tool, x) => {
    tool.transform(OG_TRANSFORM_ROTATE, { axis: [0, 0, 1], degrees: 30, pivot: [0, 0, 0] });
    tool.transform(OG_TRANSFORM_TRANSLATE, { offset: [x, 1.5, 0] });
  };
  const size = { width: 1, height: 1, depth: 1 };
  const first = new Solid(OG_PRIMITIVE_CUBOID, size, { ogId: 'first' });
  place(first, -2.5);
  const second = shared ? first.instance({ ogId: 'second' }) : new Solid(OG_PRIMITIVE_CUBOID, size, { ogId: 'second' });
  if (shared) second.transform(OG_TRANSFORM_TRANSLATE, { offset: [5, 0, 0] });
  else place(second, 2.5);
  return { wall, first, second };
}

function origins(receipt, index) {
  return receipt.faces.flatMap((face) => face.origins).filter(({ slot }) => slot.tool === index);
}

test('both actual hosted openings retain their exact authored faces', async () => {
  await boot();
  let expected;
  try {
    const { wall, first, second } = wallWithOpenings(false);
    wall.operate(OG_OPERATION_SUBTRACT, { tools: [first, second] });
    expected = { body: wall.getBrep(), report: wall.getReport() };
  } finally {
    OpenGeometry.reset();
  }
  await boot();
  try {
    const { wall, first, second } = wallWithOpenings(false);
    const previous = wall.lastInfo.shapeRevision;
    assert(previous !== null);
    const { receipt, unavailable } = wall.operateWithLineage(OG_OPERATION_SUBTRACT, { tools: [first, second] });
    assert.equal(unavailable, null);
    assert(receipt);
    const body = wall.getBrep();
    assert.deepEqual(body, expected.body);
    assert.deepEqual(wall.getReport(), expected.report);
    assert.deepEqual(wall.getReport()?.handlers, ['subtract_planar_polyhedra', 'subtract_planar_polyhedra']);
    assert.equal(wall.lastInfo.shapeRevision, previous + 1);
    assert.equal(receipt.output.brepId, body.id);
    assert.notEqual(receipt.output.brepId, receipt.output.shapeId);
    assert.equal(receipt.output.shapeId, wall.lastInfo.shapeId);
    assert.equal(receipt.output.shapeRevision, wall.lastInfo.shapeRevision);
    assert.deepEqual(receipt.inputs.map((input) => input.ogId), ['wall', 'first', 'second']);
    assert.equal(receipt.faces.length, body.topology.faces.length);
    assert(receipt.faces.every(({ face }) => body.topology.faces[face.id]?.key === face.key));
    assert(origins(receipt, 0).some((row) => row.introduced === 'Cut' && row.latest === 'Split'));
    assert(origins(receipt, 1).some((row) => row.introduced === 'Cut' && row.latest === 'Cut'));
    assert.equal(wall.classifyPoint([-2.75, 1.93, 0]), 'Outside');
    assert.equal(wall.classifyPoint([2.25, 1.93, 0]), 'Outside');
    assert.equal(wall.classifyPoint([0, 1.5, 0]), 'Inside');
    assert.equal(receipt.isCurrent(), true);
    assert.equal(receipt.isSourceCurrent('stock'), false);
    assert.equal(receipt.isSourceCurrent({ tool: 0 }), true);
  } finally {
    OpenGeometry.reset();
  }
});

test('two placed occurrences of one shape keep exact authored and mapped keys', async () => {
  await boot();
  let historic;
  let priorTool;
  try {
    const { wall, first, second } = wallWithOpenings(true);
    const inputBody = first.getBrep();
    const { receipt } = wall.operateWithLineage(OG_OPERATION_SUBTRACT, { tools: [second, first] });
    assert(receipt);
    historic = receipt;
    priorTool = second;
    const [, slot0, slot1] = receipt.inputs;
    assert(slot0 && slot1);
    assert.deepEqual([slot0.ogId, slot1.ogId], ['second', 'first']);
    assert.equal(slot0.shapeId, slot1.shapeId);
    assert.equal(slot0.mappedBrepId, slot1.mappedBrepId);
    for (const [index, prefix] of ['', 'first:'].entries()) {
      const rows = origins(receipt, index);
      assert(rows.length > 0);
      for (const row of rows) {
        const key = inputBody.topology.faces[row.authoredFace.id]?.key;
        assert.equal(row.authoredFace.key, key);
        assert.equal(row.mappedFace.key, prefix + key);
        assert.equal(row.mappedFace.id, row.authoredFace.id);
      }
    }
    first.rebuild(OG_PRIMITIVE_CUBOID, { width: 1, height: 1, depth: 1 }, { instances: 'all' });
    assert.equal(receipt.isCurrent(), true);
    assert.equal(receipt.isSourceCurrent({ tool: 0 }), false);
    assert.equal(receipt.isSourceCurrent({ tool: 1 }), false);
    assert(origins(receipt, 0).length > 0);
    wall.rebuild(OG_PRIMITIVE_CUBOID, { width: 1, height: 1, depth: 1 });
    assert.equal(receipt.isCurrent(), false);
  } finally {
    OpenGeometry.reset();
  }
  await boot();
  try {
    const { wall, first, second } = wallWithOpenings(true);
    assert.throws(
      () => wall.operateWithLineage(OG_OPERATION_SUBTRACT, { tools: [priorTool, first] }),
      failsWith('Disposed'),
    );
    assert.equal(wall.getReport(), null);
    const { receipt } = wall.operateWithLineage(OG_OPERATION_SUBTRACT, { tools: [second, first] });
    assert(receipt);
    assert.deepEqual(receipt.output, historic.output);
    assert.equal(historic.isCurrent(), false);
    assert.equal(receipt.isCurrent(), true);
  } finally {
    OpenGeometry.reset();
  }
});

test('Boolean receipt failures leave the live solid and report untouched', async () => {
  await boot();
  try {
    const { wall, first } = wallWithOpenings(false);
    const before = wall.getBrep();
    first.transform(OG_TRANSFORM_TRANSLATE, { offset: [100, 0, 0] });
    assert.throws(
      () => wall.operateWithLineage(OG_OPERATION_INTERSECT, { tools: [first] }),
      failsWith('EmptyResult'),
    );
    assert.deepEqual(wall.getBrep(), before);
    assert.equal(wall.getReport(), null);
  } finally {
    OpenGeometry.reset();
  }
});

test('a successful unsupported handler commits and returns the lineage reason', async () => {
  await boot();
  try {
    const stock = new Solid(OG_PRIMITIVE_SPHERE, { radius: 2 }, { ogId: 'sphere' });
    const tool = new Solid(OG_PRIMITIVE_SPHERE, { radius: 2 }, { ogId: 'cutter' });
    tool.transform(OG_TRANSFORM_TRANSLATE, { offset: [2, 0, 0] });
    const result = stock.operateWithLineage(OG_OPERATION_SUBTRACT, { tools: [tool] });
    assert.deepEqual(result, { receipt: null, unavailable: { pairHandlers: ['boolean_spheres'] } });
    assert.equal(stock.lastInfo.shapeRevision, 1);
    assert.deepEqual(stock.getReport()?.handlers, ['boolean_spheres']);
  } finally {
    OpenGeometry.reset();
  }
});

test('recreating a disposed cutter ID cannot revive its source', async () => {
  await boot();
  try {
    const { wall, first, second } = wallWithOpenings(true);
    const { receipt } = wall.operateWithLineage(OG_OPERATION_SUBTRACT, { tools: [second, first] });
    assert(receipt);
    const cutter = receipt.inputs[1];
    assert(cutter);
    const slot = { tool: 0 };
    assert.equal(receipt.isSourceCurrent(slot), true);
    second.dispose();
    assert.equal(receipt.isSourceCurrent(slot), false);
    const replacement = first.instance({ ogId: 'second' });
    replacement.transform(OG_TRANSFORM_TRANSLATE, { offset: [4, 0, 0] });
    assert.equal(replacement.lastInfo.shapeId, cutter.shapeId);
    assert.equal(replacement.lastInfo.shapeRevision, cutter.shapeRevision);
    assert.equal(receipt.isCurrent(), true);
    assert.equal(receipt.isSourceCurrent(slot), false);
    assert.equal(receipt.isSourceCurrent({ tool: 1 }), true);
    assert(origins(receipt, 0).length > 0);
  } finally {
    OpenGeometry.reset();
  }
});

test('recreating a disposed stock ID cannot revive its Boolean output', async () => {
  await boot();
  try {
    const size = { width: 10, height: 10, depth: 10 };
    const stock = new Solid(OG_PRIMITIVE_CUBOID, size, { ogId: 'stock' });
    const host = stock.instance({ ogId: 'host' });
    host.transform(OG_TRANSFORM_TRANSLATE, { offset: [2, 0, 0] });
    const tool = new Solid(OG_PRIMITIVE_CUBOID, { width: 2, height: 2, depth: 2 }, { ogId: 'tool' });
    const { receipt } = host.operateWithLineage(OG_OPERATION_SUBTRACT, { tools: [tool], instances: 'all' });
    assert(receipt);
    assert.equal(receipt.isCurrent(), true);
    assert.equal(receipt.isSourceCurrent({ tool: 0 }), true);
    host.dispose();
    assert.equal(receipt.isCurrent(), false);
    const replacement = stock.instance({ ogId: 'host' });
    assert.equal(replacement.lastInfo.shapeId, receipt.output.shapeId);
    assert.equal(replacement.lastInfo.shapeRevision, receipt.output.shapeRevision);
    assert.equal(receipt.isCurrent(), false);
    assert.equal(receipt.isSourceCurrent({ tool: 0 }), false);
  } finally {
    OpenGeometry.reset();
  }
});
