use super::polyhedron_holes::{block, courtyard, pocketed, HEIGHT};
use opengeometry::brep::{Accuracy, GeometryError};
use opengeometry::math::Point3;
use opengeometry::primitives::{reshape, CornerId, EditReport, FaceId, PolyhedronShape};
use opengeometry_test_support::volume;

pub(super) fn solid_box() -> PolyhedronShape {
    block(0.0, 4.0, 0.0, HEIGHT)
}

pub(super) fn gable(ridge: f64) -> PolyhedronShape {
    let mut points = solid_box().points;
    points.extend([[0.0, ridge, 2.0], [4.0, ridge, 2.0]]);
    let faces: [&[u32]; 7] = [
        &[0, 3, 2, 1],
        &[4, 5, 9, 8],
        &[8, 9, 6, 7],
        &[0, 1, 5, 4],
        &[1, 2, 6, 9, 5],
        &[2, 3, 7, 6],
        &[3, 0, 4, 8, 7],
    ];
    PolyhedronShape::new(points, faces.map(<[u32]>::to_vec).to_vec())
}

pub(super) fn prism(outline: &[[f64; 2]]) -> PolyhedronShape {
    let count = outline.len() as u32;
    let points = [0.0, HEIGHT]
        .iter()
        .flat_map(|&y| outline.iter().map(move |&[x, z]| [x, y, z]))
        .collect();
    let mut faces = vec![(0..count).rev().collect(), (count..2 * count).collect()];
    faces.extend((0..count).map(|side| {
        let next = (side + 1) % count;
        vec![side, next, count + next, count + side]
    }));
    PolyhedronShape::new(points, faces)
}

pub(super) fn l_prism() -> PolyhedronShape {
    prism(&[
        [0.0, 4.0],
        [4.0, 4.0],
        [4.0, 2.0],
        [2.0, 2.0],
        [2.0, 0.0],
        [0.0, 0.0],
    ])
}

pub(super) fn u_prism() -> PolyhedronShape {
    prism(&[
        [0.0, 4.0],
        [6.0, 4.0],
        [6.0, 0.0],
        [4.0, 0.0],
        [4.0, 2.0],
        [2.0, 2.0],
        [2.0, 0.0],
        [0.0, 0.0],
    ])
}

pub(super) fn placed(
    shape: &PolyhedronShape,
    moves: &[(usize, Point3)],
) -> (PolyhedronShape, EditReport) {
    let mut points = shape.points.clone();
    for &(corner, point) in moves {
        points[corner] = point;
    }
    reshape(shape, points, Accuracy::STANDARD).unwrap()
}

pub(super) fn size(shape: &PolyhedronShape) -> f64 {
    let body = shape.solid("mass".into(), Accuracy::STANDARD).unwrap();
    body.validate().unwrap();
    volume::estimate(&body, 0.001).value
}

pub(super) fn assert_size(shape: &PolyhedronShape, expected: f64) {
    let size = size(shape);
    assert!((size - expected).abs() <= 1e-9, "{size} versus {expected}");
}

fn turned(ring: &[u32]) -> Vec<u32> {
    let first = (0..ring.len()).min_by_key(|&at| ring[at]).unwrap();
    [&ring[first..], &ring[..first]].concat()
}

pub(super) fn assert_same_shape(shape: &PolyhedronShape, expected: &PolyhedronShape) {
    let [shape, expected] = [shape, expected].map(|shape| {
        let mut shape = shape.clone();
        let holes = shape.holes.iter_mut().flatten();
        for ring in shape.faces.iter_mut().chain(holes) {
            *ring = turned(ring);
        }
        shape
    });
    assert_eq!(shape, expected);
}

fn plan_area_at(shape: &PolyhedronShape, corner: u32) -> f64 {
    let plan = |ring: &Vec<u32>| {
        ring.iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(&from, &to)| {
                let [from, to] = [from, to].map(|at| shape.points[at as usize]);
                (from[2] * to[0] - from[0] * to[2]) / 2.0
            })
            .sum::<f64>()
    };
    let at_corner = shape.faces.iter().filter(|ring| ring.contains(&corner));
    at_corner.map(|ring| plan(ring).abs()).sum()
}

fn raised(shape: &PolyhedronShape, corner: usize) -> PolyhedronShape {
    let mut point = shape.points[corner];
    point[1] += 0.5;
    let (raised, _) = placed(shape, &[(corner, point)]);
    let lifted = plan_area_at(&raised, corner as u32) * 0.5 / 3.0;
    assert_size(&raised, size(shape) + lifted);
    raised
}

#[test]
fn a_moved_corner_folds_each_bent_quad_along_the_diagonal_that_avoids_it() {
    let (folded, report) = placed(&solid_box(), &[(6, [3.5, 2.5, 0.5])]);
    assert_eq!(folded.faces.len(), 9);
    assert_size(&folded, 134.0 / 3.0);
    for diagonal in [[5, 7], [2, 5], [2, 7]] {
        let sides = folded.faces.iter();
        let sides = sides.filter(|ring| diagonal.iter().all(|corner| ring.contains(corner)));
        assert_eq!(sides.count(), 2);
    }
    assert_eq!(
        report,
        EditReport {
            created: [6, 7, 8].map(FaceId).to_vec(),
            folded: [(1, 6), (3, 7), (4, 8)]
                .map(|(face, new)| (FaceId(face), vec![FaceId(new)]))
                .to_vec(),
            ..EditReport::default()
        }
    );
}

