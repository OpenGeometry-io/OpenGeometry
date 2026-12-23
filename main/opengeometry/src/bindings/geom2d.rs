use crate::bindings::{errors, OGWorldGraph};
use crate::geom2d::{
    boolean_curved_regions, boolean_oriented_regions, inset_curved_region, inset_tolerance,
    offset_curved_ring_variable, offset_path, offset_polyline_regions, offset_ring_variable,
    signed_area2, CurveEdge2, CurveRegion2, OffsetError, OffsetHole, OffsetOptions,
    PlanarBooleanOp, Pt2, RingRegion,
};
use crate::world_graph::{ErrorCode, GraphError};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsValue;

const REGION_TOLERANCE: f64 = 1.0e-6;
const POINT_LIMIT: usize = 100_000;
const MITER_LIMIT: f64 = 4.0;
const PATH_TOLERANCE: f64 = 1.0e-9;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegionJson {
    outer: Vec<[f64; 3]>,
    holes: Vec<Vec<[f64; 3]>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OffsetHoleJson {
    ring: Vec<f64>,
    distances: Vec<f64>,
}

#[derive(Serialize)]
struct OffsetPathJson {
    edges: Vec<CurveEdge2>,
    bevelled: Vec<usize>,
    closed: bool,
}

#[derive(Serialize)]
struct PointJson {
    x: f64,
    y: f64,
    z: f64,
}

#[derive(Serialize)]
struct RegionOutJson {
    outer: Vec<PointJson>,
    holes: Vec<Vec<PointJson>>,
}

#[wasm_bindgen]
impl OGWorldGraph {
    #[wasm_bindgen(js_name = booleanRegions2D)]
    pub fn boolean_regions_2d(
        &self,
        a_json: &str,
        b_json: &str,
        operation: &str,
    ) -> Result<String, JsValue> {
        let regions = regions(a_json, b_json, operation).map_err(errors::json)?;
        serde_json::to_string(&regions).map_err(errors::serialization)
    }

    #[wasm_bindgen(js_name = booleanCurvedRegions2D)]
    pub fn boolean_curved_regions_2d(
        &self,
        a_json: &str,
        b_json: &str,
        operation: &str,
    ) -> Result<String, JsValue> {
        let regions = curved_regions(a_json, b_json, operation).map_err(errors::json)?;
        serde_json::to_string(&regions).map_err(errors::serialization)
    }

    #[wasm_bindgen(js_name = booleanCurvedRegions2DPacked)]
    pub fn boolean_curved_regions_2d_packed(
        &self,
        a: Vec<f64>,
        b: Vec<f64>,
        operation: &str,
    ) -> Result<Vec<f64>, JsValue> {
        let regions = packed_curved_regions(&a, &b, operation).map_err(errors::json)?;
        Ok(packed(&regions))
    }

    #[wasm_bindgen(js_name = insetCurvedRegion2D)]
    pub fn inset_curved_region_2d(
        &self,
        region_json: &str,
        distance: f64,
    ) -> Result<String, JsValue> {
        let regions = curved_inset(region_json, distance).map_err(errors::json)?;
        serde_json::to_string(&regions).map_err(errors::serialization)
    }

    #[wasm_bindgen(js_name = offsetRingVariable)]
    pub fn offset_ring_variable(
        &self,
        ring: Vec<f64>,
        distances: Vec<f64>,
        holes_json: &str,
    ) -> Result<String, JsValue> {
        let regions = offset_ring(&ring, &distances, holes_json).map_err(errors::json)?;
        serde_json::to_string(&regions).map_err(errors::serialization)
    }

    #[wasm_bindgen(js_name = offsetCurvedRingVariable)]
    pub fn offset_curved_ring_variable(
        &self,
        region_json: &str,
        distances: Vec<f64>,
        hole_distances_json: &str,
    ) -> Result<String, JsValue> {
        let regions =
            curved_ring(region_json, &distances, hole_distances_json).map_err(errors::json)?;
        serde_json::to_string(&regions).map_err(errors::serialization)
    }

    #[wasm_bindgen(js_name = offsetPolylineRegions)]
    pub fn offset_polyline_regions(
        &self,
        path: Vec<f64>,
        width: f64,
        closed: bool,
        miter_limit: f64,
    ) -> Result<String, JsValue> {
        let regions = stroke(&path, width, closed, miter_limit).map_err(errors::json)?;
        serde_json::to_string(&regions).map_err(errors::serialization)
    }

    #[wasm_bindgen(js_name = offsetPolyline)]
    pub fn offset_polyline(
        &self,
        path: Vec<f64>,
        distance: f64,
        closed: Option<bool>,
        bevel: bool,
        acute_threshold_degrees: f64,
    ) -> Result<String, JsValue> {
        let options = OffsetOptions {
            bevel,
            acute_threshold_degrees,
        };
        let offset = side_offset(&path, distance, closed, options).map_err(errors::json)?;
        serde_json::to_string(&offset).map_err(errors::serialization)
    }
}

fn stroke(
    path: &[f64],
    width: f64,
    closed: bool,
    miter_limit: f64,
) -> Result<Vec<CurveRegion2>, GraphError> {
    check_size(path.len() / 3, "offset points")?;
    let limit = if miter_limit.is_finite() && miter_limit > 0.0 {
        miter_limit
    } else {
        MITER_LIMIT
    };
    offset_polyline_regions(
        &flat_ring(path, "path")?,
        width,
        closed,
        limit,
        REGION_TOLERANCE,
    )
    .map_err(offset_error)
}

fn side_offset(
    path: &[f64],
    distance: f64,
    closed: Option<bool>,
    options: OffsetOptions,
) -> Result<OffsetPathJson, GraphError> {
    check_size(path.len() / 3, "offset points")?;
    if !distance.is_finite() || !options.acute_threshold_degrees.is_finite() {
        return Err(GraphError::code(
            ErrorCode::InvalidParameter,
            "offset distance and acute threshold must be finite",
        ));
    }
    let offset = offset_path(
        &flat_ring(path, "path")?,
        distance,
        closed,
        options,
        PATH_TOLERANCE,
    );
    Ok(OffsetPathJson {
        edges: offset.edges,
        bevelled: offset.bevelled,
        closed: offset.closed,
    })
}

fn offset_error(error: OffsetError) -> GraphError {
    match error {
        OffsetError::InvalidParameter(message) => {
            GraphError::code(ErrorCode::InvalidParameter, message)
        }
        OffsetError::InvalidTopology(message) => {
            GraphError::code(ErrorCode::InvalidTopology, message)
        }
        OffsetError::Clip(error) => GraphError::from(error),
    }
}

fn offset_ring(
    ring: &[f64],
    distances: &[f64],
    holes_json: &str,
) -> Result<Vec<CurveRegion2>, GraphError> {
    let parsed: Vec<OffsetHoleJson> = serde_json::from_str(holes_json).map_err(|error| {
        GraphError::code(
            ErrorCode::InvalidParameter,
            format!("Invalid offset holes JSON: {error}"),
        )
    })?;
    check_size(
        (ring.len() + parsed.iter().map(|hole| hole.ring.len()).sum::<usize>()) / 3,
        "offset points",
    )?;
    let mut holes = Vec::with_capacity(parsed.len());
    for (index, hole) in parsed.into_iter().enumerate() {
        holes.push(OffsetHole {
            ring: flat_ring(&hole.ring, &format!("holes[{index}].ring"))?,
            distances: hole.distances,
        });
    }
    offset_ring_variable(
        &flat_ring(ring, "ring")?,
        distances,
        &holes,
        REGION_TOLERANCE,
    )
    .map_err(offset_error)
}

fn curved_ring(
    region_json: &str,
    distances: &[f64],
    hole_distances_json: &str,
) -> Result<Vec<CurveRegion2>, GraphError> {
    let region: CurveRegion2 = parsed(region_json)?;
    let hole_distances: Vec<Vec<f64>> = parsed(hole_distances_json)?;
    check_size(
        region.outer.len() + region.holes.iter().map(Vec::len).sum::<usize>(),
        "offset region edges",
    )?;
    let tolerance = inset_tolerance(&region, REGION_TOLERANCE);
    offset_curved_ring_variable(&region, distances, &hole_distances, tolerance)
        .map_err(offset_error)
}

fn flat_ring(flat: &[f64], label: &str) -> Result<Vec<Pt2>, GraphError> {
    if flat.len() % 3 != 0 || !flat.iter().all(|value| value.is_finite()) {
        return Err(GraphError::code(
            ErrorCode::InvalidParameter,
            format!("{label} must be a flat [x, y, z, ...] list of finite numbers"),
        ));
    }
    Ok(flat
        .chunks_exact(3)
        .map(|point| Pt2::new(point[0], point[2]))
        .collect())
}

fn regions(a_json: &str, b_json: &str, operation: &str) -> Result<Vec<RegionOutJson>, GraphError> {
    let operation = operation_of(operation)?;
    let a: Vec<RegionJson> = parsed(a_json)?;
    let b: Vec<RegionJson> = parsed(b_json)?;
    check_size(
        a.iter()
            .chain(&b)
            .map(|region| region.outer.len() + region.holes.iter().map(Vec::len).sum::<usize>())
            .sum(),
        "Boolean region points",
    )?;
    let base_y = a
        .iter()
        .chain(&b)
        .find_map(|region| region.outer.first().map(|point| point[1]))
        .unwrap_or(0.0);
    let result = boolean_oriented_regions(
        &contours(&a, base_y)?,
        &contours(&b, base_y)?,
        operation,
        REGION_TOLERANCE,
    )
    .map_err(|error| GraphError::code(ErrorCode::InvalidTopology, error.to_string()))?;
    Ok(result
        .iter()
        .map(|region| finished(region, base_y))
        .collect())
}

fn curved_regions(
    a_json: &str,
    b_json: &str,
    operation: &str,
) -> Result<Vec<CurveRegion2>, GraphError> {
    let operation = operation_of(operation)?;
    let a: Vec<CurveRegion2> = parsed(a_json)?;
    let b: Vec<CurveRegion2> = parsed(b_json)?;
    curved_boolean(&a, &b, operation)
}

fn packed_curved_regions(
    a: &[f64],
    b: &[f64],
    operation: &str,
) -> Result<Vec<CurveRegion2>, GraphError> {
    let operation = operation_of(operation)?;
    let a = Packed::new(a).regions()?;
    let b = Packed::new(b).regions()?;
    curved_boolean(&a, &b, operation)
}

fn curved_boolean(
    a: &[CurveRegion2],
    b: &[CurveRegion2],
    operation: PlanarBooleanOp,
) -> Result<Vec<CurveRegion2>, GraphError> {
    check_size(
        a.iter()
            .chain(b)
            .map(|region| region.outer.len() + region.holes.iter().map(Vec::len).sum::<usize>())
            .sum(),
        "Boolean region edges",
    )?;
    boolean_curved_regions(a, b, operation, REGION_TOLERANCE).map_err(GraphError::from)
}

struct Packed<'a> {
    values: &'a [f64],
    at: usize,
}

