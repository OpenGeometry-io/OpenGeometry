use super::polyhedron_fold::{
    assert_same_shape, assert_size, gable, l_prism, size, solid_box, u_prism,
};
use super::polyhedron_holes::{courtyard, pocketed, HEIGHT};
use opengeometry::brep::{Accuracy, GeometryError};
use opengeometry::primitives::{
    edit_polyhedron, extrude_face, move_corner, move_edge, move_face, split_face, CornerId,
    CornerOrEdgePoint, EditReport, FaceId, PolyhedronEdit, PolyhedronShape,
};
use serde_json::{from_value, json, to_value};

const TOP: FaceId = FaceId(1);
const ACCURACY: Accuracy = Accuracy::STANDARD;

type Edited = Result<(PolyhedronShape, EditReport), GeometryError>;

fn pair(ids: [u64; 2]) -> [CornerId; 2] {
    ids.map(CornerId)
}

fn on_edge(corners: [u64; 2], distance: f64) -> CornerOrEdgePoint {
    CornerOrEdgePoint::Edge {
        corners: pair(corners),
        distance,
    }
}

fn corner(id: u64) -> CornerOrEdgePoint {
    CornerOrEdgePoint::Corner(CornerId(id))
}

fn split_top() -> PolyhedronShape {
    let ends = [on_edge([7, 4], 2.0), on_edge([6, 5], 2.0)];
    split_face(&solid_box(), TOP, ends[0], ends[1], ACCURACY)
        .unwrap()
        .0
}

fn face_with(shape: &PolyhedronShape, corners: [u64; 2]) -> FaceId {
    let corners = corners.map(|id| {
        let place = shape.corner_ids.iter().position(|other| other.0 == id);
        place.unwrap() as u32
    });
    let holds_both = |ring: &Vec<u32>| corners.iter().all(|corner| ring.contains(corner));
    let face = shape.faces.iter().position(|ring| {
        holds_both(ring)
            && ring
                .iter()
                .all(|&at| shape.points[at as usize][1] >= HEIGHT)
    });
    shape.face_ids[face.unwrap()]
}

fn stepped(height: f64) -> (PolyhedronShape, FaceId) {
    let split = split_top();
    let half = face_with(&split, [6, 7]);
    let (stepped, _) = extrude_face(&split, half, height, ACCURACY).unwrap();
    (stepped, half)
}

fn drawn_in(shape: PolyhedronShape, inset: f64) -> PolyhedronShape {
    let sides = [
        ([4, 5], [0.0, 0.0, -inset]),
        ([5, 6], [-inset, 0.0, 0.0]),
        ([6, 7], [0.0, 0.0, inset]),
        ([7, 4], [inset, 0.0, 0.0]),
    ];
    sides.into_iter().fold(shape, |shape, (edge, offset)| {
        move_edge(&shape, pair(edge), offset, ACCURACY).unwrap().0
    })
}

fn assert_refused(edited: Edited, words: &str) {
    let message = edited.unwrap_err().to_string();
    assert!(message.contains(words), "{message}");
}

#[test]
fn top_edges_moved_in_make_a_taper() {
    let taper = drawn_in(solid_box(), 1.0);
    assert_size(&taper, 28.0);
    assert_eq!(taper.faces, solid_box().faces);
    assert_eq!(taper.face_ids, solid_box().face_ids);
}

#[test]
fn a_courtyard_box_tapers_around_its_hole() {
    let taper = drawn_in(courtyard(), 0.5);
    assert_size(&taper, 25.0);
    assert_eq!(taper.holes, courtyard().holes);
}

#[test]
fn a_split_top_and_a_raised_ridge_make_a_gable() {
    let split = split_top();
    assert_size(&split, 48.0);
    let (roof, report) = move_edge(&split, pair([8, 9]), [0.0, 2.0, 0.0], ACCURACY).unwrap();
    assert_size(&roof, 64.0);
    assert_eq!(roof.faces.len(), 7);
    assert_eq!(report, EditReport::default());
    let (flat, _) = move_edge(&roof, pair([9, 8]), [0.0, -2.0, 0.0], ACCURACY).unwrap();
    assert_same_shape(&flat, &solid_box());
}

