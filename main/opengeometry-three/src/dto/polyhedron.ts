export type PolyhedronShape = {
  points: [number, number, number][];
  faces: number[][];
  holes?: number[][][];
  faceIds: number[];
  cornerIds: number[];
};

export type PlanRegion = { outer: [number, number][]; holes: [number, number][][] };

export type HeightBounds = { lo: number; hi: number };

export type PolyhedronFace = {
  id: number;
  normal: [number, number, number];
  area: number;
  corners: number[];
  holes: number[][];
};

export type CornerOrEdgePoint =
  | { corner: number }
  | { edge: { corners: [number, number]; distance: number } };

export type PolyhedronEdit =
  | { moveFace: { face: number; distance: number } }
  | { extrudeFace: { face: number; distance: number } }
  | { moveEdge: { edge: [number, number]; offset: [number, number, number] } }
  | { moveCorner: { corner: number; offset: [number, number, number] } }
  | { splitFace: { face: number; from: CornerOrEdgePoint; to: CornerOrEdgePoint } };

export type PolyhedronEditReport = {
  created: number[];
  removed: number[];
  merged: [number, number][];
  folded: [number, number[]][];
};

export type PolyhedronEditResult = { shape: PolyhedronShape; report: PolyhedronEditReport };
