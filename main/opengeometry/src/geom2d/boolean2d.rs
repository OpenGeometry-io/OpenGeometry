use super::poly2d::{
    cross2, dedupe_ring, dot2, edge_box, nearby_boxes, point_in_ring2, ring_inside2, signed_area2,
    winding_number2, Edge2, Pt2,
};
use super::shared_vertices::{
    edge_cuts, shared_vertex_edges, touching_rings, Crossings, VertexWeld,
};
use crate::brep::GeometryError;

pub(crate) struct RingRegion {
    pub(crate) outer: Vec<Pt2>,
    pub(crate) holes: Vec<Vec<Pt2>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PlanarBooleanOp {
    Union,
    Intersection,
    Subtraction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RegionBooleanError {
    OpenBoundary,
    OrphanHole,
}

struct WeldedBoundary {
    edges: Vec<Edge2>,
    ends: Vec<(usize, usize)>,
    vertices: Vec<Pt2>,
}

impl std::fmt::Display for RegionBooleanError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::OpenBoundary => "Boolean regions produced an open boundary",
            Self::OrphanHole => "Boolean regions produced a hole outside every region",
        })
    }
}

impl From<RegionBooleanError> for GeometryError {
    fn from(error: RegionBooleanError) -> Self {
        Self::InvalidTopology(match error {
            RegionBooleanError::OpenBoundary => {
                "layered planar Boolean has an open boundary".into()
            }
            RegionBooleanError::OrphanHole => error.to_string(),
        })
    }
}

pub(crate) fn probe_reach(mid: Pt2, len: f64, most: f64, sub_edges: &[Edge2], eps: f64) -> f64 {
    let mut clearance = 2.0 * (len * 0.25).min(most);
    for &(a, b) in sub_edges {
        if a.x.min(b.x) - mid.x >= clearance
            || mid.x - a.x.max(b.x) >= clearance
            || a.z.min(b.z) - mid.z >= clearance
            || mid.z - a.z.max(b.z) >= clearance
        {
            continue;
        }
        let distance = distance_to_segment(mid, a, b);
        if distance > eps && distance < clearance {
            clearance = distance;
        }
    }
    clearance * 0.5
}

pub(super) fn distance_to_segment(point: Pt2, a: Pt2, b: Pt2) -> f64 {
    let along = Pt2::new(b.x - a.x, b.z - a.z);
    let length_squared = dot2(along, along);
    let t = if length_squared > 0.0 {
        (dot2(Pt2::new(point.x - a.x, point.z - a.z), along) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.x + t * along.x - point.x).hypot(a.z + t * along.z - point.z)
}

pub(crate) fn ring_is_degenerate(ring: &[Pt2], eps: f64) -> bool {
    let perimeter: f64 = (0..ring.len())
        .map(|index| {
            let next = ring[(index + 1) % ring.len()];
            (ring[index].x - next.x).hypot(ring[index].z - next.z)
        })
        .sum();
    ring.len() < 3 || signed_area2(ring).abs() < eps * perimeter * 0.5
}

pub(crate) fn boolean_oriented_regions(
    a: &[Vec<Pt2>],
    b: &[Vec<Pt2>],
    operation: PlanarBooleanOp,
    eps: f64,
) -> Result<Vec<RingRegion>, RegionBooleanError> {
    let mut contours = Vec::with_capacity(a.len() + b.len());
    contours.extend_from_slice(a);
    contours.extend_from_slice(b);
    let spans = |rings: &[Vec<Pt2>]| {
        rings
            .iter()
            .map(|ring| {
                ring.iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), point| {
                        (lo.min(point.z), hi.max(point.z))
                    })
            })
            .collect::<Vec<_>>()
    };
    let (a_spans, b_spans) = (spans(a), spans(b));
    let winding = |point: Pt2, rings: &[Vec<Pt2>], spans: &[(f64, f64)]| {
        rings
            .iter()
            .zip(spans)
            .filter(|(_, &(lo, hi))| lo <= point.z && point.z < hi)
            .map(|(ring, _)| winding_number2(point, ring))
            .sum::<i32>()
    };
    winding_regions_by(&contours, eps, |point| {
        let in_a = winding(point, a, &a_spans) != 0;
        let in_b = winding(point, b, &b_spans) != 0;
        match operation {
            PlanarBooleanOp::Union => in_a || in_b,
            PlanarBooleanOp::Intersection => in_a && in_b,
            PlanarBooleanOp::Subtraction => in_a && !in_b,
        }
    })
}

