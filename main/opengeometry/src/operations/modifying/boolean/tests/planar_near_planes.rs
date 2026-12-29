use super::support::{ring_against_normal, volume};
use crate::brep::{Accuracy, BrepEnvelope, Frame3};
use crate::operations::modifying::boolean::dispatch::boolean_brep;
use crate::operations::modifying::boolean::types::BooleanOp;
use crate::primitives;

const GAPS: [f64; 15] = [
    0.0, 2e-11, 5e-10, 1e-9, 1.5e-9, 2.2e-9, 2.5e-9, 2.8e-9, 5e-9, 9e-9, 1.1e-8, 2e-8, 5e-8, 1e-7,
    1e-6,
];
const VOLUME_LIMIT_PER_END_WIDTH: f64 = 1e-7;

fn sloped_host([start, end]: [f64; 2]) -> BrepEnvelope {
    let mut profile = vec![[0.0, 0.0], [4.0, 0.0], [4.0, end]];
    if start > 0.0 {
        profile.push([0.0, start]);
    }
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

fn leaning_box(end: f64, lean: f64, flare: f64, length: f64) -> BrepEnvelope {
    primitives::linear_extrusion(
        "box".into(),
        Frame3 {
            origin: [0.0, 0.0, -1.0],
            x: [lean.cos(), 0.0, -lean.sin()],
            y: [0.0, 1.0, 0.0],
            z: [lean.sin(), 0.0, lean.cos()],
        },
        vec![
            [1.0, 3.0],
            [2.0, 3.0],
            [2.0 + flare * (end - 3.0), end],
            [1.0, end],
        ],
        Vec::new(),
        length,
        Accuracy::STANDARD,
    )
    .unwrap()
}

fn check_near_ends(heights: [f64; 2], lean: f64, flare: f64) {
    let host = &sloped_host(heights);
    let length = heights[0].max(heights[1]) + 7.0;
    let mut failures = Vec::new();
    let host_volume = volume(host).abs();
    for gap in GAPS {
        for end in [4.0 - gap, 4.0 + gap] {
            let tool = &leaning_box(end, lean, flare, length);
            let depth = end - 3.0;
            let volume_limit = VOLUME_LIMIT_PER_END_WIDTH * (1.0 + flare * depth);
            let tool_volume = length * (depth + flare * depth * depth / 2.0);
            let reach = end.min(4.0) - 3.0;
            let slope = (heights[1] - heights[0]) / 4.0;
            let height = heights[0] + 3.0 * slope;
            let shared = (height * reach
                + (slope + height * flare) * reach * reach / 2.0
                + slope * flare * reach * reach * reach / 3.0)
                / lean.cos();
            for (name, first, second, operation, expected) in [
                (
                    "host - box",
                    host,
                    tool,
                    BooleanOp::Subtraction,
                    host_volume - shared,
                ),
                (
                    "box - host",
                    tool,
                    host,
                    BooleanOp::Subtraction,
                    tool_volume - shared,
                ),
                (
                    "union",
                    host,
                    tool,
                    BooleanOp::Union,
                    host_volume + tool_volume - shared,
                ),
                ("intersection", host, tool, BooleanOp::Intersection, shared),
            ] {
                let outcome =
                    boolean_brep(first, second, operation, "result".into()).and_then(|result| {
                        result.brep.validate()?;
                        Ok((
                            volume(&result.brep).abs(),
                            ring_against_normal(&result.brep),
                        ))
                    });
                let failure = match outcome {
                    Ok((_, Some(turned))) => turned,
                    Ok((found, None)) if (found - expected).abs() <= volume_limit => continue,
                    Ok((found, None)) => format!("{found} is not {expected}"),
                    Err(error) => format!("{error:?}"),
                };
                failures.push(format!("{name} at {:+.2} nm: {failure}", (end - 4.0) * 1e9));
            }
        }
    }
    assert!(failures.is_empty(), "{heights:?}\n{}", failures.join("\n"));
}

#[test]
fn a_wedge_combines_with_a_box_whose_end_nearly_meets_its_end() {
    check_near_ends([0.0, 2.0], 0.0, 0.0);
}

#[test]
fn a_steep_wedge_combines_with_a_box_whose_end_nearly_meets_its_end() {
    check_near_ends([0.0, 12.0], 0.0, 0.0);
}

#[test]
fn a_solid_that_falls_to_its_end_combines_with_a_box_whose_end_nearly_meets_it() {
    check_near_ends([3.0, 1.0], 0.0, 0.0);
}

#[test]
fn a_flat_box_combines_with_a_leaning_box_whose_end_nearly_meets_its_end() {
    check_near_ends([2.0, 2.0], std::f64::consts::PI / 6.0, 0.0);
}

#[test]
fn a_steep_wedge_combines_with_a_leaning_box_whose_end_nearly_meets_its_end() {
    check_near_ends([0.0, 12.0], std::f64::consts::PI / 12.0, 0.0);
}

#[test]
fn a_steep_wedge_combines_with_a_flared_box_whose_end_nearly_meets_its_end() {
    check_near_ends([0.0, 12.0], 0.0, 3.0);
}

#[test]
fn a_corner_that_passes_a_cutter_by_microns_leaves_a_small_step_that_faces_its_normal() {
    let upright = |id: &str, outline: Vec<[f64; 2]>, bottom: f64, height: f64| {
        primitives::linear_extrusion(
            id.into(),
            Frame3 {
                origin: [0.0, 0.0, bottom],
                ..Frame3::IDENTITY
            },
            outline,
            Vec::new(),
            height,
            Accuracy::STANDARD,
        )
        .unwrap()
    };
    let (past, slope) = (2.0e-6, 0.05);
    let top = |y: f64| 2.0 + slope * (y + past);
    let wall = upright(
        "wall",
        vec![[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [0.75, 1.0]],
        0.0,
        3.0,
    );
    let sloped = primitives::linear_extrusion(
        "sloped".into(),
        Frame3 {
            origin: [past, 0.0, 0.0],
            x: [0.0, 1.0, 0.0],
            y: [0.0, 0.0, 1.0],
            z: [1.0, 0.0, 0.0],
        },
        vec![[-1.0, top(-1.0)], [2.0, top(2.0)], [2.0, 4.0], [-1.0, 4.0]],
        Vec::new(),
        5.0,
        Accuracy::STANDARD,
    )
    .unwrap();
    let level = upright(
        "level",
        vec![[-1.0, -1.0], [past, -1.0], [past, 2.0], [-1.0, 2.0]],
        2.0,
        2.0,
    );
    let mut result = wall;
    for tool in [sloped, level] {
        result = boolean_brep(&result, &tool, BooleanOp::Subtraction, "cut".into())
            .unwrap()
            .brep;
        result.validate().unwrap();
        assert_eq!(ring_against_normal(&result), None);
    }
    let expected = 3.625 * (2.0 + slope * past) + slope * 1.75;
    assert!((volume(&result).abs() - expected).abs() <= 1.0e-9);
}
