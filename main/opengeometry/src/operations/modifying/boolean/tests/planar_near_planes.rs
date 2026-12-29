use super::support::volume;
use crate::brep::{Accuracy, BrepEnvelope, Frame3};
use crate::operations::modifying::boolean::dispatch::boolean_brep;
use crate::operations::modifying::boolean::types::BooleanOp;
use crate::primitives;

const GAPS: [f64; 11] = [
    0.0, 2e-11, 1e-9, 2.5e-9, 5e-9, 9e-9, 1.1e-8, 2e-8, 5e-8, 1e-7, 1e-6,
];
const VOLUME_LIMIT: f64 = 1e-7;

fn along_x(profile: Vec<[f64; 2]>) -> BrepEnvelope {
    primitives::linear_extrusion(
        "host".into(),
        Frame3 {
            origin: [0.0, 0.0, 0.0],
            x: [0.0, 1.0, 0.0],
            y: [0.0, 0.0, 1.0],
            z: [1.0, 0.0, 0.0],
        },
        profile,
        Vec::new(),
        6.0,
        Accuracy::STANDARD,
    )
    .unwrap()
}

fn upright_box(end: f64) -> BrepEnvelope {
    primitives::linear_extrusion(
        "box".into(),
        Frame3 {
            origin: [0.0, 0.0, -1.0],
            ..Frame3::IDENTITY
        },
        vec![[1.0, 3.0], [2.0, 3.0], [2.0, end], [1.0, end]],
        Vec::new(),
        9.0,
        Accuracy::STANDARD,
    )
    .unwrap()
}

fn check_near_ends(host: &BrepEnvelope, overlap: impl Fn(f64) -> f64) {
    let mut failures = Vec::new();
    let host_volume = volume(host).abs();
    for gap in GAPS {
        for end in [4.0 - gap, 4.0 + gap] {
            let tool = upright_box(end);
            let tool_volume = 9.0 * (end - 3.0);
            let shared = overlap(end.min(4.0));
            for (name, first, second, operation, expected) in [
                (
                    "host - box",
                    host,
                    &tool,
                    BooleanOp::Subtraction,
                    host_volume - shared,
                ),
                (
                    "box - host",
                    &tool,
                    host,
                    BooleanOp::Subtraction,
                    tool_volume - shared,
                ),
                (
                    "union",
                    host,
                    &tool,
                    BooleanOp::Union,
                    host_volume + tool_volume - shared,
                ),
                (
                    "intersection",
                    host,
                    &tool,
                    BooleanOp::Intersection,
                    shared,
                ),
            ] {
                let outcome = boolean_brep(first, second, operation, "result".into())
                    .and_then(|result| result.brep.validate().map(|_| volume(&result.brep).abs()));
                match outcome {
                    Ok(found) if (found - expected).abs() <= VOLUME_LIMIT => {}
                    Ok(found) => failures.push(format!(
                        "{name} at {:+.2} nm: {found} is not {expected}",
                        (end - 4.0) * 1e9
                    )),
                    Err(error) => failures.push(format!(
                        "{name} at {:+.2} nm: {error:?}",
                        (end - 4.0) * 1e9
                    )),
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_wedge_combines_with_a_box_whose_end_nearly_meets_its_end() {
    let wedge = along_x(vec![[0.0, 0.0], [4.0, 0.0], [4.0, 2.0]]);
    check_near_ends(&wedge, |end| (end * end - 9.0) / 4.0);
}

#[test]
fn a_flat_box_combines_with_a_box_whose_end_nearly_meets_its_end() {
    let flat = along_x(vec![[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0]]);
    check_near_ends(&flat, |end| 2.0 * (end - 3.0));
}
