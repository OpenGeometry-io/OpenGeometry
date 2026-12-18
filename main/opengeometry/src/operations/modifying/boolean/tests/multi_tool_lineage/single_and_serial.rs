use super::super::arc_extrusions_half_space::{along_x, slanted_cuboid, slanted_prism, HANDLER};
use super::super::support::sphere;
use super::{assert_same_output, cuboid, sloped_stock, ACCURACY};
use crate::brep::{fine_accuracy, BrepEnvelope, FaceRole, Frame3, Surface};
use crate::math::Point3;
use crate::operations::modifying::boolean::multi_tool::{
    multi_tool_boolean, multi_tool_boolean_with_lineage,
};
use crate::operations::modifying::boolean::types::BooleanOp;
use crate::operations::modifying::boolean::{OperandSlot, UnsupportedLineage};
use crate::primitives;
use crate::query::{classify_point, face_contains_uv, PointClassification};
use std::collections::BTreeSet;

#[test]
fn single_cuboid_opening_recovers_native_box_sources() {
    let stock = cuboid("box-stock", [0.0, 0.0, -0.1], [6.0, 3.0, 0.2]);
    let tool = cuboid("box-tool", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]);
    assert_single_opening(&stock, &tool, "boolean_boxes", [1.6, 1.15, 0.0], 4);
}

#[test]
fn single_planar_extrusion_opening_recovers_canonical_sources() {
    let stock = rectangular_extrusion("profile-stock", [0.0, 0.0, -0.1], [6.0, 3.0, 0.2]);
    let tool = rectangular_extrusion("profile-tool", [1.2, 0.65, -0.1], [0.8, 1.0, 0.2]);
    assert_single_opening(
        &stock,
        &tool,
        "boolean_planar_extrusions",
        [1.6, 1.15, 0.0],
        4,
    );
}

#[test]
fn single_layered_opening_recovers_sources_on_a_sloped_host() {
    let stock = sloped_stock();
    let tool = rectangular_extrusion("layered-tool", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]);
    assert_single_opening(
        &stock,
        &tool,
        "subtract_layered_extrusions",
        [1.6, 1.15, 0.0],
        4,
    );
}

#[test]
fn single_vertical_arc_opening_uses_the_native_batch_sources() {
    let stock = primitives::annular_cylinder(
        "ring-stock".into(),
        Frame3::IDENTITY,
        1.9,
        2.1,
        3.0,
        ACCURACY,
    )
    .unwrap();
    let tool = rectangular_extrusion("ring-opening", [1.7, -0.2, 0.65], [0.6, 0.4, 1.0]);
    assert_single_opening(
        &stock,
        &tool,
        "subtract_vertical_arc_extrusion",
        [2.0, 0.0, 1.15],
        4,
    );
}

fn rectangular_extrusion(id: &str, origin: Point3, size: Point3) -> BrepEnvelope {
    let [x, y, z] = size;
    primitives::linear_extrusion(
        id.into(),
        Frame3 {
            origin,
            ..Frame3::IDENTITY
        },
        vec![[0.0, 0.0], [x, 0.0], [x, y], [0.0, y]],
        Vec::new(),
        z,
        ACCURACY,
    )
    .unwrap()
}

