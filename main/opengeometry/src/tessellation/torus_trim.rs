use crate::brep::{BrepEnvelope, Face, GeometryError, Surface, SurfaceGeometry};
use crate::math::Point3;
use std::f64::consts::TAU;

type Ring = Vec<([f64; 2], Point3)>;

fn span(ring: &Ring, axis: usize) -> (f64, f64) {
    ring.iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (uv, _)| {
            (lo.min(uv[axis]), hi.max(uv[axis]))
        })
}

fn metric(surface: &SurfaceGeometry, loops: &[Ring]) -> Option<f64> {
    let SurfaceGeometry::Torus {
        major_radius,
        minor_radius,
        ..
    } = surface
    else {
        return None;
    };
    if loops.len() < 2 {
        return None;
    }
    let bounds = [0, 1].map(|axis| span(&loops[0], axis));
    let eps = 256.0 * f64::EPSILON * TAU;
    if bounds.iter().any(|&(lo, hi)| (hi - lo - TAU).abs() > eps) {
        return None;
    }
    let on_border = loops[0].iter().all(|(uv, _)| {
        (0..2).any(|axis| {
            let (lo, hi) = bounds[axis];
            (uv[axis] - lo).abs().min((uv[axis] - hi).abs()) <= eps
        })
    });
    on_border.then_some((major_radius + minor_radius) / minor_radius)
}

fn seam(holes: &[Ring], axis: usize) -> Option<f64> {
    let mut ranges = holes
        .iter()
        .map(|ring| {
            let (lo, hi) = span(ring, axis);
            let start = lo.rem_euclid(TAU);
            (start, start + (hi - lo))
        })
        .collect::<Vec<_>>();
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut end = ranges
        .iter()
        .map(|r| r.1 - TAU)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut gap = 256.0 * f64::EPSILON * TAU;
    let mut cut = None;
    for (lo, hi) in ranges {
        if lo - end > gap {
            gap = lo - end;
            cut = Some((lo + end) * 0.5);
        }
        end = end.max(hi);
    }
    cut
}

fn artificial_border(brep: &BrepEnvelope, face: &Face) -> bool {
    let topology = &brep.topology;
    let start = topology.loops[face.trim.outer as usize].start_halfedge;
    let mut current = start;
    for _ in 0..topology.halfedges.len() {
        let halfedge = &topology.halfedges[current as usize];
        let Some(twin) = halfedge.twin else {
            return false;
        };
        if !topology.edges[halfedge.edge as usize].chart_seam
            || topology.halfedges[twin as usize].face != Some(face.id)
        {
            return false;
        }
        let Some(next) = halfedge.next else {
            return false;
        };
        if next == start {
            return true;
        }
        current = next;
    }
    false
}

pub(super) fn relocate(
    brep: &BrepEnvelope,
    face: &Face,
    surface: &SurfaceGeometry,
    desired: [usize; 2],
    loops: &mut [Ring],
    max_triangles: usize,
) -> Result<Option<f64>, GeometryError> {
    let Some(scale) = metric(surface, loops) else {
        return Ok(None);
    };
    if desired.contains(&0) || !artificial_border(brep, face) {
        return Ok(None);
    }
    let Some((outer, holes)) = loops.split_first_mut() else {
        return Ok(None);
    };
    let (Some(u), Some(v)) = (seam(holes, 0), seam(holes, 1)) else {
        return Ok(None);
    };
    let border_size = desired[0].saturating_add(desired[1]).saturating_mul(2);
    if border_size > max_triangles {
        return Err(GeometryError::LimitExceeded("torus trim perimeter".into()));
    }
    let start = [u, v];
    let coordinate = |index: [usize; 2]| {
        std::array::from_fn(|axis| start[axis] + TAU * index[axis] as f64 / desired[axis] as f64)
    };
    let [width, height] = desired;
    let mut border = Vec::with_capacity(border_size);
    for side in 0..4 {
        for step in 0..desired[side % 2] {
            let index = match side {
                0 => [step, 0],
                1 => [width, step],
                2 => [width - step, height],
                _ => [0, height - step],
            };
            let canonical = [index[0] % width, index[1] % height];
            border.push((coordinate(index), surface.point_at(coordinate(canonical))?));
        }
    }
    for ring in holes {
        let offset = [0, 1].map(|axis| ((start[axis] - span(ring, axis).0) / TAU).ceil() * TAU);
        for (uv, _) in ring {
            uv[0] += offset[0];
            uv[1] += offset[1];
        }
    }
    *outer = border;
    Ok(Some(scale))
}
