use super::support::{graph, named};
use crate::brep::{Orientation, GROUND};
use crate::world_graph::{
    CreateOptions, CreatingOperation, ErrorCode, ExtrusionRingDirection, ExtrusionSides, Plane,
    Primitive,
};

#[test]
fn extrusion_receipt_preserves_declared_uses_and_signed_faces() {
    let mut world = graph();
    for (id, points) in [
        (
            "outer",
            [[-5.0, -4.0], [-5.0, 4.0], [5.0, 4.0], [5.0, -4.0]],
        ),
        ("hole", [[1.0, -1.0], [3.0, -1.0], [3.0, 1.0], [1.0, 1.0]]),
    ] {
        world
            .create_primitive(
                Primitive::Polyline {
                    points: points.map(|[x, y]| GROUND.point([x, y, 0.0])).to_vec(),
                    closed: true,
                },
                named(id),
            )
            .unwrap();
    }
    world
        .create_primitive(
            Primitive::Circle { radius: 0.75 },
            CreateOptions {
                plane: Some(Plane {
                    origin: Some(GROUND.point([-2.0, 0.0, 0.0])),
                    ..Plane::default()
                }),
                ..named("circle")
            },
        )
        .unwrap();
    let mark = world.mark().unwrap();
    let operation = CreatingOperation::Extrude {
        profile: "outer".into(),
        holes: vec!["circle".into(), "hole".into()],
        distance: -3.0,
    };
    let (id, changes, receipt) = world
        .create_operation_with_extrusion_receipt(operation.clone(), named("solid"))
        .unwrap();
    assert_eq!(receipt.rings.len(), 3);
    let body = world.brep(&id).unwrap();
    assert_eq!(
        receipt.shape_id,
        world.node(&id).unwrap().shape.as_deref().unwrap()
    );
    assert_eq!(
        Some(receipt.shape_revision),
        changes.added[0].shape_revision
    );
    assert_ne!(receipt.start_cap, receipt.end_cap);
    for (face, height) in [(receipt.start_cap, 0.0), (receipt.end_cap, -3.0)] {
        let edges = body
            .topology
            .halfedges
            .iter()
            .filter(|edge| edge.face == Some(face));
        assert!(edges.clone().next().is_some());
        assert!(edges.into_iter().all(|edge| {
            (GROUND.local(body.topology.vertices[edge.from as usize].position)[2] - height).abs()
                < 1e-9
        }));
    }
    for (ring, id) in receipt.rings.iter().zip(["outer", "circle", "hole"]) {
        let wire = world.brep(id).unwrap();
        assert_eq!(ring.og_id, id);
        assert_eq!(
            ring.shape_id,
            world.node(id).unwrap().shape.as_deref().unwrap()
        );
        assert_eq!(ring.shape_revision, world.shape(id).unwrap().revision);
        assert_eq!(ring.wire_id, wire.topology.wires[0].id);
        let mut cursor = wire.topology.wires[0].start_halfedge;
        let faces = match &ring.sides {
            ExtrusionSides::Declared { direction, faces } if id != "circle" => {
                assert_eq!(*direction, ExtrusionRingDirection::Reversed);
                assert!(faces.iter().all(|face| {
                    body.topology.faces[*face as usize].sense == Orientation::Forward
                }));
                faces.as_slice()
            }
            ExtrusionSides::CircleUnavailable if id == "circle" => &[],
            _ => panic!("unexpected side mapping for {id}"),
        };
        assert_eq!(ring.uses.len(), wire.topology.halfedges.len());
        for (index, source) in ring.uses.iter().enumerate() {
            let halfedge = &wire.topology.halfedges[cursor as usize];
            assert_eq!(source.halfedge_id, halfedge.id);
            assert_eq!(source.edge_id, halfedge.edge);
            assert_eq!(
                source.edge_key,
                world.shape(id).unwrap().edge_keys[halfedge.edge as usize]
            );
            if let Some(&face) = faces.get(index) {
                assert!(
                    body.topology.halfedges.iter().any(|side| {
                        if side.face != Some(face) {
                            return false;
                        }
                        let endpoints = [side.from, side.to]
                            .map(|v| body.topology.vertices[v as usize].position);
                        let declared = [halfedge.from, halfedge.to]
                            .map(|v| wire.topology.vertices[v as usize].position);
                        endpoints == declared || endpoints == [declared[1], declared[0]]
                    }),
                    "face {face} does not meet declared use {cursor} of {id}"
                );
            }
            cursor = halfedge.next.unwrap();
        }
        if id != "circle" {
            assert_eq!(faces.len(), ring.uses.len());
        }
    }
    let revision = world.revision();
    let reserved = world.reserve(1, &[]).unwrap().shape_ids;
    let failure = world.create_operation_with_extrusion_receipt(operation.clone(), named("solid"));
    assert_eq!(failure.unwrap_err().error_code(), ErrorCode::DuplicateNode);
    assert_eq!(world.revision(), revision);
    assert_eq!(world.reserve(1, &[]).unwrap().shape_ids, reserved);
    world.rollback(mark).unwrap();
    assert!(world.snapshot(&receipt.shape_id).is_err());
    let (_, _, replacement) = world
        .create_operation_with_extrusion_receipt(operation, named("solid"))
        .unwrap();
    assert_ne!(receipt.shape_id, replacement.shape_id);
}

#[test]
fn extrusion_receipt_records_as_declared_traversal() {
    let mut world = graph();
    world
        .create_primitive(
            Primitive::Rectangle {
                width: 4.0,
                breadth: 3.0,
            },
            named("outer"),
        )
        .unwrap();
    let (_, _, receipt) = world
        .create_operation_with_extrusion_receipt(
            CreatingOperation::Extrude {
                profile: "outer".into(),
                holes: Vec::new(),
                distance: 2.0,
            },
            named("solid"),
        )
        .unwrap();
    let ExtrusionSides::Declared { direction, faces } = &receipt.rings[0].sides else {
        panic!("rectangle should have declared side faces");
    };
    assert_eq!(*direction, ExtrusionRingDirection::AsDeclared);
    assert_eq!(faces.len(), 4);
}
