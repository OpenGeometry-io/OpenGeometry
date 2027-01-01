import * as THREE from 'three';
import type { Body } from '../../bodies/body';
import { OGError } from '../../errors';
import { currentRuntime, runtime, type Runtime } from '../../runtime/runtime-state';
import { handToHost, shown } from '../lod/host-drawn';
import { displayedBodies, isDisplayed, stampDisplayed, wakeDisplayed } from '../lod/displayed';
import { takeWaiting } from '../lod/host-groups';
import { evaluatePass, observe } from '../lod/lod-controller';
import { showPreview } from '../lod/preview';
import { checkedBodies, ensureGeometry, flush } from './geometry-scheduler';
export function noteDisplayed(body: Body): void {
  const state = runtime();
  const shapeId = body.lastInfo.shapeId;
  if (shapeId && state.lod.previewGenerations.has(shapeId)) watchScene(state, body);
  else unwatchScene(state, body);
  const starting = beginPass(state);
  stampDisplayed(state, body);
  state.lod.walked.set(body, state.pass);
  state.lod.drawn.delete(body);
  if (starting || state.graphMoved) flush();
  ensureGeometry(body);
}

function watchScene(state: Runtime, body: Body): void {
  let parent = body.parent;
  while (parent && !(parent instanceof THREE.Scene)) parent = parent.parent;
  if (state.lod.bodyScenes.get(body)?.deref() !== parent) unwatchScene(state, body);
  if (!parent) return;
  const scene = parent;
  const prior = state.lod.sceneHooks.get(scene);
  if (prior?.hook === scene.onBeforeRender) {
    prior.bodies.add(body);
    state.lod.bodyScenes.set(body, new WeakRef(scene));
    return;
  }
  const current: unknown = Reflect.get(scene, 'onBeforeRender');
  if (typeof current !== 'function') return;
  const saved: unknown = Reflect.get(current, 'opengeometrySceneHook');
  const original = typeof saved === 'function' ? saved : current;
  const stateRef = new WeakRef(state);
  const hook: THREE.Scene['onBeforeRender'] = (...args) => {
    Reflect.apply(original, scene, args);
    const active = stateRef.deref();
    if (!active || currentRuntime() !== active) return;
    const entry = active.lod.sceneHooks.get(scene);
    if (!entry) return;
    const pending = pendingPreviews(active, scene, entry.bodies, entry.applied);
    if (pending.size === 0) return;
    const height = args[0].getDrawingBufferSize(active.lod.bufferSize).y;
    observe(active, args[2], height, Date.now());
    for (const [shapeId, generation] of pending) entry.applied.set(shapeId, generation);
    evaluatePass(active, Date.now(), true);
    showPreview(active, entry.bodies, args[2], height);
    queueMicrotask(() => { if (currentRuntime() === active) refreshDisplayed(active); });
  };
  Reflect.set(hook, 'opengeometrySceneHook', original);
  if (!Reflect.set(scene, 'onBeforeRender', hook)) return;
  state.lod.sceneHooks.set(scene, {
    hook, original, bodies: prior?.bodies ?? new Set(), applied: prior?.applied ?? new Map<string, number>(),
  });
  state.lod.sceneHooks.get(scene)?.bodies.add(body);
  state.lod.bodyScenes.set(body, new WeakRef(scene));
}

function pendingPreviews(
  state: Runtime, scene: THREE.Scene, bodies: Set<Body>, applied: ReadonlyMap<string, number>,
): Map<string, number> {
  const counts = new Map<string, number>();
  for (const body of [...bodies]) {
    if (!belongsToScene(body, scene)) { unwatchScene(state, body); continue; }
    if (!isDisplayed(state, body)) continue;
    const shapeId = body.lastInfo.shapeId;
    const generation = shapeId ? state.lod.previewGenerations.get(shapeId) : undefined;
    if (!shapeId || generation === undefined || applied.get(shapeId) === generation) continue;
    counts.set(shapeId, (counts.get(shapeId) ?? 0) + 1);
  }
  return new Map([...counts].filter(([, count]) => count >= 16)
    .map(([shapeId]) => [shapeId, state.lod.previewGenerations.get(shapeId) ?? 0]));
}

function belongsToScene(body: Body, scene: THREE.Scene): boolean {
  let parent = body.parent;
  while (parent && parent !== scene) parent = parent.parent;
  return parent === scene;
}

export function unwatchScene(state: Runtime, body: Body): void {
  const scene = state.lod.bodyScenes.get(body)?.deref();
  if (!scene) { state.lod.bodyScenes.delete(body); return; }
  const entry = state.lod.sceneHooks.get(scene);
  entry?.bodies.delete(body);
  if (entry?.bodies.size === 0) {
    if (scene.onBeforeRender === entry.hook) Reflect.set(scene, 'onBeforeRender', entry.original);
    state.lod.sceneHooks.delete(scene);
  }
  state.lod.bodyScenes.delete(body);
}

export function noteDrawn(body: Body): void {
  const state = runtime();
  if (!shown(state, body) || (state.renderPassActive && state.lod.walked.get(body) === state.pass)) return;
  beginPass(state);
  stampDisplayed(state, body);
  state.lod.drawn.add(body);
}

export function markDisplayed(bodies: readonly Body[]): void {
  const state = runtime();
  for (const body of checkedBodies(state, bodies, 'OpenGeometry.markDisplayed')) noteDrawn(body);
}

export function setHostDrawn(bodies: readonly Body[], hostDrawn: boolean): void {
  const state = runtime();
  const label = 'OpenGeometry.setHostDrawn';
  const flag: unknown = hostDrawn;
  if (typeof flag !== 'boolean') throw new OGError('InvalidParameter', label, 'hostDrawn must be a boolean');
  for (const body of checkedBodies(state, bodies, label, !hostDrawn)) handToHost(state, body, hostDrawn);
}

export function beginPass(state: Runtime): boolean {
  if (state.renderPassActive) return false;
  state.renderPassActive = true;
  queueMicrotask(() => { endPass(state); });
  return true;
}

function endPass(state: Runtime): void {
  if (currentRuntime() !== state) return;
  const drawn = new Set(state.lod.drawn);
  state.lod.drawn.clear();
  try {
    installDrawn(state, drawn);
  } finally {
    state.renderPassActive = false;
    state.pass++;
  }
  if (state.readyShapes.size > 0) flush();
  if (evaluatePass(state, Date.now(), false)) refreshDisplayed(state);
}

function installDrawn(state: Runtime, drawn: ReadonlySet<Body>): void {
  const groups = state.groups;
  if (drawn.size === 0 && !groups.drawn && groups.pending.size === 0 && groups.woken.size === 0) return;
  flush();
  for (const body of takeWaiting(state)) {
    if (drawn.has(body) || !isDisplayed(state, body)) continue;
    wakeDisplayed(state, body);
    ensureGeometry(body);
  }
  for (const body of drawn) if (isDisplayed(state, body)) ensureGeometry(body);
}

export function refreshDisplayed(state: Runtime): void {
  for (const body of displayedBodies(state)) ensureGeometry(body);
}
