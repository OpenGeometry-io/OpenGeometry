import type {
  BooleanFaceRef, BooleanFaceRole, BooleanLineageFace, BooleanLineageInput, BooleanLineageOrigin,
  BooleanLineageReceipt, BooleanLineageUnavailable, BooleanOperandSlot,
} from '../dto/boolean-lineage';
import { OGError } from '../errors';
import { decode, isFields, isList, isNumber, isString } from './codec';

type Payload = Omit<BooleanLineageReceipt, 'isCurrent' | 'isSourceCurrent'>;
type Lineage =
  | { receipt: Payload; unavailable: null }
  | { receipt: null; unavailable: BooleanLineageUnavailable };

export function decodeBooleanLineage(value: unknown, graphScope: unknown, call: string): Lineage {
  if (!isFields(value) || value['graphScope'] !== graphScope || !isString(value['json'])) {
    throw new OGError('InvalidGeometry', call, 'malformed Boolean lineage packet');
  }
  return decode(value['json'], call, 'Boolean lineage', (candidate): candidate is Lineage => {
    if (!isFields(candidate)) return false;
    const { receipt, unavailable } = candidate;
    if (unavailable === null) return isReceipt(receipt);
    return receipt === null && (unavailable === 'missingStage'
      || (isFields(unavailable) && isList(unavailable['pairHandlers'], isString)));
  });
}

function isReceipt(value: unknown): value is Payload {
  if (!isFields(value) || value['schemaVersion'] !== 1) return false;
  const { operation, inputs, output, faces } = value;
  return (operation === 'Union' || operation === 'Subtract' || operation === 'Intersect')
    && Array.isArray(inputs) && inputs.length > 1
    && inputs.every((input: unknown, index) => isInput(input) && (index === 0
      ? input.slot === 'stock'
      : input.slot !== 'stock' && input.slot.tool === index - 1))
    && isFields(output) && isOccurrenceRevision(output) && isString(output['brepId'])
    && isList(faces, isFace);
}

function isInput(value: unknown): value is BooleanLineageInput {
  return isFields(value) && isSlot(value['slot']) && isOccurrenceRevision(value)
    && isString(value['mappedBrepId']) && isIndex(value['mappedBrepRevision']);
}

function isFace(value: unknown): value is BooleanLineageFace {
  return isFields(value) && isFaceRef(value['face']) && isList(value['origins'], isOrigin)
    && typeof value['unresolved'] === 'boolean';
}

function isOrigin(value: unknown): value is BooleanLineageOrigin {
  return isFields(value) && isSlot(value['slot']) && isFaceRef(value['mappedFace'])
    && isFaceRef(value['authoredFace']) && isRole(value['introduced']) && isRole(value['latest']);
}

function isFaceRef(value: unknown): value is BooleanFaceRef {
  return isFields(value) && isIndex(value['id']) && isString(value['key']);
}

function isSlot(value: unknown): value is BooleanOperandSlot {
  return value === 'stock' || (isFields(value) && isIndex(value['tool']));
}

function isIndex(value: unknown): value is number {
  return isNumber(value) && Number.isSafeInteger(value) && value >= 0;
}

function isOccurrenceRevision(value: Record<string, unknown>): boolean {
  return isString(value['ogId']) && isIndex(value['handle']) && isIndex(value['generation'])
    && isString(value['shapeId']) && isIndex(value['shapeRevision']);
}

function isRole(value: unknown): value is BooleanFaceRole {
  return value === 'Authored' || value === 'Preserved' || value === 'Split'
    || value === 'Cut' || value === 'Coincident';
}