fn assert_single_opening(
    stock: &BrepEnvelope,
    tool: &BrepEnvelope,
    expected_handler: &str,
    cavity: Point3,
    tool_face_count: usize,
) {
    let tools = std::slice::from_ref(tool);
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(stock, tools, BooleanOp::Subtraction, "result".into());
    let baseline = multi_tool_boolean(stock, tools, BooleanOp::Subtraction, "result".into());
    assert_eq!(outcome.handlers, [expected_handler]);
    let result = assert_same_output(outcome, baseline);
    let lineage = receipt.unwrap().unwrap();
    assert_eq!(lineage.output_id, result.brep.id);
    assert_eq!(lineage.output_revision, result.brep.revision);
    let mut stock_faces = BTreeSet::new();
    let mut tool_faces = BTreeSet::new();
    for row in &lineage.faces {
        let native = &result.brep.topology.faces[row.face.face as usize];
        assert_eq!(row.face.entity, result.brep.id);
        assert_eq!(row.face.body, result.brep.id);
        assert_eq!(row.face.key, native.key);
        assert!(!row.unresolved, "{row:?}");
        assert_eq!(row.origins.len(), native.provenance.sources.len());
        for origin in &row.origins {
            let operand = match origin.slot {
                OperandSlot::Stock => {
                    stock_faces.insert(origin.source.face);
                    stock
                }
                OperandSlot::Tool(0) => {
                    tool_faces.insert(origin.source.face);
                    assert_eq!(origin.introduced, FaceRole::Cut);
                    tool
                }
                slot => panic!("unexpected operand slot {slot:?}"),
            };
            assert_eq!(origin.source.body, operand.id);
            assert_eq!(origin.source.entity, operand.id);
            assert_eq!(
                origin.source.key,
                operand.topology.faces[origin.source.face as usize].key
            );
            assert_eq!(origin.source_revision, operand.revision);
            assert!(native.provenance.sources.contains(&origin.source));
            assert!(result
                .report
                .face_mappings
                .iter()
                .any(|mapping| mapping.source == origin.source
                    && mapping.result_faces.contains(&native.id)));
            assert_eq!(origin.introduced, origin.latest);
            assert_eq!(origin.latest, native.provenance.role);
        }
    }
    assert!(!stock_faces.is_empty());
    assert_eq!(tool_faces.len(), tool_face_count);
    assert_eq!(
        classify_point(stock, cavity).unwrap(),
        PointClassification::Inside
    );
    assert_eq!(
        classify_point(&result.brep, cavity).unwrap(),
        PointClassification::Outside
    );
    result.brep.validate().unwrap();
}

#[test]
fn coincident_retained_faces_keep_both_original_contributors() {
    let stock = cuboid("stock", [0.0; 3], [2.0; 3]);
    let mut tool = stock.clone();
    tool.id = "coincident-tool".into();
    let tools = [tool];
    for operation in [
        BooleanOp::Union,
        BooleanOp::Intersection,
        BooleanOp::Subtraction,
    ] {
        let (outcome, receipt) =
            multi_tool_boolean_with_lineage(&stock, &tools, operation, "result".into());
        let baseline = multi_tool_boolean(&stock, &tools, operation, "result".into());
        assert_eq!(outcome.handlers, ["coincident_boolean"]);
        let receipt = receipt.unwrap().unwrap();
        let brep = assert_same_output(outcome, baseline).brep;
        assert_eq!(
            receipt.faces.len(),
            if operation == BooleanOp::Subtraction {
                0
            } else {
                6
            }
        );
        assert_eq!(receipt.faces.len(), brep.topology.faces.len());
        for row in receipt.faces {
            assert!(!row.unresolved);
            assert_eq!(row.origins.len(), 2);
            for (origin, slot, body) in [
                (&row.origins[0], OperandSlot::Stock, &stock),
                (&row.origins[1], OperandSlot::Tool(0), &tools[0]),
            ] {
                let face = &body.topology.faces[row.face.face as usize];
                assert_eq!(origin.slot, slot);
                assert_eq!(origin.source.entity, body.id);
                assert_eq!(origin.source.body, body.id);
                assert_eq!(origin.source.key, face.key);
                assert_eq!(origin.source.face, face.id);
                assert_eq!(origin.introduced, FaceRole::Coincident);
                assert_eq!(origin.latest, FaceRole::Coincident);
            }
        }
    }
}

#[test]
fn single_half_space_arc_stock_uses_original_planar_cutter_face() {
    let round =
        primitives::cylinder("rod".into(), along_x([0.0; 3]), 0.1, 4.0, fine_accuracy()).unwrap();
    assert_single_opening(&round, &slanted_prism(45.0), HANDLER, [3.5, 0.0, 0.0], 1);
}

#[test]
fn single_half_space_planar_stock_uses_original_curved_cutter_faces() {
    let round =
        primitives::cylinder("rod".into(), along_x([0.0; 3]), 0.1, 4.0, fine_accuracy()).unwrap();
    assert_single_opening(&slanted_cuboid(45.0), &round, HANDLER, [3.5, 0.0, 0.0], 2);
}

