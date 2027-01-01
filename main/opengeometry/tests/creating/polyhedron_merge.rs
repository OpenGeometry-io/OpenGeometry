use super::polyhedron_fold::{assert_same_shape, assert_size, gable, placed, prism, solid_box};
use super::polyhedron_holes::{courtyard, pocketed, HEIGHT};
use opengeometry::brep::Accuracy;
use opengeometry::primitives::{
    split_face, CornerId, CornerOrEdgePoint, EditReport, FaceId, PolyhedronShape,
};

fn stepped() -> PolyhedronShape {
    let mut points = solid_box().points;
    for corner in [6, 7] {
        points[corner][1] = 4.0;
    }
    for y in [3.0, 4.0] {
        points.extend([[0.0, y, 2.0], [4.0, y, 2.0]]);
    }
    let faces: [&[u32]; 8] = [
        &[3, 2, 1, 0],
        &[4, 5, 9, 8],
        &[8, 9, 11, 10],
        &[10, 11, 6, 7],
        &[0, 1, 5, 4],
        &[1, 2, 6, 11, 9, 5],
        &[2, 3, 7, 6],
        &[3, 0, 4, 8, 10, 7],
    ];
    PolyhedronShape::new(points, faces.map(<[u32]>::to_vec).to_vec())
}

fn at_height<const COUNT: usize>(
    shape: &PolyhedronShape,
    corners: [usize; COUNT],
    height: f64,
) -> (PolyhedronShape, EditReport) {
    let moves = corners.map(|corner| {
        let [x, _, z] = shape.points[corner];
        (corner, [x, height, z])
    });
    placed(shape, &moves)
}

#[test]
fn a_step_lowered_back_flat_is_the_six_face_box() {
    assert_size(&stepped(), 56.0);
    let (flat, report) = at_height(&stepped(), [6, 7, 10, 11], HEIGHT);
    assert_eq!(flat.points, solid_box().points);
    assert_eq!(flat.corner_ids, solid_box().corner_ids);
    assert_eq!(flat.face_ids, [0, 1, 4, 5, 6, 7].map(FaceId));
    assert_size(&flat, 48.0);
    assert_eq!(
        report,
        EditReport {
            removed: [2, 3].map(FaceId).to_vec(),
            merged: vec![(FaceId(1), FaceId(3))],
            ..EditReport::default()
        }
    );
}

#[test]
fn a_step_lowered_to_a_low_riser_keeps_its_faces() {
    let (low, report) = at_height(&stepped(), [6, 7, 10, 11], HEIGHT + 0.001);
    assert_eq!(low.faces, stepped().faces);
    assert_eq!(report, EditReport::default());
}

#[test]
fn a_flat_split_stays_when_the_edit_leaves_it_flat() {
    let split = gable(HEIGHT);
    let (elsewhere, _) = placed(&split, &[(0, [0.0, -1.0, 4.0])]);
    assert_eq!(elsewhere.faces[1..3], split.faces[1..3]);
    let wider = [1, 2, 5, 6, 9].map(|corner| {
        let [_, y, z] = split.points[corner];
        (corner, [5.0, y, z])
    });
    let (wider, report) = placed(&split, &wider);
    assert_eq!(wider.faces, split.faces);
    assert_eq!(report, EditReport::default());
}

#[test]
fn a_ridge_lowered_flat_merges_the_roof_and_drops_the_ridge_corners() {
    let (flat, report) = at_height(&gable(5.0), [8, 9], HEIGHT);
    assert_eq!(flat.points, solid_box().points);
    assert_eq!(flat.face_ids, [0, 1, 3, 4, 5, 6].map(FaceId));
    assert_eq!(report.merged, [(FaceId(1), FaceId(2))]);
    assert_size(&flat, 48.0);
}

