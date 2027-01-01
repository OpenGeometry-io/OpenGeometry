import { OGError } from '../errors';
import { isFields, isString } from './codec';

export function operationParams(kind: string, params: Record<string, unknown>, call: string): Record<string, unknown> {
  if (kind === 'Extrude') {
    const holes = params['holes'] ?? [];
    if (!Array.isArray(holes)) throw new OGError('InvalidParameter', call, 'holes must be a list of bodies');
    const holeIds = holes.map((hole: unknown) => ogIdOf(hole, call, 'hole'));
    return { kind, profile: ogIdOf(params['profile'], call, 'profile'), holes: holeIds, distance: params['distance'] };
  }
  if (kind === 'Sweep') {
    const profile = ogIdOf(params['profile'], call, 'profile');
    return { kind, profile, path: ogIdOf(params['path'], call, 'path'), caps: params['caps'] };
  }
  if (kind === 'Revolve') return revolveParams(params, call);
  return { kind, ...params };
}

function revolveParams(params: Record<string, unknown>, call: string): Record<string, unknown> {
  const angle = params['angle'];
  if (angle !== undefined && (typeof angle !== 'number' || !Number.isFinite(angle))) {
    throw new OGError('InvalidParameter', call, 'angle must be a finite number of radians');
  }
  return { ...params, kind: 'Revolve', profile: ogIdOf(params['profile'], call, 'profile') };
}

function ogIdOf(value: unknown, call: string, role: string): string {
  if (isFields(value) && isString(value['ogId'])) return value['ogId'];
  throw new OGError('InvalidParameter', call, `${role} must be a body`);
}