#[test]
fn the_piece_without_the_moved_corner_keeps_the_face_id() {
    let (folded, _) = placed(&solid_box(), &[(6, [3.5, 2.5, 0.5])]);
    for face in 0..6 {
        assert_eq!(folded.face_ids[face], FaceId(face as u64));
        assert!(!folded.faces[face].contains(&6));
    }
    assert_eq!(folded.corner_ids, solid_box().corner_ids);
}

#[test]
fn a_longer_face_loses_one_triangle_and_stays_whole() {
    let (folded, _) = placed(&gable(5.0), &[(6, [3.5, 2.5, 0.5])]);
    assert_eq!(folded.faces.len(), 10);
    assert_eq!(turned(&folded.faces[4]), [1, 2, 9, 5]);
}

#[test]
fn a_raised_inward_corner_folds_only_the_top() {
    let folded = raised(&l_prism(), 9);
    assert!(folded.faces[2..8].iter().all(|ring| ring.len() == 4));
    assert_eq!(folded.faces.len(), 11);
}

#[test]
fn every_corner_of_a_u_shaped_top_can_be_raised() {
    for corner in 8..16 {
        raised(&u_prism(), corner);
    }
}

#[test]
fn every_corner_of_a_top_with_a_hole_can_be_raised() {
    for shape in [courtyard(), pocketed()] {
        for corner in (4..8).chain(12..16) {
            raised(&shape, corner);
        }
    }
}

#[test]
fn a_hole_away_from_the_fold_stays_a_hole() {
    let mut shape = courtyard();
    for corner in [8, 9, 12, 13] {
        shape.points[corner][2] = 1.8;
    }
    for (corner, x) in [(8, 0.5), (9, 1.5), (10, 1.5), (11, 0.5)] {
        shape.points[corner][0] = x;
        shape.points[corner + 4][0] = x;
    }
    let folded = raised(&shape, 5);
    assert_eq!(folded.faces.len(), 11);
    assert_eq!(
        [&folded.holes[1], &folded.holes[10]],
        [&vec![], &shape.holes[1]]
    );
}

#[test]
fn a_moved_edge_that_bends_a_face_folds_at_its_lowest_corner_id() {
    let shape = prism(&[[0.0, 4.0], [4.0, 4.0], [4.0, 0.0], [0.0, 2.0]]);
    let moves = [(6, [4.0, 4.0, 0.0]), (7, [0.0, 4.0, 2.0])];
    let (folded, _) = placed(&shape, &moves);
    assert_eq!(folded.faces.len(), 7);
    let tops = [1, 6].map(|face| turned(&folded.faces[face]));
    assert_eq!(tops, [vec![5, 6, 7], vec![4, 5, 7]]);
    let mut rotated = shape;
    rotated.faces[1].rotate_left(2);
    assert_same_shape(&placed(&rotated, &moves).0, &folded);
}

#[test]
fn a_corner_moved_and_moved_back_gives_the_first_shape() {
    for shape in [
        solid_box(),
        gable(5.0),
        l_prism(),
        u_prism(),
        courtyard(),
        pocketed(),
    ] {
        for corner in 0..shape.points.len() {
            let start = shape.points[corner];
            for step in [[0.25, 0.375, -0.125], [-0.125, -0.25, 0.375]] {
                let there = std::array::from_fn(|axis| start[axis] + step[axis]);
                let (moved, _) = placed(&shape, &[(corner, there)]);
                assert!(size(&moved) > 0.0);
                let (back, _) = placed(&moved, &[(corner, start)]);
                assert_size(&back, size(&shape));
                assert_eq!(back.points, shape.points);
                assert_eq!(back.faces.len(), shape.faces.len());
                assert_same_shape(&back, &shape);
            }
        }
    }
}

#[test]
fn unmoved_points_return_the_same_shape_and_an_empty_report() {
    let (same, report) = placed(&courtyard(), &[]);
    assert_eq!(same, courtyard());
    assert_eq!(report, EditReport::default());
}

#[test]
fn a_reshape_that_cannot_build_is_refused() {
    let shape = solid_box();
    let with_top = |y: f64| {
        let mut points = shape.points.clone();
        for point in &mut points[4..] {
            point[1] = y;
        }
        points
    };
    for points in [
        with_top(0.0),
        with_top(-1.0),
        with_top(f64::NAN),
        shape.points[..7].to_vec(),
    ] {
        assert!(reshape(&shape, points, Accuracy::STANDARD).is_err());
    }
    let mut unknown = shape.clone();
    unknown.faces[1][0] = 40;
    assert!(reshape(&unknown, with_top(4.0), Accuracy::STANDARD).is_err());
}

#[test]
fn new_face_ids_start_after_the_highest_saved_id() {
    let mut shape = solid_box();
    shape.face_ids = [30, 4, 11, 12, 13, 14].map(FaceId).to_vec();
    shape.corner_ids = (50..58).map(CornerId).collect();
    let (folded, report) = placed(&shape, &[(6, [3.5, 2.5, 0.5])]);
    assert_eq!(report.created, [31, 32, 33].map(FaceId));
    assert_eq!(folded.corner_ids, shape.corner_ids);
}

#[test]
fn a_corner_moved_through_the_floor_is_refused_as_a_crossing() {
    let shape = solid_box();
    let mut points = shape.points.clone();
    points[6] = [1.0, -1.0, 3.0];
    let refused = reshape(&shape, points, Accuracy::STANDARD);
    assert!(matches!(
        refused,
        Err(GeometryError::SelfIntersection { .. })
    ));
}
