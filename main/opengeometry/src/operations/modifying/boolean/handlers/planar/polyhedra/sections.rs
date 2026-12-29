use crate::brep::{FaceProvenance, Frame3};
use crate::geom2d::{nearby_boxes, Nearby};
use crate::math::{dot, norm, scale, sub, Point3};
pub(super) use crate::query::{
    faces_in_one_plane, local_ring, outline_on_plane, planar_faces, planar_section_loops,
    PlanarFace, PlaneSide,
};

pub(super) struct PlanarFacet {
    pub(super) key: String,
    pub(super) frame: Frame3,
    pub(super) outer: Vec<Point3>,
    pub(super) holes: Vec<Vec<Point3>>,
    pub(super) provenance: FaceProvenance,
}

pub(super) fn ring_vertex_candidates(
    rings: &[&[Point3]],
    vertices: &[Point3],
    tolerance: f64,
) -> Nearby {
    let extent = |axis: usize| {
        let (lo, hi) = vertices
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), point| {
                (lo.min(point[axis]), hi.max(point[axis]))
            });
        hi - lo
    };
    let mut axes = [0, 1, 2];
    axes.sort_by(|&first, &second| extent(second).total_cmp(&extent(first)));
    let [a, b, _] = axes;
    let reach = vertices
        .iter()
        .flatten()
        .fold(0.0_f64, |most, value| most.max(value.abs()));
    let boxes = vertices
        .iter()
        .map(|point| [point[a], point[a], point[b], point[b]])
        .chain(rings.iter().flat_map(|ring| {
            (0..ring.len()).map(|index| {
                let (from, to) = (ring[index], ring[(index + 1) % ring.len()]);
                [
                    from[a].min(to[a]),
                    from[a].max(to[a]),
                    from[b].min(to[b]),
                    from[b].max(to[b]),
                ]
            })
        }))
        .collect::<Vec<_>>();
    nearby_boxes(&boxes, 2.0 * tolerance + 16.0 * f64::EPSILON * reach)
}

pub(super) fn split_planar_ring(
    ring: &[Point3],
    vertices: &[Point3],
    near: &Nearby,
    first_edge: usize,
    tolerance: f64,
) -> Vec<Point3> {
    let mut split = Vec::new();
    for index in 0..ring.len() {
        let from = ring[index];
        let to = ring[(index + 1) % ring.len()];
        let delta = sub(to, from);
        let length = norm(delta);
        if length <= tolerance {
            continue;
        }
        split.push(from);
        let mut interior = Vec::new();
        for point in near
            .of(vertices.len() + first_edge + index)
            .filter(|&vertex| vertex < vertices.len())
            .map(|vertex| vertices[vertex])
        {
            let offset = sub(point, from);
            let fraction = dot(offset, delta) / (length * length);
            if fraction > tolerance / length
                && fraction < 1.0 - tolerance / length
                && norm(sub(offset, scale(delta, fraction))) <= tolerance
            {
                interior.push((fraction, point));
            }
        }
        interior.sort_by(|left, right| left.0.total_cmp(&right.0));
        for (_, point) in interior {
            if split
                .last()
                .is_none_or(|last| norm(sub(*last, point)) > tolerance)
            {
                split.push(point);
            }
        }
    }
    split
}
