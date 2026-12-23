use super::face_trim::face_contains_uv;
use crate::brep::{
    unit, BrepEnvelope, CurveGeometry, Frame3, GeometryError, Orientation, Surface, SurfaceGeometry,
};
use crate::geom2d::Pt2;
use crate::math::{cross, dot, norm, scale, sub, Point3};

pub(crate) struct PlanarFace {
    pub(crate) id: u32,
    pub(crate) frame: Frame3,
    pub(crate) polygon: Vec<Point3>,
    pub(crate) holes: Vec<Vec<Point3>>,
}

pub(crate) fn planar_faces(
    brep: &BrepEnvelope,
    tolerance: f64,
) -> Result<Option<Vec<PlanarFace>>, GeometryError> {
    if brep.solids.is_empty()
        || brep
            .geometry
            .curves
            .iter()
            .any(|curve| !matches!(curve, CurveGeometry::Line { .. }))
    {
        return Ok(None);
    }
    let mut faces = Vec::with_capacity(brep.topology.faces.len());
    for face in &brep.topology.faces {
        let Some(SurfaceGeometry::Plane { frame: surface }) =
            brep.geometry.surfaces.get(face.surface as usize)
        else {
            return Ok(None);
        };
        let frame = if face.sense == Orientation::Forward {
            *surface
        } else {
            Frame3 {
                origin: surface.origin,
                x: surface.x,
                y: scale(surface.y, -1.0),
                z: scale(surface.z, -1.0),
            }
        };
        let polygon = ring_points(brep, face.trim.outer)?;
        if polygon.len() < 3 {
            return Ok(None);
        }
        let mut holes = face
            .trim
            .holes
            .iter()
            .map(|&loop_id| ring_points(brep, loop_id))
            .collect::<Result<Vec<_>, _>>()?;
        let orient = |mut ring: Vec<Point3>, outer: bool| -> Option<Vec<Point3>> {
            let area = ring
                .iter()
                .enumerate()
                .map(|(index, point)| {
                    let a = frame.local(*point);
                    let b = frame.local(ring[(index + 1) % ring.len()]);
                    a[0] * b[1] - b[0] * a[1]
                })
                .sum::<f64>();
            if ring.len() < 3 || area.abs() <= tolerance * tolerance {
                return None;
            }
            if (area > 0.0) != outer {
                ring.reverse();
            }
            Some(ring)
        };
        let Some(polygon) = orient(polygon, true) else {
            return Ok(None);
        };
        for hole in &mut holes {
            let Some(oriented) = orient(std::mem::take(hole), false) else {
                return Ok(None);
            };
            *hole = oriented;
        }
        faces.push(PlanarFace {
            id: face.id,
            frame,
            polygon,
            holes,
        });
    }
    Ok(Some(faces))
}

pub(super) fn ring_vertices(brep: &BrepEnvelope, loop_id: u32) -> Result<Vec<u32>, GeometryError> {
    let topology = &brep.topology;
    let broken = || GeometryError::InvalidTopology(format!("face loop {loop_id} is not closed"));
    let start = topology
        .loops
        .get(loop_id as usize)
        .ok_or_else(broken)?
        .start_halfedge;
    let mut vertices = Vec::new();
    let mut current = start;
    while vertices.is_empty() || current != start {
        let halfedge = topology
            .halfedges
            .get(current as usize)
            .filter(|_| vertices.len() < topology.halfedges.len())
            .ok_or_else(broken)?;
        vertices.push(halfedge.from);
        current = halfedge.next.ok_or_else(broken)?;
    }
    Ok(vertices)
}

fn ring_points(brep: &BrepEnvelope, loop_id: u32) -> Result<Vec<Point3>, GeometryError> {
    ring_vertices(brep, loop_id)?
        .into_iter()
        .map(|id| {
            let vertex = brep.topology.vertices.get(id as usize);
            vertex.map(|vertex| vertex.position).ok_or_else(|| {
                GeometryError::InvalidTopology(format!("face loop {loop_id} has no vertex {id}"))
            })
        })
        .collect()
}

