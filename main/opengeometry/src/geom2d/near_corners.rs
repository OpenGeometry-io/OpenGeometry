use super::poly2d::{cross2, dedupe_ring, point_in_ring2, ring_inside2, Pt2};

pub(super) fn joined_corners(rings: Vec<Vec<Pt2>>, eps: f64) -> Vec<Vec<Pt2>> {
    rings.iter().map(|ring| dedupe_ring(ring, eps)).collect()
}

pub(super) fn freely_joined_corners(mut rings: Vec<Vec<Pt2>>, eps: f64) -> Vec<Vec<Pt2>> {
    let near = |a: Pt2, b: Pt2| (a.x - b.x).hypot(a.z - b.z) <= eps;
    for index in 0..rings.len() {
        let mut place = 1;
        while place < rings[index].len() {
            let ring = &rings[index];
            let (from, corner) = (ring[place - 1], ring[place]);
            let to = ring[(place + 1) % ring.len()];
            if near(from, corner) && corner_is_free(&rings, [from, corner, to]) {
                rings[index].remove(place);
            } else {
                place += 1;
            }
        }
        if let [first, .., from, corner] = rings[index][..] {
            if near(corner, first) && corner_is_free(&rings, [from, corner, first]) {
                rings[index].pop();
            }
        }
    }
    rings
}

fn corner_is_free(rings: &[Vec<Pt2>], triangle: [Pt2; 3]) -> bool {
    let [from, corner, to] = triangle;
    let same = |a: Pt2, b: Pt2| a.x == b.x && a.z == b.z;
    let turn = |a: Pt2, b: Pt2, q: Pt2| {
        cross2(
            Pt2::new(b.x - a.x, b.z - a.z),
            Pt2::new(q.x - a.x, q.z - a.z),
        )
    };
    let side = if turn(from, corner, to) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let low = triangle
        .iter()
        .fold((f64::INFINITY, f64::INFINITY), |low, q| {
            (low.0.min(q.x), low.1.min(q.z))
        });
    let high = triangle
        .iter()
        .fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |high, q| {
            (high.0.max(q.x), high.1.max(q.z))
        });
    let mut uses = 0;
    for &q in rings.iter().flatten() {
        if q.x < low.0 || q.x > high.0 || q.z < low.1 || q.z > high.1 {
            continue;
        }
        if same(q, corner) {
            uses += 1;
            continue;
        }
        if !same(q, from)
            && !same(q, to)
            && [(from, corner), (corner, to), (to, from)]
                .iter()
                .all(|&(a, b)| side * turn(a, b, q) >= 0.0)
        {
            return false;
        }
    }
    uses == 1
}

pub(super) fn hole_belongs(hole: &[Pt2], outer: &[Pt2], eps: f64) -> bool {
    let apart = hole
        .iter()
        .copied()
        .filter(|q| !outer.iter().any(|other| other.x == q.x && other.z == q.z))
        .collect::<Vec<_>>();
    if apart.len() == hole.len() {
        return ring_inside2(hole, outer, eps);
    }
    if apart.is_empty() {
        let middle = Pt2::new((hole[0].x + hole[1].x) / 2.0, (hole[0].z + hole[1].z) / 2.0);
        return point_in_ring2(middle, outer);
    }
    apart.iter().all(|&q| point_in_ring2(q, outer))
}
