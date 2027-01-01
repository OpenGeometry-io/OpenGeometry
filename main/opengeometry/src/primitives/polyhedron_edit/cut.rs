use super::facet::{directed_edges, Rings};
use crate::brep::Frame3;
use crate::geom2d::{segments_cross2, Pt2};
use crate::math::Point3;
use crate::primitives::profile::{profile_point_inside, segment_distance, signed_area};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) ring: usize,
    pub(super) at: usize,
}

pub(super) struct FlatFace {
    corners: BTreeMap<u32, [f64; 2]>,
    g: f64,
}

pub(super) fn edge_between(from: u32, to: u32) -> [u32; 2] {
    [from.min(to), from.max(to)]
}

fn turn(from: [f64; 2], to: [f64; 2], point: [f64; 2]) -> f64 {
    let along = [to[0] - from[0], to[1] - from[1]];
    let beside = [point[0] - from[0], point[1] - from[1]];
    (along[0] * beside[1] - along[1] * beside[0]) / along[0].hypot(along[1])
}

pub(super) fn corner_at(rings: &[Vec<u32>], place: Place) -> u32 {
    rings[place.ring][place.at]
}

pub(super) fn neighbours(rings: &[Vec<u32>], place: Place) -> [Place; 2] {
    let count = rings[place.ring].len();
    [count - 1, 1].map(|step| Place {
        ring: place.ring,
        at: (place.at + step) % count,
    })
}

pub(super) fn places(rings: &[Vec<u32>]) -> impl Iterator<Item = Place> + '_ {
    let ring_places = |ring: usize| (0..rings[ring].len()).map(move |at| Place { ring, at });
    (0..rings.len()).flat_map(ring_places)
}

impl FlatFace {
    pub(super) fn new(points: &[Point3], rings: &[Vec<u32>], frame: Frame3, g: f64) -> Self {
        let flat = |&corner: &u32| {
            let local = frame.local(points[corner as usize]);
            (corner, [local[0], local[1]])
        };
        Self {
            corners: rings.iter().flatten().map(flat).collect(),
            g,
        }
    }

    pub(super) fn length(&self, [from, to]: [u32; 2]) -> f64 {
        let [a, b] = [from, to].map(|corner| self.corners[&corner]);
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    pub(super) fn area(&self, rings: &[Vec<u32>]) -> f64 {
        rings
            .iter()
            .map(|ring| signed_area(&self.flat_ring(ring)))
            .sum()
    }

    fn flat_ring(&self, ring: &[u32]) -> Vec<[f64; 2]> {
        ring.iter().map(|corner| self.corners[corner]).collect()
    }

    pub(super) fn is_clear(
        &self,
        rings: &[Vec<u32>],
        [from, to]: [Place; 2],
        edges: &BTreeSet<[u32; 2]>,
    ) -> bool {
        let ends = [from, to].map(|place| corner_at(rings, place));
        if ends[0] == ends[1] || edges.contains(&edge_between(ends[0], ends[1])) {
            return false;
        }
        let [a, b] = ends.map(|corner| self.corners[&corner]);
        let point = |[x, z]: [f64; 2]| Pt2::new(x, z);
        self.opens_towards(rings, from, b)
            && self.opens_towards(rings, to, a)
            && rings.iter().flatten().all(|corner| {
                ends.contains(corner) || segment_distance(self.corners[corner], a, b) > 4.0 * self.g
            })
            && directed_edges(rings).all(|(start, end)| {
                let [c, d] = [start, end].map(|corner| point(self.corners[&corner]));
                ends.contains(&start)
                    || ends.contains(&end)
                    || !segments_cross2(point(a), point(b), c, d, self.g)
            })
    }

    fn opens_towards(&self, rings: &[Vec<u32>], place: Place, target: [f64; 2]) -> bool {
        let [before, after] =
            neighbours(rings, place).map(|place| self.corners[&corner_at(rings, place)]);
        let at = self.corners[&corner_at(rings, place)];
        let inside = [turn(before, at, target), turn(at, after, target)]
            .map(|distance| distance > 4.0 * self.g);
        if turn(before, at, after) >= 0.0 {
            inside[0] && inside[1]
        } else {
            inside[0] || inside[1]
        }
    }

    pub(super) fn divided(&self, mut rings: Rings, [from, to]: [Place; 2]) -> Vec<Rings> {
        let around = |ring: &[u32], at: usize| [&ring[at..], &ring[..=at]].concat();
        if from.ring != to.ring {
            let joined = [from, to].map(|place| around(&rings[place.ring], place.at));
            rings[from.ring.min(to.ring)] = joined.concat();
            rings.remove(from.ring.max(to.ring));
            return vec![rings];
        }
        let [low, high] = [from.at.min(to.at), from.at.max(to.at)];
        let ring = &rings[from.ring];
        let mut loops = [
            ring[low..=high].to_vec(),
            [&ring[high..], &ring[..=low]].concat(),
        ];
        if signed_area(&self.flat_ring(&loops[0])) < 0.0 {
            loops.swap(0, 1);
        }
        let [cut, rest] = loops;
        rings[from.ring] = rest;
        let outline = self.flat_ring(&cut);
        let holes = rings.split_off(1);
        let (mut inside, mut outside) = (vec![cut], rings);
        for (index, hole) in holes.into_iter().enumerate() {
            let is_rest = index + 1 == from.ring;
            if !is_rest && profile_point_inside(self.corners[&hole[0]], &outline) {
                inside.push(hole);
            } else {
                outside.push(hole);
            }
        }
        vec![inside, outside]
    }
}
