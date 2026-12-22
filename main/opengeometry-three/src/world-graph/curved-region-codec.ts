import type { CurvedRegion2D, CurvedRegionEdge } from '../dto/regions';

const LINE = 0;
const ARC = 1;

export function packedCurvedRegions(regions: unknown): Float64Array | null {
  if (!isList(regions)) return null;
  const values: number[] = [regions.length];
  for (const region of regions) {
    if (!isPlain(region, 2)) return null;
    const holes = region['holes'];
    if (!isList(holes)) return null;
    values.push(holes.length);
    if (!packedRing(region['outer'], values)) return null;
    for (const hole of holes) if (!packedRing(hole, values)) return null;
  }
  return new Float64Array(values);
}

export function unpackedCurvedRegions(values: Float64Array): CurvedRegion2D[] | null {
  for (const value of values) if (!Number.isFinite(value)) return null;
  let at = 0;
  const next = (): number => values[at++] ?? Number.NaN;
  const ring = (): CurvedRegionEdge[] => {
    const edges: CurvedRegionEdge[] = [];
    for (let count = next(); count > 0; count--) {
      edges.push(next() === LINE
        ? { kind: 'line', from: [next(), next()], to: [next(), next()] }
        : { kind: 'arc', center: [next(), next()], radius: next(), start_angle: next(), sweep_angle: next() });
    }
    return edges;
  };
  const regions: CurvedRegion2D[] = [];
  for (let count = next(); count > 0; count--) {
    let holeCount = next();
    const outer = ring();
    const holes: CurvedRegionEdge[][] = [];
    for (; holeCount > 0; holeCount--) holes.push(ring());
    regions.push({ outer, holes });
  }
  return regions;
}

function packedRing(ring: unknown, values: number[]): boolean {
  if (!isList(ring)) return false;
  values.push(ring.length);
  for (const edge of ring) {
    if (isPlain(edge, 3) && edge['kind'] === 'line') {
      values.push(LINE);
      if (!packedPair(edge['from'], values) || !packedPair(edge['to'], values)) return false;
    } else if (isPlain(edge, 5) && edge['kind'] === 'arc') {
      values.push(ARC);
      if (!packedPair(edge['center'], values) || !packedNumber(edge['radius'], values)
        || !packedNumber(edge['start_angle'], values) || !packedNumber(edge['sweep_angle'], values)) return false;
    } else {
      return false;
    }
  }
  return true;
}

function packedPair(pair: unknown, values: number[]): boolean {
  return isList(pair) && pair.length === 2 && packedNumber(pair[0], values) && packedNumber(pair[1], values);
}

function packedNumber(value: unknown, values: number[]): boolean {
  if (typeof value !== 'number' || !Number.isFinite(value)) return false;
  values.push(value === 0 ? 0 : value);
  return true;
}

function isPlain(value: unknown, keys: number): value is Record<string, unknown> {
  if (typeof value !== 'object' || value === null || 'toJSON' in value) return false;
  const prototype: unknown = Object.getPrototypeOf(value);
  if (prototype !== Object.prototype && prototype !== null) return false;
  let count = 0;
  for (const key in value) if (Object.hasOwn(value, key)) count++;
  return count === keys;
}

function isList(value: unknown): value is unknown[] {
  return Array.isArray(value) && !('toJSON' in value);
}
