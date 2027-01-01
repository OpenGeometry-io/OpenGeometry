import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { initSync, OGWorldGraph } from '../../opengeometry/pkg/opengeometry.js';

initSync({ module: readFileSync(new URL('../../opengeometry/pkg/opengeometry_bg.wasm', import.meta.url)) });
const ENCODE = JSON.stringify;
const TARGET = 'stock';
const OPERATION = ENCODE('Subtract');
const SCOPE = ENCODE('Node');
const ACCURACY = { geometric: 1e-8, intersection: 1e-9, tessellation: 0.01, exchange: 1e-6 };

function inputGraph() {
  const graph = new OGWorldGraph(ENCODE(ACCURACY));
  for (const ogId of ['stock', 'tool']) {
    graph.createPrimitive(ENCODE({ kind: 'Cuboid', width: 2, height: 2, depth: 2 }), ENCODE({ ogId }));
  }
  graph.transform('tool', ENCODE({ kind: 'Translate', offset: [1, 0, 0] }));
  return graph;
}

test('Boolean WASM receipts use the same per-graph scope and publish the ordinary change set', () => {
  const first = inputGraph();
  const second = inputGraph();
  const ordinary = inputGraph();
  try {
    const tools = ENCODE(['tool']);
    const stock = JSON.parse(first.node('stock'));
    const tool = JSON.parse(first.node('tool'));
    const firstPacket = first.operateWithLineage(TARGET, OPERATION, tools, SCOPE);
    const secondPacket = second.operateWithLineage(TARGET, OPERATION, tools, SCOPE);
    const payload = JSON.parse(firstPacket.json);
    assert.equal(firstPacket.graphScope, first.extrusionReceiptScope());
    assert.notEqual(firstPacket.graphScope, secondPacket.graphScope);
    assert.deepEqual(payload, JSON.parse(secondPacket.json));
    const changes = JSON.parse(ordinary.operate(TARGET, OPERATION, tools, SCOPE));
    assert.deepEqual(payload.changes, changes);
    const receipt = payload.receipt;
    for (const [occurrence, node] of [[receipt.inputs[0], stock], [receipt.inputs[1], tool], [receipt.output, stock]]) {
      assert.deepEqual(
        [occurrence.ogId, occurrence.handle, occurrence.generation],
        [node.ogId, node.handle, node.generation],
      );
    }
    assert.equal(receipt.output.shapeId, changes.changed[0].shapeId);
    assert.equal(receipt.output.shapeRevision, changes.changed[0].shapeRevision);
    assert(receipt.faces.some((row) => row.origins.some((origin) => origin.slot.tool === 0)));
  } finally {
    for (const graph of [first, second, ordinary]) graph.free();
  }
});

test('Boolean WASM failures have the ordinary error and do not advance the graph', () => {
  const graph = inputGraph();
  try {
    const revision = graph.revision();
    const tools = ENCODE(['tool', 'tool']);
    let failure;
    assert.throws(() => graph.operate(TARGET, OPERATION, tools, SCOPE), (error) => {
      failure = JSON.parse(String(error));
      return failure.code === 'DuplicateNode';
    });
    assert.throws(() => graph.operateWithLineage(TARGET, OPERATION, tools, SCOPE), (error) => {
      assert.deepEqual(JSON.parse(String(error)), failure);
      return true;
    });
    assert.equal(graph.revision(), revision);
  } finally {
    graph.free();
  }
});