#[test]
fn faces_merge_only_within_the_resolution_of_one_plane() {
    for (rise, faces) in [(1e-9, 6), (1e-7, 7), (1e-5, 7)] {
        let (shape, _) = at_height(&gable(5.0), [8, 9], HEIGHT + rise);
        assert_eq!(shape.faces.len(), faces, "{rise}");
    }
}

#[test]
fn the_larger_face_keeps_its_id() {
    let mut shape = gable(5.0);
    for corner in [8, 9] {
        shape.points[corner][2] = 3.0;
    }
    let (_, report) = at_height(&shape, [8, 9], HEIGHT);
    assert_eq!(report.merged, [(FaceId(2), FaceId(1))]);
    assert_eq!(report.removed, [FaceId(1)]);
}

#[test]
fn a_folded_top_with_a_hole_merges_back_around_its_hole() {
    let (bent, _) = at_height(&courtyard(), [13], 3.5);
    assert!(bent.holes[1..].iter().all(Vec::is_empty));
    let (flat, _) = at_height(&bent, [13], HEIGHT);
    assert_same_shape(&flat, &courtyard());
}

#[test]
fn a_pocket_floor_raised_to_the_top_closes_the_hole() {
    let (closed, report) = at_height(&pocketed(), [8, 9, 10, 11], HEIGHT);
    assert_same_shape(&closed, &solid_box());
    assert_eq!(report.removed, [6, 7, 8, 9, 10].map(FaceId));
    assert_eq!(report.merged, [(FaceId(1), FaceId(10))]);
}

#[test]
fn an_upright_edge_moved_into_line_merges_its_two_sides() {
    let shape = prism(&[[0.0, 4.0], [4.0, 4.0], [4.0, 0.0], [2.0, -1.0], [0.0, 0.0]]);
    let moves = [(3, [2.0, 0.0, 0.0]), (8, [2.0, HEIGHT, 0.0])];
    let (straight, report) = placed(&shape, &moves);
    assert_eq!([straight.faces.len(), straight.points.len()], [6, 8]);
    assert_eq!(report.merged, [(FaceId(4), FaceId(5))]);
    assert_size(&straight, 48.0);
}

#[test]
fn a_flat_split_stays_beside_a_face_that_merges() {
    let mut shape = stepped();
    shape
        .points
        .extend([[0.0, HEIGHT, 3.0], [4.0, HEIGHT, 3.0]]);
    shape.faces[1] = vec![4, 5, 13, 12];
    shape.faces[5] = vec![1, 2, 6, 11, 9, 13, 5];
    shape.faces[7] = vec![3, 0, 4, 12, 8, 10, 7];
    shape.faces.push(vec![12, 13, 9, 8]);
    let shape = PolyhedronShape::new(shape.points, shape.faces);
    let (flat, report) = at_height(&shape, [6, 7, 10, 11], HEIGHT);
    assert_eq!(flat.faces[1], [4, 5, 9, 8]);
    assert_eq!(flat.faces.len(), 7);
    assert_eq!(report.merged, [(FaceId(3), FaceId(8))]);
}

#[test]
fn faces_whose_hole_would_touch_the_outline_stay_apart() {
    let mut points = solid_box().points;
    points.extend([[2.0, HEIGHT, 3.0], [3.0, HEIGHT, 1.5], [3.0, 4.0, 2.75]]);
    let mut faces = solid_box().faces;
    faces[1] = vec![4, 5, 8];
    for ring in [
        [4, 8, 9, 5, 6, 7].as_slice(),
        &[8, 5, 10],
        &[9, 8, 10],
        &[5, 9, 10],
    ] {
        faces.push(ring.to_vec());
    }
    let shape = PolyhedronShape::new(points, faces);
    let (raised, _) = at_height(&shape, [4], 3.5);
    assert!(raised.faces.len() > shape.faces.len());
    let (flat, _) = at_height(&raised, [4], HEIGHT);
    assert_eq!(flat.faces.len(), shape.faces.len());
    assert_eq!(flat.points, shape.points);
}

