import { dropMember } from '../rendering/lod/host-groups';
import { primePreview } from '../rendering/lod/preview';
import { unwatchScene } from '../rendering/geometry/render-pass';
import { bodyKey, reindexShape, releaseShapeIfEmpty, runtime } from '../runtime/runtime-state';
import type { Body } from './body';
import { forgetWorldBrep } from './world-brep-cache';

export function register(body: Body): void {
  const state = runtime();
  state.bodies.set(bodyKey(body.handle, body.generation), body);
  state.pickTargets.set(body.surface, body).set(body.outline, body);
  reindexShape(state, body, null);
  primePreview(state, body);
}

export function unregister(body: Body): void {
  const state = runtime();
  unwatchScene(state, body);
  state.displayed.delete(body);
  dropMember(state, body);
  state.displayBounds.delete(body);
  forgetWorldBrep(state, body.ogId);
  state.lod.stale = true;
  state.limbo.delete(body);
  state.bodies.delete(bodyKey(body.handle, body.generation));
  state.pickTargets.delete(body.surface);
  state.pickTargets.delete(body.outline);
  if (body.record) state.records.release(body.record);
  const info = body.lastInfo;
  if (!info.shapeId) return;
  state.byShape.get(info.shapeId)?.delete(body);
  releaseShapeIfEmpty(state, info.shapeId, info.shapeRevision ?? 0);
  if (!state.byShape.has(info.shapeId)) {
    state.lod.previewGenerations.delete(info.shapeId);
    state.lod.queuedPreviews.delete(info.shapeId);
  }
}