fn winding_regions_by(
    polys: &[Vec<Pt2>],
    eps: f64,
    filled: impl Fn(Pt2) -> bool,
) -> Result<Vec<RingRegion>, RegionBooleanError> {
    let mut edges: Vec<Edge2> = Vec::new();
    for poly in polys {
        let m = poly.len();
        for i in 0..m {
            let a = poly[i];
            let b = poly[(i + 1) % m];
            if (a.x - b.x).hypot(a.z - b.z) > eps {
                edges.push((a, b));
            }
        }
    }
    let every_edge = || {
        polys
            .iter()
            .flat_map(|poly| {
                poly.iter()
                    .copied()
                    .zip(poly.iter().copied().cycle().skip(1))
            })
            .collect()
    };
    recovered_regions(&edges, every_edge, eps, filled)
}

pub(crate) fn regions_from_edges_by(
    edges: &[Edge2],
    eps: f64,
    filled: impl Fn(Pt2) -> bool,
) -> Result<Vec<RingRegion>, RegionBooleanError> {
    recovered_regions(edges, || edges.to_vec(), eps, filled)
}

fn recovered_regions(
    edges: &[Edge2],
    every_edge: impl FnOnce() -> Vec<Edge2>,
    eps: f64,
    filled: impl Fn(Pt2) -> bool,
) -> Result<Vec<RingRegion>, RegionBooleanError> {
    let result = regions_at_limit(edges, eps, Crossings::OnEachEdge, eps, &filled);
    if result.is_ok() {
        return result;
    }

    let every_edge = every_edge();
    let scale = every_edge.iter().fold(1.0_f64, |most, (from, to)| {
        [from.x, from.z, to.x, to.z]
            .iter()
            .fold(most, |most, value| most.max(value.abs()))
    });
    let rounding = (32.0 * f64::EPSILON * scale).min(eps);
    match regions_at_limit(&every_edge, rounding, Crossings::OnePoint, eps, &filled) {
        Ok(regions) if regions_are_simple(&regions) => return Ok(regions),
        _ => {}
    }

    [1.0, 2.0, 4.0, 8.0, 16.0, 32.0]
        .into_iter()
        .filter_map(|reach| shared_vertex_regions(edges, eps, reach * eps, &filled).ok())
        .find(|regions| regions_are_simple(regions))
        .map_or(result, Ok)
}

fn regions_at_limit(
    edges: &[Edge2],
    limit: f64,
    crossings: Crossings,
    eps: f64,
    filled: impl Fn(Pt2) -> bool,
) -> Result<Vec<RingRegion>, RegionBooleanError> {
    let split = subdivided_edges(edges, limit, crossings);
    let boundary = match crossings {
        Crossings::OnEachEdge => welded_boundary(boundary_edges(&split, limit, filled), limit),
        Crossings::OnePoint => face_boundary(&split, limit, filled)?,
    };
    if has_doubled_edges(&boundary, limit) {
        return Err(RegionBooleanError::OpenBoundary);
    }
    if crossings == Crossings::OnEachEdge {
        return nested_regions(joined_corners(boundary_loops(&boundary, limit)?, eps), eps);
    }
    let loops = boundary_loops(&boundary, limit)?;
    nested_regions(
        freely_joined_corners(
            loops.iter().flat_map(|ring| touching_rings(ring)).collect(),
            eps,
        ),
        eps,
    )
}