#[test]
fn a_moved_corner_folds_its_three_faces() {
    let offset = [-0.5, -0.5, 0.5];
    let (folded, report) = move_corner(&solid_box(), CornerId(6), offset, ACCURACY).unwrap();
    assert_size(&folded, 134.0 / 3.0);
    assert_eq!(report.folded.len(), 3);
}

#[test]
fn half_a_split_top_extruded_makes_a_step() {
    let (step, half) = stepped(1.0);
    assert_size(&step, 56.0);
    assert_eq!([step.faces.len(), step.points.len()], [8, 12]);
    assert!(step.face_ids.contains(&half));
    let raised = [6, 7, 8, 9].map(|id| {
        let place = step.corner_ids.iter().position(|other| other.0 == id);
        step.points[place.unwrap()][1]
    });
    assert_eq!(raised, [4.0; 4]);
}

#[test]
fn a_step_pushed_back_level_is_the_box_again() {
    let (step, half) = stepped(1.0);
    for edited in [
        move_face(&step, half, -1.0, ACCURACY),
        extrude_face(&step, half, -1.0, ACCURACY),
    ] {
        let (flat, report) = edited.unwrap();
        assert_size(&flat, 48.0);
        assert_eq!(flat.points, solid_box().points);
        assert_eq!(flat.faces.len(), 6);
        assert_eq!(report.merged.len(), 1);
        assert!(report.created.is_empty());
    }
}

#[test]
fn half_a_split_top_pushed_down_makes_a_lower_step() {
    let (step, _) = stepped(-1.0);
    assert_size(&step, 40.0);
    assert_eq!([step.faces.len(), step.points.len()], [8, 12]);
}

#[test]
fn an_extruded_face_between_upright_sides_only_moves() {
    for shape in [solid_box(), courtyard()] {
        for distance in [1.0, -1.0] {
            let extruded = extrude_face(&shape, TOP, distance, ACCURACY).unwrap();
            let moved = move_face(&shape, TOP, distance, ACCURACY).unwrap();
            assert_same_shape(&extruded.0, &moved.0);
            assert_eq!(extruded.1, moved.1);
        }
    }
}

#[test]
fn a_pocket_floor_extrudes_up_and_down() {
    for (distance, size) in [(0.5, 46.0), (-0.5, 42.0)] {
        let (edited, _) = extrude_face(&pocketed(), FaceId(10), distance, ACCURACY).unwrap();
        assert_size(&edited, size);
        assert_eq!(edited.faces.len(), 11);
    }
}

#[test]
fn an_extruded_roof_slope_gets_a_riser_only_where_a_neighbour_would_bend() {
    let (roof, report) = extrude_face(&gable(4.0), TOP, 0.5, ACCURACY).unwrap();
    assert_size(&roof, 56.0 + 0.5 * 4.0 * 5.0_f64.sqrt());
    assert_eq!(report.created.len(), 2);
    assert_eq!(roof.faces.len(), 9);
}

fn face_area(shape: &PolyhedronShape, face: usize) -> f64 {
    let rings = std::iter::once(&shape.faces[face]).chain(&shape.holes[face]);
    let mut total = [0.0; 3];
    for ring in rings {
        for (&from, &to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let [a, b] = [from, to].map(|corner| shape.points[corner as usize]);
            for (axis, sum) in total.iter_mut().enumerate() {
                let [next, last] = [(axis + 1) % 3, (axis + 2) % 3];
                *sum += (a[next] * b[last] - a[last] * b[next]) / 2.0;
            }
        }
    }
    total.iter().map(|value| value * value).sum::<f64>().sqrt()
}

