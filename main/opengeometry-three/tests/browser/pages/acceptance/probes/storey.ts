import * as THREE from 'three';
import {
  OpenGeometry, SystemAssembly, Wire, Solid,
  OG_PRIMITIVE_RECTANGLE, OG_PRIMITIVE_CUBOID, OG_OPERATION_EXTRUDE, OG_OPERATION_SUBTRACT, OG_TRANSFORM_TRANSLATE,
} from '../../../../../../dist/index.js';
import { activeBackend, flushCount } from '../../../../../../dist/testing.js';
import type { StoreyPerformance, StoreyResult } from '../../../support/fixture-types';
import { required } from '../../../support/test-page';
import type { AcceptancePage } from '../../acceptance-probes';

type StoreyRender = Pick<StoreyResult, 'renderMs' | 'buildAndRenderMs' | 'renderFlushes' | 'geometryCount'
  | 'failed' | 'firstSubmission' | 'secondSubmission' | 'settlementMs' | 'buildAndSecondSubmitMs'
  | 'graphicsBackend' | 'diagnosticGraphicsMs' | 'coverage' | 'representativePick' | 'camera'>;

const WALLS = 200;
const RAIL_INSTANCES = 1000;
const OPENING = { width: 0.6, height: 2.0, depth: 0.4 };

let storeyData: { root: SystemAssembly; bodies: Solid[] } | undefined;

function nextFrame(): Promise<void> {
  return new Promise<void>((resolve) => requestAnimationFrame(() => { resolve(); }));
}

function grid(index: number, columns: number): [number, number, number] {
  return [(index % columns) * 8, 0, Math.floor(index / columns) * 8];
}

function buildWall(index: number, members: (Wire | Solid)[]): Solid {
  const name = String(index);
  const profile = new Wire(OG_PRIMITIVE_RECTANGLE, { width: 6, breadth: 0.2 }, { ogId: `storey-profile-${name}` });
  const wall = new Solid(OG_OPERATION_EXTRUDE, { profile, distance: 3 }, { ogId: `storey-wall-${name}` });
  const cutters: Solid[] = [];
  for (let opening = 0; opening < 4; opening++) {
    const cutter = new Solid(OG_PRIMITIVE_CUBOID, OPENING, { ogId: `storey-opening-${name}-${String(opening)}` });
    cutter.transform(OG_TRANSFORM_TRANSLATE, { offset: [-2.1 + 1.4 * opening, 0, 0] });
    cutters.push(cutter);
  }
  wall.operate(OG_OPERATION_SUBTRACT, { tools: cutters });
  for (const cutter of cutters) cutter.dispose();
  wall.transform(OG_TRANSFORM_TRANSLATE, { offset: grid(index, 20) });
  members.push(profile, wall);
  return wall;
}

async function buildWalls(members: (Wire | Solid)[]): Promise<Solid[]> {
  const walls: Solid[] = [];
  for (let index = 0; index < WALLS; index++) {
    walls.push(buildWall(index, members));
    if (index % 10 === 9) await nextFrame();
  }
  return walls;
}

async function buildRails(rail: Solid): Promise<Solid[]> {
  const rails: Solid[] = [];
  for (let index = 0; index < RAIL_INSTANCES; index++) {
    const copy = rail.instance({ ogId: `storey-rail-${String(index)}` });
    copy.transform(OG_TRANSFORM_TRANSLATE, { offset: grid(index, 40) });
    rails.push(copy);
    if (index % 50 === 0) await nextFrame();
  }
  return rails;
}

function openingCount(wall: Solid): number {
  const cuts = wall.getBrep().topology.faces.filter((face) => face.provenance.role === 'Cut');
  return new Set(cuts.flatMap((face) => face.provenance.sources.map((source) => source.body))).size;
}

function openingRange(walls: Solid[]): { min: number; max: number } {
  const counts = walls.map(openingCount);
  return { min: Math.min(...counts), max: Math.max(...counts) };
}

function storeyCamera(bodies: Solid[]): THREE.PerspectiveCamera {
  const box = new THREE.Box3();
  for (const body of bodies) {
    box.union(new THREE.Box3().setFromArray(required(body.getBounds(), `${body.ogId} bounds`)));
  }
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const camera = new THREE.PerspectiveCamera(50, 640 / 480);
  const distance = sphere.radius / Math.sin(THREE.MathUtils.degToRad(camera.fov / 2));
  camera.position.copy(sphere.center).addScaledVector(new THREE.Vector3(1, 1.2, 1).normalize(), distance);
  camera.near = (distance - sphere.radius) * 0.9;
  camera.far = (distance + sphere.radius) * 1.1;
  camera.lookAt(sphere.center);
  camera.updateProjectionMatrix();
  camera.updateMatrixWorld();
  return camera;
}

