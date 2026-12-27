use super::{area, edges_of, p, rectangle, regions, DEFAULT_EPS};
use crate::geom2d::boolean2d::{boolean_oriented_regions, PlanarBooleanOp};
use crate::geom2d::poly2d::{signed_area2, Pt2};

struct Seeded(u64);

impl Seeded {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (high - low) * ((self.0 >> 11) as f64 / (1u64 << 53) as f64)
    }
}

fn convex_overlap(subject: &[Pt2], clip: &[Pt2]) -> f64 {
    let mut ring = subject.to_vec();
    for (a, b) in edges_of(clip) {
        let side = |q: Pt2| (b.x - a.x) * (q.z - a.z) - (b.z - a.z) * (q.x - a.x);
        ring = edges_of(&ring)
            .into_iter()
            .flat_map(|(from, to)| {
                let (d0, d1) = (side(from), side(to));
                let crossing = ((d0 >= 0.0) != (d1 >= 0.0)).then(|| {
                    let t = d0 / (d0 - d1);
                    p(from.x + t * (to.x - from.x), from.z + t * (to.z - from.z))
                });
                (d0 >= 0.0).then_some(from).into_iter().chain(crossing)
            })
            .collect();
    }
    if ring.is_empty() {
        return 0.0;
    }
    let origin = ring[0];
    signed_area2(
        &ring
            .iter()
            .map(|q| p(q.x - origin.x, q.z - origin.z))
            .collect::<Vec<_>>(),
    )
}

fn perimeter(ring: &[Pt2]) -> f64 {
    edges_of(ring)
        .iter()
        .map(|(a, b)| (a.x - b.x).hypot(a.z - b.z))
        .sum()
}

fn corner_cut_failures(a: &[Pt2], b: &[Pt2]) -> Vec<String> {
    let overlap = convex_overlap(a, b);
    let (area_a, area_b) = (signed_area2(a), signed_area2(b));
    let tolerance = 2.0 * DEFAULT_EPS * (perimeter(a) + perimeter(b));
    [
        (PlanarBooleanOp::Union, area_a + area_b - overlap),
        (PlanarBooleanOp::Intersection, overlap),
        (PlanarBooleanOp::Subtraction, area_a - overlap),
    ]
    .into_iter()
    .filter_map(|(operation, expected)| {
        match boolean_oriented_regions(&[a.to_vec()], &[b.to_vec()], operation, DEFAULT_EPS) {
            Err(error) => Some(format!("{operation:?}: {error}")),
            Ok(regions) if (area(&regions) - expected).abs() > tolerance => Some(format!(
                "{operation:?}: area {}, expected {expected}",
                area(&regions)
            )),
            Ok(_) => None,
        }
    })
    .collect()
}

#[test]
fn a_crossing_kept_on_one_edge_of_a_corner_and_dropped_on_the_other_still_closes() {
    let square = rectangle(0.0, 0.0, 4.0, 3.0);
    for (along_x, along_z) in [(1.02e-6, 0.6e-6), (0.6e-6, 1.02e-6), (1.5e-6, 0.4e-6)] {
        let (dx, dz) = (along_x * 1.0e6, along_z * 1.0e6);
        let cover = vec![p(along_x + dx, -dz), p(-dx, along_z + dz), p(-3.0, -3.0)];
        assert_eq!(
            corner_cut_failures(&square, &cover),
            Vec::<String>::new(),
            "{along_x} {along_z}"
        );
        assert!(regions(
            &[square.clone()],
            &[cover.clone()],
            PlanarBooleanOp::Intersection
        )
        .is_empty());
    }
}

#[test]
fn seeded_cuts_near_a_corner_give_the_exact_areas() {
    let mut seeded = Seeded(0x9e37_79b9_7f4a_7c15);
    let mut failures = Vec::new();
    for index in 0..20_000 {
        let corner = p(seeded.between(-20.0, 20.0), seeded.between(-20.0, 20.0));
        let turn = seeded.between(0.0, std::f64::consts::TAU);
        let opening = seeded.between(0.3, 2.8);
        let at = |angle: f64, reach: f64| {
            p(
                corner.x + reach * angle.cos(),
                corner.z + reach * angle.sin(),
            )
        };
        let shape = vec![
            corner,
            at(turn, seeded.between(0.5, 8.0)),
            at(turn + opening, seeded.between(0.5, 8.0)),
        ];
        let depth = seeded.between(0.1e-6, 10.0e-6);
        let inward = turn + opening * seeded.between(0.1, 0.9);
        let middle = at(inward, depth);
        let (nx, nz) = (inward.cos(), inward.sin());
        let (left, right) = (seeded.between(0.5, 6.0), seeded.between(0.5, 6.0));
        let cover = vec![
            p(middle.x - nz * left, middle.z + nx * left),
            at(inward + std::f64::consts::PI, seeded.between(0.5, 6.0)),
            p(middle.x + nz * right, middle.z - nx * right),
        ];
        for (first, second) in [(&shape, &cover), (&cover, &shape)] {
            failures.extend(
                corner_cut_failures(first, second)
                    .into_iter()
                    .map(|failure| format!("{index}: {failure}")),
            );
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures, first {:?}",
        failures.len(),
        &failures[..failures.len().min(6)]
    );
}

#[test]
fn a_run_of_short_edges_is_never_joined_into_one_point() {
    let quarter = std::f64::consts::FRAC_PI_2;
    let mut seeded = Seeded(0x9e37_79b9_7f4a_7c15);
    let mut wrong = Vec::new();
    for index in 0..1_500 {
        let radius = 60.0 * seeded.between(1.2e-6, 12.0e-6) / quarter;
        let mut shape = (0..=60)
            .map(|step| {
                let angle = quarter * (2.0 + f64::from(step) / 60.0);
                p(radius + radius * angle.cos(), radius + radius * angle.sin())
            })
            .collect::<Vec<_>>();
        shape.extend([p(5.0, 0.0), p(5.0, 4.0), p(0.0, 4.0)]);
        let near = shape[seeded.between(0.0, 60.9) as usize];
        let turn = seeded.between(0.0, std::f64::consts::TAU);
        let depth = seeded.between(-10.0e-6, 10.0e-6);
        let (nx, nz) = (turn.cos(), turn.sin());
        let middle = p(near.x + depth * nx, near.z + depth * nz);
        let cover = vec![
            p(middle.x - nz * 2.0, middle.z + nx * 2.0),
            p(middle.x - nx * 3.0, middle.z - nz * 3.0),
            p(middle.x + nz * 2.5, middle.z - nx * 2.5),
        ];
        wrong.extend(
            corner_cut_failures(&shape, &cover)
                .into_iter()
                .filter(|failure| failure.contains("area"))
                .map(|failure| format!("{index}: {failure}")),
        );
    }
    assert!(
        wrong.is_empty(),
        "{} wrong, first {}",
        wrong.len(),
        wrong[0]
    );
}
