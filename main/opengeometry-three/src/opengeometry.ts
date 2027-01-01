import type * as THREE from 'three';
import type { Body } from './bodies/body';
import type { SystemAssembly } from './bodies/system-assembly';
import type { Events, Listener } from './dto/events';
import type { AnalyticExchangeBodyV2 } from './dto/ifc-body';
import type { MarkStats } from './dto/mark-stats';
import type {
  HeightBounds, PlanRegion, PolyhedronEdit, PolyhedronEditResult, PolyhedronFace,
} from './dto/polyhedron';
import type { PolyhedronParams } from './dto/primitives';
import type {
  CurvedRegion2D, OffsetHole, OffsetPath2D, OffsetPolylineOptions, OffsetRegion, RegionOperation,
} from './dto/regions';
import type { StepExport } from './dto/step-export';
import { OGError } from './errors';
import { exportStep } from './export/export-step';
import { exportIfcBody } from './export/ifc-body';
import { createMark, markStats, type OGMark } from './marks/og-mark';
import { transaction } from './marks/transaction';
import {
  offsetCurvedRingVariable, offsetPolyline, offsetPolylineRegions, offsetRingVariable,
} from './operations/offsets';
import {
  editPolyhedron, polyhedronFaces, polyhedronHeightBounds, polyhedronPlanOutline, polyhedronSectionAtHeight,
  polyhedronVolume,
} from './operations/polyhedra';
import { booleanCurvedRegions2D, booleanRegions2D, insetCurvedRegion2D } from './operations/regions';
import { resolveHit } from './picking/resolve-hit';
import { flush } from './rendering/geometry/geometry-scheduler';
import { HostGroup } from './rendering/geometry/host-group';
import { markDisplayed, setHostDrawn } from './rendering/geometry/render-pass';
import { settled } from './rendering/geometry/settle';
import { observeCamera } from './rendering/lod/camera-observer';
import { motionHint, overrideChanged } from './rendering/lod/lod-controller';
import { createRuntimeOnce } from './runtime/create-runtime';
import { on } from './runtime/event-bus';
import { reset } from './runtime/reset';
import { currentRuntime, runtime } from './runtime/runtime-state';

export class OpenGeometry {
  static async create(
    input: { wasmURL?: string | URL; wasmModule?: WebAssembly.Module } = {},
    options: { workerURL?: string | URL; tessellation?: 'worker' | 'inline' } = {},
  ): Promise<typeof OpenGeometry> {
    if (currentRuntime()) return this;
    await createRuntimeOnce(input, options);
    return this;
  }

  static on(event: Events, handler: Listener): () => boolean { return on(event, handler); }
  static flush(options: { geometry?: 'sync'; bodies?: readonly Body[] } = {}): void { flush(options); }
  static markDisplayed(bodies: readonly Body[]): void { markDisplayed(bodies); }
  static setHostDrawn(bodies: readonly Body[], hostDrawn: boolean): void { setHostDrawn(bodies, hostDrawn); }
  static hostGroup(bodies: readonly Body[]): HostGroup { return new HostGroup(bodies); }
  static settled(options: { deflection?: number } = {}): Promise<{ failed: { ogId: string; error: unknown }[] }> {
    return settled(options);
  }

  static setDisplayDeflection(world?: number): void {
    if (world !== undefined && (!Number.isFinite(world) || world <= 0)) {
      throw new OGError('InvalidParameter', 'setDisplayDeflection', 'deflection must be positive');
    }
    Object.assign(runtime(), { displayDeflection: world });
    overrideChanged(runtime());
  }

  static releaseIdleGeometry(): { records: number; bytes: number } { return runtime().records.releaseIdle(); }

  static setCameraMotion(moving: boolean): void {
    const state = runtime();
    if (moving) motionHint(state, Date.now());
  }

  static observeCamera(renderer: THREE.WebGLRenderer, camera: THREE.Camera): void { observeCamera(renderer, camera); }

  static resolveHit(
    hit: THREE.Intersection,
  ): { ogId: string; shapeRevision: number; faceId?: number; edgeId?: number } | undefined {
    return resolveHit(hit);
  }

  static exportStep(options: {
    nodes: (Body | SystemAssembly | string)[];
    unit?: 'metre' | 'millimetre';
    modelUnit?: 'metre' | 'millimetre';
    upAxis?: 'Y' | 'Z';
    name?: string;
    timestamp?: string;
  }): Promise<StepExport> { return exportStep(options); }

  static exportIfcBody(
    node: Body | SystemAssembly,
    options: { modelUnit?: 'metre' | 'millimetre' } = {},
  ): AnalyticExchangeBodyV2 { return exportIfcBody(node, options); }

  static booleanRegions2D(
    a: readonly OffsetRegion[],
    b: readonly OffsetRegion[],
    operation: RegionOperation,
  ): OffsetRegion[] { return booleanRegions2D(a, b, operation); }

  static booleanCurvedRegions2D(
    a: readonly CurvedRegion2D[],
    b: readonly CurvedRegion2D[],
    operation: RegionOperation,
  ): CurvedRegion2D[] { return booleanCurvedRegions2D(a, b, operation); }

  static insetCurvedRegion2D(region: CurvedRegion2D, distance: number): CurvedRegion2D[] {
    return insetCurvedRegion2D(region, distance);
  }

  static offsetRingVariable(
    ring: readonly number[] | Float64Array,
    distances: readonly number[] | Float64Array,
    holes: readonly OffsetHole[] = [],
  ): CurvedRegion2D[] { return offsetRingVariable(ring, distances, holes); }

  static offsetCurvedRingVariable(
    region: CurvedRegion2D,
    distances: readonly number[] | Float64Array,
    holeDistances: readonly (readonly number[] | Float64Array)[] = [],
  ): CurvedRegion2D[] { return offsetCurvedRingVariable(region, distances, holeDistances); }

  static offsetPolylineRegions(
    path: readonly number[] | Float64Array,
    width: number,
    closed: boolean,
    miterLimit = 4,
  ): CurvedRegion2D[] { return offsetPolylineRegions(path, width, closed, miterLimit); }

  static offsetPolyline(
    path: readonly number[] | Float64Array,
    distance: number,
    options: OffsetPolylineOptions = {},
  ): OffsetPath2D { return offsetPolyline(path, distance, options); }

  static polyhedronSectionAtHeight(shape: PolyhedronParams, height: number): PlanRegion[] {
    return polyhedronSectionAtHeight(shape, height);
  }

  static polyhedronPlanOutline(shape: PolyhedronParams): PlanRegion[] { return polyhedronPlanOutline(shape); }
  static polyhedronHeightBounds(shape: PolyhedronParams): HeightBounds { return polyhedronHeightBounds(shape); }
  static polyhedronVolume(shape: PolyhedronParams): number { return polyhedronVolume(shape); }
  static polyhedronFaces(shape: PolyhedronParams): PolyhedronFace[] { return polyhedronFaces(shape); }

  static editPolyhedron(shape: PolyhedronParams, edit: PolyhedronEdit): PolyhedronEditResult {
    return editPolyhedron(shape, edit);
  }

  static mark(): OGMark { return createMark(); }
  static markStats(): MarkStats { return markStats(); }
  static transaction<T>(fn: () => T, options: { dryRun?: boolean } = {}): T { return transaction(fn, options); }

  static reset(): void { reset(); }
}
