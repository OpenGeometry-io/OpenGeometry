use super::support::{box_primitive, copy_named, near_within};
use opengeometry::brep::SurfaceGeometry;
use opengeometry::math::Point3;
use opengeometry::primitives::{CornerId, FaceId, PolyhedronShape};
use opengeometry::world_graph::{
    CreatingOperation, EditScope, ErrorCode, MirrorPlane, ModifyingOperation, Primitive, WorldGraph,
};
use opengeometry_test_support::volume;
use opengeometry_test_support::world_graph::{graph, named};

fn block(top: f64) -> PolyhedronShape {
    PolyhedronShape {
        points: vec![
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [4.0, 4.0, 0.0],
            [0.0, 4.0, 0.0],
            [0.0, 0.0, top],
            [4.0, 0.0, top],
            [4.0, 4.0, top],
            [0.0, 4.0, top],
        ],
        faces: vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ],
        holes: vec![Vec::new(); 6],
        face_ids: [10, 11, 12, 13, 14, 15].map(FaceId).to_vec(),
        corner_ids: [20, 21, 22, 23, 24, 25, 26, 27].map(CornerId).to_vec(),
    }
}

fn world_with_block() -> WorldGraph {
    let mut world = graph();
    world
        .create_primitive(Primitive::Polyhedron(block(3.0)), named("block"))
        .unwrap();
    world
}

fn stored<'world>(world: &'world WorldGraph, og_id: &str) -> Option<&'world PolyhedronShape> {
    world.shape(og_id).unwrap().polyhedron.as_deref()
}

fn assert_cleared(change: impl FnOnce(&mut WorldGraph)) {
    let mut world = world_with_block();
    let mark = world.mark().unwrap();
    change(&mut world);
    assert_eq!(world.shape("block").unwrap().revision, 1);
    assert_eq!(stored(&world, "block"), None);
    world.rollback(mark).unwrap();
    assert_eq!(stored(&world, "block"), Some(&block(3.0)));
}

fn corner_positions(world: &WorldGraph) -> Vec<Point3> {
    let body = world.brep("block").unwrap();
    let vertices = body.topology.vertices.iter();
    vertices.map(|vertex| vertex.position).collect()
}

fn named_planes(world: &WorldGraph) -> Vec<(String, [f64; 4])> {
    let body = world.brep("block").unwrap();
    body.topology
        .faces
        .iter()
        .map(|face| {
            let SurfaceGeometry::Plane { frame } = &body.geometry.surfaces[face.surface as usize]
            else {
                panic!("face {} is not planar", face.id);
            };
            let [x, y, z] = frame.z;
            let offset = (0..3).map(|axis| frame.z[axis] * frame.origin[axis]).sum();
            let saved = serde_json::to_value(face).unwrap();
            (saved["key"].as_str().unwrap().to_owned(), [x, y, z, offset])
        })
        .collect()
}

#[test]
fn a_created_polyhedron_keeps_its_shape_and_other_primitives_have_none() {
    let mut world = world_with_block();
    world
        .create_primitive(box_primitive(), named("box"))
        .unwrap();
    assert_eq!(stored(&world, "block"), Some(&block(3.0)));
    assert_eq!(stored(&world, "box"), None);
}

#[test]
fn a_rebuild_replaces_the_stored_shape_and_a_refused_rebuild_keeps_it() {
    let mut world = world_with_block();
    world
        .rebuild_primitive("block", Primitive::Polyhedron(block(5.0)), EditScope::Node)
        .unwrap();
    assert_eq!(stored(&world, "block"), Some(&block(5.0)));
    let error = world
        .rebuild_primitive("block", Primitive::Polyhedron(block(-5.0)), EditScope::Node)
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::InvalidTopology);
    assert_eq!(stored(&world, "block"), Some(&block(5.0)));
}

#[test]
fn copies_of_a_polyhedron_keep_its_shape_after_the_original_changes() {
    let mut world = world_with_block();
    world.duplicate("block", copy_named("duplicate")).unwrap();
    world.instance("block", copy_named("instance")).unwrap();
    assert_eq!(stored(&world, "instance"), Some(&block(3.0)));
    world.make_unique("instance").unwrap().unwrap();
    world
        .rebuild_primitive("block", Primitive::Polyhedron(block(5.0)), EditScope::Node)
        .unwrap();
    assert_eq!(stored(&world, "duplicate"), Some(&block(3.0)));
    assert_eq!(stored(&world, "instance"), Some(&block(3.0)));
}

