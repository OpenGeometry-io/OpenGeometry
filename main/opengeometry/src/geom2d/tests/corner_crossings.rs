use super::{area, edges_of, p, rectangle, regions, DEFAULT_EPS};
use crate::geom2d::boolean2d::{
    boolean_oriented_regions, regions_from_edges_by, PlanarBooleanOp, RingRegion,
};
use crate::geom2d::poly2d::{signed_area2, winding_number2, Pt2};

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
        &failures[..failures.len().min(12)]
    );
}

#[test]
fn a_run_of_short_edges_is_never_joined_into_one_point() {
    let quarter = std::f64::consts::FRAC_PI_2;
    let mut seeded = Seeded(0x9e37_79b9_7f4a_7c15);
    let mut wrong = Vec::new();
    for index in 0..200 {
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

fn turned(ring: &[Pt2], turn: f64, mirrored: bool) -> Vec<Pt2> {
    let (cos, sin) = (turn.cos(), turn.sin());
    let side = if mirrored { -1.0 } else { 1.0 };
    let mut moved = ring
        .iter()
        .map(|q| p(side * (q.x * cos - q.z * sin), q.x * sin + q.z * cos))
        .collect::<Vec<_>>();
    if mirrored {
        moved.reverse();
    }
    moved
}

fn with_moved_edges(ring: &[Pt2], mut moved: impl FnMut() -> f64) -> Vec<Pt2> {
    let lines = edges_of(ring)
        .into_iter()
        .map(|(a, b)| {
            let (dx, dz) = (b.x - a.x, b.z - a.z);
            let length = dx.hypot(dz);
            let out = moved();
            (
                p(a.x + out * dz / length, a.z - out * dx / length),
                p(dx / length, dz / length),
            )
        })
        .collect::<Vec<_>>();
    (0..lines.len())
        .map(|index| {
            let (from, along) = lines[(index + lines.len() - 1) % lines.len()];
            let (onto, across) = lines[index];
            let t = ((onto.x - from.x) * across.z - (onto.z - from.z) * across.x)
                / (along.x * across.z - along.z * across.x);
            p(from.x + t * along.x, from.z + t * along.z)
        })
        .collect()
}

fn assert_none(failures: &[String]) {
    assert!(
        failures.is_empty(),
        "{} failures, first {:#?}",
        failures.len(),
        &failures[..failures.len().min(12)]
    );
}

#[test]
fn corners_apart_with_their_edges_within_the_limit_still_close() {
    let base = rectangle(0.0, 0.0, 5.0, 6.0);
    let mut failures = Vec::new();
    for (row, column) in (0..=60).flat_map(|row| (0..=60).map(move |column| (row, column))) {
        let (dx, dz) = (f64::from(row) * 2.5e-8, f64::from(column) * 2.5e-8);
        for (dx, dz) in [(dx, dz), (-dx, dz), (dx, -dz), (-dx, -dz)] {
            let other = rectangle(0.0, dz, 5.0 + dx, 6.0);
            failures.extend(
                corner_cut_failures(&base, &other)
                    .into_iter()
                    .map(|failure| format!("{dx:e} {dz:e}: {failure}")),
            );
        }
    }
    assert_none(&failures);
}

#[test]
fn seeded_outlines_with_every_edge_near_its_own_give_the_exact_areas() {
    let mut seeded = Seeded(0x9e37_79b9_7f4a_7c15);
    let mut failures = Vec::new();
    for index in 0..12_000 {
        let count = seeded.between(3.0, 7.0) as usize;
        let radius = seeded.between(1.0, 12.0);
        let mut angles = Vec::new();
        while angles.len() < count {
            let angle = seeded.between(0.0, std::f64::consts::TAU);
            if angles.iter().all(|other: &f64| {
                let apart = (angle - other).abs();
                apart.min(std::f64::consts::TAU - apart) > 0.15
            }) {
                angles.push(angle);
            }
        }
        angles.sort_by(f64::total_cmp);
        let middle = p(seeded.between(-20.0, 20.0), seeded.between(-20.0, 20.0));
        let shape = angles
            .iter()
            .map(|angle| {
                p(
                    middle.x + radius * angle.cos(),
                    middle.z + radius * angle.sin(),
                )
            })
            .collect::<Vec<_>>();
        let reach = seeded.between(0.1e-6, 2.0e-6);
        let other = with_moved_edges(&shape, || {
            if seeded.between(0.0, 1.0) < 0.3 {
                0.0
            } else {
                seeded.between(-reach, reach)
            }
        });
        for mirrored in [false, true] {
            let (first, second) = (turned(&shape, 0.0, mirrored), turned(&other, 0.0, mirrored));
            for (a, b) in [(&first, &second), (&second, &first)] {
                failures.extend(
                    corner_cut_failures(a, b)
                        .into_iter()
                        .map(|failure| format!("{index} {count} corners {mirrored}: {failure}")),
                );
            }
        }
    }
    assert_none(&failures);
}

#[test]
fn three_outlines_one_after_the_other_give_the_exact_areas() {
    let mut seeded = Seeded(0x9e37_79b9_7f4a_7c15);
    let mut failures = Vec::new();
    for index in 0..6_000 {
        let boxes = [(); 3].map(|()| {
            [(0.0, 1.0), (0.0, 1.5), (5.0, -1.0), (6.0, -1.5)].map(|(line, step)| {
                let far = if seeded.between(0.0, 1.0) < 0.2 {
                    step
                } else {
                    0.0
                };
                line + far + seeded.between(-1.5e-6, 1.5e-6)
            })
        });
        let cuts = |low: usize| {
            let mut cuts = boxes
                .iter()
                .flat_map(|sides| [sides[low], sides[low + 2]])
                .collect::<Vec<_>>();
            cuts.sort_by(f64::total_cmp);
            cuts
        };
        let expected = |keep: fn(usize) -> bool| {
            let (columns, rows) = (cuts(0), cuts(1));
            columns
                .windows(2)
                .flat_map(|x| rows.windows(2).map(move |z| (x, z)))
                .filter(|(x, z)| {
                    let (x, z) = ((x[0] + x[1]) / 2.0, (z[0] + z[1]) / 2.0);
                    keep(
                        boxes
                            .iter()
                            .filter(|b| b[0] < x && x < b[2] && b[1] < z && z < b[3])
                            .count(),
                    )
                })
                .map(|(x, z)| (x[1] - x[0]) * (z[1] - z[0]))
                .sum::<f64>()
        };
        let turn = if index % 3 == 0 {
            0.0
        } else {
            seeded.between(0.0, std::f64::consts::TAU)
        };
        let rings = boxes.map(|b| turned(&rectangle(b[0], b[1], b[2], b[3]), turn, index % 2 == 1));
        for (operation, expected) in [
            (PlanarBooleanOp::Union, expected(|count| count > 0)),
            (PlanarBooleanOp::Intersection, expected(|count| count == 3)),
        ] {
            let mut current = vec![rings[0].clone()];
            for (step, ring) in rings[1..].iter().enumerate() {
                match boolean_oriented_regions(&current, &[ring.clone()], operation, DEFAULT_EPS) {
                    Err(error) => {
                        failures.push(format!("{index} {step} {operation:?}: {error}"));
                        current.clear();
                        break;
                    }
                    Ok(next) => {
                        current = next
                            .into_iter()
                            .flat_map(|region| std::iter::once(region.outer).chain(region.holes))
                            .collect();
                    }
                }
            }
            let found = current.iter().map(|ring| signed_area2(ring)).sum::<f64>();
            if !current.is_empty() && (found - expected).abs() > 2.0e-4 {
                failures.push(format!(
                    "{index} {operation:?}: area {found}, expected {expected}"
                ));
            }
        }
    }
    assert_none(&failures);
}

fn sharp_triangle(seeded: &mut Seeded) -> Vec<Pt2> {
    loop {
        let mut angles = [(); 3].map(|()| seeded.between(0.0, std::f64::consts::TAU));
        angles.sort_by(f64::total_cmp);
        let ring = angles
            .map(|angle| p(6.0 * angle.cos(), 6.0 * angle.sin()))
            .to_vec();
        let apart = [
            angles[1] - angles[0],
            angles[2] - angles[1],
            angles[0] + std::f64::consts::TAU - angles[2],
        ];
        if apart.iter().all(|&gap| gap > 0.02) {
            return ring;
        }
    }
}

fn ragged_outline(seeded: &mut Seeded, count: usize, low: f64, high: f64) -> Vec<Pt2> {
    let turn = seeded.between(0.0, std::f64::consts::TAU);
    (0..count)
        .map(|index| {
            let step = index as f64 + seeded.between(0.0, 0.7);
            let angle = turn + step * std::f64::consts::TAU / count as f64;
            let reach = seeded.between(low, high);
            p(reach * angle.cos(), reach * angle.sin())
        })
        .collect()
}

fn with_near_corners_joined(rings: &[Vec<Pt2>], reach: f64) -> Vec<Vec<Pt2>> {
    let mut corners: Vec<Pt2> = Vec::new();
    let mut joined = |point: Pt2| {
        let near = |other: &&Pt2| (other.x - point.x).hypot(other.z - point.z) <= reach;
        corners.iter().find(near).copied().unwrap_or_else(|| {
            corners.push(point);
            point
        })
    };
    rings
        .iter()
        .map(|ring| ring.iter().map(|&point| joined(point)).collect())
        .collect()
}

fn outline_failure(a: &[Pt2], b: &[Pt2], eps: f64, join: f64) -> Option<String> {
    let expected = signed_area2(a) + signed_area2(b) - convex_overlap(a, b);
    let rings = with_near_corners_joined(&[a.to_vec(), b.to_vec()], join);
    let edges = rings
        .iter()
        .flat_map(|ring| edges_of(ring))
        .collect::<Vec<_>>();
    let tolerance = 2.0 * (eps + join) * (perimeter(a) + perimeter(b));
    match regions_from_edges_by(&edges, eps, |point| {
        rings.iter().any(|ring| winding_number2(point, ring) != 0)
    }) {
        Err(error) => Some(error.to_string()),
        Ok(found) => {
            let found = area(&found);
            ((found - expected).abs() > tolerance)
                .then(|| format!("area {found}, expected {expected}"))
        }
    }
}

#[test]
fn an_edge_soup_with_corners_apart_and_edges_within_the_limit_still_closes() {
    let base = rectangle(0.0, 0.0, 5.0, 6.0);
    let mut failures = Vec::new();
    for (eps, join) in [(1.0e-9, 0.0), (1.0e-9, 1.0e-8), (1.0e-6, 0.0)] {
        for (row, column) in (0..=40).flat_map(|row| (0..=40).map(move |column| (row, column))) {
            let (dx, dz) = (f64::from(row) * eps / 25.0, f64::from(column) * eps / 25.0);
            for (dx, dz) in [(dx, dz), (-dx, dz), (dx, -dz), (-dx, -dz)] {
                let other = rectangle(0.0, dz, 5.0 + dx, 6.0);
                failures.extend(
                    outline_failure(&base, &other, eps, join)
                        .map(|failure| format!("{eps:e} {join:e} {dx:e} {dz:e}: {failure}")),
                );
            }
        }
    }
    let other = rectangle(-1.6786e-9, 0.0, 5.0, 6.000_000_009_867_6);
    failures.extend(outline_failure(&base, &other, 1.0e-9, 1.0e-8));
    assert_none(&failures);
}

#[test]
fn seeded_edge_soups_with_every_edge_near_its_own_give_the_exact_areas() {
    let mut seeded = Seeded(0x9e37_79b9_7f4a_7c15);
    let mut failures = Vec::new();
    for index in 0..24_000 {
        let shape = match index % 3 {
            0 => turned(
                &rectangle(0.0, 0.0, 5.0, 6.0),
                seeded.between(0.0, 6.0),
                false,
            ),
            1 => {
                let count = seeded.between(4.0, 7.0) as usize;
                ragged_outline(&mut seeded, count, 6.0, 6.0 + 1.0e-9)
            }
            _ => sharp_triangle(&mut seeded),
        };
        let reach = 10.0_f64.powf(seeded.between(-10.0, -6.0));
        let other = with_moved_edges(&shape, || {
            if seeded.between(0.0, 1.0) < 0.3 {
                0.0
            } else {
                seeded.between(-reach, reach)
            }
        });
        for join in [0.0, 1.0e-8] {
            failures.extend(
                outline_failure(&shape, &other, 1.0e-9, join)
                    .map(|failure| format!("{index} {reach:e} {join:e}: {failure}")),
            );
        }
    }
    assert_none(&failures);
}

fn rings_of(found: Vec<RingRegion>) -> Vec<Vec<Pt2>> {
    found
        .into_iter()
        .flat_map(|region| std::iter::once(region.outer).chain(region.holes))
        .collect()
}

fn broken_area_laws(a: &[Vec<Pt2>], b: &[Vec<Pt2>]) -> Vec<String> {
    let total = |rings: &[Vec<Pt2>]| rings.iter().map(|ring| signed_area2(ring)).sum::<f64>();
    let around = |rings: &[Vec<Pt2>]| rings.iter().map(|ring| perimeter(ring)).sum::<f64>();
    let tolerance = 2.5 * DEFAULT_EPS * (around(a) + around(b));
    let mut broken = Vec::new();
    let mut run = |name: &str, a: &[Vec<Pt2>], b: &[Vec<Pt2>], operation| {
        boolean_oriented_regions(a, b, operation, DEFAULT_EPS)
            .map(rings_of)
            .map_err(|error| broken.push(format!("{name}: {error}")))
            .ok()
    };
    let found = (
        run("a or b", a, b, PlanarBooleanOp::Union),
        run("b or a", b, a, PlanarBooleanOp::Union),
        run("a and b", a, b, PlanarBooleanOp::Intersection),
        run("b and a", b, a, PlanarBooleanOp::Intersection),
        run("a less b", a, b, PlanarBooleanOp::Subtraction),
        run("b less a", b, a, PlanarBooleanOp::Subtraction),
    );
    let (Some(either), Some(either_back), Some(both), Some(both_back), Some(rest), Some(other)) =
        found
    else {
        return broken;
    };
    let Some(whole) = run("a less b, or b", &rest, b, PlanarBooleanOp::Union) else {
        return broken;
    };
    for (law, left, right) in [
        ("order of a union", total(&either), total(&either_back)),
        ("order of an intersection", total(&both), total(&both_back)),
        (
            "union and intersection",
            total(&either) + total(&both),
            total(a) + total(b),
        ),
        ("a in two parts", total(&rest) + total(&both), total(a)),
        ("b in two parts", total(&other) + total(&both), total(b)),
        ("the part put back", total(&whole), total(&either)),
    ] {
        if (left - right).abs() > tolerance {
            broken.push(format!("{law}: {left} and {right}"));
        }
    }
    broken
}

#[test]
fn seeded_areas_add_up_in_either_order_and_after_a_part_is_put_back() {
    let mut seeded = Seeded(0x2545_f491_4f6c_dd1d);
    let mut failures = Vec::new();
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
    for index in 0..30_000 {
        let reach = 10.0_f64.powf(seeded.between(-7.5, -5.0));
        let count = seeded.between(4.0, 10.0) as usize;
        let shape = match index % 5 {
            0..=2 => ragged_outline(&mut seeded, count, 6.0, 12.0),
            3 => turned(&steps, seeded.between(0.0, 6.0), index % 2 == 0),
            _ => sharp_triangle(&mut seeded),
        };
        let other = if index % 5 < 2 {
            shape
                .iter()
                .map(|q| {
                    p(
                        q.x + seeded.between(-reach, reach),
                        q.z + seeded.between(-reach, reach),
                    )
                })
                .collect()
        } else {
            with_moved_edges(&shape, || {
                if seeded.between(0.0, 1.0) < 0.3 {
                    0.0
                } else {
                    seeded.between(-reach, reach)
                }
            })
        };
        failures.extend(
            broken_area_laws(&[shape], &[other])
                .into_iter()
                .map(|failure| format!("{index} {reach:e}: {failure}")),
        );
    }
    assert_none(&failures);
}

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