impl<'a> Packed<'a> {
    fn new(values: &'a [f64]) -> Self {
        Self { values, at: 0 }
    }

    fn next(&mut self) -> Result<f64, GraphError> {
        let value = self.values.get(self.at).copied().ok_or_else(malformed)?;
        self.at += 1;
        Ok(value)
    }

    fn count(&mut self) -> Result<usize, GraphError> {
        let value = self.next()?;
        if value.fract() != 0.0 || value < 0.0 || value > self.values.len() as f64 {
            return Err(malformed());
        }
        Ok(value as usize)
    }

    fn pair(&mut self) -> Result<[f64; 2], GraphError> {
        Ok([self.next()?, self.next()?])
    }

    fn edge(&mut self) -> Result<CurveEdge2, GraphError> {
        let kind = self.next()?;
        if kind == 0.0 {
            return Ok(CurveEdge2::Line {
                from: self.pair()?,
                to: self.pair()?,
            });
        }
        if kind == 1.0 {
            return Ok(CurveEdge2::Arc {
                center: self.pair()?,
                radius: self.next()?,
                start_angle: self.next()?,
                sweep_angle: self.next()?,
            });
        }
        Err(malformed())
    }

    fn ring(&mut self) -> Result<Vec<CurveEdge2>, GraphError> {
        (0..self.count()?).map(|_| self.edge()).collect()
    }

