mod single_and_serial;

use crate::brep::{Accuracy, BrepEnvelope, FaceRole, Frame3, Surface};
use crate::math::{add, scale, Point3};
use crate::operations::modifying::boolean::multi_tool::{
    multi_tool_boolean, multi_tool_boolean_with_lineage, MultiToolOutcome,
};
use crate::operations::modifying::boolean::types::{BooleanOp, BooleanResult};
use crate::operations::modifying::boolean::OperandSlot;
use crate::primitives;
use crate::query::{classify_point, face_contains_uv, PointClassification};
use std::collections::BTreeSet;

const ACCURACY: Accuracy = Accuracy {
    geometric: 1.0e-9,
    intersection: 1.0e-10,
    tessellation: 0.01,
    exchange: 1.0e-5,
};

fn cuboid(id: &str, origin: Point3, size: Point3) -> BrepEnvelope {
    primitives::cuboid(
        id.into(),
        Frame3 {
            origin,
            ..Frame3::IDENTITY
        },
        size,
        ACCURACY,
    )
    .unwrap()
}

fn sloped_stock() -> BrepEnvelope {
    primitives::polyhedron(
        "stock".into(),
        &[
            [0.0, 0.0, -0.1],
            [6.0, 0.0, -0.1],
            [6.0, 0.0, 0.1],
            [0.0, 0.0, 0.1],
            [0.0, 2.0, -0.1],
            [6.0, 4.0, -0.1],
            [6.0, 4.0, 0.1],
            [0.0, 2.0, 0.1],
        ],
        &[
            vec![0, 1, 2, 3],
            vec![4, 7, 6, 5],
            vec![0, 4, 5, 1],
            vec![3, 2, 6, 7],
            vec![0, 3, 7, 4],
            vec![1, 5, 6, 2],
        ],
        ACCURACY,
    )
    .unwrap()
}

#[test]
fn sloped_fallback_keeps_both_opening_sources_and_their_birth_roles() {
    assert_two_openings(
        sloped_stock(),
        ["subtract_planar_polyhedra", "subtract_planar_polyhedra"],
        FaceRole::Split,
    );
}

#[test]
fn rectilinear_batch_uses_append_aliases_without_altering_the_result() {
    assert_two_openings(
        cuboid("stock", [0.0, 0.0, -0.1], [6.0, 3.0, 0.2]),
        ["subtract_planar_cutters", "boolean_rectilinear"],
        FaceRole::Cut,
    );
}

#[test]
fn disjoint_serial_cutter_has_no_origin_and_preserves_earlier_cut_birth() {
    let host = sloped_stock();
    let tools = [
        cuboid("first", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]),
        cuboid("disjoint", [8.0, 0.65, -0.5], [0.8, 1.0, 1.0]),
    ];
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&host, &tools, BooleanOp::Subtraction, "result".into());
    assert_eq!(
        outcome.handlers,
        ["subtract_planar_polyhedra", "separate_boolean"]
    );
    let receipt = receipt.unwrap().unwrap();
    let tool_origins = receipt
        .faces
        .iter()
        .flat_map(|face| &face.origins)
        .filter(|origin| matches!(origin.slot, OperandSlot::Tool(_)))
        .collect::<Vec<_>>();
    assert_eq!(tool_origins.len(), 4);
    assert!(tool_origins
        .iter()
        .all(|origin| origin.slot == OperandSlot::Tool(0)
            && origin.introduced == FaceRole::Cut
            && origin.latest == FaceRole::Preserved));
}

#[test]
fn serial_operand_slots_are_scoped_to_actual_stages() {
    let host = sloped_stock();
    let mut tools = [
        cuboid("reused-tool", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]),
        cuboid("reused-tool", [4.0, 0.65, -0.5], [0.8, 1.0, 1.0]),
    ];
    for face in &mut tools[1].topology.faces {
        face.key.push_str("-second-placement");
    }
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&host, &tools, BooleanOp::Subtraction, "result".into());
    let result = outcome.result.unwrap();
    let receipt = receipt.unwrap().unwrap();
    let mut counts = [0; 2];
    for face in &receipt.faces {
        for origin in &face.origins {
            if let OperandSlot::Tool(slot) = origin.slot {
                counts[slot] += 1;
                let native_face = &result.brep.topology.faces[face.face.face as usize];
                let surface = result.brep.geometry.surface(native_face.surface).unwrap();
                let x = surface
                    .point_at(native_face.trim.uv_bounds.map(|bound| bound.midpoint()))
                    .unwrap()[0];
                assert!((x - [1.6, 4.4][slot]).abs() <= 0.4 + 1e-8);
            }
        }
    }
    assert_eq!(counts, [4, 4]);
}

