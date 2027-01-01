use super::support::volume;
use crate::brep::{Accuracy, BrepEnvelope, Frame3, GeometryError};
use crate::math::Point3;
use crate::operations::modifying::boolean::dispatch::boolean_brep_with_handlers;
use crate::operations::modifying::boolean::multi_tool::multi_tool_boolean;
use crate::operations::modifying::boolean::types::BooleanOp;
use crate::primitives;

const OFFSETS: [f64; 7] = [1e-12, 1e-10, 1e-8, 5e-8, 1e-6, 1e-5, 3e-5];
const LEDGES: [f64; 3] = [1e-12, 1e-9, 1e-8];
const THICKNESS: f64 = 0.25;
const VOLUME_BOUND: f64 = 1e-8;

fn plate(outer: Vec<[f64; 2]>, holes: Vec<Vec<[f64; 2]>>) -> BrepEnvelope {
    primitives::linear_extrusion(
        "plate".into(),
        Frame3::IDENTITY,
        outer,
        holes,
        THICKNESS,
        Accuracy::STANDARD,
    )
    .unwrap()
}

fn slab(corner: f64, opposite: f64) -> BrepEnvelope {
    plate(
        vec![
            [-opposite, 0.0],
            [4.5, 0.0],
            [4.5 + corner, 3.0],
            [0.0, 3.0],
        ],
        Vec::new(),
    )
}

fn stepped_plate(ledge: f64) -> BrepEnvelope {
    plate(
        vec![
            [0.0, 0.0],
            [4.5, 0.0],
            [4.5, 2.0],
            [3.0, 2.0],
            [3.0, 4.0],
            [0.0, 4.0],
        ],
        vec![vec![
            [1.0, 1.0],
            [2.2, 1.0],
            [2.2, 2.0 + ledge],
            [1.0, 2.0 + ledge],
        ]],
    )
}

fn cutter(id: &str, origin: Point3, size: Point3) -> BrepEnvelope {
    primitives::cuboid(
        id.into(),
        Frame3 {
            origin,
            ..Frame3::IDENTITY
        },
        size,
        Accuracy::STANDARD,
    )
    .unwrap()
}

fn corner_cutter() -> BrepEnvelope {
    cutter("corner", [3.0, 2.0, -1.0], [2.0, 2.0, 2.0])
}

fn middle_cutter() -> BrepEnvelope {
    cutter("middle", [0.5, 0.5, -1.0], [1.0, 1.0, 2.0])
}

fn assert_cut(brep: &BrepEnvelope, area: f64, label: &str) {
    brep.validate().unwrap();
    assert_eq!(brep.solids.len(), 1, "{label}");
    let measured = volume(brep);
    let expected = area * THICKNESS;
    assert!(
        (measured - expected).abs() <= VOLUME_BOUND,
        "{label}: {measured} versus {expected}"
    );
}

fn slab_area(corner: f64, opposite: f64) -> f64 {
    12.0 + corner * 2.0 / 3.0 + opposite * 1.5
}

fn stepped_area(ledge: f64) -> f64 {
    15.0 - 1.2 * (1.0 + ledge)
}

#[test]
fn box_cut_of_a_nearly_square_slab_follows_its_leaning_side() {
    for offset in OFFSETS {
        for opposite in [0.0, offset] {
            let label = format!("{offset} and {opposite}");
            let (result, _) = boolean_brep_with_handlers(
                &slab(offset, opposite),
                &corner_cutter(),
                BooleanOp::Subtraction,
                "cut".into(),
            )
            .unwrap_or_else(|error| panic!("{label}: {error}"));
            assert_cut(&result.brep, slab_area(offset, opposite), &label);
        }
    }
}

#[test]
fn box_cut_of_a_stepped_plate_keeps_a_hole_edge_just_past_the_step() {
    for ledge in LEDGES {
        let label = format!("{ledge}");
        let (result, _) = boolean_brep_with_handlers(
            &stepped_plate(ledge),
            &middle_cutter(),
            BooleanOp::Subtraction,
            "cut".into(),
        )
        .unwrap_or_else(|error| panic!("{label}: {error}"));
        assert_cut(&result.brep, stepped_area(ledge) - 0.75, &label);
    }
}

#[test]
fn many_box_cutters_of_nearly_rectilinear_hosts_match_the_exact_volume() {
    let far = cutter("far", [2.5, 0.25, -1.0], [1.0, 0.5, 2.0]);
    let cutters = [middle_cutter(), far];
    let hosts = OFFSETS
        .map(|offset| (slab(offset, offset), 13.5 + 3.0 * offset - 1.5))
        .into_iter()
        .chain(LEDGES.map(|ledge| (stepped_plate(ledge), stepped_area(ledge) - 1.25)));
    for (index, (host, area)) in hosts.enumerate() {
        let outcome = multi_tool_boolean(&host, &cutters, BooleanOp::Subtraction, "cut".into());
        let result = outcome
            .result
            .unwrap_or_else(|error| panic!("host {index}: {error}"));
        assert_cut(&result.brep, area, &format!("host {index}"));
    }
}

#[test]
fn exactly_rectilinear_hosts_stay_on_the_rectilinear_handler() {
    for (host, area) in [
        (slab(0.0, 0.0), 13.5),
        (stepped_plate(0.0), stepped_area(0.0) + 0.25),
        (stepped_plate(5e-8), stepped_area(5e-8) + 0.25),
    ] {
        let first = middle_cutter();
        let second = cutter("far", [2.5, 0.25, -1.0], [1.0, 0.5, 2.0]);
        let (result, handlers) =
            boolean_brep_with_handlers(&host, &first, BooleanOp::Subtraction, "cut".into())
                .unwrap();
        assert_eq!(handlers, ["boolean_rectilinear"]);
        assert_cut(&result.brep, area - 1.0, "one cutter");
        let outcome = multi_tool_boolean(
            &host,
            &[first, second],
            BooleanOp::Subtraction,
            "cut".into(),
        );
        assert_eq!(
            outcome.handlers,
            ["subtract_planar_cutters", "boolean_rectilinear"]
        );
        assert_cut(&outcome.result.unwrap().brep, area - 1.5, "two cutters");
    }
}

#[test]
fn a_skin_thinner_than_the_tolerance_between_host_and_cutter_stays_refused() {
    let host = slab(0.0, 0.0);
    let cutters = [
        cutter("skin", [2.5, 1.0, -1.0], [2.0 - 2e-8, 1.0, 2.0]),
        cutter("far", [0.5, 0.25, -1.0], [1.0, 0.5, 2.0]),
    ];
    let alone =
        boolean_brep_with_handlers(&host, &cutters[0], BooleanOp::Subtraction, "cut".into())
            .map(|_| ());
    let batch = multi_tool_boolean(&host, &cutters, BooleanOp::Subtraction, "cut".into())
        .result
        .map(|_| ());
    for result in [alone, batch] {
        assert_eq!(
            result,
            Err(GeometryError::UnresolvedIntersection(
                "cuboid arrangement contains sub-tolerance features".into()
            ))
        );
    }
}
