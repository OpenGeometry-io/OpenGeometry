use super::support::{bits, box_primitive, copy_named};
use opengeometry::brep::{BrepEnvelope, SurfaceGeometry};
use opengeometry::primitives::{
    edit_polyhedron, CornerId, CornerOrEdgePoint, EditReport, FaceId, PolyhedronEdit,
    PolyhedronShape,
};
use opengeometry::world_graph::{
    ChangeSet, EditScope, ErrorCode, ErrorDetails, ModifyingOperation, Primitive, WorldGraph,
};
use opengeometry_test_support::volume;
use opengeometry_test_support::world_graph::{graph, named};

const TOP: FaceId = FaceId(1);
const RAISE: PolyhedronEdit = PolyhedronEdit::MoveFace {
    face: TOP,
    distance: 1.0,
};
const THROUGH_THE_FLOOR: PolyhedronEdit = PolyhedronEdit::MoveCorner {
    corner: CornerId(6),
    offset: [-3.0, -4.0, 3.0],
};

fn block() -> PolyhedronShape {
    let points = [0.0, 3.0]
        .map(|y| [[0.0, y, 4.0], [4.0, y, 4.0], [4.0, y, 0.0], [0.0, y, 0.0]])
        .concat();
    let faces: [[u32; 4]; 6] = [
        [3, 2, 1, 0],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    PolyhedronShape::new(points, faces.map(|ring| ring.to_vec()).to_vec())
}

fn world_with_block() -> WorldGraph {
    let mut world = graph();
    world
        .create_primitive(Primitive::Polyhedron(block()), named("block"))
        .unwrap();
    world
}

fn stored(world: &WorldGraph, og_id: &str) -> PolyhedronShape {
    let shape = world.shape(og_id).unwrap().polyhedron.as_deref();
    shape.unwrap().clone()
}

fn size(world: &WorldGraph, og_id: &str) -> f64 {
    volume::estimate(&world.brep(og_id).unwrap(), 0.001).value
}

fn state(world: &WorldGraph) -> (u64, u64, String, PolyhedronShape) {
    (
        world.revision(),
        world.shape("block").unwrap().revision,
        bits(&*world.brep("block").unwrap()),
        stored(world, "block"),
    )
}

fn changed_nodes(changes: &ChangeSet) -> Vec<&str> {
    assert!(changes.added.is_empty() && changes.removed.is_empty());
    let changed = changes.changed.iter();
    changed.map(|change| change.og_id.as_str()).collect()
}

fn assert_unchanged(world: &WorldGraph, before: &(u64, u64, String, PolyhedronShape)) {
    assert_eq!(&state(world), before);
    let changes = world.changes_since(before.0).unwrap();
    assert!(changed_nodes(&changes).is_empty());
}

fn face_names(body: &BrepEnvelope) -> Vec<String> {
    let faces = body.topology.faces.iter();
    faces
        .inspect(|face| {
            let surface = &body.geometry.surfaces[face.surface as usize];
            assert!(matches!(surface, SurfaceGeometry::Plane { .. }));
        })
        .map(|face| {
            let saved = serde_json::to_value(face).unwrap();
            saved["key"].as_str().unwrap().to_owned()
        })
        .collect()
}

#[test]
fn each_edit_changes_the_body_and_its_stored_shape_in_one_revision() {
    let edits = [
        RAISE,
        PolyhedronEdit::ExtrudeFace {
            face: TOP,
            distance: 1.0,
        },
        PolyhedronEdit::MoveEdge {
            edge: [CornerId(4), CornerId(5)],
            offset: [0.0, 0.0, -1.0],
        },
        PolyhedronEdit::MoveCorner {
            corner: CornerId(6),
            offset: [-0.5, -0.5, 0.5],
        },
        PolyhedronEdit::SplitFace {
            face: TOP,
            from: CornerOrEdgePoint::Corner(CornerId(4)),
            to: CornerOrEdgePoint::Edge {
                corners: [CornerId(5), CornerId(6)],
                distance: 1.0,
            },
        },
    ];
    for (edit, expected_size) in edits.iter().zip([64.0, 64.0, 42.0, 134.0 / 3.0, 48.0]) {
        let mut world = world_with_block();
        let before = world.revision();
        let (changes, report) = world
            .edit_polyhedron("block", edit, EditScope::Node)
            .unwrap();
        let accuracy = world.brep("block").unwrap().accuracy;
        let (shape, expected_report) = edit_polyhedron(&block(), edit, accuracy).unwrap();
        assert_eq!(stored(&world, "block"), shape);
        assert_eq!(report, expected_report);
        assert_eq!(world.revision(), before + 1);
        assert_eq!(world.shape("block").unwrap().revision, 1);
        assert_eq!(changed_nodes(&changes), ["block"]);
        assert_eq!(changes, world.changes_since(before).unwrap());
        assert!((size(&world, "block") - expected_size).abs() < 1e-9);
        let body = world.brep("block").unwrap();
        let ids = shape.face_ids.iter().map(|id| format!("face-{}", id.0));
        for (name, id) in face_names(&body).iter().zip(ids) {
            assert!(name.ends_with(&id), "{name} is not {id}");
        }
    }
}

#[test]
fn an_edit_uses_the_ids_that_the_edit_before_it_made() {
    let mut world = world_with_block();
    let split = PolyhedronEdit::SplitFace {
        face: TOP,
        from: CornerOrEdgePoint::Corner(CornerId(4)),
        to: CornerOrEdgePoint::Corner(CornerId(6)),
    };
    let (_, report) = world
        .edit_polyhedron("block", &split, EditScope::Node)
        .unwrap();
    let extrude = PolyhedronEdit::ExtrudeFace {
        face: report.created[0],
        distance: 1.0,
    };
    world
        .edit_polyhedron("block", &extrude, EditScope::Node)
        .unwrap();
    assert!((size(&world, "block") - 56.0).abs() < 1e-9);
}

#[test]
fn a_refused_edit_changes_nothing() {
    let refusals = [
        (THROUGH_THE_FLOOR, ErrorCode::SelfIntersection),
        (
            PolyhedronEdit::MoveFace {
                face: FaceId(6),
                distance: 1.0,
            },
            ErrorCode::InvalidParameter,
        ),
        (
            PolyhedronEdit::MoveFace {
                face: TOP,
                distance: f64::NAN,
            },
            ErrorCode::InvalidParameter,
        ),
        (
            PolyhedronEdit::SplitFace {
                face: TOP,
                from: CornerOrEdgePoint::Corner(CornerId(4)),
                to: CornerOrEdgePoint::Corner(CornerId(5)),
            },
            ErrorCode::InvalidParameter,
        ),
        (
            PolyhedronEdit::MoveFace {
                face: TOP,
                distance: -4.0,
            },
            ErrorCode::InvalidTopology,
        ),
    ];
    for (edit, code) in refusals {
        let mut world = world_with_block();
        let before = state(&world);
        let error = world
            .edit_polyhedron("block", &edit, EditScope::Node)
            .unwrap_err();
        assert_eq!(error.error_code(), code, "{error}");
        assert_unchanged(&world, &before);
        let (changes, _) = world
            .edit_polyhedron("block", &RAISE, EditScope::Node)
            .unwrap();
        assert_eq!(changed_nodes(&changes), ["block"]);
        assert_eq!(world.revision(), before.0 + 1);
    }
}

#[test]
fn a_crossing_refusal_names_only_faces_of_the_stored_shape() {
    let mut shape = block();
    shape.face_ids = [30, 31, 32, 33, 34, 35].map(FaceId).to_vec();
    let mut world = graph();
    world
        .create_primitive(Primitive::Polyhedron(shape.clone()), named("block"))
        .unwrap();
    let error = world
        .edit_polyhedron("block", &THROUGH_THE_FLOOR, EditScope::Node)
        .unwrap_err();
    let ErrorDetails::SelfIntersection { faces } = error.details() else {
        panic!("{error}");
    };
    assert_eq!(faces, [30, 31]);
}

#[test]
fn a_body_without_a_stored_shape_is_refused() {
    let mut world = world_with_block();
    world
        .create_primitive(box_primitive(), named("box"))
        .unwrap();
    let before = world.revision();
    let error = world
        .edit_polyhedron("box", &RAISE, EditScope::Node)
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::InvalidOperand);
    assert_eq!(world.revision(), before);
    world
        .operate(
            "block",
            ModifyingOperation::Subtract,
            &["box".into()],
            EditScope::Node,
        )
        .unwrap();
    let error = world
        .edit_polyhedron("block", &RAISE, EditScope::Node)
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::InvalidOperand);
    let error = world
        .edit_polyhedron("nothing", &RAISE, EditScope::Node)
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::UnknownNode);
}

