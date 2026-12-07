export type ExtrusionSourceUse = {
  readonly halfedgeId: number;
  readonly edgeId: number;
  readonly edgeKey: string;
};

export type ExtrusionSides =
  | {
    readonly kind: 'Declared';
    readonly direction: 'AsDeclared' | 'Reversed';
    readonly faces: readonly number[];
  }
  | { readonly kind: 'CircleUnavailable' };

export type ExtrusionRingReceipt = {
  readonly ogId: string;
  readonly shapeId: string;
  readonly shapeRevision: number;
  readonly wireId: number;
  readonly uses: readonly ExtrusionSourceUse[];
  readonly sides: ExtrusionSides;
};

export type ExtrusionReceipt = {
  readonly shapeId: string;
  readonly shapeRevision: number;
  readonly startCap: number;
  readonly endCap: number;
  readonly rings: readonly ExtrusionRingReceipt[];
  isCurrent(): boolean;
};