#[test]
fn a_mirrored_polyhedron_rebuilds_from_its_stored_shape_with_each_id_on_its_face() {
    let mut world = world_with_block();
    let plane = MirrorPlane {
        origin: [1.0, 2.0, 0.5],
        normal: [1.0, 2.0, 3.0],
    };
    world.mirror("block", plane, EditScope::Node).unwrap();
    let mirrored = stored(&world, "block").unwrap().clone();
    assert_eq!(mirrored.face_ids, block(3.0).face_ids);
    assert_eq!(mirrored.corner_ids, block(3.0).corner_ids);
    let corners = corner_positions(&world);
    let planes = named_planes(&world);
    world
        .rebuild_primitive("block", Primitive::Polyhedron(mirrored), EditScope::Node)
        .unwrap();
    assert_eq!(corner_positions(&world), corners);
    for (rebuilt, before) in named_planes(&world).iter().zip(&planes) {
        assert_eq!(rebuilt.0, before.0);
        near_within(&rebuilt.1, &before.1, 1e-12);
    }
    assert_eq!(named_planes(&world).len(), planes.len());
    let size = volume::estimate(&world.brep("block").unwrap(), 0.001);
    assert!((size.value - 48.0).abs() <= size.error_bound);
}

#[test]
fn a_mirrored_polyhedron_with_a_hole_rebuilds_from_its_stored_shape() {
    let mut shape = block(3.0);
    for height in [0.0, 3.0] {
        shape
            .points
            .extend([[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]].map(|[x, y]| [x, y, height]));
    }
    shape.faces.extend([
        vec![9, 8, 12, 13],
        vec![10, 9, 13, 14],
        vec![11, 10, 14, 15],
        vec![8, 11, 15, 12],
    ]);
    let mut shape = PolyhedronShape::new(shape.points, shape.faces);
    shape.holes[0].push(vec![8, 9, 10, 11]);
    shape.holes[1].push(vec![15, 14, 13, 12]);
    let mut world = graph();
    world
        .create_primitive(Primitive::Polyhedron(shape), named("block"))
        .unwrap();
    let plane = MirrorPlane {
        origin: [1.0, 2.0, 0.5],
        normal: [1.0, 2.0, 3.0],
    };
    world.mirror("block", plane, EditScope::Node).unwrap();
    let mirrored = stored(&world, "block").unwrap().clone();
    let planes = named_planes(&world);
    world
        .rebuild_primitive("block", Primitive::Polyhedron(mirrored), EditScope::Node)
        .unwrap();
    for (rebuilt, before) in named_planes(&world).iter().zip(&planes) {
        assert_eq!(rebuilt.0, before.0);
        near_within(&rebuilt.1, &before.1, 1e-12);
    }
    let size = volume::estimate(&world.brep("block").unwrap(), 0.001);
    assert!((size.value - 36.0).abs() <= size.error_bound);
}

#[test]
fn a_rebuild_to_another_primitive_clears_the_stored_shape() {
    assert_cleared(|world| {
        world
            .rebuild_primitive("block", box_primitive(), EditScope::Node)
            .unwrap();
    });
}

#[test]
fn a_boolean_clears_the_stored_shape() {
    assert_cleared(|world| {
        world
            .create_primitive(box_primitive(), named("tool"))
            .unwrap();
        world
            .operate(
                "block",
                ModifyingOperation::Subtract,
                &["tool".into()],
                EditScope::Node,
            )
            .unwrap();
    });
}

#[test]
fn a_rebuild_as_an_extrusion_clears_the_stored_shape() {
    assert_cleared(|world| {
        world
            .create_primitive(
                Primitive::Rectangle {
                    width: 2.0,
                    breadth: 2.0,
                },
                named("profile"),
            )
            .unwrap();
        let extrusion = CreatingOperation::Extrude {
            profile: "profile".into(),
            holes: Vec::new(),
            distance: 2.0,
        };
        world
            .rebuild_operation("block", extrusion, EditScope::Node)
            .unwrap();
    });
}