#[test]
fn an_extruded_face_adds_its_area_times_the_distance() {
    for shape in [
        solid_box(),
        gable(4.0),
        l_prism(),
        u_prism(),
        courtyard(),
        pocketed(),
        stepped(1.0).0,
        drawn_in(solid_box(), 1.0),
    ] {
        for (face, &id) in shape.face_ids.iter().enumerate() {
            for distance in [0.25, -0.25] {
                match extrude_face(&shape, id, distance, ACCURACY) {
                    Ok((edited, _)) => {
                        assert_size(&edited, size(&shape) + face_area(&shape, face) * distance);
                    }
                    Err(refusal) => {
                        assert!(distance < 0.0, "{refusal}");
                        assert!(matches!(refusal, GeometryError::SelfIntersection { .. }));
                    }
                }
            }
        }
    }
}

#[test]
fn move_face_never_adds_a_riser() {
    let split = split_top();
    let half = face_with(&split, [6, 7]);
    let (tilted, _) = move_face(&split, half, 1.0, ACCURACY).unwrap();
    assert_eq!(tilted.faces.len(), 7);
    assert_size(&tilted, 60.0);
}

#[test]
fn a_zero_move_returns_the_same_shape() {
    let shape = courtyard();
    for edited in [
        move_face(&shape, TOP, 0.0, ACCURACY),
        extrude_face(&shape, TOP, 0.0, ACCURACY),
        move_edge(&shape, pair([4, 5]), [0.0; 3], ACCURACY),
        move_corner(&shape, CornerId(4), [0.0; 3], ACCURACY),
    ] {
        assert_eq!(edited.unwrap(), (shape.clone(), EditReport::default()));
    }
}

#[test]
fn a_face_pushed_to_zero_thickness_or_beyond_is_refused() {
    for shape in [solid_box(), courtyard(), split_top()] {
        for distance in [-HEIGHT, -HEIGHT - 1.0, f64::NAN, f64::INFINITY] {
            assert!(move_face(&shape, TOP, distance, ACCURACY).is_err());
            assert!(extrude_face(&shape, TOP, distance, ACCURACY).is_err());
        }
    }
}

#[test]
fn a_split_adds_a_face_and_its_corners_to_the_neighbours() {
    let ends = [on_edge([4, 5], 1.0), on_edge([6, 7], 1.0)];
    let (split, report) = split_face(&solid_box(), TOP, ends[0], ends[1], ACCURACY).unwrap();
    assert_eq!(split.points[8..], [[1.0, HEIGHT, 4.0], [3.0, HEIGHT, 0.0]]);
    assert_eq!(split.corner_ids[8..], pair([8, 9]));
    assert_eq!(report.created, [FaceId(6)]);
    assert!(report.removed.is_empty());
    assert_eq!([split.faces[2].len(), split.faces[4].len()], [5, 5]);
    assert_size(&split, 48.0);
}

#[test]
fn a_split_keeps_the_face_id_on_the_larger_piece() {
    for ends in [
        [on_edge([4, 5], 1.0), on_edge([7, 6], 1.0)],
        [on_edge([6, 7], 3.0), on_edge([5, 4], 3.0)],
    ] {
        let (split, _) = split_face(&solid_box(), TOP, ends[0], ends[1], ACCURACY).unwrap();
        assert_eq!(face_with(&split, [5, 6]), TOP);
        assert_eq!(face_with(&split, [4, 7]), FaceId(6));
    }
}

#[test]
fn a_split_joins_two_corners() {
    let (split, _) = split_face(&solid_box(), TOP, corner(4), corner(6), ACCURACY).unwrap();
    assert_eq!([split.faces.len(), split.points.len()], [7, 8]);
    assert_size(&split, 48.0);
}

