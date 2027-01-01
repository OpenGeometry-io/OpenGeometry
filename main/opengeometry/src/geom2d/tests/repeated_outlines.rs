use super::corner_crossings::{assert_none, broken_area_laws, rings_of, with_moved_edges};
use super::{p, DEFAULT_EPS};
use crate::geom2d::boolean2d::{boolean_oriented_regions, PlanarBooleanOp};
use crate::geom2d::poly2d::Pt2;

struct Mulberry(u32);

impl Mulberry {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = (self.0 ^ (self.0 >> 15)).wrapping_mul(1 | self.0);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

#[test]
fn an_outline_drawn_over_itself_four_times_closes_at_every_step() {
    let steps = [
        (0.0, 0.0),
        (8.0, 0.0),
        (8.0, 3.0),
        (5.0, 3.0),
        (5.0, 6.0),
        (2.0, 6.0),
        (2.0, 4.0),
        (0.0, 4.0),
    ]
    .map(|(x, z)| p(x, z));
    let operations = [
        PlanarBooleanOp::Union,
        PlanarBooleanOp::Subtraction,
        PlanarBooleanOp::Union,
        PlanarBooleanOp::Intersection,
    ];
    let mut failures = Vec::new();
    for (away, reach) in [0.0, 100.0, 1.0e4]
        .into_iter()
        .flat_map(|away| [1.0e-6, 3.0e-6, 1.0e-5].map(|reach| (away, reach)))
    {
        let mut seeded = Mulberry(77);
        for index in 0..200 {
            let turn = if index % 3 == 0 {
                0.0
            } else {
                seeded.next() * std::f64::consts::TAU
            };
            let (cos, sin) = (turn.cos(), turn.sin());
            let placed = |ring: Vec<Pt2>| {
                ring.iter()
                    .map(|q| p(away + q.x * cos - q.z * sin, away + q.x * sin + q.z * cos))
                    .collect::<Vec<_>>()
            };
            let mut current = vec![placed(with_moved_edges(&steps, || {
                (2.0 * seeded.next() - 1.0) * reach
            }))];
            for step in 0..4 {
                let next = [placed(with_moved_edges(&steps, || {
                    if seeded.next() < 0.25 {
                        0.0
                    } else {
                        (2.0 * seeded.next() - 1.0) * reach
                    }
                }))];
                let failed = failures.len();
                failures.extend(
                    broken_area_laws(&current, &next)
                        .into_iter()
                        .map(|failure| format!("{away} {reach:e} {index} {step}: {failure}")),
                );
                if failures.len() > failed {
                    break;
                }
                let operation = operations[(index + step) % 4];
                let Ok(found) = boolean_oriented_regions(&current, &next, operation, DEFAULT_EPS)
                else {
                    failures.push(format!("{away} {reach:e} {index} {step}: {operation:?}"));
                    break;
                };
                if found.is_empty() {
                    break;
                }
                current = rings_of(found);
            }
        }
    }
    assert_none(&failures);
}
