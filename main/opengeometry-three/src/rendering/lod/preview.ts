import type * as THREE from 'three';
import type { Body } from '../../bodies/body';
import { call } from '../../kernel/kernel-session';
import { MAX_TRIANGLES, PIXELS_AT_REST } from '../../limits';
import { emit } from '../../runtime/event-bus';
import { currentRuntime, type Runtime } from '../../runtime/runtime-state';
import { GeometryRecord } from '../records/geometry-record';
import { validateDisplayBuffers } from '../records/validate-display-buffers';
import { localTarget, shapeBuckets } from './body-size';
import { displayBounds } from './display-bounds';
import { isDisplayed } from './displayed';
import { worldUnitsPerPixel } from './screen-metrics';

const PREVIEW_TRIANGLES = 1_000_000;
const FIRST_BATCH = 16;
const PREVIEW_ERROR_FACTOR = 4;

export function primePreview(state: Runtime, body: Body, deferred = false): void {
  const { shapeId, shapeRevision: revision } = body.lastInfo;
  const count = shapeId ? state.byShape.get(shapeId)?.size ?? 0 : 0;
  if (!shapeId || revision === null || count < FIRST_BATCH
    || (!deferred && !Number.isInteger(Math.log2(count)))) return;
  if (state.renderPassActive) {
    if (state.lod.queuedPreviews.has(shapeId)) return;
    state.lod.queuedPreviews.add(shapeId);
    queueMicrotask(() => {
      state.lod.queuedPreviews.delete(shapeId);
      if (currentRuntime() === state && state.byShape.get(shapeId)?.has(body)) primePreview(state, body, true);
    });
    return;
  }
  const buckets = shapeBuckets(state, body);
  if (!buckets) return;
  const limit = Math.floor(PREVIEW_TRIANGLES / (2 * count));
  const angle = body.appearance.smoothAngle;
  const record = state.records.coarsest(shapeId, revision, angle);
  const excess = [...state.byShape.get(shapeId) ?? []].some((member) => (member.record?.triangles ?? 0) > limit);
  if (record && !excess) return;
  state.lod.previewGenerations.set(shapeId, (state.lod.previewGenerations.get(shapeId) ?? 0) + 1);
  if (record && record.triangles <= limit) return;
  const ratio = record ? Math.max(2, (record.triangles / limit) ** 2) : 1;
  const bucket = 2 ** Math.ceil(Math.log2(Math.max(buckets.static, (record?.bucket ?? 0) * ratio)));
  try {
    const buffers = validateDisplayBuffers(call('OpenGeometry.flush', (): unknown =>
      state.graph.buffers(shapeId, bucket, MAX_TRIANGLES, angle)));
    state.records.put(new GeometryRecord(shapeId, buffers, angle));
  } catch (error) {
    emit('error', error);
  }
}

export function showPreview(state: Runtime, bodies: Iterable<Body>, camera: THREE.Camera, height: number): void {
  const overrides = new Map<string, boolean>();
  const graphRevision = call('OpenGeometry.flush', () => state.graph.revision());
  for (const body of bodies) {
    if (!isDisplayed(state, body)) continue;
    const { shapeId, shapeRevision: revision } = body.lastInfo;
    if (!shapeId || revision === null) continue;
    let overridden = overrides.get(shapeId);
    if (overridden === undefined) {
      const marks = state.lod.shapes.get(shapeId);
      overridden = state.displayDeflection !== undefined || state.lod.temporaries.length > 0
        || marks?.pinned !== undefined || marks?.forced !== undefined
        || [...state.byShape.get(shapeId) ?? []].some((member) => member.appearance.deflection !== undefined);
      overrides.set(shapeId, overridden);
    }
    if (overridden) continue;
    const bounds = displayBounds(state, body, graphRevision);
    if (!bounds) continue;
    const target = localTarget(worldUnitsPerPixel(camera, bounds, height) * PIXELS_AT_REST, body);
    if (target === undefined) continue;
    const record = state.records.coarsest(shapeId, revision, body.appearance.smoothAngle);
    if (!record || record.bucket > PREVIEW_ERROR_FACTOR * target) continue;
    if (body.record && record.triangles >= body.record.triangles) continue;
    body.install(record);
  }
}