#[test]
fn an_edit_of_a_shared_shape_needs_the_scope_of_all_instances() {
    let mut world = world_with_block();
    world.instance("block", copy_named("twin")).unwrap();
    let before = state(&world);
    let error = world
        .edit_polyhedron("block", &RAISE, EditScope::Node)
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::SharedShape);
    assert_unchanged(&world, &before);
    let (changes, _) = world
        .edit_polyhedron("block", &RAISE, EditScope::AllInstances)
        .unwrap();
    assert_eq!(changed_nodes(&changes), ["block", "twin"]);
    for og_id in ["block", "twin"] {
        assert!((size(&world, og_id) - 64.0).abs() < 1e-9);
    }
}

#[test]
fn a_rollback_brings_back_the_shape_before_the_edit() {
    let mut world = world_with_block();
    let mark = world.mark().unwrap();
    let fold = PolyhedronEdit::MoveCorner {
        corner: CornerId(6),
        offset: [-0.5, -0.5, 0.5],
    };
    let (_, report) = world
        .edit_polyhedron("block", &fold, EditScope::Node)
        .unwrap();
    assert_eq!(report.created, [6, 7, 8].map(FaceId));
    world.rollback(mark).unwrap();
    assert_eq!(stored(&world, "block"), block());
    assert!((size(&world, "block") - 48.0).abs() < 1e-9);
}

