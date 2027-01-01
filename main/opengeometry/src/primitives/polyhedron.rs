use super::polyhedron_crossing::crossing_faces;
use super::profile::{loops_touch, profile_point_inside, signed_area, validate_profile_loop};
use crate::brep::{
    padded_uv_bounds, plane_boundary, unit, Accuracy, BrepEnvelope, Builder, CurveGeometry, Frame3,
    GeometryError, Orientation, SurfaceGeometry,
};
use crate::math::{add, cross, dot, norm, scale, sub, Interval, Point3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const MAX_ID: u64 = (1 << 53) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FaceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CornerId(pub u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "SavedPolyhedron")]
pub struct PolyhedronShape {
    pub points: Vec<Point3>,
    pub faces: Vec<Vec<u32>>,
    #[serde(skip_serializing_if = "no_holes")]
    pub holes: Vec<Vec<Vec<u32>>>,
    pub face_ids: Vec<FaceId>,
    pub corner_ids: Vec<CornerId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SavedPolyhedron {
    points: Vec<Point3>,
    faces: Vec<Vec<u32>>,
    holes: Option<Vec<Vec<Vec<u32>>>>,
    face_ids: Option<Vec<FaceId>>,
    corner_ids: Option<Vec<CornerId>>,
}

impl From<SavedPolyhedron> for PolyhedronShape {
    fn from(saved: SavedPolyhedron) -> Self {
        let ring_order = Self::new(saved.points, saved.faces);
        Self {
            holes: saved.holes.unwrap_or(ring_order.holes),
            face_ids: saved.face_ids.unwrap_or(ring_order.face_ids),
            corner_ids: saved.corner_ids.unwrap_or(ring_order.corner_ids),
            points: ring_order.points,
            faces: ring_order.faces,
        }
    }
}

impl PolyhedronShape {
    pub fn new(points: Vec<Point3>, faces: Vec<Vec<u32>>) -> Self {
        Self {
            holes: vec![Vec::new(); faces.len()],
            face_ids: (0..).map(FaceId).take(faces.len()).collect(),
            corner_ids: (0..).map(CornerId).take(points.len()).collect(),
            points,
            faces,
        }
    }

    pub fn solid(&self, id: String, accuracy: Accuracy) -> Result<BrepEnvelope, GeometryError> {
        let planes = self.checked(accuracy)?;
        let mut builder = Builder::new(id, accuracy)?;
        for point in &self.points {
            builder.vertex(*point);
        }
        let uses = add_edges(&mut builder, self)?;
        add_faces(&mut builder, self, &planes, &uses, accuracy.geometric)?;
        builder.finish_solid()
    }

    pub(super) fn checked(&self, accuracy: Accuracy) -> Result<Vec<FacePlane>, GeometryError> {
        accuracy.validate()?;
        let g = accuracy.geometric;
        check_counts(self)?;
        check_points(self)?;
        check_coincident(&self.points, g)?;
        let planes = (0..self.faces.len())
            .map(|index| face_plane(self, index, g))
            .collect::<Result<Vec<_>, _>>()?;
        let edges = edge_map(self)?;
        check_vertex_fans(self)?;
        check_one_shell(self.faces.len(), &edges)?;
        check_outward(&self.points, &planes, g)?;
        check_crossing(self, &planes, g)?;
        Ok(planes)
    }

    pub(super) fn rings(&self, face: usize) -> impl Iterator<Item = &Vec<u32>> {
        std::iter::once(&self.faces[face]).chain(&self.holes[face])
    }

