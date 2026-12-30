use crate::brep::{BrepEnvelope, Face, GeometryError, Surface, SurfaceGeometry};
use crate::math::Point3;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::ops::Range;

type Sample = ([f64; 2], Point3);
type Ring = Vec<Sample>;

pub(super) struct Fan {
    pole: Sample,
    segments: Range<usize>,
}

pub(super) fn close(
    fans: Vec<Fan>,
    uv: &mut Vec<[f64; 2]>,
    points: &mut Vec<Point3>,
    triangles: &mut Vec<[usize; 3]>,
) {
    for Fan {
        pole: (coordinate, point),
        segments,
    } in fans
    {
        let pole = uv.len();
        uv.push(coordinate);
        points.push(point);
        triangles.extend(segments.map(|i| [pole, i, i + 1]));
    }
}

fn paired_holes(brep: &BrepEnvelope, face: &Face, surface: &SurfaceGeometry) -> bool {
    let topology = &brep.topology;
    let [hole] = face.trim.holes.as_slice() else {
        return false;
    };
    let start = topology.loops[*hole as usize].start_halfedge;
    let Some(twin) = topology.halfedges[start as usize].twin else {
        return false;
    };
    let adjacent = &topology.halfedges[twin as usize];
    let Some(id) = adjacent.face else {
        return false;
    };
    let partner = &topology.faces[id as usize];
    let [other] = partner.trim.holes.as_slice() else {
        return false;
    };
    if adjacent.loop_ref != Some(*other) {
        return false;
    }
    let (cone, sphere) = match (surface, brep.geometry.surface(partner.surface)) {
        (SurfaceGeometry::Cone { .. }, Ok(SurfaceGeometry::Sphere { .. })) => (face, partner),
        (SurfaceGeometry::Sphere { .. }, Ok(SurfaceGeometry::Cone { .. })) => (partner, face),
        _ => return false,
    };
    let bounds = cone.trim.uv_bounds[0];
    let start = topology.loops[sphere.trim.outer as usize].start_halfedge;
    let mut current = start;
    for _ in 0..topology.halfedges.len() {
        let side = &topology.halfedges[current as usize];
        if !topology.edges[side.edge as usize].chart_seam
            || side
                .twin
                .is_some_and(|id| topology.halfedges[id as usize].face != Some(sphere.id))
        {
            return false;
        }
        let Some(next) = side.next else { return false };
        if next == start {
            return bounds.hi - bounds.lo > TAU;
        }
        current = next;
    }
    false
}

pub(super) fn prepare(
    brep: &BrepEnvelope,
    face: &Face,
    surface: &SurfaceGeometry,
    loops: &mut [Ring],
    budget: usize,
) -> Result<Vec<Fan>, GeometryError> {
    let [outer, hole] = loops else {
        return Ok(Vec::new());
    };
    if outer.len() < 6
        || hole.is_empty()
        || outer[0].1 != outer[1].1
        || outer[1].0[0] - outer[0].0[0] != TAU
    {
        return Ok(Vec::new());
    }
    if !paired_holes(brep, face, surface) {
        return Ok(Vec::new());
    }
    if outer.len() > budget / 4 {
        return Err(GeometryError::LimitExceeded("polar trim rows".into()));
    }
    match surface {
        SurfaceGeometry::Cone { .. }
            if outer[0].0[1] == 0.0 && hole.iter().any(|x| x.0[0] < outer[0].0[0]) =>
        {
            cone(surface, outer, hole)
        }
        SurfaceGeometry::Sphere { .. } => sphere(surface, outer, hole),
        _ => Ok(Vec::new()),
    }
}

fn cone(
    surface: &SurfaceGeometry,
    outer: &mut Ring,
    hole: &Ring,
) -> Result<Vec<Fan>, GeometryError> {
    let pole = outer[0];
    let base = outer[2].0[1];
    let cap = &outer[2..];
    if cap[0].1 != cap[cap.len() - 1].1 || cap.iter().any(|sample| sample.0[1] != base) {
        return Ok(Vec::new());
    }
    let (lo, hi) = hole
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x.0[0]), hi.max(x.0[0]))
        });
    let middle = (lo + hi + TAU) * 0.5;
    let Some(&anchor) = cap
        .iter()
        .filter(|x| x.0[0] > hi && x.0[0] < lo + TAU)
        .min_by(|a, b| (a.0[0] - middle).abs().total_cmp(&(b.0[0] - middle).abs()))
    else {
        return Ok(Vec::new());
    };
    let mut row = cap[..cap.len() - 1].to_vec();
    for (uv, _) in &mut row {
        if uv[0] >= anchor.0[0] {
            uv[0] -= TAU
        }
    }
    row.sort_by(|a, b| b.0[0].total_cmp(&a.0[0]));
    row.insert(0, anchor);
    let latitude = hole.iter().map(|x| x.0[1]).fold(f64::INFINITY, f64::min) * 0.5;
    if latitude <= 0.0 || latitude >= base {
        return Ok(Vec::new());
    }
    let mut border = Vec::new();
    for sample in row.iter().rev() {
        let uv = [sample.0[0], latitude];
        border.push((uv, surface.point_at(uv)?));
    }
    border[0].1 = border[row.len() - 1].1;
    let segments = 0..row.len() - 1;
    border.extend(row);
    *outer = border;
    Ok(vec![Fan { pole, segments }])
}

fn sphere(
    surface: &SurfaceGeometry,
    outer: &mut Ring,
    hole: &Ring,
) -> Result<Vec<Fan>, GeometryError> {
    let count = outer.len() / 2;
    if !outer.len().is_multiple_of(2)
        || outer[0].0[1] != -FRAC_PI_2
        || outer[count].0[1] != FRAC_PI_2
        || outer[count].1 != outer[count + 1].1
    {
        return Ok(Vec::new());
    }
    let mut border = Vec::new();
    let mut fans = Vec::new();
    for section in outer.chunks_exact(count) {
        let pole = section[0];
        let [u, v] = pole.0;
        let distance = hole
            .iter()
            .map(|x| (x.0[1] - v).abs())
            .fold((section[2].0[1] - v).abs(), f64::min);
        if distance <= 0.0 {
            return Ok(Vec::new());
        }
        let latitude = v - v.signum() * distance * 0.5;
        let seam = surface.point_at([u, latitude])?;
        let start = border.len();
        let segments = outer.len();
        for j in 0..=segments {
            let angle = u + (section[1].0[0] - u) * (j as f64 / segments as f64);
            let uv = [angle, latitude];
            let point = if j == 0 || j == segments {
                seam
            } else {
                surface.point_at(uv)?
            };
            border.push((uv, point));
        }
        fans.push(Fan {
            pole,
            segments: start..start + segments,
        });
        border.extend_from_slice(&section[2..]);
    }
    *outer = border;
    Ok(fans)
}