fn joined_corners(rings: Vec<Vec<Pt2>>, eps: f64) -> Vec<Vec<Pt2>> {
    rings.iter().map(|ring| dedupe_ring(ring, eps)).collect()
}

fn freely_joined_corners(mut rings: Vec<Vec<Pt2>>, eps: f64) -> Vec<Vec<Pt2>> {
    let near = |a: Pt2, b: Pt2| (a.x - b.x).hypot(a.z - b.z) <= eps;
    for index in 0..rings.len() {
        let mut place = 1;
        while place < rings[index].len() {
            let ring = &rings[index];
            let (from, corner) = (ring[place - 1], ring[place]);
            let to = ring[(place + 1) % ring.len()];
            if near(from, corner) && corner_is_free(&rings, [from, corner, to]) {
                rings[index].remove(place);
            } else {
                place += 1;
            }
        }
        if let [first, .., from, corner] = rings[index][..] {
            if near(corner, first) && corner_is_free(&rings, [from, corner, first]) {
                rings[index].pop();
            }
        }
    }
    rings
}

fn corner_is_free(rings: &[Vec<Pt2>], triangle: [Pt2; 3]) -> bool {
    let [from, corner, to] = triangle;
    let same = |a: Pt2, b: Pt2| a.x == b.x && a.z == b.z;
    let turn = |a: Pt2, b: Pt2, q: Pt2| {
        cross2(
            Pt2::new(b.x - a.x, b.z - a.z),
            Pt2::new(q.x - a.x, q.z - a.z),
        )
    };
    let side = if turn(from, corner, to) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let low = triangle
        .iter()
        .fold((f64::INFINITY, f64::INFINITY), |low, q| {
            (low.0.min(q.x), low.1.min(q.z))
        });
    let high = triangle
        .iter()
        .fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |high, q| {
            (high.0.max(q.x), high.1.max(q.z))
        });
    let mut uses = 0;
    for &q in rings.iter().flatten() {
        if q.x < low.0 || q.x > high.0 || q.z < low.1 || q.z > high.1 {
            continue;
        }
        if same(q, corner) {
            uses += 1;
            continue;
        }
        if !same(q, from)
            && !same(q, to)
            && [(from, corner), (corner, to), (to, from)]
                .iter()
                .all(|&(a, b)| side * turn(a, b, q) >= 0.0)
        {
            return false;
        }
    }
    uses == 1
}

fn hole_belongs(hole: &[Pt2], outer: &[Pt2], eps: f64) -> bool {
    let apart = hole
        .iter()
        .copied()
        .filter(|q| !outer.iter().any(|other| other.x == q.x && other.z == q.z))
        .collect::<Vec<_>>();
    if apart.len() == hole.len() {
        return ring_inside2(hole, outer, eps);
    }
    if apart.is_empty() {
        let middle = Pt2::new((hole[0].x + hole[1].x) / 2.0, (hole[0].z + hole[1].z) / 2.0);
        return point_in_ring2(middle, outer);
    }
    apart.iter().all(|&q| point_in_ring2(q, outer))
}

fn has_doubled_edges(boundary: &WeldedBoundary, limit: f64) -> bool {
    let boxes = boundary
        .edges
        .iter()
        .map(|&edge| edge_box(edge))
        .collect::<Vec<_>>();
    let near = nearby_boxes(&boxes, limit);
    boundary.edges.iter().enumerate().any(|(index, &(a, b))| {
        let along = Pt2::new(b.x - a.x, b.z - a.z);
        let middle = Pt2::new((a.x + b.x) / 2.0, (a.z + b.z) / 2.0);
        near.of(index).any(|other| {
            let (c, d) = boundary.edges[other];
            other != index
                && boundary.ends[index].1 != boundary.ends[other].0
                && boundary.ends[other].1 != boundary.ends[index].0
                && dot2(along, Pt2::new(d.x - c.x, d.z - c.z)) > 0.0
                && distance_to_segment(middle, c, d) <= limit
        })
    })
}

