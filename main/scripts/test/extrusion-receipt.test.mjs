import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { initSync, OGWorldGraph } from '../../opengeometry/pkg/opengeometry.js';

initSync({ module: readFileSync(new URL('../../opengeometry/pkg/opengeometry_bg.wasm', import.meta.url)) });
const ACCURACY = { geometric: 1e-8, intersection: 1e-9, tessellation: 0.01, exchange: 1e-6 };
const PROFILE = { kind: 'Rectangle', width: 4, breadth: 3 };
const EXTRUSION = { kind: 'Extrude', profile: 'profile', holes: [], distance: 2 };
const ENCODE = JSON.stringify;

test('WASM receipts are scoped to a single OGWorldGraph despite colliding shape IDs', () => {
  const graphs = [new OGWorldGraph(ENCODE(ACCURACY)), new OGWorldGraph(ENCODE(ACCURACY))];
  const packets = graphs.map((graph) => {
    graph.createPrimitive(ENCODE(PROFILE), ENCODE({ ogId: 'profile' }));
    return graph.createOperationWithExtrusionReceipt(ENCODE(EXTRUSION), ENCODE({ ogId: 'solid' }));
  });
  const payloads = packets.map((packet) => JSON.parse(packet.json));
  assert.deepEqual(payloads[0], payloads[1]);
  assert.notEqual(packets[0].graphScope, packets[1].graphScope);
  for (const [i, graph] of graphs.entries()) {
    assert.equal(packets[i].graphScope, graph.extrusionReceiptScope());
    const { receipt, changes } = payloads[i];
    assert.equal(receipt.shapeId, changes.added[0].shapeId);
    assert.equal(receipt.shapeRevision, changes.added[0].shapeRevision);
    const edgeKeys = JSON.parse(graph.edgeKeys('profile'));
    assert(receipt.rings[0].uses.every((use) => use.edgeKey === edgeKeys[use.edgeId]));
    const ordinaryCreation = graph.createOperation(ENCODE(EXTRUSION), ENCODE({ ogId: 'ordinary' }));
    assert.deepEqual(Object.keys(JSON.parse(ordinaryCreation)), ['changes', 'ogId']);
    graph.free();
  }
});

test('WASM refuses non-extrusion receipts without creating a node or changing revision', () => {
  const graph = new OGWorldGraph(ENCODE(ACCURACY));
  graph.createPrimitive(ENCODE(PROFILE), ENCODE({ ogId: 'profile' }));

  const revision = graph.revision();
  const revolve = { kind: 'Revolve', profile: 'profile' };
  assert.throws(
    () => graph.createOperationWithExtrusionReceipt(ENCODE(revolve), ENCODE({ ogId: 'rejected' })),
    (error) => {
      const failure = JSON.parse(String(error));
      return failure.code === 'InvalidParameter'
        && failure.message === 'an extrusion receipt requires an extrude operation';
    },
  );
  assert.equal(graph.revision(), revision);
  assert.throws(() => graph.node('rejected'), (error) => JSON.parse(String(error)).code === 'UnknownNode');
  graph.free();
});
