import type { Creation } from '../dto/creation';
import type { ExtrusionReceipt, ExtrusionRingReceipt } from '../dto/extrusion-receipt';
import { OGError } from '../errors';
import { decode, isFields, isList, isNumber, isString, type Fields } from './codec';

type ExtrusionCreation = Creation & { receipt: Omit<ExtrusionReceipt, 'isCurrent'> };

export function decodeExtrusionCreation(value: unknown, graphScope: unknown, call: string): ExtrusionCreation {
  if (!isFields(value) || value['graphScope'] !== graphScope || !isString(value['json'])) {
    throw new OGError('InvalidGeometry', call, 'malformed extrusion creation packet');
  }
  return decode(value['json'], call, 'extrusion creation', (payload): payload is ExtrusionCreation => {
    if (!isFields(payload) || !isString(payload['ogId']) || !isFields(payload['receipt'])) return false;
    const receipt = payload['receipt'];
    return isShapeIdentity(receipt) && isTopologyId(receipt['startCap']) && isTopologyId(receipt['endCap'])
      && isList(receipt['rings'], isExtrusionRing) && receipt['rings'].length > 0;
  });
}

function isShapeIdentity(value: Fields): boolean {
  const revision = value['shapeRevision'];
  return isString(value['shapeId']) && isNumber(revision) && Number.isSafeInteger(revision) && revision >= 0;
}

function isTopologyId(value: unknown): value is number {
  return isNumber(value) && Number.isInteger(value) && value >= 0 && value <= 0xffffffff;
}

function isExtrusionRing(value: unknown): value is ExtrusionRingReceipt {
  if (!isFields(value) || !isString(value['ogId']) || !isShapeIdentity(value) || !isTopologyId(value['wireId'])) {
    return false;
  }
  const { uses, sides } = value;
  if (!isList(uses, (use) => isFields(use) && isTopologyId(use['halfedgeId'])
    && isTopologyId(use['edgeId']) && isString(use['edgeKey'])) || !isFields(sides)) return false;
  return sides['kind'] === 'CircleUnavailable' || (sides['kind'] === 'Declared'
    && (sides['direction'] === 'AsDeclared' || sides['direction'] === 'Reversed')
    && isList(sides['faces'], isTopologyId) && sides['faces'].length === uses.length);
}