    fn region(&mut self) -> Result<CurveRegion2, GraphError> {
        let holes = self.count()?;
        let outer = self.ring()?;
        let holes = (0..holes).map(|_| self.ring()).collect::<Result<_, _>>()?;
        Ok(CurveRegion2 { outer, holes })
    }

    fn regions(mut self) -> Result<Vec<CurveRegion2>, GraphError> {
        let regions = (0..self.count()?)
            .map(|_| self.region())
            .collect::<Result<_, _>>()?;
        if self.at != self.values.len() {
            return Err(malformed());
        }
        Ok(regions)
    }
}

fn malformed() -> GraphError {
    GraphError::code(
        ErrorCode::InvalidParameter,
        "packed curved regions are malformed",
    )
}

fn packed(regions: &[CurveRegion2]) -> Vec<f64> {
    let mut values = vec![regions.len() as f64];
    for region in regions {
        values.push(region.holes.len() as f64);
        for ring in std::iter::once(&region.outer).chain(&region.holes) {
            values.push(ring.len() as f64);
            for edge in ring {
                match edge {
                    CurveEdge2::Line { from, to } => {
                        values.extend([0.0, from[0], from[1], to[0], to[1]]);
                    }
                    CurveEdge2::Arc {
                        center,
                        radius,
                        start_angle,
                        sweep_angle,
                    } => {
                        values.extend([
                            1.0,
                            center[0],
                            center[1],
                            *radius,
                            *start_angle,
                            *sweep_angle,
                        ]);
                    }
                }
            }
        }
    }
    values
}