#[test]
fn a_split_beside_a_hole_leaves_the_hole_on_its_piece() {
    let ends = [on_edge([4, 5], 0.5), on_edge([7, 6], 0.5)];
    let (split, _) = split_face(&courtyard(), TOP, ends[0], ends[1], ACCURACY).unwrap();
    assert_eq!(split.holes[1].len(), 1);
    assert_eq!(split.holes[10], Vec::<Vec<u32>>::new());
    assert_size(&split, 36.0);
}

#[test]
fn a_split_that_does_not_cross_its_face_is_refused() {
    let shape = courtyard();
    let refusals = [
        ([corner(4), corner(6)], "does not cross face 1"),
        ([corner(4), corner(12)], "does not cross face 1"),
        ([corner(4), corner(5)], "does not cross face 1"),
        ([corner(4), corner(4)], "does not cross face 1"),
        ([corner(4), corner(0)], "corner 0 is not on face 1"),
        ([corner(4), corner(70)], "corner 70 is not on face 1"),
        (
            [corner(4), on_edge([5, 7], 1.0)],
            "no edge from corner 5 to corner 7",
        ),
        ([corner(4), on_edge([5, 6], 0.0)], "between its corners"),
        ([corner(4), on_edge([5, 6], 4.0)], "between its corners"),
        (
            [corner(4), on_edge([5, 6], f64::NAN)],
            "between its corners",
        ),
    ];
    for ([from, to], words) in refusals {
        assert_refused(split_face(&shape, TOP, from, to, ACCURACY), words);
    }
}

#[test]
fn an_edit_of_an_unknown_part_is_refused() {
    let shape = solid_box();
    let up = [0.0, 1.0, 0.0];
    for (edited, words) in [
        (move_face(&shape, FaceId(6), 1.0, ACCURACY), "no face 6"),
        (extrude_face(&shape, FaceId(6), 1.0, ACCURACY), "no face 6"),
        (
            move_corner(&shape, CornerId(8), up, ACCURACY),
            "no corner 8",
        ),
        (
            move_edge(&shape, pair([4, 6]), up, ACCURACY),
            "no edge from corner 4 to corner 6",
        ),
    ] {
        assert_refused(edited, words);
    }
}

#[test]
fn a_shape_with_a_wrong_hole_list_is_refused_by_each_edit() {
    let mut shape = solid_box();
    shape.holes.pop();
    for edited in [
        move_face(&shape, TOP, 1.0, ACCURACY),
        extrude_face(&shape, TOP, 1.0, ACCURACY),
        move_edge(&shape, pair([4, 5]), [1.0; 3], ACCURACY),
        move_corner(&shape, CornerId(4), [1.0; 3], ACCURACY),
        split_face(&shape, TOP, corner(4), corner(6), ACCURACY),
    ] {
        assert_refused(edited, "6 faces but 5 hole lists");
    }
}

#[test]
fn a_corner_pushed_through_the_floor_is_refused_as_a_crossing() {
    let edited = move_corner(&solid_box(), CornerId(6), [-3.0, -4.0, 3.0], ACCURACY);
    assert!(matches!(
        edited,
        Err(GeometryError::SelfIntersection { .. })
    ));
}

#[test]
fn each_edit_reads_from_json_and_does_what_its_function_does() {
    let shape = solid_box();
    let up = [0.0, 1.0, 0.0];
    let halves = [on_edge([7, 4], 2.0), corner(5)];
    let cases = [
        (
            json!({"moveFace": {"face": 1, "distance": 0.5}}),
            move_face(&shape, TOP, 0.5, ACCURACY),
        ),
        (
            json!({"extrudeFace": {"face": 1, "distance": 0.5}}),
            extrude_face(&shape, TOP, 0.5, ACCURACY),
        ),
        (
            json!({"moveEdge": {"edge": [5, 4], "offset": [0.0, 1.0, 0.0]}}),
            move_edge(&shape, pair([5, 4]), up, ACCURACY),
        ),
        (
            json!({"moveCorner": {"corner": 6, "offset": [0.0, 1.0, 0.0]}}),
            move_corner(&shape, CornerId(6), up, ACCURACY),
        ),
        (
            json!({"splitFace": {
                "face": 1,
                "from": {"edge": {"corners": [7, 4], "distance": 2.0}},
                "to": {"corner": 5},
            }}),
            split_face(&shape, TOP, halves[0], halves[1], ACCURACY),
        ),
    ];
    for (value, expected) in cases {
        let edit: PolyhedronEdit = from_value(value.clone()).unwrap();
        assert_eq!(to_value(edit).unwrap(), value);
        let edited = edit_polyhedron(&shape, &edit, ACCURACY).unwrap();
        assert_eq!(edited, expected.unwrap());
    }
}

