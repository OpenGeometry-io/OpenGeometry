use crate::support::assert_valid_closed;
use opengeometry::brep::FaceRole;
use opengeometry::query::PointClassification::{Inside, Outside};
use opengeometry::world_graph::{
    CopyOptions, CreatingOperation, EditScope, ErrorCode, ErrorDetails, MirrorPlane,
    ModifyingOperation, OperandSlot, Primitive, Transform, UnsupportedLineage, WorldGraph,
};
use opengeometry_test_support::volume;
use opengeometry_test_support::world_graph::{graph, named};

struct Tool {
    og_id: &'static str,
    size: [f64; 3],
    axis: [f64; 3],
    degrees: f64,
    offset: [f64; 3],
}

const OVERLAPPING_DOORS: [Tool; 2] = [
    Tool {
        og_id: "first",
        size: [1.0, 2.1, 1.0],
        axis: [0.0, 0.0, 1.0],
        degrees: 0.0,
        offset: [-2.5, -0.5, 0.0],
    },
    Tool {
        og_id: "second",
        size: [1.0, 2.1, 1.0],
        axis: [0.0, 0.0, 1.0],
        degrees: 0.0,
        offset: [-2.0, -0.5, 0.0],
    },
];

const OBLIQUE_OPENINGS: [Tool; 2] = [
    Tool {
        og_id: "first",
        size: [1.0, 1.0, 1.0],
        axis: [0.0, 0.0, 1.0],
        degrees: 30.0,
        offset: [-2.5, 1.5, 0.0],
    },
    Tool {
        og_id: "second",
        size: [1.0, 1.0, 1.0],
        axis: [0.0, 0.0, 1.0],
        degrees: 30.0,
        offset: [2.5, 1.5, 0.0],
    },
];

fn wall_with(tools: &[Tool]) -> WorldGraph {
    let mut world = graph();
    world
        .create_primitive(
            Primitive::Rectangle {
                width: 10.0,
                breadth: 0.3,
            },
            named("profile"),
        )
        .unwrap();
    world
        .create_operation(
            CreatingOperation::Extrude {
                profile: "profile".into(),
                holes: Vec::new(),
                distance: 3.0,
            },
            named("wall"),
        )
        .unwrap();
    for tool in tools {
        let [width, height, depth] = tool.size;
        world
            .create_primitive(
                Primitive::Cuboid {
                    width,
                    height,
                    depth,
                },
                named(tool.og_id),
            )
            .unwrap();
        world
            .transform(
                tool.og_id,
                Transform::Rotate {
                    axis: tool.axis,
                    degrees: tool.degrees,
                    pivot: Some([0.0; 3]),
                },
            )
            .unwrap();
        world
            .transform(
                tool.og_id,
                Transform::Translate {
                    offset: tool.offset,
                },
            )
            .unwrap();
    }
    world
}

fn subtract(world: &mut WorldGraph, tools: &[&str]) -> Result<(), ErrorCode> {
    world
        .operate(
            "wall",
            ModifyingOperation::Subtract,
            &tools
                .iter()
                .map(|tool| tool.to_string())
                .collect::<Vec<_>>(),
            EditScope::Node,
        )
        .map(|_| ())
        .map_err(|error| error.error_code())
}

fn add_round(world: &mut WorldGraph, x: f64, degrees: f64) {
    world
        .create_primitive(
            Primitive::Cylinder {
                radius: 0.4,
                height: 2.0,
            },
            named("round"),
        )
        .unwrap();
    world
        .transform(
            "round",
            Transform::Rotate {
                axis: [1.0, 0.0, 0.0],
                degrees,
                pivot: Some([0.0; 3]),
            },
        )
        .unwrap();
    world
        .transform(
            "round",
            Transform::Translate {
                offset: [x, 1.5, -1.0],
            },
        )
        .unwrap();
}

fn handlers(world: &WorldGraph) -> Vec<String> {
    serde_json::from_value(world.report("wall").unwrap().unwrap()["handlers"].clone()).unwrap()
}

#[test]
fn plain_coverage_gap_batch_falls_back_serially() {
    for (tools, expected_volume) in [(OVERLAPPING_DOORS, 8.28), (OBLIQUE_OPENINGS, 8.4)] {
        let mut serial = wall_with(&tools);
        let mut expected_handlers = Vec::new();
        for tool in &tools {
            subtract(&mut serial, &[tool.og_id]).unwrap();
            expected_handlers.extend(handlers(&serial));
        }
        let mut world = wall_with(&tools);
        subtract(&mut world, &["first", "second"]).unwrap();
        let result = world.brep("wall").unwrap();
        result.validate().unwrap();
        assert_eq!(result.revision, 1);
        assert_eq!(handlers(&world), expected_handlers);
        let measured = volume::estimate(&result, 0.01);
        assert!(
            (measured.value - expected_volume).abs() <= measured.error_bound,
            "{} against {expected_volume}",
            measured.value
        );
    }
}

