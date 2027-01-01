export type BooleanOperation = 'Union' | 'Subtract' | 'Intersect';
export type BooleanOperandSlot = 'stock' | { readonly tool: number };
export type BooleanFaceRole = 'Authored' | 'Preserved' | 'Split' | 'Cut' | 'Coincident';

export type BooleanFaceRef = {
  readonly id: number;
  readonly key: string;
};

export type BooleanShapeRevision = {
  readonly shapeId: string;
  readonly shapeRevision: number;
};

export type BooleanOccurrenceRevision = BooleanShapeRevision & {
  readonly ogId: string;
  readonly handle: number;
  readonly generation: number;
};

export type BooleanLineageInput = BooleanOccurrenceRevision & {
  readonly slot: BooleanOperandSlot;
  readonly mappedBrepId: string;
  readonly mappedBrepRevision: number;
};

export type BooleanLineageOrigin = {
  readonly slot: BooleanOperandSlot;
  readonly mappedFace: BooleanFaceRef;
  readonly authoredFace: BooleanFaceRef;
  readonly introduced: BooleanFaceRole;
  readonly latest: BooleanFaceRole;
};

export type BooleanLineageFace = {
  readonly face: BooleanFaceRef;
  readonly origins: readonly BooleanLineageOrigin[];
  readonly unresolved: boolean;
};

export type BooleanLineageReceipt = {
  readonly schemaVersion: 1;
  readonly operation: BooleanOperation;
  readonly inputs: readonly BooleanLineageInput[];
  readonly output: BooleanOccurrenceRevision & { readonly brepId: string };
  readonly faces: readonly BooleanLineageFace[];
  isCurrent(): boolean;
  isSourceCurrent(slot: BooleanOperandSlot): boolean;
};

export type BooleanLineageUnavailable = 'missingStage' | { readonly pairHandlers: readonly string[] };

export type BooleanLineageResult =
  | { readonly receipt: BooleanLineageReceipt; readonly unavailable: null }
  | { readonly receipt: null; readonly unavailable: BooleanLineageUnavailable };
