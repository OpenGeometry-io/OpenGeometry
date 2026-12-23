use opengeometry::brep::Accuracy;
use opengeometry::math::Point3;
use opengeometry::primitives::{polyhedron, FaceId, PolyhedronShape};
use opengeometry::world_graph::{
    EditScope, ErrorCode, ErrorDetails, GraphError, Primitive, WorldGraph,
};
use opengeometry_test_support::volume;
use opengeometry_test_support::world_graph::{graph, named};
use std::sync::Arc;
use std::time::{Duration, Instant};

const BOX_FACES: [&[u32]; 6] = [
    &[0, 3, 2, 1],
    &[4, 5, 6, 7],
    &[0, 1, 5, 4],
    &[1, 2, 6, 5],
    &[2, 3, 7, 6],
    &[3, 0, 4, 7],
];

const CORNER_FOLDED_FACES: [&[u32]; 9] = [
    &[0, 3, 2, 1],
    &[4, 5, 7],
    &[5, 6, 7],
    &[0, 1, 5, 4],
    &[1, 2, 5],
    &[2, 6, 5],
    &[2, 3, 7],
    &[2, 7, 6],
    &[3, 0, 4, 7],
];

const RIDGE_FACES: [&[u32]; 7] = [
    &[0, 3, 2, 1],
    &[4, 5, 9, 8],
    &[8, 9, 6, 7],
    &[0, 1, 5, 4],
    &[1, 2, 6, 9, 5],
    &[2, 3, 7, 6],
    &[3, 0, 4, 8, 7],
];

const STEP_FACES: [&[u32]; 8] = [
    &[0, 3, 2, 1],
    &[4, 5, 9, 8],
    &[8, 9, 11, 10],
    &[10, 11, 6, 7],
    &[0, 1, 5, 4],
    &[1, 2, 6, 11, 9, 5],
    &[2, 3, 7, 6],
    &[3, 0, 4, 8, 10, 7],
];

const COURTYARD_CUT_FACES: [&[u32]; 12] = [
    &[0, 3, 2, 10, 11, 8],
    &[2, 1, 0, 8, 9, 10],
    &[4, 5, 6, 14, 13, 12],
    &[6, 7, 4, 12, 15, 14],
    &[0, 1, 5, 4],
    &[1, 2, 6, 5],
    &[2, 3, 7, 6],
    &[3, 0, 4, 7],
    &[9, 8, 12, 13],
    &[10, 9, 13, 14],
    &[11, 10, 14, 15],
    &[8, 11, 15, 12],
];

fn square(low: f64, high: f64, height: f64) -> [Point3; 4] {
    [[low, low], [high, low], [high, high], [low, high]].map(|[x, depth]| [x, height, -depth])
}

fn box_points() -> Vec<Point3> {
    [square(0.0, 4.0, 0.0), square(0.0, 4.0, 3.0)].concat()
}

fn shape(points: Vec<Point3>, faces: &[&[u32]]) -> PolyhedronShape {
    PolyhedronShape::new(points, faces.iter().map(|ring| ring.to_vec()).collect())
}

fn with_corner_at(corner: Point3) -> PolyhedronShape {
    let mut points = box_points();
    points[6] = corner;
    shape(points, &CORNER_FOLDED_FACES)
}

fn ridged(ridge: f64) -> PolyhedronShape {
    let mut points = box_points();
    points.extend([[0.0, ridge, -2.0], [4.0, ridge, -2.0]]);
    shape(points, &RIDGE_FACES)
}

fn stepped() -> PolyhedronShape {
    let mut points = box_points();
    points[6][1] = 4.0;
    points[7][1] = 4.0;
    points.extend([
        [0.0, 3.0, -2.0],
        [4.0, 3.0, -2.0],
        [0.0, 4.0, -2.0],
        [4.0, 4.0, -2.0],
    ]);
    shape(points, &STEP_FACES)
}

fn courtyard_points() -> Vec<Point3> {
    [
        box_points(),
        square(1.0, 3.0, 0.0).to_vec(),
        square(1.0, 3.0, 3.0).to_vec(),
    ]
    .concat()
}

fn courtyard() -> PolyhedronShape {
    let faces = [&BOX_FACES[..], &COURTYARD_CUT_FACES[8..]].concat();
    let mut shape = shape(courtyard_points(), &faces);
    shape.holes[0] = vec![vec![8, 9, 10, 11]];
    shape.holes[1] = vec![vec![15, 14, 13, 12]];
    shape
}

fn with_pocket_floor_at(height: f64) -> PolyhedronShape {
    let faces = [
        &BOX_FACES[..],
        &COURTYARD_CUT_FACES[8..],
        &[&[8, 9, 10, 11]],
    ]
    .concat();
    let mut points = courtyard_points();
    for point in &mut points[8..12] {
        point[1] = height;
    }
    let mut shape = shape(points, &faces);
    shape.holes[1] = vec![vec![15, 14, 13, 12]];
    shape
}

