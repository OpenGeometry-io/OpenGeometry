use opengeometry::math::Point3;
use opengeometry::primitives::{CornerId, FaceId, PolyhedronShape};
use opengeometry::tessellation::tessellate;
use opengeometry::world_graph::{EditScope, ErrorCode, ModifyingOperation, Primitive, WorldGraph};
use opengeometry_test_support::volume;
use opengeometry_test_support::world_graph::{graph, named};

pub(super) const HEIGHT: f64 = 3.0;

fn square(low: f64, high: f64, y: f64) -> [Point3; 4] {
    [[low, high], [high, high], [high, low], [low, low]].map(|[x, z]| [x, y, z])
}

fn walls(first: u32, inward: bool) -> Vec<Vec<u32>> {
    (0..4)
        .map(|side| {
            let next = (side + 1) % 4;
            let mut wall = vec![side, next, next + 4, side + 4];
            if inward {
                wall.reverse();
            }
            wall.into_iter().map(|corner| corner + first).collect()
        })
        .collect()
}

pub(super) fn block(low: f64, high: f64, bottom: f64, top: f64) -> PolyhedronShape {
    let points = [square(low, high, bottom), square(low, high, top)].concat();
    let caps = vec![vec![3, 2, 1, 0], vec![4, 5, 6, 7]];
    PolyhedronShape::new(points, [caps, walls(0, false)].concat())
}

pub(super) fn courtyard() -> PolyhedronShape {
    let mut shape = block(0.0, 4.0, 0.0, HEIGHT);
    shape.points.extend(square(1.0, 3.0, 0.0));
    shape.points.extend(square(1.0, 3.0, HEIGHT));
    shape.faces.extend(walls(8, true));
    let mut shape = PolyhedronShape::new(shape.points, shape.faces);
    shape.holes[0] = vec![vec![8, 9, 10, 11]];
    shape.holes[1] = vec![vec![15, 14, 13, 12]];
    shape
}

pub(super) fn pocketed() -> PolyhedronShape {
    let mut shape = courtyard();
    for point in &mut shape.points[8..12] {
        point[1] = 2.0;
    }
    shape.holes[0].clear();
    let mut faces = shape.faces.clone();
    faces.push(vec![8, 9, 10, 11]);
    PolyhedronShape {
        holes: [shape.holes, vec![Vec::new()]].concat(),
        ..PolyhedronShape::new(shape.points, faces)
    }
}

fn world_with(shape: PolyhedronShape) -> WorldGraph {
    let mut world = graph();
    world
        .create_primitive(Primitive::Polyhedron(shape), named("mass"))
        .unwrap();
    world
}

fn hole_counts(world: &WorldGraph) -> Vec<(String, usize)> {
    let body = world.brep("mass").unwrap();
    body.topology
        .faces
        .iter()
        .map(|face| {
            let saved = serde_json::to_value(face).unwrap();
            let holes = saved["trim"]["holes"].as_array().unwrap().len();
            (saved["key"].as_str().unwrap().to_owned(), holes)
        })
        .collect()
}

fn measured(world: &WorldGraph, expected: f64) {
    let body = world.brep("mass").unwrap();
    body.validate().unwrap();
    let size = volume::estimate(&body, 0.001);
    assert!(
        (size.value - expected).abs() <= 1e-12 * expected,
        "{} versus {expected}",
        size.value
    );
}

fn refusal(shape: PolyhedronShape) -> String {
    let mut world = graph();
    let error = world
        .create_primitive(Primitive::Polyhedron(shape), named("mass"))
        .unwrap_err();
    assert_eq!(world.node_count(), 0);
    assert_eq!(error.error_code(), ErrorCode::InvalidParameter);
    error.message()
}

fn refusal_after(change: impl FnOnce(&mut PolyhedronShape)) -> String {
    let mut shape = courtyard();
    change(&mut shape);
    refusal(shape)
}

#[test]
fn a_box_with_a_courtyard_measures_the_box_minus_the_courtyard() {
    let world = world_with(courtyard());
    measured(&world, 4.0 * 4.0 * HEIGHT - 2.0 * 2.0 * HEIGHT);
    let body = world.brep("mass").unwrap();
    let topology = &body.topology;
    assert_eq!([topology.vertices.len(), topology.edges.len()], [16, 24]);
    let holed = hole_counts(&world)
        .into_iter()
        .filter(|(_, holes)| *holes == 1)
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    assert_eq!(holed, ["face-0", "face-1"]);
}

#[test]
fn a_box_with_a_pocket_measures_the_box_minus_the_pocket() {
    let world = world_with(pocketed());
    measured(&world, 44.0);
    assert_eq!(world.brep("mass").unwrap().topology.faces.len(), 11);
}