#[test]
fn an_edit_with_an_unknown_field_does_not_read() {
    for value in [
        json!({"moveFace": {"face": 1, "distance": 0.5, "step": true}}),
        json!({"splitFace": {
            "face": 1,
            "from": {"corner": 4},
            "to": {"edge": {"corners": [5, 6], "distance": 1.0, "point": [0, 0, 0]}},
        }}),
        json!({"tiltFace": {"face": 1, "distance": 0.5}}),
    ] {
        assert!(from_value::<PolyhedronEdit>(value).is_err());
    }
}

#[test]
fn an_id_that_javascript_cannot_hold_is_refused() {
    let highest = (1 << 53) - 1;
    let mut shape = solid_box();
    shape.face_ids[0] = FaceId(highest);
    shape.corner_ids[0] = CornerId(highest);
    assert_size(&shape, 48.0);
    for edited in [
        extrude_face(&gable_with_ids(highest), TOP, 0.5, ACCURACY),
        move_corner(&shape, CornerId(6), [-0.5, -0.5, 0.5], ACCURACY),
        split_face(&shape, TOP, corner(4), corner(6), ACCURACY),
        split_face(&shape, TOP, corner(4), on_edge([5, 6], 1.0), ACCURACY),
    ] {
        assert_refused(edited, "no unused id");
    }
    let mut high_face = solid_box();
    high_face.face_ids[0] = FaceId(highest + 1);
    let mut high_corner = solid_box();
    high_corner.corner_ids[0] = CornerId(u64::MAX);
    for shape in [high_face, high_corner] {
        let refusal = shape.solid("mass".into(), ACCURACY).unwrap_err();
        assert!(refusal.to_string().contains("id is above 9007199254740991"));
    }
}

fn gable_with_ids(highest: u64) -> PolyhedronShape {
    let mut shape = gable(4.0);
    shape.face_ids[0] = FaceId(highest);
    shape
}

fn crossing_faces(edited: Edited) -> [u64; 2] {
    let Err(GeometryError::SelfIntersection { faces }) = edited else {
        panic!("{edited:?}");
    };
    faces
}

fn with_face_ids_from(first: u64, mut shape: PolyhedronShape) -> PolyhedronShape {
    shape.face_ids = (first..).map(FaceId).take(shape.faces.len()).collect();
    shape
}

#[test]
fn a_crossing_names_the_face_that_a_folded_piece_came_from() {
    let shape = with_face_ids_from(30, solid_box());
    let edited = move_corner(&shape, CornerId(6), [-3.0, -4.0, 3.0], ACCURACY);
    assert_eq!(crossing_faces(edited), [30, 31]);
}

#[test]
fn a_crossing_names_the_extruded_face_for_its_new_side() {
    let shape = with_face_ids_from(30, drawn_in(solid_box(), 1.0));
    let edited = extrude_face(&shape, FaceId(31), -3.5, ACCURACY);
    assert_eq!(crossing_faces(edited), [30, 31]);
}

#[test]
fn a_crossing_names_its_sources_in_order() {
    let mut shape = solid_box();
    shape.face_ids.reverse();
    let edited = move_corner(&shape, CornerId(6), [-3.0, -4.0, 3.0], ACCURACY);
    assert_eq!(crossing_faces(edited), [4, 5]);
}
