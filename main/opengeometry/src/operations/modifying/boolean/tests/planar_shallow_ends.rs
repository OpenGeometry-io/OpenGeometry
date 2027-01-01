use super::support::{ring_against_normal, volume};
use crate::brep::{Accuracy, BrepEnvelope};
use crate::math::Point3;
use crate::operations::modifying::boolean::dispatch::boolean_brep_with_handlers;
use crate::operations::modifying::boolean::types::BooleanOp;
use crate::primitives;

const TURNS: [f64; 6] = [1.0e-6, 1.0e-5, 3.0e-5, 1.0e-4, 1.0e-3, 1.0e-2];

const PRISM: [[f64; 2]; 3] = [[0.0, -4.0], [3.0, 0.0], [0.0, 4.0]];

const BLOCK: [[f64; 2]; 4] = [[0.5, -3.0], [5.0, -3.0], [5.0, 3.0], [0.5, 3.0]];

fn extruded(id: &str, section: &[[f64; 2]], start: f64, end: impl Fn(f64) -> f64) -> BrepEnvelope {
    let count = section.len() as u32;
    let at = |x: &dyn Fn(f64) -> f64| {
        section
            .iter()
            .map(|&[y, z]| [x(z), y, z])
            .collect::<Vec<Point3>>()
    };
    let points = [at(&|_| start), at(&end)].concat();
    let mut faces = vec![
        (0..count).rev().collect::<Vec<_>>(),
        (count..2 * count).collect(),
    ];
    faces.extend((0..count).map(|index| {
        let next = (index + 1) % count;
        vec![index, next, count + next, count + index]
    }));
    primitives::polyhedron(id.into(), &points, &faces, Accuracy::STANDARD).unwrap()
}

fn assert_volumes(prism: &BrepEnvelope, block: &BrepEnvelope, expected: [f64; 3], label: &str) {
    let operations = [
        BooleanOp::Subtraction,
        BooleanOp::Intersection,
        BooleanOp::Union,
    ];
    for (operation, expected) in operations.into_iter().zip(expected) {
        let (result, _) = boolean_brep_with_handlers(prism, block, operation, "cut".into())
            .unwrap_or_else(|error| panic!("{operation:?} {label}: {error:?}"));
        result.brep.validate().unwrap();
        assert!(result.brep.topology.shells.iter().all(|s| s.is_closed));
        assert_eq!(
            ring_against_normal(&result.brep),
            None,
            "{operation:?} {label}"
        );
        let measured = volume(&result.brep);
        assert!(
            (measured - expected).abs() <= 1.0e-7,
            "{operation:?} {label}: {measured} != {expected}"
        );
    }
}

#[test]
fn a_block_whose_end_crosses_the_prism_end_at_a_shallow_angle_combines_with_the_prism() {
    for slant in [0.0, 0.33] {
        let prism = extruded("prism", &PRISM, 0.0, |z| 10.0 + slant * z);
        for turn in TURNS {
            let block = extruded("block", &BLOCK, 5.0, |z| 10.0 + (slant + turn) * z);
            let common = 41.25 - 4.5 * turn;
            assert_volumes(
                &prism,
                &block,
                [120.0 - common, common, 120.0 + 135.0 - common],
                &format!("slant {slant} turn {turn}"),
            );
        }
    }
}