#[test]
fn mixed_cutter_batch_gap_never_falls_back() {
    let rotated = |og_id, x| Tool {
        og_id,
        size: [0.6, 1.0, 1.0],
        axis: [0.0, 1.0, 0.0],
        degrees: 30.0,
        offset: [x, 1.5, 0.0],
    };
    let mut world = wall_with(&[rotated("first", -2.5), rotated("second", 0.0)]);
    add_round(&mut world, 2.5, 90.0);
    let revision = world.revision();
    let node_count = world.node_count();
    let brep_before = world.brep("wall").unwrap().to_json().unwrap();
    let report_before = world.report("wall").unwrap().cloned();
    let tools = ["first", "second", "round"].map(String::from);
    let error = world
        .operate(
            "wall",
            ModifyingOperation::Subtract,
            &tools,
            EditScope::Node,
        )
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::CoverageGap);
    assert!(
        error.message().contains("mixed cutter batch"),
        "{}",
        error.message()
    );
    assert_eq!(
        error.details(),
        ErrorDetails::Operate {
            handlers: Vec::new(),
            attempted: vec![
                "subtract_planar_cutters".into(),
                "subtract_planar_cutters".into()
            ],
            families: Some(Box::new([
                "mixed cutter batch".into(),
                "planar stage".into()
            ])),
            tool_index: 0,
            og_ids: vec![
                "wall".into(),
                "first".into(),
                "second".into(),
                "round".into()
            ],
        }
    );
    let captured_error = world
        .operate_with_lineage(
            "wall",
            ModifyingOperation::Subtract,
            &tools,
            EditScope::Node,
        )
        .unwrap_err();
    assert_eq!(captured_error.error_code(), error.error_code());
    assert_eq!(captured_error.message(), error.message());
    assert_eq!(captured_error.details(), error.details());
    assert_eq!(world.revision(), revision);
    assert_eq!(world.node_count(), node_count);
    assert_eq!(world.brep("wall").unwrap().to_json().unwrap(), brep_before);
    assert_eq!(world.report("wall").unwrap().cloned(), report_before);
}

#[test]
fn mixed_cutter_batch_gap_names_the_failing_cylindrical_step_gap() {
    let mut world = wall_with(&OVERLAPPING_DOORS[..1]);
    add_round(&mut world, 4.8, 80.0);
    let tools = ["first", "round"].map(String::from);
    let error = world
        .operate(
            "wall",
            ModifyingOperation::Subtract,
            &tools,
            EditScope::Node,
        )
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::CoverageGap);
    assert!(
        error.message().contains("cylindrical stage"),
        "{}",
        error.message()
    );
    let ErrorDetails::Operate {
        attempted,
        families,
        ..
    } = error.details()
    else {
        panic!("{error:?}");
    };
    assert_eq!(
        families,
        Some(Box::new([
            "canonical aligned cuboid".into(),
            "canonical aligned cuboid".into()
        ]))
    );
    let expected = [
        "subtract_planar_cutters",
        "subtract_planar_cutters",
        "separate_boolean",
        "boolean_boxes",
        "boolean_planar_extrusions",
        "boolean_rectilinear",
        "separate_boolean",
        "cylinder_box_boolean",
        "subtract_vertical_arc_extrusion",
        "subtract_half_space_from_arc_extrusion",
        "generic_two_sided_cutter_band_subtraction",
        "generic_multiple_closed_loops_boolean",
        "generic_single_closed_loop_boolean",
        "generic_non_intersecting_boolean",
        "prismatic_curved_boolean",
    ];
    assert_eq!(attempted, expected.map(String::from).to_vec());
}