fn shared_vertex_regions(
    edges: &[Edge2],
    eps: f64,
    join: f64,
    filled: impl Fn(Pt2) -> bool,
) -> Result<Vec<RingRegion>, RegionBooleanError> {
    let split = shared_vertex_edges(edges, eps, join).ok_or(RegionBooleanError::OpenBoundary)?;
    let boundary = welded_boundary(boundary_edges(&split, eps, filled), eps);
    let loops = boundary_loops(&boundary, eps)?;
    nested_regions(
        joined_corners(
            loops.iter().flat_map(|ring| touching_rings(ring)).collect(),
            eps,
        ),
        eps,
    )
}

fn regions_are_simple(regions: &[RingRegion]) -> bool {
    regions.iter().all(|region| {
        std::iter::once(&region.outer)
            .chain(&region.holes)
            .all(|ring| recovered_ring_is_simple(ring))
    })
}

pub(super) fn recovered_ring_is_simple(ring: &[Pt2]) -> bool {
    let edges = ring
        .iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
        .collect::<Vec<_>>();
    let boxes = edges.iter().map(|&edge| edge_box(edge)).collect::<Vec<_>>();
    let nearby = nearby_boxes(&boxes, 0.0);
    let difference = |to: Pt2, from: Pt2| Pt2::new(to.x - from.x, to.z - from.z);
    let straddle = |(a, b): Edge2, (c, d): Edge2| {
        let direction = difference(b, a);
        let left = cross2(direction, difference(c, a));
        let right = cross2(direction, difference(d, a));
        left <= 0.0 && right >= 0.0 || left >= 0.0 && right <= 0.0
    };

    edges.iter().enumerate().all(|(index, &(a, b))| {
        let next = (index + 1) % edges.len();
        let toward_previous = difference(a, b);
        let toward_next = difference(edges[next].1, b);
        if dot2(toward_previous, toward_previous) == 0.0
            || (cross2(toward_previous, toward_next) == 0.0
                && dot2(toward_previous, toward_next) > 0.0)
        {
            return false;
        }

        nearby
            .of(index)
            .filter(|&other| {
                other > index
                    && other != next
                    && (other + 1) % edges.len() != index
                    && boxes[index][0] <= boxes[other][1]
                    && boxes[other][0] <= boxes[index][1]
                    && boxes[index][2] <= boxes[other][3]
                    && boxes[other][2] <= boxes[index][3]
            })
            .all(|other| {
                !straddle(edges[index], edges[other]) || !straddle(edges[other], edges[index])
            })
    })
}

fn subdivided_edges(edges: &[Edge2], eps: f64, crossings: Crossings) -> Vec<Edge2> {
    let mut split: Vec<Edge2> = Vec::new();
    for (&(ea, eb), cuts) in edges.iter().zip(edge_cuts(edges, eps, crossings)) {
        let mut previous = ea;
        for (point, _) in cuts {
            if (previous.x - point.x).hypot(previous.z - point.z) > eps
                && (eb.x - point.x).hypot(eb.z - point.z) > eps
            {
                split.push((previous, point));
                previous = point;
            }
        }
        let end = Pt2::new(ea.x + (eb.x - ea.x), ea.z + (eb.z - ea.z));
        if (previous.x - end.x).hypot(previous.z - end.z) > eps {
            split.push((previous, end));
        }
    }
    split
}