fn curved_inset(region_json: &str, distance: f64) -> Result<Vec<CurveRegion2>, GraphError> {
    if !distance.is_finite() || distance <= 0.0 {
        return Err(GraphError::code(
            ErrorCode::InvalidParameter,
            "inset distance must be a finite number above zero",
        ));
    }
    let region: CurveRegion2 = parsed(region_json)?;
    check_size(
        region.outer.len() + region.holes.iter().map(Vec::len).sum::<usize>(),
        "inset region edges",
    )?;
    let tolerance = inset_tolerance(&region, REGION_TOLERANCE);
    inset_curved_region(&region, distance, tolerance).map_err(GraphError::from)
}

fn operation_of(text: &str) -> Result<PlanarBooleanOp, GraphError> {
    match text {
        "union" => Ok(PlanarBooleanOp::Union),
        "intersection" => Ok(PlanarBooleanOp::Intersection),
        "subtraction" => Ok(PlanarBooleanOp::Subtraction),
        _ => Err(GraphError::code(
            ErrorCode::InvalidParameter,
            "Unknown 2D Boolean operation",
        )),
    }
}

fn parsed<T: DeserializeOwned>(json: &str) -> Result<T, GraphError> {
    serde_json::from_str(json).map_err(|error| {
        GraphError::code(
            ErrorCode::InvalidParameter,
            format!("Invalid Boolean regions JSON: {error}"),
        )
    })
}

fn check_size(count: usize, items: &str) -> Result<(), GraphError> {
    if count > POINT_LIMIT {
        return Err(GraphError::code(
            ErrorCode::LimitExceeded,
            format!("2D {items}, {count} in all, more than {POINT_LIMIT}"),
        ));
    }
    Ok(())
}

fn contours(regions: &[RegionJson], base_y: f64) -> Result<Vec<Vec<Pt2>>, GraphError> {
    let mut loops = Vec::new();
    for region in regions {
        for (ring, outer) in std::iter::once((&region.outer, true))
            .chain(region.holes.iter().map(|hole| (hole, false)))
        {
            loops.push(checked_ring(ring, outer, base_y)?);
        }
    }
    Ok(loops)
}

fn checked_ring(ring: &[[f64; 3]], outer: bool, base_y: f64) -> Result<Vec<Pt2>, GraphError> {
    if ring.len() < 3
        || ring.iter().any(|point| {
            !point.iter().all(|value| value.is_finite())
                || (point[1] - base_y).abs() > REGION_TOLERANCE
        })
    {
        return Err(GraphError::code(
            ErrorCode::InvalidParameter,
            "Boolean region ring must contain at least three finite coplanar points",
        ));
    }
    let points: Vec<Pt2> = ring
        .iter()
        .map(|point| Pt2::new(point[0], point[2]))
        .collect();
    let area = signed_area2(&points);
    if area.abs() <= REGION_TOLERANCE * REGION_TOLERANCE || (area < 0.0) != outer {
        return Err(GraphError::code(
            ErrorCode::InvalidParameter,
            "Boolean region ring has degenerate or incorrect winding",
        ));
    }
    Ok(points)
}

fn finished(region: &RingRegion, base_y: f64) -> RegionOutJson {
    RegionOutJson {
        outer: lifted(&region.outer, base_y, true),
        holes: region
            .holes
            .iter()
            .map(|hole| lifted(hole, base_y, false))
            .collect(),
    }
}

fn lifted(ring: &[Pt2], base_y: f64, clockwise: bool) -> Vec<PointJson> {
    let mut points = ring.to_vec();
    if (signed_area2(&points) < 0.0) != clockwise {
        points.reverse();
    }
    let start = canonical_start(&points);
    points.rotate_left(start);
    points
        .iter()
        .map(|point| PointJson {
            x: point.x,
            y: base_y,
            z: point.z,
        })
        .collect()
}

fn canonical_start(ring: &[Pt2]) -> usize {
    let mut start = 0;
    for (index, point) in ring.iter().enumerate().skip(1) {
        let dx = point.x - ring[start].x;
        if dx < -1.0e-9 || (dx.abs() <= 1.0e-9 && point.z < ring[start].z - 1.0e-9) {
            start = index;
        }
    }
    start
}