    fn all_rings(&self) -> impl Iterator<Item = (usize, &Vec<u32>)> {
        (0..self.faces.len()).flat_map(|face| self.rings(face).map(move |ring| (face, ring)))
    }
}

fn no_holes(holes: &[Vec<Vec<u32>>]) -> bool {
    holes.iter().all(Vec::is_empty)
}

pub(super) struct FacePlane {
    pub(super) frame: Frame3,
    area: Point3,
    uv: Vec<[f64; 2]>,
}

struct EdgeRecord {
    from: u32,
    faces: Vec<usize>,
}

type EdgeMap = BTreeMap<(u32, u32), EdgeRecord>;

type RingUses = Vec<(u32, Orientation)>;

pub fn polyhedron(
    id: String,
    points: &[Point3],
    faces: &[Vec<u32>],
    accuracy: Accuracy,
) -> Result<BrepEnvelope, GeometryError> {
    PolyhedronShape::new(points.to_vec(), faces.to_vec()).solid(id, accuracy)
}

fn check_counts(shape: &PolyhedronShape) -> Result<(), GeometryError> {
    let faces = shape.faces.len();
    if shape.holes.len() != faces {
        return Err(invalid(format!(
            "polyhedron has {faces} faces but {} hole lists",
            shape.holes.len()
        )));
    }
    let face_ids = shape.face_ids.iter().map(|id| id.0);
    let corner_ids = shape.corner_ids.iter().map(|id| id.0);
    check_ids("face", face_ids, faces)?;
    check_ids("corner", corner_ids, shape.points.len())
}

fn check_points(shape: &PolyhedronShape) -> Result<(), GeometryError> {
    let PolyhedronShape { points, faces, .. } = shape;
    if points.iter().flatten().any(|value| !value.is_finite()) {
        return Err(invalid("polyhedron points must be finite".into()));
    }
    if points.len() < 4 || faces.len() < 4 {
        return Err(invalid(
            "polyhedron needs at least four points and four faces".into(),
        ));
    }
    let mut used = vec![false; points.len()];
    for index in 0..faces.len() {
        if faces[index].len() < 3 {
            return Err(invalid(format!("face {index} has fewer than three points")));
        }
        if shape.holes[index].iter().any(|hole| hole.len() < 3) {
            return Err(invalid(format!(
                "face {index} has a hole with fewer than three points"
            )));
        }
        let ring = shape.rings(index).flatten().copied().collect::<Vec<_>>();
        for (position, &point) in ring.iter().enumerate() {
            let Some(slot) = used.get_mut(point as usize) else {
                return Err(invalid(format!(
                    "face {index} uses point {point}, which does not exist"
                )));
            };
            if ring[..position].contains(&point) {
                return Err(invalid(format!("face {index} uses point {point} twice")));
            }
            *slot = true;
        }
    }
    if let Some(unused) = used.iter().position(|used| !used) {
        return Err(invalid(format!("point {unused} is not used by any face")));
    }
    Ok(())
}

fn check_ids(
    kind: &str,
    mut ids: impl ExactSizeIterator<Item = u64> + Clone,
    count: usize,
) -> Result<(), GeometryError> {
    if ids.len() != count {
        return Err(invalid(format!(
            "polyhedron has {count} {kind}s but {} {kind} ids",
            ids.len()
        )));
    }
    if let Some(high) = ids.clone().position(|id| id > MAX_ID) {
        return Err(invalid(format!("{kind} {high} id is above {MAX_ID}")));
    }
    let mut seen = BTreeSet::new();
    if let Some(repeated) = ids.position(|id| !seen.insert(id)) {
        return Err(invalid(format!("{kind} {repeated} repeats a {kind} id")));
    }
    Ok(())
}

fn check_coincident(points: &[Point3], g: f64) -> Result<(), GeometryError> {
    let resolution = 4.0 * g;
    let mut order = (0..points.len()).collect::<Vec<_>>();
    order.sort_by(|a, b| points[*a][0].total_cmp(&points[*b][0]));
    for (rank, &a) in order.iter().enumerate() {
        for &b in order[rank + 1..]
            .iter()
            .take_while(|&&b| points[b][0] - points[a][0] <= resolution)
        {
            if norm(sub(points[a], points[b])) <= resolution {
                return Err(invalid(format!(
                    "points {} and {} coincide",
                    a.min(b),
                    a.max(b)
                )));
            }
        }
    }
    Ok(())
}

fn mean(points: &[Point3]) -> Point3 {
    let first = points[0];
    let offsets = points
        .iter()
        .fold([0.0; 3], |sum, point| add(sum, sub(*point, first)));
    add(first, scale(offsets, 1.0 / points.len() as f64))
}

pub(super) fn ring_area(points: &[Point3], ring: &[u32], origin: Point3) -> Point3 {
    let offset = |corner: &u32| sub(points[*corner as usize], origin);
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .fold([0.0; 3], |sum, (a, b)| {
            add(sum, cross(offset(a), offset(b)))
        })
}

fn outline_plane(
    points: &[Point3],
    outline: &[u32],
    index: usize,
    g: f64,
) -> Result<(Frame3, Point3), GeometryError> {
    let corners = outline
        .iter()
        .map(|&corner| points[corner as usize])
        .collect::<Vec<_>>();
    let centroid = mean(&corners);
    let area = ring_area(points, outline, centroid);
    if norm(area) <= 32.0 * g * g {
        return Err(GeometryError::UnresolvedIntersection(format!(
            "face {index} area is below geometric resolution"
        )));
    }
    let frame = Frame3::from_axis(centroid, area, sub(corners[1], corners[0]))?;
    Ok((frame, area))
}

pub(super) fn lies_flat(points: &[Point3], rings: &[Vec<u32>], g: f64) -> bool {
    outline_plane(points, &rings[0], 0, g).is_ok_and(|(frame, _)| {
        rings
            .iter()
            .flatten()
            .all(|&corner| frame.local(points[corner as usize])[2].abs() <= g)
    })
}

fn face_plane(shape: &PolyhedronShape, index: usize, g: f64) -> Result<FacePlane, GeometryError> {
    let at = |point: &u32| shape.points[*point as usize];
    let (frame, area) = outline_plane(&shape.points, &shape.faces[index], index, g)?;
    let mut corners = shape.rings(index).flatten();
    if let Some(point) = corners.find(|point| frame.local(at(point))[2].abs() > g) {
        return Err(invalid(format!(
            "point {point} is off the plane of face {index}"
        )));
    }
    let flattened = |ring: &Vec<u32>| {
        ring.iter()
            .map(|point| frame.local(at(point)))
            .map(|local| [local[0], local[1]])
            .collect::<Vec<_>>()
    };
    let uv = flattened(&shape.faces[index]);
    validate_profile_loop(&uv, g, &format!("face {index}"))?;
    let holes = shape.holes[index].iter().map(flattened).collect::<Vec<_>>();
    check_holes(&uv, &holes, index, g)?;
    Ok(FacePlane {
        frame,
        area: shape.holes[index]
            .iter()
            .map(|hole| ring_area(&shape.points, hole, frame.origin))
            .fold(area, add),
        uv,
    })
}

fn check_holes(
    outline: &[[f64; 2]],
    holes: &[Vec<[f64; 2]>],
    index: usize,
    g: f64,
) -> Result<(), GeometryError> {
    for (position, hole) in holes.iter().enumerate() {
        let name = format!("hole {position} of face {index}");
        validate_profile_loop(hole, g, &name)?;
        if signed_area(outline) * signed_area(hole) > 0.0 {
            return Err(invalid(format!("{name} winds the same way as its outline")));
        }
        if loops_touch(hole, outline, g) || !profile_point_inside(hole[0], outline) {
            return Err(invalid(format!("{name} is not inside its outline")));
        }
        if holes[..position].iter().any(|other| {
            loops_touch(hole, other, g)
                || profile_point_inside(hole[0], other)
                || profile_point_inside(other[0], hole)
        }) {
            return Err(invalid(format!("{name} meets another hole")));
        }
    }
    Ok(())
}

fn edge_map(shape: &PolyhedronShape) -> Result<EdgeMap, GeometryError> {
    let mut edges = EdgeMap::new();
    for (index, ring) in shape.all_rings() {
        for (position, &from) in ring.iter().enumerate() {
            let to = ring[(position + 1) % ring.len()];
            let record = edges
                .entry((from.min(to), from.max(to)))
                .or_insert(EdgeRecord {
                    from,
                    faces: Vec::new(),
                });
            if record.faces.len() == 2 {
                return Err(topology(format!(
                    "edge {from}-{to} is used by more than two faces"
                )));
            }
            if let Some(other) = record.faces.first().filter(|_| record.from == from) {
                return Err(topology(format!(
                    "faces {other} and {index} both run {from}-{to}"
                )));
            }
            record.faces.push(index);
        }
    }
    if let Some(((lo, hi), _)) = edges.iter().find(|(_, record)| record.faces.len() == 1) {
        return Err(topology(format!(
            "edge {lo}-{hi} has one face: the shell is open"
        )));
    }
    Ok(edges)
}

fn check_vertex_fans(shape: &PolyhedronShape) -> Result<(), GeometryError> {
    let mut corners = vec![Vec::new(); shape.points.len()];
    for (_, ring) in shape.all_rings() {
        for (position, &point) in ring.iter().enumerate() {
            let previous = ring[(position + ring.len() - 1) % ring.len()];
            let next = ring[(position + 1) % ring.len()];
            corners[point as usize].push((previous, next));
        }
    }
    for (vertex, fan) in corners.iter().enumerate() {
        let links = fan.iter().copied().collect::<BTreeMap<_, _>>();
        let Some(&(start, _)) = fan.first() else {
            continue;
        };
        let mut incoming = start;
        let mut visited = 0;
        while let Some(&outgoing) = links.get(&incoming) {
            visited += 1;
            incoming = outgoing;
            if incoming == start || visited > fan.len() {
                break;
            }
        }
        if visited != fan.len() || links.len() != fan.len() {
            return Err(topology(format!(
                "vertex {vertex} is pinched: its faces do not form one fan"
            )));
        }
    }
    Ok(())
}

fn check_one_shell(faces: usize, edges: &EdgeMap) -> Result<(), GeometryError> {
    let mut neighbours = vec![Vec::new(); faces];
    for record in edges.values() {
        if let [a, b] = record.faces[..] {
            neighbours[a].push(b);
            neighbours[b].push(a);
        }
    }
    let mut reached = vec![false; faces];
    let mut stack = vec![0];
    reached[0] = true;
    while let Some(face) = stack.pop() {
        for &next in &neighbours[face] {
            if !reached[next] {
                reached[next] = true;
                stack.push(next);
            }
        }
    }
    if reached.contains(&false) {
        return Err(topology("the faces form more than one shell".into()));
    }
    Ok(())
}

fn check_outward(points: &[Point3], planes: &[FacePlane], g: f64) -> Result<(), GeometryError> {
    let origin = mean(points);
    let volume = planes
        .iter()
        .map(|plane| dot(plane.area, sub(plane.frame.origin, origin)))
        .sum::<f64>();
    let area = planes.iter().map(|plane| norm(plane.area)).sum::<f64>();
    if volume <= 3.0 * g * area {
        return Err(topology(
            "faces wind inward or enclose no volume; reverse every ring of an inward shell".into(),
        ));
    }
    Ok(())
}

fn check_crossing(
    shape: &PolyhedronShape,
    planes: &[FacePlane],
    g: f64,
) -> Result<(), GeometryError> {
    let frames = planes.iter().map(|plane| plane.frame);
    match crossing_faces(&shape.points, &shape.faces, &shape.holes, frames, g) {
        Some(faces) => {
            let mut faces = faces.map(|face| shape.face_ids[face].0);
            faces.sort_unstable();
            Err(GeometryError::SelfIntersection { faces })
        }
        None => Ok(()),
    }
}

fn add_edges(
    builder: &mut Builder,
    shape: &PolyhedronShape,
) -> Result<Vec<Vec<RingUses>>, GeometryError> {
    let points = &shape.points;
    let mut created = BTreeMap::new();
    let mut uses = vec![Vec::new(); shape.faces.len()];
    for (index, ring) in shape.all_rings() {
        let mut ring_uses = Vec::with_capacity(ring.len());
        for (position, &from) in ring.iter().enumerate() {
            let to = ring[(position + 1) % ring.len()];
            let key = (from.min(to), from.max(to));
            if let Some(&(edge, first)) = created.get(&key) {
                let sense = if first == from {
                    Orientation::Forward
                } else {
                    Orientation::Reverse
                };
                ring_uses.push((edge, sense));
                continue;
            }
            let delta = sub(points[to as usize], points[from as usize]);
            let edge = builder.edge(
                CurveGeometry::Line {
                    origin: points[from as usize],
                    direction: unit(delta)?,
                },
                Interval::new(0.0, norm(delta))?,
                false,
            );
            created.insert(key, (edge, from));
            ring_uses.push((edge, Orientation::Forward));
        }
        uses[index].push(ring_uses);
    }
    Ok(uses)
}

fn add_faces(
    builder: &mut Builder,
    shape: &PolyhedronShape,
    planes: &[FacePlane],
    uses: &[Vec<RingUses>],
    g: f64,
) -> Result<(), GeometryError> {
    for (index, plane) in planes.iter().enumerate() {
        let boundary = |(ring, ring_uses): (&Vec<u32>, &RingUses)| {
            ring.iter()
                .zip(ring_uses)
                .enumerate()
                .map(|(position, (&from, &(edge, sense)))| {
                    let to = ring[(position + 1) % ring.len()];
                    plane_boundary(builder, plane.frame, edge, from, to, sense)
                })
                .collect::<Result<Vec<_>, _>>()
        };
        let outline = boundary((&shape.faces[index], &uses[index][0]))?;
        let holes = shape.holes[index]
            .iter()
            .zip(&uses[index][1..])
            .map(boundary)
            .collect::<Result<Vec<_>, _>>()?;
        builder.face_with_holes(
            &format!("face-{}", shape.face_ids[index].0),
            SurfaceGeometry::Plane { frame: plane.frame },
            padded_uv_bounds(&plane.uv, g),
            outline,
            holes,
        )?;
    }
    Ok(())
}

pub(super) fn invalid(message: String) -> GeometryError {
    GeometryError::InvalidGeometry(message)
}

fn topology(message: String) -> GeometryError {
    GeometryError::InvalidTopology(message)
}
