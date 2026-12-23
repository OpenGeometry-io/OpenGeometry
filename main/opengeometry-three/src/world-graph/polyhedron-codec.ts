import { OG_PRIMITIVE_POLYHEDRON } from '../constants/primitives';
import type {
  HeightBounds, PlanRegion, PolyhedronEditResult, PolyhedronFace, PolyhedronShape,
} from '../dto/polyhedron';
import { OGError } from '../errors';
import { decode, encode, isFields, isList, isNumber, isPoint, type Fields } from './codec';

export function shapeJson(shape: unknown, call: string): string {
  if (!isFields(shape)) throw new OGError('InvalidParameter', call, 'shape must be a polyhedron shape');
  checkIds(shape, call);
  return encode(shape);
}

export function editJson(edit: unknown, call: string): string {
  if (!isFields(edit)) throw new OGError('InvalidParameter', call, 'edit must be a polyhedron edit');
  return encode(edit);
}

export function primitiveJson(kind: string, params: Fields, call: string): string {
  if (kind === OG_PRIMITIVE_POLYHEDRON) checkIds(params, call);
  return encode({ kind, ...params });
}

export function decodePolyhedronShape(text: string, call: string): PolyhedronShape | null {
  return decode(text, call, 'polyhedron shape', (value): value is PolyhedronShape | null => (
    value === null || isPolyhedronShape(value)
  ));
}

export function decodePolyhedronEdit(text: string, call: string): PolyhedronEditResult {
  const { shape, report } = decode(text, call, 'polyhedron edit', isEditResult);
  return { shape, report };
}

export function decodePlanRegions(text: string, call: string): PlanRegion[] {
  return decode(text, call, 'plan regions', (value): value is PlanRegion[] => isList(value, isPlanRegion));
}

export function decodeHeightBounds(text: string, call: string): HeightBounds {
  return decode(text, call, 'height bounds', (value): value is HeightBounds => isFields(value)
    && isNumber(value['lo']) && isNumber(value['hi']));
}

export function decodePolyhedronFaces(text: string, call: string): PolyhedronFace[] {
  return decode(text, call, 'polyhedron faces', (value): value is PolyhedronFace[] => isList(value, isPolyhedronFace));
}

function checkIds(shape: Fields, call: string): void {
  for (const field of ['faceIds', 'cornerIds']) {
    if (shape[field] === undefined || isIds(shape[field])) continue;
    const range = `whole numbers from 0 to ${String(Number.MAX_SAFE_INTEGER)}`;
    throw new OGError('InvalidParameter', call, `${field} must be a list of ${range}`);
  }
}

function isId(value: unknown): boolean {
  return Number.isSafeInteger(value) && Number(value) >= 0;
}

function isIds(value: unknown): value is unknown[] {
  return isList(value, isId);
}

function isIndices(value: unknown): boolean {
  return isList(value, isNumber);
}

function isRings(value: unknown): boolean {
  return isList(value, isIndices);
}

function isPolyhedronShape(value: unknown): value is PolyhedronShape {
  return isFields(value) && isList(value['points'], isPoint) && isRings(value['faces'])
    && (value['holes'] === undefined || isList(value['holes'], isRings))
    && isIds(value['faceIds']) && isIds(value['cornerIds']);
}

function isEditResult(value: unknown): value is PolyhedronEditResult {
  if (!isFields(value) || !isPolyhedronShape(value['shape'])) return false;
  const report = value['report'];
  return isFields(report) && isIds(report['created']) && isIds(report['removed'])
    && isList(report['merged'], (pair) => isIds(pair) && pair.length === 2)
    && isList(report['folded'], isFold);
}

function isFold(value: unknown): boolean {
  return Array.isArray(value) && value.length === 2 && isId(value[0]) && isIds(value[1]);
}

function isPlanRegion(value: unknown): boolean {
  const isPlanRing = (ring: unknown): boolean => isList(ring, (point) => isIndices(point));
  return isFields(value) && isPlanRing(value['outer']) && isList(value['holes'], isPlanRing);
}

function isPolyhedronFace(value: unknown): boolean {
  return isFields(value) && isId(value['id']) && isPoint(value['normal']) && isNumber(value['area'])
    && isIds(value['corners']) && isList(value['holes'], isIds);
}