#[test]
fn a_courtyard_box_tessellates_each_face_to_its_area_outside_the_hole() {
    let world = world_with(courtyard());
    let body = world.brep("mass").unwrap();
    let mesh = tessellate(&body, 0.01, 10_000).unwrap();
    let mut areas = [0.0; 10];
    for (corners, &face) in mesh.indices.chunks_exact(3).zip(&mesh.triangle_face_ids) {
        let [a, b, c]: [Point3; 3] = std::array::from_fn(|corner| {
            let at = corners[corner] as usize * 3;
            std::array::from_fn(|axis| mesh.positions[at + axis])
        });
        let [ab, ac]: [Point3; 2] =
            [b, c].map(|point| std::array::from_fn(|axis| point[axis] - a[axis]));
        let area = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        areas[face as usize] += area[0].hypot(area[1]).hypot(area[2]) / 2.0;
    }
    let expected = [12.0, 12.0, 12.0, 12.0, 12.0, 12.0, 6.0, 6.0, 6.0, 6.0];
    for (area, expected) in areas.iter().zip(expected) {
        assert!((area - expected).abs() <= 1e-12, "{areas:?}");
    }
}

#[test]
fn a_courtyard_box_unites_with_a_box() {
    let mut world = world_with(courtyard());
    world
        .create_primitive(
            Primitive::Polyhedron(block(0.25, 0.75, 2.0, 4.0)),
            named("block"),
        )
        .unwrap();
    world
        .operate(
            "mass",
            ModifyingOperation::Union,
            &["block".into()],
            EditScope::Node,
        )
        .unwrap();
    measured(&world, 36.25);
}

#[test]
fn face_and_corner_ids_stay_on_their_faces_when_faces_with_holes_are_reordered() {
    let mut shape = courtyard();
    shape.face_ids = (0..10).map(|face| FaceId(40 + face)).collect();
    shape.corner_ids = (0..16).map(|corner| CornerId(90 + corner)).collect();
    shape.faces.rotate_left(1);
    shape.holes.rotate_left(1);
    shape.face_ids.rotate_left(1);
    let world = world_with(shape.clone());
    let counts = hole_counts(&world);
    assert_eq!(counts[0], ("face-41".into(), 1));
    assert_eq!(counts[9], ("face-40".into(), 1));
    assert!(counts[1..9].iter().all(|(_, holes)| *holes == 0));
    let stored = world.shape("mass").unwrap().polyhedron.as_deref();
    assert_eq!(stored, Some(&shape));
}

#[test]
fn holes_survive_a_json_round_trip() {
    let json = serde_json::to_value(Primitive::Polyhedron(courtyard())).unwrap();
    let mut holes = vec![serde_json::json!([]); 10];
    holes[0] = serde_json::json!([[8, 9, 10, 11]]);
    holes[1] = serde_json::json!([[15, 14, 13, 12]]);
    assert_eq!(json["holes"], serde_json::Value::Array(holes));
    let Primitive::Polyhedron(read) = serde_json::from_value(json).unwrap() else {
        panic!("not a polyhedron");
    };
    assert_eq!(read, courtyard());
}

#[test]
fn a_saved_polyhedron_without_holes_reads_and_saves_without_them() {
    let shape = block(0.0, 4.0, 0.0, HEIGHT);
    let json = serde_json::to_value(&shape).unwrap();
    assert_eq!(json.get("holes"), None);
    let read = serde_json::from_value::<PolyhedronShape>(json).unwrap();
    assert_eq!(read, shape);
    assert_eq!(read.holes, vec![Vec::<Vec<u32>>::new(); 6]);
}

#[test]
fn a_hole_that_is_not_one_clear_ring_inside_its_face_is_refused() {
    assert_eq!(
        refusal_after(|shape| shape.holes[1][0].reverse()),
        "hole 0 of face 1 winds the same way as its outline"
    );
    assert_eq!(
        refusal_after(|shape| {
            for point in &mut shape.points[8..] {
                point[0] += 10.0;
            }
        }),
        "hole 0 of face 0 is not inside its outline"
    );
    assert_eq!(
        refusal_after(|shape| {
            for corner in [8, 11, 12, 15] {
                shape.points[corner][0] = 0.0;
            }
        }),
        "hole 0 of face 0 is not inside its outline"
    );
    assert_eq!(
        refusal_after(|shape| shape.points[13][1] = 2.5),
        "point 13 is off the plane of face 1"
    );
    assert_eq!(
        refusal_after(|shape| shape.holes[1][0].truncate(2)),
        "face 1 has a hole with fewer than three points"
    );
    assert_eq!(
        refusal_after(|shape| shape.holes[1][0][0] = 5),
        "face 1 uses point 5 twice"
    );
}

#[test]
fn holes_of_one_face_that_overlap_or_nest_are_refused() {
    for [low, high] in [[1.5, 2.5], [2.0, 3.5], [0.5, 3.5]] {
        let mut shape = courtyard();
        shape.points.extend(square(low, high, 0.0));
        shape.points.extend(square(low, high, HEIGHT));
        shape.faces.extend(walls(16, true));
        shape.holes[0].push(vec![16, 17, 18, 19]);
        shape.holes[1].push(vec![23, 22, 21, 20]);
        shape.holes.extend(vec![Vec::new(); 4]);
        let shape = PolyhedronShape {
            holes: shape.holes,
            ..PolyhedronShape::new(shape.points, shape.faces)
        };
        assert_eq!(refusal(shape), "hole 1 of face 0 meets another hole");
    }
}

#[test]
fn a_hole_list_that_does_not_name_each_face_is_refused() {
    assert_eq!(
        refusal_after(|shape| {
            shape.holes.pop();
        }),
        "polyhedron has 10 faces but 9 hole lists"
    );
}
