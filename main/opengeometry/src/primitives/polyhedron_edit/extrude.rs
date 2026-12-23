use super::facet::{directed_edges, facets_of, numbered, Facet, Rings};
use super::merge::merged;
use super::parts::face_position;
use super::report::EditReport;
use super::reshape::finished;
use super::straight::remove_straight_corner;
use crate::brep::{Accuracy, GeometryError};
use crate::math::{add, scale, Point3};
use crate::primitives::polyhedron::{CornerId, FaceId, PolyhedronShape};
use std::collections::{BTreeMap, BTreeSet};

struct Lift {
    shape: PolyhedronShape,
    points: Vec<Point3>,
    feet: BTreeMap<u32, u32>,
}

pub fn extrude_face(
    shape: &PolyhedronShape,
    face: FaceId,
    distance: f64,
    accuracy: Accuracy,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    let planes = shape.checked(accuracy)?;
    let face = face_position(shape, face)?;
    let lift = lifted(shape, face, scale(planes[face].frame.z, distance))?;
    let mut report = EditReport::default();
    if lift.points == lift.shape.points {
        return Ok((shape.clone(), report));
    }
    let g = accuracy.geometric;
    let mut facets = facets_of(shape);
    let mut open = directed_edges(&facets[face].rings).collect::<BTreeSet<_>>();
    for (index, facet) in facets.iter_mut().enumerate() {
        if index == face {
            continue;
        }
        let stretched = on_feet(&facet.rings, &lift.feet, &open);
        let height = |&corner: &u32| {
            let point = lift.points[corner as usize];
            planes[index].frame.local(point)[2].abs()
        };
        if stretched.iter().flatten().all(|corner| height(corner) <= g) {
            for (from, to) in directed_edges(&facet.rings) {
                open.remove(&(to, from));
            }
            facet.rings = stretched;
        } else {
            facet.rings = on_feet(&facet.rings, &lift.feet, &BTreeSet::new());
        }
    }
    let risers = numbered(open, shape.face_ids.iter().map(|id| id.0))?;
    facets.extend(risers.into_iter().map(|((from, to), id)| Facet {
        id: FaceId(id),
        source: shape.face_ids[face],
        rings: vec![vec![lift.feet[&from], lift.feet[&to], to, from]],
    }));
    for &foot in lift.feet.values() {
        remove_straight_corner(&lift.points, &mut facets, foot, g);
    }
    let facets = merged(&lift.shape, &lift.points, facets, g, &mut report);
    finished(&lift.shape, &lift.points, facets, accuracy, report)
}

fn lifted(shape: &PolyhedronShape, face: usize, offset: Point3) -> Result<Lift, GeometryError> {
    let mut lift = Lift {
        shape: shape.clone(),
        points: shape.points.clone(),
        feet: BTreeMap::new(),
    };
    let corners = shape.rings(face).flatten().copied();
    for (corner, id) in numbered(corners, shape.corner_ids.iter().map(|id| id.0))? {
        let point = shape.points[corner as usize];
        lift.feet.insert(corner, lift.points.len() as u32);
        lift.points[corner as usize] = add(point, offset);
        lift.points.push(point);
        lift.shape.points.push(point);
        lift.shape.corner_ids.push(CornerId(id));
    }
    Ok(lift)
}

fn on_feet(rings: &[Vec<u32>], feet: &BTreeMap<u32, u32>, raised: &BTreeSet<(u32, u32)>) -> Rings {
    let foot = |corner: u32| feet.get(&corner).copied().unwrap_or(corner);
    rings
        .iter()
        .map(|ring| {
            directed_edges(std::slice::from_ref(ring))
                .flat_map(|(from, to)| {
                    let climbs = raised.contains(&(to, from));
                    let climb = if climbs { vec![from, to] } else { Vec::new() };
                    std::iter::once(foot(from)).chain(climb)
                })
                .collect()
        })
        .collect()
}