#[test]
fn box_grid_binds_native_alias_to_the_actual_input_stock_face() {
    let stock = cuboid("authored-stock", [0.0, 0.0, -0.1], [6.0, 3.0, 0.2]);
    let disjoint = cuboid("disjoint", [8.0, 0.65, -0.5], [0.8, 1.0, 1.0]);
    let first = multi_tool_boolean(
        &stock,
        &[disjoint],
        BooleanOp::Subtraction,
        "actual-stock".into(),
    );
    assert_eq!(first.handlers, ["separate_boolean"]);
    let actual_stock = first.result.unwrap().brep;
    let tools = [cuboid("opening", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0])];
    let operation = BooleanOp::Subtraction;
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&actual_stock, &tools, operation, "result".into());
    let baseline = multi_tool_boolean(&actual_stock, &tools, operation, "result".into());
    assert_eq!(outcome.handlers, ["boolean_boxes"]);
    let result = assert_same_output(outcome, baseline);
    let receipt = receipt.unwrap().unwrap();
    let mut stock_faces = BTreeSet::new();
    for row in receipt.faces {
        assert!(!row.unresolved);
        let native_face = &result.brep.topology.faces[row.face.face as usize];
        for origin in row
            .origins
            .into_iter()
            .filter(|origin| origin.slot == OperandSlot::Stock)
        {
            let actual_face = &actual_stock.topology.faces[origin.source.face as usize];
            stock_faces.insert(actual_face.id);
            assert_eq!(origin.source.entity, actual_stock.id);
            assert_eq!(origin.source.body, actual_stock.id);
            assert_eq!(origin.source.key, actual_face.key);
            assert_eq!(origin.source_revision, actual_stock.revision);
            let [native_alias] = actual_face.provenance.sources.as_slice() else {
                panic!("expected one native alias for the preserved stock face");
            };
            assert_eq!(native_alias.body, stock.id);
            assert!(native_face.provenance.sources.contains(native_alias));
            assert!(result.report.face_mappings.iter().any(
                |row| row.source == *native_alias && row.result_faces.contains(&native_face.id)
            ));
        }
    }
    assert_eq!(stock_faces.len(), 6);
}

#[test]
fn layered_serial_cut_retains_prior_cut_birth_on_the_sloped_stock() {
    let stock = sloped_stock();
    let tools = [
        rectangular_extrusion("first-profile", [1.2, 0.65, -0.5], [0.8, 1.0, 1.0]),
        rectangular_extrusion("second-profile", [1.8, 1.1, -0.5], [0.8, 1.0, 1.0]),
    ];
    let operation = BooleanOp::Subtraction;
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&stock, &tools, operation, "result".into());
    let baseline = multi_tool_boolean(&stock, &tools, operation, "result".into());
    assert_eq!(
        outcome.handlers,
        ["subtract_layered_extrusions", "subtract_layered_extrusions"]
    );
    let result = assert_same_output(outcome, baseline);
    let receipt = receipt.unwrap().unwrap();
    for (slot, point) in [[1.2, 0.9, 0.0], [2.6, 1.8, 0.0]].into_iter().enumerate() {
        let mut matches = receipt.faces.iter().filter(|row| {
            let native = &result.brep.topology.faces[row.face.face as usize];
            let surface = result.brep.geometry.surface(native.surface).unwrap();
            let uv = surface.project(point, None).unwrap();
            surface
                .point_at(uv)
                .unwrap()
                .into_iter()
                .zip(point)
                .all(|(x, y)| (x - y).abs() < 1e-8)
                && face_contains_uv(&result.brep, native, uv).unwrap() == Some(true)
        });
        let face = matches.next().unwrap();
        assert!(matches.next().is_none());
        assert!(!face.unresolved);
        let [origin] = face.origins.as_slice() else {
            panic!("expected exactly one origin")
        };
        assert_eq!(origin.slot, OperandSlot::Tool(slot));
        assert_eq!(origin.introduced, FaceRole::Cut);
        assert_eq!(origin.latest, [FaceRole::Split, FaceRole::Cut][slot]);
        let cutter_face = &tools[slot].topology.faces[origin.source.face as usize];
        assert_eq!(origin.source.entity, tools[slot].id);
        assert_eq!(origin.source.body, tools[slot].id);
        assert_eq!(origin.source.key, cutter_face.key);
    }
}