#[test]
fn a_round_opening_crossing_the_end_of_a_notched_wall_builds_with_the_prismatic_handler() {
    let mut world = wall_with(&OVERLAPPING_DOORS[..1]);
    add_round(&mut world, 4.8, 90.0);
    subtract(&mut world, &["first", "round"]).unwrap();
    assert!(handlers(&world).contains(&"prismatic_curved_boolean".to_string()));
    let mut captured = wall_with(&OVERLAPPING_DOORS[..1]);
    add_round(&mut captured, 4.8, 90.0);
    let (changes, receipt) = captured
        .operate_with_lineage(
            "wall",
            ModifyingOperation::Subtract,
            &["first".into(), "round".into()],
            EditScope::Node,
        )
        .unwrap();
    assert_eq!(changes.changed.len(), 1);
    assert_eq!(changes.changed[0].shape_revision, Some(1));
    assert_eq!(
        receipt.unwrap_err(),
        UnsupportedLineage::PairHandlers(vec!["prismatic_curved_boolean".into()])
    );
    assert_eq!(
        world.report("wall").unwrap(),
        captured.report("wall").unwrap()
    );
    let body = world.brep("wall").unwrap();
    assert_eq!(
        body.to_json().unwrap(),
        captured.brep("wall").unwrap().to_json().unwrap()
    );
    assert_valid_closed(&body, 1, "notched wall");
    let segment = 0.16 * (0.5_f64).acos() - 0.2 * 0.12_f64.sqrt();
    let opening = (std::f64::consts::PI * 0.16 - segment) * 0.3;
    let measured = volume::estimate(&body, 1e-4);
    assert!(
        (measured.value - (9.0 - 0.48 - opening)).abs() <= measured.error_bound,
        "{} within {}",
        measured.value,
        measured.error_bound
    );
}

#[test]
fn intermediate_empty_two_tool_intersect_gives_empty_result() {
    let mut world = graph();
    for (og_id, x) in [("target", 0.0), ("far", 10.0), ("near", 0.5)] {
        world
            .create_primitive(
                Primitive::Cuboid {
                    width: 2.0,
                    height: 2.0,
                    depth: 2.0,
                },
                named(og_id),
            )
            .unwrap();
        world
            .transform(
                og_id,
                Transform::Translate {
                    offset: [x, 0.0, 0.0],
                },
            )
            .unwrap();
    }
    let revision = world.revision();
    let brep_before = world.brep("target").unwrap().to_json().unwrap();
    let error = world
        .operate(
            "target",
            ModifyingOperation::Intersect,
            &["far".into(), "near".into()],
            EditScope::Node,
        )
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::EmptyResult, "{error:?}");
    let opted_in_error = world
        .operate_with_lineage(
            "target",
            ModifyingOperation::Intersect,
            &["far".into(), "near".into()],
            EditScope::Node,
        )
        .unwrap_err();
    assert_eq!(opted_in_error.error_code(), error.error_code());
    assert_eq!(opted_in_error.message(), error.message());
    assert_eq!(opted_in_error.details(), error.details());
    assert!(world.report("target").unwrap().is_none());
    assert_eq!(world.revision(), revision);
    assert_eq!(
        world.brep("target").unwrap().to_json().unwrap(),
        brep_before
    );
}

#[test]
fn graph_lineage_tracks_two_hosted_openings_through_serial_execution() {
    let tools = ["first", "second"].map(String::from);
    let mut ordinary = wall_with(&OBLIQUE_OPENINGS);
    let mut captured = wall_with(&OBLIQUE_OPENINGS);
    let ordinary_changes = ordinary
        .operate(
            "wall",
            ModifyingOperation::Subtract,
            &tools,
            EditScope::Node,
        )
        .unwrap();
    let (changes, receipt) = captured
        .operate_with_lineage(
            "wall",
            ModifyingOperation::Subtract,
            &tools,
            EditScope::Node,
        )
        .unwrap();
    let receipt = receipt.unwrap();
    assert_eq!(ordinary_changes, changes);
    assert_eq!(captured.revision(), ordinary.revision());
    assert_eq!(
        captured.report("wall").unwrap(),
        ordinary.report("wall").unwrap()
    );
    assert_eq!(
        captured.brep("wall").unwrap().to_json().unwrap(),
        ordinary.brep("wall").unwrap().to_json().unwrap()
    );
    let wall = captured.brep("wall").unwrap();
    assert_valid_closed(&wall, 1, "wall with both openings");
    for p in [[-2.75, 1.93, 0.0], [2.25, 1.93, 0.0]] {
        assert_eq!(captured.classify_point("wall", p).unwrap(), Outside);
    }
    assert_eq!(
        captured.classify_point("wall", [0.0, 1.5, 0.0]).unwrap(),
        Inside
    );
    assert_eq!(receipt.schema_version, 1);
    assert_eq!(receipt.operation, ModifyingOperation::Subtract);
    assert_eq!(handlers(&captured), ["subtract_planar_polyhedra"; 2]);
    assert_eq!(
        receipt.output.shape_id,
        *captured.node("wall").unwrap().shape.as_ref().unwrap()
    );
    assert_eq!(
        receipt.output.shape_revision,
        captured.shape("wall").unwrap().revision
    );
    assert_eq!(receipt.output.brep_id, wall.id);
    assert_ne!(receipt.output.brep_id, receipt.output.shape_id);
    assert_eq!(receipt.faces.len(), wall.topology.faces.len());
    let wall_json: serde_json::Value = serde_json::from_str(&wall.to_json().unwrap()).unwrap();
    for face in &receipt.faces {
        assert_eq!(
            face.face.key,
            wall_json["topology"]["faces"][face.face.id as usize]["key"]
                .as_str()
                .unwrap()
        );
    }
    assert!(receipt.faces.iter().any(|face| face
        .origins
        .iter()
        .any(|origin| { origin.slot == OperandSlot::Stock })));
    assert!(receipt
        .faces
        .iter()
        .any(|face| face.origins.iter().any(|origin| {
            origin.slot == OperandSlot::Tool(0)
                && origin.introduced == FaceRole::Cut
                && origin.latest == FaceRole::Split
        })));
    assert!(receipt
        .faces
        .iter()
        .any(|face| face.origins.iter().any(|origin| {
            origin.slot == OperandSlot::Tool(1)
                && origin.introduced == FaceRole::Cut
                && origin.latest == FaceRole::Cut
        })));
}