#[test]
fn identical_stage_tuples_stay_unresolved_instead_of_selecting_an_operand() {
    let host = sloped_stock();
    let mut tool = cuboid(&host.id, [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]);
    for face in &mut tool.topology.faces {
        face.key
            .clone_from(&host.topology.faces[face.id as usize].key);
    }
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&host, &[tool], BooleanOp::Subtraction, "result".into());
    assert_eq!(outcome.handlers, ["subtract_planar_polyhedra"]);
    assert!(outcome.result.is_ok());
    let receipt = receipt.unwrap().unwrap();
    assert!(!receipt.faces.is_empty());
    assert!(receipt
        .faces
        .iter()
        .all(|face| face.unresolved && face.origins.is_empty()));
}

fn mixed_round_cutter(x: f64, revision: u64) -> BrepEnvelope {
    let mut round = primitives::cylinder(
        "round".into(),
        Frame3 {
            origin: [x, 1.15, -0.5],
            ..Frame3::IDENTITY
        },
        0.4,
        1.0,
        ACCURACY,
    )
    .unwrap();
    round.revision = revision;
    round
}

#[test]
fn mixed_native_chain_retains_original_planar_and_round_cut_lineage() {
    let tools = [
        cuboid("first", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]),
        mixed_round_cutter(4.4, 7),
    ];
    assert_mixed_openings(
        &tools,
        [1.6, 4.4],
        [4, 1],
        [FaceRole::Preserved, FaceRole::Cut],
        &[
            "subtract_planar_cutters",
            "subtract_planar_cutters",
            "subtract_planar_polyhedra",
            "generic_two_sided_cutter_band_subtraction",
        ],
    );
}

#[test]
fn interleaved_mixed_cutters_preserve_each_occurrence_of_the_same_round_id() {
    let mut planar = cuboid("planar", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]);
    planar.revision = 11;
    let tools = [
        mixed_round_cutter(4.4, 7),
        planar,
        mixed_round_cutter(5.4, 13),
    ];
    assert_mixed_openings(
        &tools,
        [4.4, 1.6, 5.4],
        [1, 4, 1],
        [FaceRole::Preserved, FaceRole::Preserved, FaceRole::Cut],
        &[
            "subtract_planar_cutters",
            "subtract_planar_cutters",
            "subtract_planar_polyhedra",
            "generic_two_sided_cutter_band_subtraction",
            "generic_two_sided_cutter_band_subtraction",
        ],
    );
}

fn assert_mixed_openings<const N: usize>(
    tools: &[BrepEnvelope; N],
    centers: [f64; N],
    expected_counts: [usize; N],
    latest_roles: [FaceRole; N],
    handlers: &[&str],
) {
    let host = sloped_stock();
    let operation = BooleanOp::Subtraction;
    let (outcome, receipt) = std::thread::scope(|scope| {
        let ordinary = scope.spawn(|| multi_tool_boolean(&host, tools, operation, "result".into()));
        let (outcome, receipt) =
            multi_tool_boolean_with_lineage(&host, tools, operation, "result".into());
        assert_eq!(outcome.handlers, handlers);
        (
            assert_same_output(outcome, ordinary.join().unwrap()),
            receipt,
        )
    });
    let brep = &outcome.brep;
    for center in centers {
        assert_eq!(
            classify_point(brep, [center, 1.15, 0.0]).unwrap(),
            PointClassification::Outside
        );
    }
    assert_eq!(
        classify_point(brep, [3.0, 1.15, 0.0]).unwrap(),
        PointClassification::Inside
    );
    let lineage = receipt.unwrap().unwrap();
    assert_eq!(lineage.output_id, brep.id);
    assert_eq!(lineage.output_revision, brep.revision);
    assert_eq!(lineage.faces.len(), brep.topology.faces.len());
    let mut cut_counts = [0; N];
    for face in &lineage.faces {
        assert!(!face.unresolved, "{face:?}");
        assert_eq!(face.face.body, brep.id);
        assert_eq!(face.face.entity, brep.id);
        let output = &brep.topology.faces[face.face.face as usize];
        assert_eq!(face.face.key, output.key);
        for origin in &face.origins {
            let body = match origin.slot {
                OperandSlot::Stock => &host,
                OperandSlot::Tool(slot) => {
                    assert_eq!(origin.introduced, FaceRole::Cut);
                    assert_eq!(origin.latest, latest_roles[slot]);
                    cut_counts[slot] += 1;
                    &tools[slot]
                }
            };
            let source = &body.topology.faces[origin.source.face as usize];
            assert_eq!(origin.source.entity, body.id);
            assert_eq!(origin.source.body, body.id);
            assert_eq!(origin.source.key, source.key);
            assert_eq!(origin.source_revision, body.revision);
            assert_eq!(origin.latest, output.provenance.role);
        }
    }
    assert_eq!(cut_counts, expected_counts);
}