#[test]
fn planar_extrusion_paths_compose_across_two_successful_stages() {
    let stock = rectangular_extrusion("profile-stock", [0.0, 0.0, -0.1], [6.0, 3.0, 0.2]);
    let tools = [
        rectangular_extrusion("first-extension", [5.0, 0.0, -0.1], [2.0, 3.0, 0.2]),
        rectangular_extrusion("second-extension", [6.0, 0.0, -0.1], [2.0, 3.0, 0.2]),
    ];
    let operation = BooleanOp::Union;
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&stock, &tools, operation, "result".into());
    let baseline = multi_tool_boolean(&stock, &tools, operation, "result".into());
    assert_eq!(
        outcome.handlers,
        ["boolean_planar_extrusions", "boolean_planar_extrusions"]
    );
    let result = assert_same_output(outcome, baseline);
    let receipt = receipt.unwrap().unwrap();
    let mut represented = BTreeSet::new();
    for row in receipt.faces {
        assert!(!row.unresolved, "{row:?}");
        let native = &result.brep.topology.faces[row.face.face as usize];
        for origin in row.origins {
            represented.insert(origin.slot);
            let body = match origin.slot {
                OperandSlot::Stock => &stock,
                OperandSlot::Tool(slot) => &tools[slot],
            };
            assert_eq!(origin.source.entity, body.id);
            assert_eq!(origin.source.body, body.id);
            assert_eq!(
                origin.source.key,
                body.topology.faces[origin.source.face as usize].key
            );
            assert_eq!(origin.latest, native.provenance.role);
        }
    }
    assert_eq!(
        represented,
        BTreeSet::from([
            OperandSlot::Stock,
            OperandSlot::Tool(0),
            OperandSlot::Tool(1)
        ])
    );
    assert_eq!(
        classify_point(&result.brep, [7.5, 1.5, 0.0]).unwrap(),
        PointClassification::Inside
    );
}

#[test]
fn later_stage_failure_emits_no_receipt_for_a_completed_prefix() {
    let stock = cuboid("stock", [0.0; 3], [2.0; 3]);
    let mut invalid = cuboid("invalid", [3.0, 0.0, 0.0], [2.0; 3]);
    invalid.topology.faces[1].key = invalid.topology.faces[0].key.clone();
    let tools = [cuboid("first", [1.0, 0.0, 0.0], [2.0; 3]), invalid];
    let operation = BooleanOp::Union;
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&stock, &tools, operation, "result".into());
    let baseline = multi_tool_boolean(&stock, &tools, operation, "result".into());
    assert_eq!(outcome.handlers, ["boolean_boxes"]);
    assert_eq!(outcome.handlers, baseline.handlers);
    assert_eq!(outcome.attempted, baseline.attempted);
    assert_eq!(outcome.families, baseline.families);
    assert_eq!(outcome.tool_index, 1);
    assert_eq!(outcome.tool_index, baseline.tool_index);
    let error = outcome.result.err().expect("invalid second tool must fail");
    let baseline_error = baseline.result.err().expect("legacy operation must fail");
    assert_eq!(format!("{error:?}"), format!("{baseline_error:?}"));
    assert!(receipt.is_none());
}

#[test]
fn other_successful_pairs_remain_explicitly_unsupported() {
    let stock = sphere("first", [0.0; 3], 2.0);
    let tools = [sphere("second", [2.0, 0.0, 0.0], 2.0)];
    let operation = BooleanOp::Subtraction;
    let (outcome, receipt) =
        multi_tool_boolean_with_lineage(&stock, &tools, operation, "result".into());
    let baseline = multi_tool_boolean(&stock, &tools, operation, "result".into());
    assert_eq!(outcome.handlers, ["boolean_spheres"]);
    let result = assert_same_output(outcome, baseline);
    result.brep.validate().unwrap();
    assert_eq!(
        receipt.unwrap().unwrap_err(),
        UnsupportedLineage::PairHandlers(vec!["boolean_spheres".into()])
    );
}
