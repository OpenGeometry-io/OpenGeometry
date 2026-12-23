use super::support::{graph, named};
use crate::primitives::PolyhedronShape;
use crate::world_graph::Primitive;

#[test]
fn rollback_restores_a_stored_shape_that_changed_without_its_body() {
    let points = vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let faces = vec![vec![0, 2, 1], vec![0, 1, 3], vec![0, 3, 2], vec![1, 2, 3]];
    let shape = PolyhedronShape::new(points, faces);
    let mut world = graph();
    world
        .create_primitive(Primitive::Polyhedron(shape.clone()), named("solid"))
        .unwrap();
    let shape_id = world.node("solid").unwrap().shape.clone().unwrap();
    let mark = world.mark().unwrap();
    world
        .mutate(|draft| {
            draft.shapes.get_mut(&shape_id).unwrap().polyhedron = None;
            Ok(())
        })
        .unwrap();
    assert_eq!(world.shape("solid").unwrap().polyhedron, None);
    world.rollback(mark).unwrap();
    let restored = world.shape("solid").unwrap().polyhedron.as_deref();
    assert_eq!(restored, Some(&shape));
}