#[test]
fn mixed_chain_failure_after_successful_planar_stage_exposes_no_partial_lineage() {
    let host = sloped_stock();
    let tools = [
        cuboid("planar", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]),
        mixed_round_cutter(4.4, u64::MAX),
    ];
    let operation = BooleanOp::Subtraction;
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&host, &tools, operation, "result".into());
    let baseline = multi_tool_boolean(&host, &tools, operation, "result".into());
    assert!(outcome
        .attempted
        .iter()
        .any(|handler| handler == "generic_two_sided_cutter_band_subtraction"));
    assert_eq!(outcome.handlers, baseline.handlers);
    assert_eq!(outcome.attempted, baseline.attempted);
    assert_eq!(outcome.families, baseline.families);
    assert_eq!(outcome.tool_index, baseline.tool_index);
    let error = outcome.result.err().expect("mixed operation should fail");
    let baseline_error = baseline
        .result
        .err()
        .expect("ordinary operation should fail");
    assert_eq!(format!("{error:?}"), format!("{baseline_error:?}"));
    assert!(receipt.is_none());
}

#[test]
fn mixed_chain_that_removes_all_stock_has_an_empty_receipt() {
    let host = cuboid("stock", [0.0; 3], [2.0; 3]);
    let planar = cuboid("trim", [1.0, -0.5, -0.5], [2.0, 3.0, 3.0]);
    let round = primitives::cylinder(
        "round".into(),
        Frame3 {
            origin: [0.5, 1.0, -1.0],
            ..Frame3::IDENTITY
        },
        1.3,
        4.0,
        ACCURACY,
    )
    .unwrap();
    let tools = [planar, round];
    let operation = BooleanOp::Subtraction;
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&host, &tools, operation, "result".into());
    assert_eq!(
        outcome.handlers,
        [
            "subtract_planar_cutters",
            "subtract_planar_cutters",
            "boolean_boxes",
            "generic_non_intersecting_boolean",
        ],
    );
    let baseline = multi_tool_boolean(&host, &tools, operation, "result".into());
    let result = assert_same_output(outcome, baseline);
    assert!(result.brep.topology.faces.is_empty());
    assert!(result.brep.solids.is_empty());
    let receipt = receipt.unwrap().unwrap();
    assert_eq!(receipt.output_id, result.brep.id);
    assert_eq!(receipt.output_revision, result.brep.revision);
    assert!(receipt.faces.is_empty());
}

