use super::planar_section::{planar_faces, ring_vertices, PlanarFace};
use crate::brep::{Accuracy, BrepEnvelope, Frame3, GeometryError};
use crate::geom2d::{regions_from_edges_by, Pt2};
use crate::math::{add, cross, dot, finite, scale, sub, Interval, Point3};
use std::collections::HashMap;

const PLAN: Frame3 = Frame3 {
    origin: [0.0; 3],
    x: [1.0, 0.0, 0.0],
    y: [0.0, 0.0, 1.0],
    z: [0.0, -1.0, 0.0],
};

#[derive(Clone, Debug, PartialEq)]
pub struct Region2 {
    pub outer: Vec<[f64; 2]>,
    pub holes: Vec<Vec<[f64; 2]>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PolyhedronFace {
    pub name: String,
    pub normal: Point3,
    pub area: f64,
    pub corners: Vec<u32>,
    pub holes: Vec<Vec<u32>>,
}

#[derive(Clone, Copy)]
enum Side {
    Below,
    Above,
}

struct Level {
    height: f64,
    tolerance: f64,
}

pub fn section_at_height(
    body: &BrepEnvelope,
    height: f64,
    accuracy: Accuracy,
) -> Result<Vec<Region2>, GeometryError> {
    let level = Level {
        height: finite(height)?,
        tolerance: accuracy.geometric,
    };
    let faces = flat_faces(body, accuracy)?;
    let chains = [Side::Below, Side::Above].map(|side| {
        faces
            .iter()
            .flat_map(|face| level.edges(face, side))
            .collect()
    });
    enclosed_regions(&chains, accuracy)
}

pub fn plan_outline(
    body: &BrepEnvelope,
    accuracy: Accuracy,
) -> Result<Vec<Region2>, GeometryError> {
    let faces = flat_faces(body, accuracy)?;
    enclosed_regions(&[underside_edges(&faces)], accuracy)
}

pub fn height_bounds(body: &BrepEnvelope) -> Result<Interval, GeometryError> {
    let faces = flat_faces(body, body.accuracy)?;
    let (lo, hi) = faces
        .iter()
        .flat_map(|face| &face.polygon)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), point| {
            (lo.min(point[1]), hi.max(point[1]))
        });
    Ok(Interval::new(lo, hi)?)
}

pub fn planar_volume(body: &BrepEnvelope) -> Result<f64, GeometryError> {
    Ok(flat_faces(body, body.accuracy)?
        .iter()
        .map(|face| dot(area_vector(face), face.polygon[0]) / 3.0)
        .sum())
}