#[test]
fn a_polyhedron_with_an_id_that_javascript_cannot_hold_is_not_created() {
    let mut shape = block();
    shape.corner_ids[0] = CornerId(1 << 53);
    let error = graph()
        .create_primitive(Primitive::Polyhedron(shape), named("block"))
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::InvalidParameter);
}

#[test]
fn an_edit_keeps_the_saved_ids() {
    let mut shape = block();
    shape.face_ids = [30, 31, 32, 33, 34, 35].map(FaceId).to_vec();
    shape.corner_ids = (50..58).map(CornerId).collect();
    let mut world = graph();
    world
        .create_primitive(Primitive::Polyhedron(shape.clone()), named("block"))
        .unwrap();
    let raise = PolyhedronEdit::MoveFace {
        face: FaceId(31),
        distance: 1.0,
    };
    world
        .edit_polyhedron("block", &raise, EditScope::Node)
        .unwrap();
    let edited = stored(&world, "block");
    assert_eq!(edited.face_ids, shape.face_ids);
    assert_eq!(edited.corner_ids, shape.corner_ids);
    assert_eq!(edited.points[4][1], 4.0);
}

#[test]
fn a_zero_move_gives_no_revision_and_no_change() {
    let mut world = world_with_block();
    let before = state(&world);
    for edit in [
        PolyhedronEdit::MoveFace {
            face: TOP,
            distance: 0.0,
        },
        PolyhedronEdit::ExtrudeFace {
            face: TOP,
            distance: 0.0,
        },
        PolyhedronEdit::MoveEdge {
            edge: [CornerId(4), CornerId(5)],
            offset: [0.0; 3],
        },
        PolyhedronEdit::MoveCorner {
            corner: CornerId(6),
            offset: [0.0; 3],
        },
    ] {
        let (changes, report) = world
            .edit_polyhedron("block", &edit, EditScope::Node)
            .unwrap();
        assert!(changed_nodes(&changes).is_empty());
        assert_eq!(changes, world.changes_since(before.0).unwrap());
        assert_eq!(report, EditReport::default());
        assert_unchanged(&world, &before);
    }
}
