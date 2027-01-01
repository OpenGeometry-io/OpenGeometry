use crate::brep::{Accuracy, Frame3};
use crate::math::{cross, sub, Point3};
use crate::primitives::polyhedron::PolyhedronShape;
use crate::primitives::polyhedron_crossing::crossing_faces;

const PLATE: [Point3; 4] = [
    [0.0, 0.0, 0.0],
    [4.0, 0.0, 0.0],
    [4.0, 4.0, 0.0],
    [0.0, 4.0, 0.0],
];

fn frame_of(shape: &PolyhedronShape, face: usize) -> Frame3 {
    let [origin, first, last] =
        [0, 1, shape.faces[face].len() - 1].map(|at| shape.points[shape.faces[face][at] as usize]);
    let normal = cross(sub(first, origin), sub(last, origin));
    Frame3::from_axis(origin, normal, sub(first, origin)).unwrap()
}

fn crosses(shape: &PolyhedronShape) -> bool {
    let frames = (0..shape.faces.len()).map(|face| frame_of(shape, face));
    let g = Accuracy::STANDARD.geometric;
    let found = crossing_faces(&shape.points, &shape.faces, &shape.holes, frames, g);
    assert!(matches!(found, None | Some([0, 1])), "{found:?}");
    found.is_some()
}

fn plate_beside(corners: &[Point3]) -> PolyhedronShape {
    let points = [&PLATE, corners].concat();
    let count = points.len() as u32;
    PolyhedronShape::new(points, vec![vec![0, 1, 2, 3], (4..count).collect()])
}

fn holed_plate_beside(corners: &[Point3]) -> PolyhedronShape {
    let mut shape = plate_beside(corners);
    let first = shape.points.len() as u32;
    shape.points.extend([
        [1.0, 1.0, 0.0],
        [1.0, 3.0, 0.0],
        [3.0, 3.0, 0.0],
        [3.0, 1.0, 0.0],
    ]);
    shape.corner_ids = PolyhedronShape::new(shape.points.clone(), Vec::new()).corner_ids;
    shape.holes[0] = vec![(first..first + 4).collect()];
    shape
}

fn level(low: [f64; 2], high: [f64; 2]) -> [Point3; 4] {
    [
        [low[0], low[1], 0.0],
        [high[0], low[1], 0.0],
        [high[0], high[1], 0.0],
        [low[0], high[1], 0.0],
    ]
}

fn upright(from: f64, to: f64) -> [Point3; 4] {
    [
        [from, 2.0, -1.0],
        [to, 2.0, -1.0],
        [to, 2.0, 1.0],
        [from, 2.0, 1.0],
    ]
}

#[test]
fn faces_in_one_plane_cross_when_they_overlap_or_touch() {
    assert!(crosses(&plate_beside(&level([1.0, 1.0], [2.0, 2.0]))));
    assert!(crosses(&plate_beside(&level([-1.0, -1.0], [5.0, 5.0]))));
    assert!(crosses(&plate_beside(&level([-1.0, 1.0], [5.0, 2.0]))));
    assert!(crosses(&plate_beside(&level([4.0, 1.0], [5.0, 2.0]))));
    assert!(!crosses(&plate_beside(&level([4.001, 1.0], [5.0, 2.0]))));
}

#[test]
fn a_face_through_a_hole_crosses_only_when_it_reaches_the_rim() {
    assert!(crosses(&plate_beside(&upright(1.5, 2.5))));
    assert!(!crosses(&holed_plate_beside(&upright(1.5, 2.5))));
    assert!(crosses(&holed_plate_beside(&upright(1.5, 3.0))));
    assert!(crosses(&holed_plate_beside(&upright(0.5, 3.5))));
}

#[test]
fn a_face_in_the_plane_of_a_hole_crosses_only_when_it_reaches_the_rim() {
    assert!(!crosses(&holed_plate_beside(&level(
        [1.5, 1.5],
        [2.5, 2.5]
    ))));
    assert!(crosses(&holed_plate_beside(&level([1.5, 1.5], [3.0, 2.5]))));
    assert!(crosses(&holed_plate_beside(&level([0.5, 0.5], [3.5, 3.5]))));
}

#[test]
fn faces_that_share_two_corners_cross_along_the_chord_between_them() {
    let points = [&PLATE[..], &[[2.0, 2.0, 1.0], [2.0, 2.0, -1.0]]].concat();
    let through = PolyhedronShape::new(points.clone(), vec![vec![0, 1, 2, 3], vec![0, 5, 2, 4]]);
    assert!(crosses(&through));
    let along = PolyhedronShape::new(points, vec![vec![0, 1, 2, 3], vec![0, 2, 4]]);
    assert!(crosses(&along));
}

#[test]
fn faces_that_share_an_edge_do_not_cross_at_a_very_small_angle() {
    let rise = 1e-6;
    let points = [
        &PLATE[..],
        &[[1.0, -0.005, 5e-9], [3.0, -0.005, 5e-9]],
        &[[4.0, -4.0, 4.0 * rise], [0.0, -4.0, 4.0 * rise]],
    ]
    .concat();
    let sliver = PolyhedronShape::new(points.clone(), vec![vec![0, 1, 2, 3], vec![1, 0, 4, 5]]);
    assert!(!crosses(&sliver));
    let wide = PolyhedronShape::new(points, vec![vec![0, 1, 2, 3], vec![1, 0, 7, 6]]);
    assert!(!crosses(&wide));
}

#[test]
fn separate_faces_with_edges_on_one_line_do_not_cross_at_any_angle() {
    let cut_ell = [
        [-0.5, 0.7],
        [0.0, 0.0],
        [4.0, 0.0],
        [4.0, 4.0],
        [9.0, 4.0],
        [9.0, 8.0],
        [0.0, 8.0],
    ];
    for step in 0..2000 {
        let angle = f64::from(step) * 0.000157;
        let (sin, cos) = angle.sin_cos();
        for gap in [0.02, 0.1, 0.3] {
            let block = [[4.0 + gap, 0.0], [8.0, 0.0], [8.0, 3.0], [4.0 + gap, 3.0]];
            let points = cut_ell
                .iter()
                .chain(&block)
                .map(|[x, depth]| [x * cos - depth * sin, x * sin + depth * cos, 0.0])
                .collect();
            let tops = PolyhedronShape::new(points, vec![(0..7).collect(), (7..11).collect()]);
            assert!(!crosses(&tops), "angle {angle:?}, gap {gap}");
        }
    }
}