function diagnosticCoverage(renderer: THREE.WebGLRenderer): NonNullable<StoreyResult['coverage']> {
  const gl = renderer.getContext();
  const { width, height } = gl.canvas;
  const pixels = new Uint8Array(width * height * 4);
  gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
  let occupied = 0;
  let hash = 2166136261;
  const bounds = { left: width, bottom: height, right: -1, top: -1 };
  for (let offset = 0; offset < pixels.length; offset += 4) {
    hash = Math.imul(hash ^ (pixels[offset] ?? 0), 16777619) >>> 0;
    const colored = pixels[offset] !== 247 || pixels[offset + 1] !== 248 || pixels[offset + 2] !== 251;
    if (!colored) continue;
    const pixel = offset / 4;
    const x = pixel % width;
    const y = Math.floor(pixel / width);
    occupied += 1;
    bounds.left = Math.min(bounds.left, x);
    bounds.right = Math.max(bounds.right, x);
    bounds.bottom = Math.min(bounds.bottom, y);
    bounds.top = Math.max(bounds.top, y);
  }
  return { occupied, hash, bounds };
}

function diagnosticPick(camera: THREE.PerspectiveCamera): StoreyResult['representativePick'] {
  const wall = storeyData?.bodies[0];
  if (!wall) return undefined;
  const bounds = required(wall.getBounds(), 'first wall bounds');
  const point = new THREE.Vector3((bounds[0] + bounds[3]) / 2, bounds[4] - 0.1, (bounds[2] + bounds[5]) / 2);
  const direction = point.sub(camera.position).normalize();
  const hit = new THREE.Raycaster(camera.position, direction).intersectObject(wall.surface)[0];
  return hit ? OpenGeometry.resolveHit(hit) : undefined;
}

async function renderStorey(
  page: AcceptancePage, camera: THREE.PerspectiveCamera, buildStart: number,
): Promise<StoreyRender> {
  const beforeRenderFlush = flushCount();
  const beforeRender = performance.now();
  page.renderer.render(page.scene, camera);
  const afterRender = performance.now();
  const renderMs = afterRender - beforeRender;
  const buildAndRenderMs = afterRender - buildStart;
  const renderFlushes = flushCount() - beforeRenderFlush;
  const firstSubmission = { triangles: page.renderer.info.render.triangles, calls: page.renderer.info.render.calls };
  const graphics = page.renderer.getContext();
  const extension = graphics.getExtension('WEBGL_debug_renderer_info');
  const graphicsBackend = String(graphics.getParameter(extension?.UNMASKED_RENDERER_WEBGL ?? graphics.RENDERER));
  const cameraInfo = { position: camera.position.toArray(), fov: camera.fov, near: camera.near, far: camera.far,
    width: graphics.drawingBufferWidth, height: graphics.drawingBufferHeight };
  const settlementStart = performance.now();
  const { failed } = await OpenGeometry.settled();
  const settlementMs = performance.now() - settlementStart;
  page.renderer.render(page.scene, camera);
  const secondSubmission = { triangles: page.renderer.info.render.triangles, calls: page.renderer.info.render.calls };
  const buildAndSecondSubmitMs = performance.now() - buildStart;
  const diagnostic = new URLSearchParams(location.search).has('diagnosticReadback');
  const graphicsStart = performance.now();
  const coverage = diagnostic ? diagnosticCoverage(page.renderer) : undefined;
  const diagnosticGraphicsMs = diagnostic ? performance.now() - graphicsStart : undefined;
  const representativePick = diagnostic ? diagnosticPick(camera) : undefined;
  const geometryCount = page.renderer.info.memory.geometries;
  return { renderMs, buildAndRenderMs, renderFlushes, geometryCount, failed: failed.length,
    firstSubmission, secondSubmission, settlementMs, buildAndSecondSubmitMs, graphicsBackend,
    diagnosticGraphicsMs, coverage, representativePick, camera: cameraInfo };
}

export async function buildStorey(page: AcceptancePage): Promise<StoreyResult> {
  const buildStart = performance.now();
  const storey = new SystemAssembly({ ogId: 'storey' });
  const members: (Wire | Solid)[] = [];
  const walls = await buildWalls(members);
  const rails = await buildRails(page.rail);
  storey.addChild([...members, ...rails]);
  storeyData = { root: storey, bodies: [...walls, ...rails] };
  page.scene.add(...walls, ...rails);
  const rendered = await renderStorey(page, storeyCamera(storeyData.bodies), buildStart);
  return {
    walls: walls.length, uniqueWalls: walls.filter((wall) => wall.getInstanceCount() === 1).length,
    openingsPerWall: openingRange(walls), instances: rails.length, flushCount: flushCount(),
    backend: activeBackend(), ...rendered,
  };
}

export async function storeyPerformanceProbe(): Promise<StoreyPerformance> {
  if (!storeyData) throw new Error('buildStorey must run first');
  const startTransform = performance.now();
  storeyData.root.transform(OG_TRANSFORM_TRANSLATE, { offset: [1, 0, 0] });
  const transformMs = performance.now() - startTransform;
  const startFlush = performance.now();
  OpenGeometry.flush();
  const flushMs = performance.now() - startFlush;
  const transformFlushMs = transformMs + flushMs;
  const startStep = performance.now();
  const exported = await OpenGeometry.exportStep({ nodes: storeyData.bodies });
  const stepMs = performance.now() - startStep;
  return {
    transformFlushMs, transformMs, flushMs, stepMs, bytes: exported.text.length,
    products: exported.report.products, entities: exported.report.entities,
  };
}