fn boundary_edges(split: &[Edge2], eps: f64, filled: impl Fn(Pt2) -> bool) -> Vec<Edge2> {
    let mut boundary: Vec<Edge2> = Vec::new();
    let boxes = split.iter().map(|&edge| edge_box(edge)).collect::<Vec<_>>();
    let most = 1.0e-4;
    let near = nearby_boxes(&boxes, 4.0 * most);
    for (index, &(a, b)) in split.iter().enumerate() {
        let dx = b.x - a.x;
        let dz = b.z - a.z;
        let len = dx.hypot(dz);
        if len < eps {
            continue;
        }
        let nx = -dz / len;
        let nz = dx / len;
        let mx = (a.x + b.x) / 2.0;
        let mz = (a.z + b.z) / 2.0;
        let mut nearby = near.of(index).collect::<Vec<_>>();
        nearby.insert(nearby.partition_point(|&other| other < index), index);
        let nearby = nearby.iter().map(|&other| split[other]).collect::<Vec<_>>();
        let middle = Pt2::new(mx, mz);
        let probe = probe_reach(middle, len, most, &nearby, eps);
        let left = filled(Pt2::new(mx + nx * probe, mz + nz * probe));
        let right = filled(Pt2::new(mx - nx * probe, mz - nz * probe));
        if left == right {
            continue;
        }
        if left {
            boundary.push((a, b));
        } else {
            boundary.push((b, a));
        }
    }
    boundary
}

fn face_boundary(
    split: &[Edge2],
    limit: f64,
    filled: impl Fn(Pt2) -> bool,
) -> Result<WeldedBoundary, RegionBooleanError> {
    let WeldedBoundary {
        ends: mut sides,
        vertices,
        ..
    } = welded_boundary(split.to_vec(), limit);
    let mut seen = std::collections::HashSet::new();
    sides.retain(|&(from, to)| seen.insert((from.min(to), from.max(to))));
    sides = sides
        .into_iter()
        .flat_map(|(from, to)| [(from, to), (to, from)])
        .collect();

    let mut around: Vec<Vec<usize>> = vec![Vec::new(); vertices.len()];
    for (side, &(from, _)) in sides.iter().enumerate() {
        around[from].push(side);
    }
    let mut next = vec![0; sides.len()];
    for leaving in &mut around {
        let direction = |side: usize| {
            let (from, to) = (vertices[sides[side].0], vertices[sides[side].1]);
            (to.z - from.z).atan2(to.x - from.x)
        };
        leaving.sort_by(|&first, &second| direction(first).total_cmp(&direction(second)));
        for (place, &side) in leaving.iter().enumerate() {
            next[side ^ 1] = leaving[(place + leaving.len() - 1) % leaving.len()];
        }
    }

    let edges = sides
        .iter()
        .map(|&(from, to)| (vertices[from], vertices[to]))
        .collect::<Vec<_>>();
    let whole = edges.iter().copied().step_by(2).collect::<Vec<_>>();
    let boxes = whole.iter().map(|&edge| edge_box(edge)).collect::<Vec<_>>();
    let most = 1.0e-4;
    let near = nearby_boxes(&boxes, 4.0 * most);
    let reaches = whole
        .iter()
        .enumerate()
        .map(|(index, &(a, b))| {
            let middle = Pt2::new((a.x + b.x) / 2.0, (a.z + b.z) / 2.0);
            let nearby = near.of(index).map(|other| whole[other]).collect::<Vec<_>>();
            let length = (b.x - a.x).hypot(b.z - a.z);
            probe_reach(middle, length, most, &nearby, 0.0)
        })
        .collect::<Vec<_>>();

    let beside = |side: usize| {
        let ((a, b), reach) = (edges[side], reaches[side / 2]);
        let share = reach / (b.x - a.x).hypot(b.z - a.z);
        filled(Pt2::new(
            (a.x + b.x) / 2.0 - (b.z - a.z) * share,
            (a.z + b.z) / 2.0 + (b.x - a.x) * share,
        ))
    };
    let mut inside: Vec<Option<bool>> = vec![None; sides.len()];
    for start in 0..sides.len() {
        if inside[start].is_some() {
            continue;
        }
        let mut face = vec![start];
        let mut side = next[start];
        while side != start {
            face.push(side);
            side = next[side];
        }
        let widest = face.iter().copied().fold(start, |best, side| {
            if reaches[side / 2] > reaches[best / 2] {
                side
            } else {
                best
            }
        });
        let kept = beside(widest);
        if face
            .iter()
            .any(|&side| reaches[side / 2] > limit && beside(side) != kept)
        {
            return Err(RegionBooleanError::OpenBoundary);
        }
        for side in face {
            inside[side] = Some(kept);
        }
    }

    let kept = (0..sides.len())
        .filter(|&side| inside[side] == Some(true) && inside[side ^ 1] == Some(false))
        .collect::<Vec<_>>();
    Ok(WeldedBoundary {
        edges: kept.iter().map(|&side| edges[side]).collect(),
        ends: kept.iter().map(|&side| sides[side]).collect(),
        vertices,
    })
}