fn with_split_top(shape: &PolyhedronShape, distance: f64) -> PolyhedronShape {
    let [from, to] = [[4, 5], [7, 6]].map(|corners| CornerOrEdgePoint::Edge {
        corners: corners.map(CornerId),
        distance,
    });
    split_face(shape, FaceId(1), from, to, Accuracy::STANDARD)
        .unwrap()
        .0
}

#[test]
fn a_flat_split_stays_when_the_face_beside_it_folds() {
    let shape = with_split_top(
        &prism(&[[0.0, 4.0], [4.0, 4.0], [4.0, 0.0], [0.0, 2.0]]),
        1.0,
    );
    let (folded, report) = at_height(&shape, [5], HEIGHT + 0.5);
    assert_eq!(folded.face_ids[6], FaceId(6));
    assert_eq!(folded.faces[6], shape.faces[6]);
    assert!(report.merged.is_empty() && report.removed.is_empty());
    let (flat, _) = at_height(&folded, [5], HEIGHT);
    assert_same_shape(&flat, &shape);
}

#[test]
fn a_flat_strip_beside_a_hole_stays_when_the_other_side_folds() {
    let shape = with_split_top(&courtyard(), 0.5);
    let (folded, report) = at_height(&shape, [6], HEIGHT + 0.5);
    assert_eq!(folded.face_ids[10], FaceId(10));
    assert_eq!(folded.faces[10], shape.faces[10]);
    assert!(!report.removed.contains(&FaceId(10)));
}

#[test]
fn a_face_keeps_its_id_when_new_pieces_merge_into_it() {
    let mut points = solid_box().points;
    points[6] = [4.0, HEIGHT, 1.0];
    points.extend([[3.0, HEIGHT, 0.0], [4.0, 2.0, 0.0]]);
    let faces: [&[u32]; 7] = [
        &[3, 2, 1, 0],
        &[4, 5, 6, 8, 7],
        &[0, 1, 5, 4],
        &[1, 2, 9, 6, 5],
        &[2, 3, 7, 8, 9],
        &[3, 0, 4, 7],
        &[6, 9, 8],
    ];
    let shape = PolyhedronShape::new(points, faces.map(<[u32]>::to_vec).to_vec());
    let [far, left, low] = [5, 8, 9].map(|corner: usize| shape.points[corner]);
    let between = std::array::from_fn(|axis| 0.2 * far[axis] + 0.4 * (left[axis] + low[axis]));
    let (merged, report) = placed(&shape, &[(6, between)]);
    assert_eq!(merged.face_ids, shape.face_ids);
    assert_eq!(merged.faces[6].len(), 3);
    assert_eq!(report, EditReport::default());
}

fn faces_away_from(shape: &PolyhedronShape, corner: u32) -> Vec<(FaceId, Vec<Vec<u32>>)> {
    (0..shape.faces.len())
        .map(|face| {
            let rings = std::iter::once(&shape.faces[face]).chain(&shape.holes[face]);
            (shape.face_ids[face], rings.cloned().collect::<Vec<_>>())
        })
        .filter(|(_, rings)| !rings.iter().flatten().any(|at| *at == corner))
        .collect()
}

#[test]
fn a_moved_corner_changes_only_faces_that_use_it() {
    for shape in [
        with_split_top(&solid_box(), 1.0),
        with_split_top(&courtyard(), 0.5),
        with_split_top(&pocketed(), 0.5),
        gable(HEIGHT),
        stepped(),
    ] {
        for corner in 0..shape.points.len() {
            let [x, y, z] = shape.points[corner];
            for step in [0.25, -0.25] {
                for point in [[x + step, y, z], [x, y + step, z], [x, y, z + step]] {
                    let (moved, _) = placed(&shape, &[(corner, point)]);
                    let kept = faces_away_from(&moved, corner as u32);
                    for face in faces_away_from(&shape, corner as u32) {
                        assert!(kept.contains(&face), "{face:?} after {corner} to {point:?}");
                    }
                }
            }
        }
    }
}
