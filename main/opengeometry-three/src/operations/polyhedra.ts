import type {
  HeightBounds, PlanRegion, PolyhedronEdit, PolyhedronEditResult, PolyhedronFace,
} from '../dto/polyhedron';
import type { PolyhedronParams } from '../dto/primitives';
import { call } from '../kernel/kernel-session';
import {
  decodeHeightBounds, decodePlanRegions, decodePolyhedronEdit, decodePolyhedronFaces, editJson, shapeJson,
} from '../world-graph/polyhedron-codec';
import { worldGraph } from '../world-graph/world-graph-client';

const SECTION = 'OpenGeometry.polyhedronSectionAtHeight';
const OUTLINE = 'OpenGeometry.polyhedronPlanOutline';
const HEIGHTS = 'OpenGeometry.polyhedronHeightBounds';
const VOLUME = 'OpenGeometry.polyhedronVolume';
const FACES = 'OpenGeometry.polyhedronFaces';
const EDIT = 'OpenGeometry.editPolyhedron';

export function polyhedronSectionAtHeight(shape: PolyhedronParams, height: number): PlanRegion[] {
  const json = shapeJson(shape, SECTION);
  return decodePlanRegions(call(SECTION, () => worldGraph().polyhedronSectionAtHeight(json, height)), SECTION);
}

export function polyhedronPlanOutline(shape: PolyhedronParams): PlanRegion[] {
  const json = shapeJson(shape, OUTLINE);
  return decodePlanRegions(call(OUTLINE, () => worldGraph().polyhedronPlanOutline(json)), OUTLINE);
}

export function polyhedronHeightBounds(shape: PolyhedronParams): HeightBounds {
  const json = shapeJson(shape, HEIGHTS);
  return decodeHeightBounds(call(HEIGHTS, () => worldGraph().polyhedronHeightBounds(json)), HEIGHTS);
}

export function polyhedronVolume(shape: PolyhedronParams): number {
  const json = shapeJson(shape, VOLUME);
  return call(VOLUME, () => worldGraph().polyhedronVolume(json));
}

export function polyhedronFaces(shape: PolyhedronParams): PolyhedronFace[] {
  const json = shapeJson(shape, FACES);
  return decodePolyhedronFaces(call(FACES, () => worldGraph().polyhedronShapeFaces(json)), FACES);
}

export function editPolyhedron(shape: PolyhedronParams, edit: PolyhedronEdit): PolyhedronEditResult {
  const json = shapeJson(shape, EDIT);
  const change = editJson(edit, EDIT);
  return decodePolyhedronEdit(call(EDIT, () => worldGraph().editPolyhedronShape(json, change)), EDIT);
}