fn prism(sides: u32) -> PolyhedronShape {
    let points = [0.0, 30.0]
        .iter()
        .flat_map(|&height| {
            (0..sides).map(move |step| {
                let angle = std::f64::consts::TAU * f64::from(step) / f64::from(sides);
                [20.0 * angle.cos(), height, -20.0 * angle.sin()]
            })
        })
        .collect();
    let mut faces = vec![
        (0..sides).rev().collect::<Vec<_>>(),
        (sides..2 * sides).collect(),
    ];
    faces.extend((0..sides).map(|side| {
        let next = (side + 1) % sides;
        vec![side, next, sides + next, sides + side]
    }));
    PolyhedronShape::new(points, faces)
}

fn prisms(outlines: &[(&[[f64; 2]], [f64; 2])]) -> PolyhedronShape {
    let mut points = Vec::new();
    let mut faces = Vec::new();
    for &(outline, heights) in outlines {
        let first = points.len() as u32;
        let count = outline.len() as u32;
        for height in heights {
            points.extend(outline.iter().map(|&[x, depth]| [x, height, -depth]));
        }
        faces.push((first..first + count).rev().collect::<Vec<_>>());
        faces.push((first + count..first + 2 * count).collect());
        faces.extend((0..count).map(|side| {
            let next = (side + 1) % count;
            [side, next, count + next, count + side]
                .map(|corner| first + corner)
                .to_vec()
        }));
    }
    PolyhedronShape::new(points, faces)
}

fn two_towers_on_a_podium(angle: f64, gap: f64) -> PolyhedronShape {
    let (sin, cos) = angle.sin_cos();
    let turned = |outline: &[[f64; 2]]| {
        let turn = |&[x, depth]: &[f64; 2]| [x * cos - depth * sin, x * sin + depth * cos];
        outline.iter().map(turn).collect::<Vec<_>>()
    };
    let podium = turned(&[[-1.0, -1.0], [10.0, -1.0], [10.0, 9.0], [-1.0, 9.0]]);
    let cut_ell = turned(&[
        [-0.5, 0.7],
        [0.0, 0.0],
        [4.0, 0.0],
        [4.0, 4.0],
        [9.0, 4.0],
        [9.0, 8.0],
        [0.0, 8.0],
    ]);
    let block = turned(&[[4.0 + gap, 0.0], [8.0, 0.0], [8.0, 3.0], [4.0 + gap, 3.0]]);
    let mut shape = prisms(&[
        (&podium, [0.0, 1.0]),
        (&cut_ell, [1.0, 5.0]),
        (&block, [1.0, 5.0]),
    ]);
    let feet = [shape.faces.remove(6), shape.faces.remove(14)];
    let mut standing = PolyhedronShape::new(shape.points, shape.faces);
    standing.holes[1] = feet.to_vec();
    standing
}

fn placed(mut shape: PolyhedronShape, scale: f64, offset: f64) -> PolyhedronShape {
    for point in &mut shape.points {
        *point = point.map(|value| value * scale + offset);
    }
    shape
}

fn created(shape: PolyhedronShape) -> Result<WorldGraph, GraphError> {
    let mut world = graph();
    world.create_primitive(Primitive::Polyhedron(shape), named("mass"))?;
    Ok(world)
}

fn crossing_faces(shape: PolyhedronShape) -> [u64; 2] {
    let error = created(shape).err().unwrap();
    assert_eq!(error.error_code(), ErrorCode::SelfIntersection);
    let ErrorDetails::SelfIntersection { faces } = error.details() else {
        panic!("{:?}", error.details());
    };
    faces
}

#[test]
fn a_corner_pushed_through_the_floor_is_refused_with_the_two_faces_that_cross() {
    let mut pushed = with_corner_at([1.0, -1.0, -1.0]);
    assert_eq!(crossing_faces(pushed.clone()), [0, 2]);
    pushed.face_ids = (0..9).map(|face| FaceId(100 + face)).collect();
    assert_eq!(crossing_faces(pushed), [100, 102]);
}

#[test]
fn a_refusal_names_the_lower_face_id_first() {
    let mut pushed = with_corner_at([1.0, -1.0, -1.0]);
    pushed.face_ids = (0..9).rev().map(FaceId).collect();
    assert_eq!(crossing_faces(pushed), [6, 8]);
}

#[test]
fn a_crossing_is_refused_far_from_the_origin_and_at_one_millimetre() {
    let pushed = || with_corner_at([1.0, -1.0, -1.0]);
    assert_eq!(crossing_faces(placed(pushed(), 1.0, 500_000.0)), [0, 2]);
    assert_eq!(crossing_faces(placed(pushed(), 0.00025, 0.0)), [0, 2]);
}

