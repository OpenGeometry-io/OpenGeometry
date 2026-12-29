use crate::brep::{
    BrepEnvelope, CurveGeometry, Frame3, GeometryError, Orientation, SurfaceGeometry,
};
use crate::geom2d::{Edge2, Pt2};
use crate::math::{cross, dot, norm, scale, sub, Point3};

pub(crate) struct PlanarFace {
    pub(crate) id: u32,
    pub(crate) frame: Frame3,
    pub(crate) polygon: Vec<Point3>,
    pub(crate) holes: Vec<Vec<Point3>>,
}

impl PlanarFace {
    fn rings(&self) -> impl Iterator<Item = &Vec<Point3>> {
        std::iter::once(&self.polygon).chain(&self.holes)
    }

    fn has_edge(&self, ends: [Point3; 2]) -> bool {
        ends.iter()
            .all(|end| self.rings().flatten().any(|corner| corner == end))
    }

    fn edge_shared_with(&self, other: &PlanarFace) -> Option<[Point3; 2]> {
        self.rings()
            .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
            .map(|(&from, &to)| [from, to])
            .find(|&ends| other.has_edge(ends))
    }
}

pub(crate) type FacesInOnePlane<'a> = [&'a PlanarFace; 2];

pub(crate) fn faces_in_one_plane<'a>(
    first: &'a [PlanarFace],
    second: &'a [PlanarFace],
    tolerance: f64,
) -> Vec<FacesInOnePlane<'a>> {
    first
        .iter()
        .flat_map(|a| second.iter().map(move |b| [a, b]))
        .filter(|[a, b]| lie_in_one_plane(a, b, tolerance))
        .collect()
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

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PlaneSide {
    Above,
    Below,
}

impl PlaneSide {
    pub(crate) fn other(self) -> Self {
        match self {
            PlaneSide::Above => PlaneSide::Below,
            PlaneSide::Below => PlaneSide::Above,
        }
    }
}

struct SectionCorner {
    point: Point3,
    distance: f64,
    above: bool,
}

pub(crate) fn planar_section_loops(
    faces: &[PlanarFace],
    section: &PlanarFace,
    side: PlaneSide,
    in_one_plane: &[FacesInOnePlane],
) -> Vec<Edge2> {
    let plane = section.frame;
    let (level, beside): (Vec<&FacesInOnePlane>, Vec<&FacesInOnePlane>) = in_one_plane
        .iter()
        .partition(|[own, _]| own.id == section.id);
    let level = level
        .iter()
        .flat_map(|[_, face]| face.rings().flatten().copied())
        .collect::<Vec<_>>();
    let beside = beside
        .iter()
        .filter_map(|[own, face]| Some((section.edge_shared_with(own)?, *face)))
        .collect::<Vec<_>>();
    let crossing = |face: &PlanarFace, below: &SectionCorner, above: &SectionCorner| {
        let point = plane_crossing(below, above);
        let ends = [below.point, above.point];
        let shared = beside
            .iter()
            .filter(|_| below.distance != 0.0 && above.distance != 0.0)
            .find(|(_, end)| end.has_edge(ends))
            .and_then(|(edge, end)| Some((nearest_on_line(*edge, ends)?, end.id == face.id)));
        match shared {
            Some((corner, true)) => [corner; 2],
            Some((corner, false)) => [point, corner],
            None => [point; 2],
        }
    };
    let corner = |&point: &Point3| {
        let distance = dot(plane.z, sub(point, plane.origin));
        let rounding = 64.0 * f64::EPSILON * (norm(point) + norm(plane.origin));
        if distance.abs() <= rounding || level.contains(&point) {
            SectionCorner {
                point,
                distance: 0.0,
                above: side == PlaneSide::Below,
            }
        } else {
            SectionCorner {
                point,
                distance,
                above: distance > 0.0,
            }
        }
    };
    let mut edges = Vec::new();
    for face in faces {
        let (mut rising, mut falling) = (Vec::new(), Vec::new());
        for ring in face.rings() {
            let corners = ring.iter().map(corner).collect::<Vec<_>>();
            for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                match (from.above, to.above) {
                    (false, true) => rising.push(crossing(face, from, to)),
                    (true, false) => falling.push(crossing(face, to, from)),
                    _ => {}
                }
            }
        }
        if rising.len() > 1 {
            let direction = cross(plane.z, face.frame.z);
            let along = |left: &[Point3; 2], right: &[Point3; 2]| {
                dot(left[0], direction).total_cmp(&dot(right[0], direction))
            };
            rising.sort_by(along);
            falling.sort_by(along);
        }
        for ([from, start], [to, end]) in falling.into_iter().zip(rising) {
            edges.push((from, to));
            edges.extend([(start, from), (to, end)].iter().filter(|(a, b)| a != b));
        }
    }
    edges
        .into_iter()
        .map(|(from, to)| (local_point(from, plane), local_point(to, plane)))
        .collect()
}

fn lie_in_one_plane(a: &PlanarFace, b: &PlanarFace, tolerance: f64) -> bool {
    outline_on_plane(a.frame, &b.polygon, tolerance)
        || outline_on_plane(b.frame, &a.polygon, tolerance)
}

pub(crate) fn outline_on_plane(plane: Frame3, outline: &[Point3], tolerance: f64) -> bool {
    outline
        .iter()
        .all(|&point| dot(plane.z, sub(point, plane.origin)).abs() <= tolerance)
}

fn plane_crossing(below: &SectionCorner, above: &SectionCorner) -> Point3 {
    if below.distance == 0.0 {
        return below.point;
    }
    if above.distance == 0.0 {
        return above.point;
    }
    let fraction = below.distance / (below.distance - above.distance);
    std::array::from_fn(|axis| {
        below.point[axis] + fraction * (above.point[axis] - below.point[axis])
    })
}

fn nearest_on_line([start, end]: [Point3; 2], [from, to]: [Point3; 2]) -> Option<Point3> {
    let (along, other) = (sub(end, start), sub(to, from));
    let normal = cross(along, other);
    let square = dot(normal, normal);
    if square <= f64::EPSILON * dot(along, along) * dot(other, other) {
        return None;
    }
    let fraction = dot(cross(sub(from, start), other), normal) / square;
    Some(std::array::from_fn(|axis| {
        start[axis] + fraction * along[axis]
    }))
}

pub(crate) fn local_ring(points: &[Point3], frame: Frame3) -> Vec<Pt2> {
    points
        .iter()
        .map(|&point| local_point(point, frame))
        .collect()
}

fn local_point(point: Point3, frame: Frame3) -> Pt2 {
    let local = frame.local(point);
    Pt2::new(local[0], local[1])
}