pub fn polyhedron_faces(body: &BrepEnvelope) -> Result<Vec<PolyhedronFace>, GeometryError> {
    flat_faces(body, body.accuracy)?
        .iter()
        .zip(&body.topology.faces)
        .map(|(flat, face)| {
            Ok(PolyhedronFace {
                name: face.key.clone(),
                normal: flat.frame.z,
                area: dot(area_vector(flat), flat.frame.z),
                corners: ring_vertices(body, face.trim.outer)?,
                holes: face
                    .trim
                    .holes
                    .iter()
                    .map(|&hole| ring_vertices(body, hole))
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

fn flat_faces(body: &BrepEnvelope, accuracy: Accuracy) -> Result<Vec<PlanarFace>, GeometryError> {
    planar_faces(body, accuracy.intersection)?.ok_or_else(|| {
        GeometryError::UnsupportedGeometry("polyhedron queries need a solid with flat faces".into())
    })
}

fn rings(face: &PlanarFace) -> impl Iterator<Item = &Vec<Point3>> {
    std::iter::once(&face.polygon).chain(&face.holes)
}

fn area_vector(face: &PlanarFace) -> Point3 {
    let origin = face.polygon[0];
    let doubled = rings(face)
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
        .fold([0.0; 3], |sum, (from, to)| {
            add(sum, cross(sub(*from, origin), sub(*to, origin)))
        });
    scale(doubled, 0.5)
}

fn underside_edges(faces: &[PlanarFace]) -> Vec<(Pt2, Pt2)> {
    let edges = faces
        .iter()
        .filter(|face| dot(face.frame.z, PLAN.z) > 0.0)
        .flat_map(rings)
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
        .collect::<Vec<_>>();
    let key = |from: &Point3, to: &Point3| [*from, *to].map(|point| point.map(f64::to_bits));
    let mut unpaired = HashMap::new();
    for (from, to) in &edges {
        *unpaired.entry(key(from, to)).or_insert(0_usize) += 1;
    }
    edges
        .into_iter()
        .filter(|(from, to)| match unpaired.get_mut(&key(to, from)) {
            Some(reverse) if *reverse > 0 => {
                *reverse -= 1;
                false
            }
            _ => true,
        })
        .map(|(from, to)| (Pt2::new(from[0], from[2]), Pt2::new(to[0], to[2])))
        .collect()
}

impl Level {
    fn edges(&self, face: &PlanarFace, side: Side) -> Vec<(Pt2, Pt2)> {
        let mut crossings = rings(face)
            .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
            .filter_map(
                |(from, to)| match (self.over(*from, side), self.over(*to, side)) {
                    (false, true) => Some(self.crossing(*from, *to)),
                    (true, false) => Some(self.crossing(*to, *from)),
                    _ => None,
                },
            )
            .collect::<Vec<_>>();
        let along = |point: &Pt2| point.x * face.frame.z[2] - point.z * face.frame.z[0];
        crossings.sort_by(|left, right| along(left).total_cmp(&along(right)));
        crossings
            .chunks_exact(2)
            .map(|pair| (pair[0], pair[1]))
            .collect()
    }

    fn over(&self, point: Point3, side: Side) -> bool {
        let rise = point[1] - self.height;
        match side {
            Side::Below => rise >= -self.tolerance,
            Side::Above => rise > self.tolerance,
        }
    }

    fn crossing(&self, low: Point3, high: Point3) -> Pt2 {
        let [drop, rise] = [self.height - low[1], high[1] - self.height];
        if rise <= self.tolerance {
            return Pt2::new(high[0], high[2]);
        }
        if drop <= self.tolerance {
            return Pt2::new(low[0], low[2]);
        }
        let point = add(low, scale(sub(high, low), drop / (drop + rise)));
        Pt2::new(point[0], point[2])
    }
}

fn encloses(edges: &[(Pt2, Pt2)], point: Pt2) -> bool {
    edges
        .iter()
        .map(|&(from, to)| {
            let left = (to.x - from.x) * (point.z - from.z) - (to.z - from.z) * (point.x - from.x);
            if from.z <= point.z && point.z < to.z && left > 0.0 {
                1
            } else if to.z <= point.z && point.z < from.z && left < 0.0 {
                -1
            } else {
                0
            }
        })
        .sum::<i32>()
        != 0
}

fn enclosed_regions(
    chains: &[Vec<(Pt2, Pt2)>],
    accuracy: Accuracy,
) -> Result<Vec<Region2>, GeometryError> {
    let mut corners = Vec::new();
    let chains = chains
        .iter()
        .map(|edges| joined_edges(edges, &mut corners, accuracy.geometric))
        .collect::<Vec<_>>();
    let regions = regions_from_edges_by(&chains.concat(), accuracy.intersection, |point| {
        chains.iter().any(|edges| encloses(edges, point))
    })?;
    let turning = |ring: &Vec<Pt2>| turning_points(ring, accuracy.intersection);
    Ok(regions
        .iter()
        .map(|region| Region2 {
            outer: turning(&region.outer),
            holes: region.holes.iter().map(turning).collect(),
        })
        .collect())
}

fn joined_edges(edges: &[(Pt2, Pt2)], corners: &mut Vec<Pt2>, reach: f64) -> Vec<(Pt2, Pt2)> {
    let mut corner = |point: Pt2| {
        let near = |other: &&Pt2| (other.x - point.x).hypot(other.z - point.z) <= reach;
        if let Some(&found) = corners.iter().find(near) {
            return found;
        }
        corners.push(point);
        point
    };
    edges
        .iter()
        .map(|&(from, to)| (corner(from), corner(to)))
        .collect()
}

fn turning_points(ring: &[Pt2], tolerance: f64) -> Vec<[f64; 2]> {
    let mut corners: Vec<[f64; 2]> = Vec::with_capacity(ring.len());
    let last = ring[ring.len() - 1];
    for (index, point) in ring.iter().enumerate() {
        let before = corners.last().copied().unwrap_or([last.x, last.z]);
        let after = ring
            .get(index + 1)
            .copied()
            .unwrap_or_else(|| match corners.first() {
                Some(first) => Pt2::new(first[0], first[1]),
                None => ring[0],
            });
        let arriving = [point.x - before[0], point.z - before[1]];
        let leaving = [after.x - point.x, after.z - point.z];
        let turn = arriving[0] * leaving[1] - arriving[1] * leaving[0];
        let chord = (after.x - before[0]).hypot(after.z - before[1]);
        if turn.abs() > tolerance * chord
            || arriving[0] * leaving[0] + arriving[1] * leaving[1] < 0.0
        {
            corners.push([point.x, point.z]);
        }
    }
    corners
}
