use super::facet::Facet;
use crate::math::{cross, norm, scale, sub, Point3};

pub(super) fn remove_straight_corner(points: &[Point3], facets: &mut [Facet], corner: u32, g: f64) {
    let mut places = Vec::new();
    for (facet, ring) in facets
        .iter()
        .enumerate()
        .flat_map(|(facet, Facet { rings, .. })| (0..rings.len()).map(move |ring| (facet, ring)))
    {
        let corners = &facets[facet].rings[ring];
        if let Some(at) = corners.iter().position(|other| *other == corner) {
            if !is_straight(points, corners, at, g) {
                return;
            }
            places.push((facet, ring, at));
        }
    }
    if places.len() == 2 {
        for (facet, ring, at) in places {
            facets[facet].rings[ring].remove(at);
        }
    }
}

fn is_straight(points: &[Point3], ring: &[u32], at: usize, g: f64) -> bool {
    let count = ring.len();
    let [before, corner, after] =
        [at + count - 1, at, at + 1].map(|at| points[ring[at % count] as usize]);
    let (along, offset) = (sub(after, before), sub(corner, before));
    let length = norm(along);
    length <= 4.0 * g || norm(cross(offset, scale(along, 1.0 / length))) <= g
}