fn welded_boundary(mut edges: Vec<Edge2>, eps: f64) -> WeldedBoundary {
    let mut weld = VertexWeld::new(eps.max(f64::EPSILON));
    let mut seen: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    let mut ends: Vec<(usize, usize)> = Vec::new();
    edges.retain(|&(a, b)| {
        let key = (weld.weld(a), weld.weld(b));
        let fresh = key.0 != key.1 && seen.insert(key);
        if fresh {
            ends.push(key);
        }
        fresh
    });
    WeldedBoundary {
        edges,
        ends,
        vertices: weld.into_vertices(),
    }
}

fn boundary_loops(welded: &WeldedBoundary, eps: f64) -> Result<Vec<Vec<Pt2>>, RegionBooleanError> {
    let boundary = &welded.edges;
    let mut out_edges: Vec<Vec<usize>> = vec![Vec::new(); welded.vertices.len()];
    for (idx, &(start, _)) in welded.ends.iter().enumerate() {
        out_edges[start].push(idx);
    }
    let mut used = vec![false; boundary.len()];
    let mut raw_loops: Vec<Vec<Pt2>> = Vec::new();
    for start in 0..boundary.len() {
        if used[start] {
            continue;
        }
        let mut loop_pts: Vec<Pt2> = Vec::new();
        let mut cur = start;
        let mut last = start;
        let mut guard = 0;
        while !used[cur] && guard <= boundary.len() {
            guard += 1;
            used[cur] = true;
            last = cur;
            let (a, b) = boundary[cur];
            loop_pts.push(a);
            let back = Pt2::new(a.x - b.x, a.z - b.z);
            let mut best: Option<usize> = None;
            let mut best_cw = f64::INFINITY;
            for &c in &out_edges[welded.ends[cur].1] {
                if used[c] {
                    continue;
                }
                let (ca, cb) = boundary[c];
                let out_dir = Pt2::new(cb.x - ca.x, cb.z - ca.z);
                let mut cw = -cross2(back, out_dir).atan2(dot2(back, out_dir));
                if cw < eps {
                    cw += 2.0 * std::f64::consts::PI;
                }
                if cw < best_cw {
                    best_cw = cw;
                    best = Some(c);
                }
            }
            match best {
                Some(next) => cur = next,
                None => break,
            }
        }
        if welded.ends[last].1 != welded.ends[start].0 {
            return Err(RegionBooleanError::OpenBoundary);
        }
        if loop_pts.len() >= 3 {
            raw_loops.push(loop_pts);
        }
    }
    Ok(raw_loops)
}

fn nested_regions(rings: Vec<Vec<Pt2>>, eps: f64) -> Result<Vec<RingRegion>, RegionBooleanError> {
    let mut regions: Vec<RingRegion> = Vec::new();
    let mut holes: Vec<Vec<Pt2>> = Vec::new();
    for ring in rings {
        if ring_is_degenerate(&ring, eps) {
            continue;
        }
        if signed_area2(&ring) > 0.0 {
            regions.push(RingRegion {
                outer: ring,
                holes: Vec::new(),
            });
        } else {
            holes.push(ring);
        }
    }
    for hole in holes {
        regions
            .iter_mut()
            .filter(|region| hole_belongs(&hole, &region.outer, eps))
            .min_by(|first, second| {
                signed_area2(&first.outer)
                    .abs()
                    .total_cmp(&signed_area2(&second.outer).abs())
            })
            .ok_or(RegionBooleanError::OrphanHole)?
            .holes
            .push(hole);
    }
    Ok(regions)
}