#[test]
fn towers_of_one_height_with_front_edges_on_one_line_build() {
    let world = created(two_towers_on_a_podium(798.0 * 0.000157, 0.1)).unwrap();
    let size = volume::estimate(&world.brep("mass").unwrap(), 0.001);
    let expected = 110.0 + 4.0 * (54.0 + 3.0 * 3.9);
    assert!((size.value - expected).abs() <= size.error_bound.max(1e-9));
}

#[test]
fn a_bow_tie_face_and_two_separate_prisms_are_refused_by_the_earlier_checks() {
    let bow_tie: &[[f64; 2]] = &[[0.0, 0.0], [4.0, 4.0], [4.0, 0.0], [0.0, 3.0]];
    let square: &[[f64; 2]] = &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let beside: &[[f64; 2]] = &[[2.0, 0.0], [3.0, 0.0], [3.0, 1.0], [2.0, 1.0]];
    for (shape, code, message) in [
        (
            prisms(&[(bow_tie, [0.0, 1.0])]),
            ErrorCode::InvalidParameter,
            "face 0 self-intersects",
        ),
        (
            prisms(&[(square, [0.0, 1.0]), (beside, [0.0, 1.0])]),
            ErrorCode::InvalidTopology,
            "the faces form more than one shell",
        ),
    ] {
        let error = created(shape).err().unwrap();
        assert_eq!(error.error_code(), code);
        assert!(error.message().contains(message), "{}", error.message());
    }
}

#[test]
fn a_corner_that_only_touches_the_floor_is_refused() {
    assert_eq!(crossing_faces(with_corner_at([1.0, 0.0, -1.0])), [0, 5]);
    assert!(created(with_corner_at([1.0, 1e-6, -1.0])).is_ok());
}

#[test]
fn a_refused_crossing_rebuild_keeps_the_body_the_shape_and_the_revision() {
    let mut world = created(shape(box_points(), &BOX_FACES)).unwrap();
    let revision = world.revision();
    let before = world.shape("mass").unwrap().clone();
    let pushed = Primitive::Polyhedron(with_corner_at([1.0, -1.0, -1.0]));
    let error = world
        .rebuild_primitive("mass", pushed, EditScope::Node)
        .unwrap_err();
    assert_eq!(error.error_code(), ErrorCode::SelfIntersection);
    let after = world.shape("mass").unwrap();
    assert!(Arc::ptr_eq(&before.brep, &after.brep));
    assert_eq!(before.polyhedron, after.polyhedron);
    assert_eq!(world.revision(), revision);
    let size = volume::estimate(&after.brep, 0.001);
    assert!((size.value - 48.0).abs() <= size.error_bound.max(1e-9));
}

#[test]
fn every_valid_edited_solid_still_builds() {
    for (name, shape, expected) in [
        ("box", shape(box_points(), &BOX_FACES), 48.0),
        ("gable", ridged(5.0), 64.0),
        ("flat split", ridged(3.0), 48.0),
        ("step", stepped(), 56.0),
        ("chamfer", with_corner_at([3.5, 2.5, -3.5]), 134.0 / 3.0),
        (
            "cut courtyard",
            shape(courtyard_points(), &COURTYARD_CUT_FACES),
            36.0,
        ),
        ("courtyard", courtyard(), 36.0),
        ("pocket", with_pocket_floor_at(2.0), 44.0),
    ] {
        let world = created(shape).unwrap_or_else(|error| panic!("{name}: {error}"));
        let size = volume::estimate(&world.brep("mass").unwrap(), 0.001);
        assert!(
            (size.value - expected).abs() <= size.error_bound.max(1e-9),
            "{name}: {}",
            size.value
        );
    }
}

#[test]
fn a_pocket_pushed_to_or_through_the_floor_is_refused() {
    assert_eq!(crossing_faces(with_pocket_floor_at(-1.0)), [0, 6]);
    assert_eq!(crossing_faces(with_pocket_floor_at(0.0)), [0, 6]);
}

#[test]
fn a_hole_that_crosses_its_outline_is_refused_before_the_crossing_check() {
    let mut shape = courtyard();
    for corner in [9, 10, 13, 14] {
        shape.points[corner][0] = 5.0;
    }
    let error = created(shape).err().unwrap();
    assert_eq!(error.error_code(), ErrorCode::InvalidParameter);
    assert_eq!(
        error.message(),
        "hole 0 of face 0 is not inside its outline"
    );
}

#[test]
fn two_hundred_faces_build_well_inside_a_loose_time_bound() {
    let PolyhedronShape { points, faces, .. } = prism(198);
    assert_eq!(faces.len(), 200);
    let start = Instant::now();
    polyhedron("prism".into(), &points, &faces, Accuracy::STANDARD).unwrap();
    assert!(start.elapsed() < Duration::from_secs(5));
}
