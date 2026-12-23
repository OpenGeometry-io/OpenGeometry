import type {
  HeightBounds, PlanRegion, PolyhedronEdit, PolyhedronEditResult, PolyhedronFace, PolyhedronShape,
} from '../dto/polyhedron';
import { call } from '../kernel/kernel-session';
import {
  decodeHeightBounds, decodePlanRegions, decodePolyhedronEdit, decodePolyhedronFaces, decodePolyhedronShape, editJson,
} from '../world-graph/polyhedron-codec';
import { scope } from '../world-graph/codec';
import { worldGraph } from '../world-graph/world-graph-client';

export function storedPolyhedron(ogId: string): PolyhedronShape | null {
  const label = 'Solid.getPolyhedron';
  return decodePolyhedronShape(call(label, () => worldGraph().polyhedronShape(ogId)), label);
}

export function sectionAtHeight(ogId: string, height: number): PlanRegion[] {
  const label = 'Solid.sectionAtHeight';
  return decodePlanRegions(call(label, () => worldGraph().sectionAtHeight(ogId, height)), label);
}

export function planOutline(ogId: string): PlanRegion[] {
  const label = 'Solid.planOutline';
  return decodePlanRegions(call(label, () => worldGraph().planOutline(ogId)), label);
}

export function heightBounds(ogId: string): HeightBounds {
  const label = 'Solid.heightBounds';
  return decodeHeightBounds(call(label, () => worldGraph().heightBounds(ogId)), label);
}

export function planarVolume(ogId: string): number {
  return call('Solid.planarVolume', () => worldGraph().planarVolume(ogId));
}

export function solidFaces(ogId: string): PolyhedronFace[] {
  const label = 'Solid.polyhedronFaces';
  return decodePolyhedronFaces(call(label, () => worldGraph().polyhedronFaces(ogId)), label);
}

export function editSolid(ogId: string, edit: PolyhedronEdit, options: { instances?: 'all' }): PolyhedronEditResult {
  const label = 'Solid.editPolyhedron';
  const change = editJson(edit, label);
  return decodePolyhedronEdit(call(label, () => worldGraph().editPolyhedron(ogId, change, scope(options))), label);
}