pub(crate) fn planar_section_segments(
    brep: &BrepEnvelope,
    faces: &[PlanarFace],
    section: Frame3,
    tolerance: f64,
) -> Result<Vec<(Pt2, Pt2)>, GeometryError> {
    let mut segments = Vec::<(Pt2, Pt2)>::new();
    for source in faces {
        let direction = cross(source.frame.z, section.z);
        if norm(direction) <= 1.0e-10 {
            continue;
        }
        let direction = unit(direction)?;
        let crossings = section_crossings(source, section, direction, tolerance);
        let face = &brep.topology.faces[source.id as usize];
        let surface = brep.geometry.surface(face.surface)?;
        for pair in crossings.windows(2) {
            if norm(sub(pair[0], pair[1])) <= tolerance {
                continue;
            }
            let midpoint = scale(
                [
                    pair[0][0] + pair[1][0],
                    pair[0][1] + pair[1][1],
                    pair[0][2] + pair[1][2],
                ],
                0.5,
            );
            let on_trim_edge = on_source_trim_edge(source, midpoint, tolerance);
            if face_contains_uv(brep, face, surface.project(midpoint, None)?)? != Some(true)
                && !on_trim_edge
            {
                continue;
            }
            let a = section.local(pair[0]);
            let b = section.local(pair[1]);
            let mut from = Pt2::new(a[0], a[1]);
            let mut to = Pt2::new(b[0], b[1]);
            let edge = sub(pair[1], pair[0]);
            if dot(cross(edge, section.z), source.frame.z) < 0.0 {
                std::mem::swap(&mut from, &mut to);
            }
            segments.push((from, to));
        }
    }
    Ok(segments)
}

fn section_crossings(
    source: &PlanarFace,
    section: Frame3,
    direction: Point3,
    tolerance: f64,
) -> Vec<Point3> {
    let mut crossings = Vec::new();
    for ring in std::iter::once(&source.polygon).chain(&source.holes) {
        for index in 0..ring.len() {
            let from = ring[index];
            let to = ring[(index + 1) % ring.len()];
            let from_distance = dot(section.z, sub(from, section.origin));
            let to_distance = dot(section.z, sub(to, section.origin));
            if from_distance.abs() <= tolerance {
                crossings.push(from);
            }
            if (from_distance < -tolerance && to_distance > tolerance)
                || (from_distance > tolerance && to_distance < -tolerance)
            {
                let fraction = from_distance / (from_distance - to_distance);
                crossings.push([
                    from[0] + fraction * (to[0] - from[0]),
                    from[1] + fraction * (to[1] - from[1]),
                    from[2] + fraction * (to[2] - from[2]),
                ]);
            }
        }
    }
    crossings.sort_by(|left, right| dot(*left, direction).total_cmp(&dot(*right, direction)));
    crossings.dedup_by(|left, right| norm(sub(*left, *right)) <= tolerance);
    crossings
}

fn on_source_trim_edge(source: &PlanarFace, midpoint: Point3, tolerance: f64) -> bool {
    std::iter::once(&source.polygon)
        .chain(&source.holes)
        .any(|ring| {
            ring.iter().enumerate().any(|(index, &from)| {
                let to = ring[(index + 1) % ring.len()];
                let edge = sub(to, from);
                let length_squared = dot(edge, edge);
                if length_squared <= tolerance * tolerance {
                    return false;
                }
                let fraction = dot(sub(midpoint, from), edge) / length_squared;
                fraction >= -tolerance
                    && fraction <= 1.0 + tolerance
                    && norm(sub(sub(midpoint, from), scale(edge, fraction))) <= tolerance
            })
        })
}

pub(crate) fn local_ring(points: &[Point3], frame: Frame3) -> Vec<Pt2> {
    points
        .iter()
        .map(|point| {
            let local = frame.local(*point);
            Pt2::new(local[0], local[1])
        })
        .collect::<Vec<_>>()
}