fn assert_two_openings(host: BrepEnvelope, expected_handlers: [&str; 2], first_latest: FaceRole) {
    let tools = [
        cuboid("first", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]),
        cuboid("second", [4.0, 0.65, -0.5], [0.8, 1.0, 1.0]),
    ];
    let operation = BooleanOp::Subtraction;
    let baseline = multi_tool_boolean(&host, &tools, operation, "result".into());
    let (opted_in, receipt) =
        multi_tool_boolean_with_lineage(&host, &tools, operation, "result".into());
    assert_eq!(baseline.handlers, expected_handlers);
    assert_eq!(opted_in.handlers, baseline.handlers);
    assert_eq!(opted_in.attempted, baseline.attempted);
    assert_eq!(opted_in.families, baseline.families);
    assert_eq!(opted_in.tool_index, baseline.tool_index);
    let baseline = baseline.result.unwrap();
    let result = opted_in.result.unwrap();
    assert_eq!(
        serde_json::to_value(&result.brep).unwrap(),
        serde_json::to_value(&baseline.brep).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&result.report).unwrap(),
        serde_json::to_value(&baseline.report).unwrap()
    );

    let lineage = receipt.unwrap().unwrap();
    let brep = &result.brep;
    assert_eq!(lineage.output_id, brep.id);
    assert_eq!(lineage.output_revision, brep.revision);
    assert_eq!(lineage.faces.len(), brep.topology.faces.len());
    let mut source_faces = std::array::from_fn::<_, 3, _>(|_| BTreeSet::new());
    let mut latest = Vec::new();
    for face in &lineage.faces {
        assert!(!face.unresolved, "{face:?}");
        assert_eq!(
            face.face.key,
            brep.topology.faces[face.face.face as usize].key
        );
        for origin in &face.origins {
            let (body, surviving) = match origin.slot {
                OperandSlot::Stock => (&host, &mut source_faces[0]),
                OperandSlot::Tool(slot) => (&tools[slot], &mut source_faces[slot + 1]),
            };
            surviving.insert(origin.source.face);
            assert_eq!(origin.source.entity, body.id);
            assert_eq!(origin.source.body, body.id);
            assert_eq!(
                origin.source.key,
                body.topology.faces[origin.source.face as usize].key
            );
            assert_eq!(origin.source_revision, body.revision);
            if let OperandSlot::Tool(slot) = origin.slot {
                assert_eq!(origin.introduced, FaceRole::Cut);
                assert_eq!(origin.latest, [first_latest, FaceRole::Cut][slot]);
                latest.push((slot, face.face.face));
            }
        }
    }
    assert_eq!(source_faces.map(|faces| faces.len()), [6, 4, 4]);

    brep.validate().unwrap();
    assert!(brep.topology.shells.iter().all(|shell| shell.is_closed));
    for x in [1.6, 4.4] {
        assert_eq!(
            classify_point(&host, [x, 1.15, 0.0]).unwrap(),
            PointClassification::Inside
        );
        assert_eq!(
            classify_point(brep, [x, 1.15, 0.0]).unwrap(),
            PointClassification::Outside
        );
    }
    assert_eq!(
        classify_point(brep, [3.0, 1.0, 0.0]).unwrap(),
        PointClassification::Inside
    );
    for (slot, center) in [1.6, 4.4].into_iter().enumerate() {
        for (point, into_void) in [
            ([center - 0.4, 1.15, 0.0], [1.0, 0.0, 0.0]),
            ([center + 0.4, 1.15, 0.0], [-1.0, 0.0, 0.0]),
            ([center, 0.65, 0.0], [0.0, 1.0, 0.0]),
            ([center, 1.65, 0.0], [0.0, -1.0, 0.0]),
        ] {
            let faces = latest
                .iter()
                .filter(|(owner, id)| {
                    let face = &brep.topology.faces[*id as usize];
                    let surface = brep.geometry.surface(face.surface).unwrap();
                    let uv = surface.project(point, None).unwrap();
                    let on_surface = surface
                        .point_at(uv)
                        .unwrap()
                        .into_iter()
                        .zip(point)
                        .all(|(a, b)| (a - b).abs() < 1e-8);
                    *owner == slot
                        && on_surface
                        && face_contains_uv(brep, face, uv).unwrap() == Some(true)
                })
                .collect::<Vec<_>>();
            assert_eq!(faces.len(), 1, "reveal at {point:?} for cutter {slot}");
            let normal = brep.face_normal_at(faces[0].1, point).unwrap();
            assert!(normal
                .into_iter()
                .zip(into_void)
                .all(|(a, b)| (a - b).abs() < 1e-8));
            assert_eq!(
                classify_point(brep, add(point, scale(into_void, 0.01))).unwrap(),
                PointClassification::Outside
            );
            assert_eq!(
                classify_point(brep, add(point, scale(into_void, -0.01))).unwrap(),
                PointClassification::Inside
            );
        }
    }
}

fn assert_same_output(outcome: MultiToolOutcome, baseline: MultiToolOutcome) -> BooleanResult {
    assert_eq!(outcome.handlers, baseline.handlers);
    assert_eq!(outcome.attempted, baseline.attempted);
    assert_eq!(outcome.families, baseline.families);
    assert_eq!(outcome.tool_index, baseline.tool_index);
    let result = outcome.result.unwrap();
    let baseline = baseline.result.unwrap();
    assert_eq!(
        serde_json::to_vec(&result.brep).unwrap(),
        serde_json::to_vec(&baseline.brep).unwrap()
    );
    assert_eq!(
        serde_json::to_vec(&result.report).unwrap(),
        serde_json::to_vec(&baseline.report).unwrap()
    );
    result
}