#[test]
fn graph_lineage_keeps_distinct_instances_and_authored_revisions() {
    let mut world = wall_with(&OBLIQUE_OPENINGS[..1]);
    world
        .instance(
            "first",
            CopyOptions {
                og_id: Some("second".into()),
                ..CopyOptions::default()
            },
        )
        .unwrap();
    world
        .transform(
            "second",
            Transform::Translate {
                offset: [5.0, 0.0, 0.0],
            },
        )
        .unwrap();
    let tool_body = world.brep("first").unwrap();
    let tool_faces: serde_json::Value =
        serde_json::from_str(&tool_body.to_json().unwrap()).unwrap();
    let (_, receipt) = world
        .operate_with_lineage(
            "wall",
            ModifyingOperation::Subtract,
            &["second".into(), "first".into()],
            EditScope::Node,
        )
        .unwrap();
    let receipt = receipt.unwrap();
    assert_eq!(
        receipt
            .inputs
            .iter()
            .map(|input| (input.slot, input.og_id.as_str()))
            .collect::<Vec<_>>(),
        [
            (OperandSlot::Stock, "wall"),
            (OperandSlot::Tool(0), "second"),
            (OperandSlot::Tool(1), "first")
        ]
    );
    let second = &receipt.inputs[1];
    let first = &receipt.inputs[2];
    assert_eq!(second.shape_id, first.shape_id);
    for input in [first, second] {
        assert_eq!(input.shape_revision, tool_body.revision);
        assert_eq!(input.mapped_brep_id, tool_body.id);
        assert_eq!(input.mapped_brep_revision, tool_body.revision + 1);
    }
    for (slot, prefix) in [(OperandSlot::Tool(0), ""), (OperandSlot::Tool(1), "first:")] {
        let origins: Vec<_> = receipt
            .faces
            .iter()
            .flat_map(|face| &face.origins)
            .filter(|origin| origin.slot == slot)
            .collect();
        assert!(!origins.is_empty());
        for origin in origins {
            let key = tool_faces["topology"]["faces"][origin.authored_face.id as usize]["key"]
                .as_str()
                .unwrap();
            assert_eq!(origin.authored_face.key, key);
            assert_eq!(origin.mapped_face.id, origin.authored_face.id);
            assert_eq!(origin.mapped_face.key, format!("{prefix}{key}"));
        }
    }
    world
        .mirror(
            "first",
            MirrorPlane {
                origin: [0.0; 3],
                normal: [1.0, 0.0, 0.0],
            },
            EditScope::AllInstances,
        )
        .unwrap();
    assert_eq!(
        world.shape("first").unwrap().revision,
        first.shape_revision + 1
    );
    assert_eq!(
        world.shape("second").unwrap().revision,
        second.shape_revision + 1
    );
    assert_eq!(
        world.shape("wall").unwrap().revision,
        receipt.output.shape_revision
    );
    assert_eq!(first.shape_revision, tool_body.revision);
}
