use crate::brep::{BrepEnvelope, FaceProvenance, Frame3, GeometryError};
use crate::geom2d::{nearby_boxes, Nearby, Pt2};
use crate::math::{dot, norm, scale, sub, Point3};
pub(super) use crate::query::{local_ring, planar_faces, planar_section_segments, PlanarFace};

pub(super) struct PlanarFacet {
    pub(super) key: String,
    pub(super) frame: Frame3,
    pub(super) outer: Vec<Point3>,
    pub(super) holes: Vec<Vec<Point3>>,
    pub(super) provenance: FaceProvenance,
}

pub(super) fn convex_faces(
    brep: &BrepEnvelope,
    tolerance: f64,
) -> Result<Option<Vec<PlanarFace>>, GeometryError> {
    let Some(faces) = planar_faces(brep, tolerance)? else {
        return Ok(None);
    };
    if brep.solids.len() != 1
        || brep.topology.shells.len() != 1
        || faces.iter().any(|face| !face.holes.is_empty())
    {
        return Ok(None);
    }
    for face in &faces {
        if brep
            .topology
            .vertices
            .iter()
            .any(|vertex| dot(face.frame.z, sub(vertex.position, face.frame.origin)) > tolerance)
        {
            return Ok(None);
        }
    }
    Ok(Some(faces))
}

pub(super) fn convex_section_polygon(
    cutter: &BrepEnvelope,
    faces: &[PlanarFace],
    section: Frame3,
    tolerance: f64,
) -> Vec<Pt2> {
    let mut limits = [[f64::INFINITY, f64::NEG_INFINITY]; 2];
    for vertex in &cutter.topology.vertices {
        let local = section.local(vertex.position);
        for axis in 0..2 {
            limits[axis][0] = limits[axis][0].min(local[axis]);
            limits[axis][1] = limits[axis][1].max(local[axis]);
        }
    }
    if limits.iter().any(|bound| !bound[0].is_finite()) {
        return Vec::new();
    }
    let span = (limits[0][1] - limits[0][0])
        .max(limits[1][1] - limits[1][0])
        .max(1.0);
    let corners = [
        [limits[0][0] - span, limits[1][0] - span],
        [limits[0][1] + span, limits[1][0] - span],
        [limits[0][1] + span, limits[1][1] + span],
        [limits[0][0] - span, limits[1][1] + span],
    ]
    .map(|point| section.point([point[0], point[1], 0.0]));
    let clipped = clip_convex_face(&corners, faces, tolerance);
    if clipped.len() < 3 {
        return Vec::new();
    }
    let result = clipped
        .iter()
        .map(|point| {
            let local = section.local(*point);
            Pt2::new(local[0], local[1])
        })
        .collect::<Vec<_>>();
    let twice_area = result
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let next = result[(index + 1) % result.len()];
            point.x * next.z - next.x * point.z
        })
        .sum::<f64>();
    if twice_area.abs() <= tolerance * tolerance {
        Vec::new()
    } else {
        result
    }
}

fn clip_convex_face(polygon: &[Point3], planes: &[PlanarFace], tolerance: f64) -> Vec<Point3> {
    let mut result = polygon.to_vec();
    for plane in planes {
        if result.len() < 3 {
            return Vec::new();
        }
        let mut next = Vec::new();
        let Some(&mut_previous) = result.last() else {
            return Vec::new();
        };
        let mut previous = mut_previous;
        let mut previous_distance = dot(plane.frame.z, sub(previous, plane.frame.origin));
        for &current in &result {
            let distance = dot(plane.frame.z, sub(current, plane.frame.origin));
            let previous_inside = previous_distance <= tolerance;
            let current_inside = distance <= tolerance;
            if previous_inside != current_inside {
                let fraction = previous_distance / (previous_distance - distance);
                next.push([
                    previous[0] + fraction * (current[0] - previous[0]),
                    previous[1] + fraction * (current[1] - previous[1]),
                    previous[2] + fraction * (current[2] - previous[2]),
                ]);
            }
            if current_inside {
                next.push(current);
            }
            previous = current;
            previous_distance = distance;
        }
        next.dedup_by(|left, right| norm(sub(*left, *right)) <= tolerance / 4.0);
        if next.len() > 1 && norm(sub(next[0], next[next.len() - 1])) <= tolerance / 4.0 {
            next.pop();
        }
        result = next;
    }
    if result.len() < 3 {
        Vec::new()
    } else {
        result
    }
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
