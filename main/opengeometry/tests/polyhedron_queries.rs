use opengeometry::brep::{Accuracy, BrepEnvelope, Frame3, GeometryError};
use opengeometry::math::Point3;
use opengeometry::operations::modifying::boolean::{boolean_brep, BooleanOp};
use opengeometry::primitives::{cylinder, linear_extrusion, polyhedron};
use opengeometry::query::{
    height_bounds, plan_outline, planar_volume, polyhedron_faces, section_at_height, Region2,
};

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

const PLAN: [[f64; 2]; 4] = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];

fn quad_prism(base: [[f64; 2]; 4], bottom: f64, top: [[f64; 2]; 4], height: f64) -> Vec<Point3> {
    let ring = |corners: [[f64; 2]; 4], level: f64| corners.map(|[x, z]| [x, level, z]);
    [ring(base, bottom), ring(top, height)].concat()
}

fn box_points() -> Vec<Point3> {
    quad_prism(PLAN, 0.0, PLAN, 3.0)
}

fn solid_with(points: &[Point3], faces: &[&[u32]], accuracy: Accuracy) -> BrepEnvelope {
    let rings = faces
        .iter()
        .map(|ring| ring.iter().rev().copied().collect())
        .collect::<Vec<_>>();
    polyhedron("mass".into(), points, &rings, accuracy).unwrap()
}

fn solid(points: &[Point3], faces: &[&[u32]]) -> BrepEnvelope {
    solid_with(points, faces, Accuracy::STANDARD)
}

fn taper_points() -> Vec<Point3> {
    let top = PLAN.map(|corner| corner.map(|value| 1.0 + value / 2.0));
    quad_prism(PLAN, 0.0, top, 3.0)
}

fn ridged(ridge: f64) -> BrepEnvelope {
    let mut points = box_points();
    points.extend([[0.0, ridge, 2.0], [4.0, ridge, 2.0]]);
    solid(&points, &RIDGE_FACES)
}

fn stepped() -> BrepEnvelope {
    let mut points = box_points();
    points[6][1] = 4.0;
    points[7][1] = 4.0;
    points.extend([
        [0.0, 3.0, 2.0],
        [4.0, 3.0, 2.0],
        [0.0, 4.0, 2.0],
        [4.0, 4.0, 2.0],
    ]);
    solid(&points, &STEP_FACES)
}

fn chamfered() -> BrepEnvelope {
    let mut points = box_points();
    points[6] = [3.5, 2.5, 3.5];
    solid(&points, &CORNER_FOLDED_FACES)
}

fn united(first: &BrepEnvelope, second: &BrepEnvelope) -> BrepEnvelope {
    boolean_brep(first, second, BooleanOp::Union, "united".into())
        .unwrap()
        .brep
}

fn block([x, z]: [f64; 2], [far_x, far_z]: [f64; 2], bottom: f64, top: f64) -> BrepEnvelope {
    let plan = [[x, z], [far_x, z], [far_x, far_z], [x, far_z]];
    solid(&quad_prism(plan, bottom, plan, top), &BOX_FACES)
}

fn upright_prism(profile: Vec<[f64; 2]>) -> BrepEnvelope {
    linear_extrusion(
        "prism".into(),
        Frame3::IDENTITY,
        profile,
        Vec::new(),
        2.0,
        Accuracy::STANDARD,
    )
    .unwrap()
}

fn without(tool: Vec<Point3>) -> BrepEnvelope {
    boolean_brep(
        &solid(&box_points(), &BOX_FACES),
        &solid(&tool, &BOX_FACES),
        BooleanOp::Subtraction,
        "cut".into(),
    )
    .unwrap()
    .brep
}

fn yard() -> [[f64; 2]; 4] {
    PLAN.map(|corner| corner.map(|value| 1.0 + value / 2.0))
}

fn cut_courtyard() -> BrepEnvelope {
    without(quad_prism(yard(), -1.0, yard(), 4.0))
}

fn holed_courtyard() -> BrepEnvelope {
    let upward = Frame3 {
        origin: [0.0; 3],
        x: [0.0, 0.0, 1.0],
        y: [1.0, 0.0, 0.0],
        z: [0.0, 1.0, 0.0],
    };
    let holes = vec![yard().to_vec()];
    linear_extrusion(
        "yard".into(),
        upward,
        PLAN.to_vec(),
        holes,
        3.0,
        Accuracy::STANDARD,
    )
    .unwrap()
}

fn wall_with_window(frame: Frame3) -> BrepEnvelope {
    linear_extrusion(
        "wall".into(),
        frame,
        vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]],
        vec![vec![[1.0, 1.0], [3.0, 1.0], [3.0, 2.0], [1.0, 2.0]]],
        0.5,
        Accuracy::STANDARD,
    )
    .unwrap()
}

fn turned_leaning_box(turn: f64, lean: [f64; 2], shift: f64) -> BrepEnvelope {
    let (sine, cosine) = turn.sin_cos();
    let points = box_points()
        .iter()
        .map(|&[x, y, z]| {
            let x = if y > 0.0 && x > 0.0 { x + lean[0] } else { x };
            let z = if y > 0.0 && z > 0.0 { z + lean[1] } else { z };
            [
                x * cosine - z * sine + shift,
                y,
                x * sine + z * cosine - shift,
            ]
        })
        .collect::<Vec<_>>();
    solid(&points, &BOX_FACES)
}

fn archway() -> BrepEnvelope {
    let passage = PLAN.map(|[x, z]| [1.0 + x / 2.0, 1.5 * z - 1.0]);
    without(quad_prism(passage, -1.0, passage, 2.0))
}

fn section(body: &BrepEnvelope, height: f64) -> Vec<Region2> {
    section_at_height(body, height, body.accuracy).unwrap()
}

fn outline(body: &BrepEnvelope) -> Vec<Region2> {
    plan_outline(body, body.accuracy).unwrap()
}

fn twice_area(ring: &[[f64; 2]]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(from, to)| from[0] * to[1] - to[0] * from[1])
        .sum()
}

fn assert_ring(ring: &[[f64; 2]], expected: &[[f64; 2]]) {
    let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-9;
    let matches = ring.len() == expected.len()
        && (0..ring.len()).any(|start| {
            (0..ring.len()).all(|index| same(ring[(start + index) % ring.len()], expected[index]))
        });
    assert!(matches, "{ring:?} is not {expected:?}");
}

fn assert_outline(regions: &[Region2], expected: &[[f64; 2]]) {
    assert_eq!(regions.len(), 1, "{regions:?}");
    assert!(regions[0].holes.is_empty(), "{regions:?}");
    assert_ring(&regions[0].outer, expected);
}

fn assert_yard(regions: &[Region2]) {
    assert_eq!(regions.len(), 1, "{regions:?}");
    assert_ring(&regions[0].outer, &PLAN);
    assert_eq!(regions[0].holes.len(), 1);
    assert_ring(
        &regions[0].holes[0],
        &[[1.0, 1.0], [1.0, 3.0], [3.0, 3.0], [3.0, 1.0]],
    );
}

#[test]
fn taper_section_at_mid_height_is_a_three_metre_square() {
    assert_outline(
        &section(&solid(&taper_points(), &BOX_FACES), 1.5),
        &[[0.5, 0.5], [3.5, 0.5], [3.5, 3.5], [0.5, 3.5]],
    );
}

#[test]
fn courtyard_section_has_one_hole_at_every_level() {
    for body in [cut_courtyard(), holed_courtyard()] {
        for height in [0.0, 1.5, 3.0] {
            assert_yard(&section(&body, height));
        }
    }
}

#[test]
fn section_through_a_flat_top_or_floor_returns_its_outline() {
    let body = solid(&box_points(), &BOX_FACES);
    assert_outline(&section(&body, 3.0), &PLAN);
    assert_outline(&section(&body, 0.0), &PLAN);
    assert_outline(&section(&ridged(3.0), 3.0), &PLAN);
}

#[test]
fn section_above_below_or_touching_only_a_ridge_is_empty() {
    let body = ridged(5.0);
    for height in [-1.0, 5.0, 6.0] {
        assert!(section(&body, height).is_empty());
    }
}

#[test]
fn section_at_a_step_covers_the_lower_top_and_the_higher_half() {
    let body = stepped();
    assert_outline(&section(&body, 3.0), &PLAN);
    let higher = [[0.0, 2.0], [4.0, 2.0], [4.0, 4.0], [0.0, 4.0]];
    assert_outline(&section(&body, 3.5), &higher);
    assert_outline(&section(&body, 4.0), &higher);
}

#[test]
fn section_through_two_legs_returns_two_regions_and_the_lintel_joins_them() {
    let body = archway();
    let regions = section(&body, 1.0);
    assert_eq!(regions.len(), 2);
    for region in &regions {
        assert!(region.holes.is_empty());
        assert!((twice_area(&region.outer) - 8.0).abs() <= 1e-9);
    }
    assert_outline(&section(&body, 2.0), &PLAN);
    assert_outline(&outline(&body), &PLAN);
}

#[test]
fn section_through_a_window_in_a_wall_face_leaves_the_two_sides() {
    let along_z = Frame3 {
        origin: [0.0; 3],
        x: [0.0, 0.0, 1.0],
        y: [0.0, 1.0, 0.0],
        z: [-1.0, 0.0, 0.0],
    };
    let walls = [
        (
            Frame3::IDENTITY,
            [[0.0, 0.0], [4.0, 0.0], [4.0, 0.5], [0.0, 0.5]],
        ),
        (along_z, [[-0.5, 0.0], [0.0, 0.0], [0.0, 4.0], [-0.5, 4.0]]),
    ];
    for (frame, whole) in walls {
        let body = wall_with_window(frame);
        let regions = section(&body, 1.5);
        assert_eq!(regions.len(), 2, "{regions:?}");
        for region in &regions {
            assert!(region.holes.is_empty());
            assert!((twice_area(&region.outer) - 1.0).abs() <= 1e-9);
        }
        assert_outline(&section(&body, 0.5), &whole);
        assert_outline(&outline(&body), &whole);
    }
}

#[test]
fn plan_outline_of_a_wall_that_leans_by_the_tolerance_is_closed() {
    for shift in [0.0, 500_000.0] {
        for size in [1e-12, 1e-10, 9.99e-10, 1e-9, 1.05e-9, 5e-9, 1e-6] {
            for lean in [[size, 0.0], [size, size]] {
                for turn in 0..100 {
                    let body = turned_leaning_box(f64::from(turn) * 0.0628, lean, shift);
                    let regions = outline(&body);
                    assert_eq!(regions.len(), 1, "{regions:?}");
                    assert!(regions[0].holes.is_empty(), "{regions:?}");
                    let [x, z] = regions[0].outer[0];
                    let local = regions[0]
                        .outer
                        .iter()
                        .map(|point| [point[0] - x, point[1] - z])
                        .collect::<Vec<_>>();
                    assert!((twice_area(&local) - 32.0).abs() <= 1e-4, "{regions:?}");
                }
            }
        }
    }
}

#[test]
fn section_of_a_nearly_flat_roof_stops_at_the_slope_line() {
    let mut points = box_points();
    points[6][1] = 3.004;
    points[7][1] = 3.004;
    let coarse = Accuracy {
        geometric: 1e-6,
        ..Accuracy::STANDARD
    };
    assert_outline(
        &section(&solid_with(&points, &BOX_FACES, coarse), 3.002),
        &[[0.0, 2.0], [4.0, 2.0], [4.0, 4.0], [0.0, 4.0]],
    );
}

#[test]
fn plan_outline_of_an_overhang_is_the_union_of_floor_and_top() {
    let top = PLAN.map(|corner| corner.map(|value| value + 1.0));
    let leaning = solid(&quad_prism(PLAN, 0.0, top, 3.0), &BOX_FACES);
    assert_outline(
        &outline(&leaning),
        &[
            [0.0, 0.0],
            [4.0, 0.0],
            [5.0, 1.0],
            [5.0, 5.0],
            [1.0, 5.0],
            [0.0, 4.0],
        ],
    );
}

#[test]
fn plan_outline_keeps_a_courtyard_open_and_drops_seams_between_faces() {
    assert_yard(&outline(&cut_courtyard()));
    assert_yard(&outline(&holed_courtyard()));
    assert_outline(&outline(&ridged(5.0)), &PLAN);
    assert_outline(&outline(&stepped()), &PLAN);
}

#[test]
fn plan_outline_closes_where_two_parts_touch_along_an_underside_edge() {
    let keel = upright_prism(vec![[0.0, 0.0], [1.0, 3.0], [-1.0, 3.0]]);
    let wing = upright_prism(vec![[0.0, 0.0], [4.0, 0.0], [4.0, 1.0]]);
    let body = united(&keel, &wing);
    assert!((planar_volume(&body).unwrap() - 10.0).abs() <= 1e-9);
    assert_outline(
        &outline(&body),
        &[[-1.0, 0.0], [4.0, 0.0], [4.0, 2.0], [-1.0, 2.0]],
    );
}

#[test]
fn plan_outline_covers_undersides_that_lie_over_each_other_once() {
    let stem = united(
        &block([0.0, 0.0], [4.0, 4.0], 0.0, 1.0),
        &block([0.0, 0.0], [1.0, 4.0], 0.5, 3.0),
    );
    let bracket = united(&stem, &block([0.0, 0.0], [6.0, 4.0], 2.0, 4.0));
    assert_outline(
        &outline(&bracket),
        &[[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]],
    );
    let bridged = united(&cut_courtyard(), &block([1.5, 0.0], [2.5, 4.0], 2.0, 4.0));
    let regions = outline(&bridged);
    assert_eq!(regions.len(), 1, "{regions:?}");
    assert_ring(&regions[0].outer, &PLAN);
    assert_eq!(regions[0].holes.len(), 2);
    for hole in &regions[0].holes {
        assert!((twice_area(hole) + 2.0).abs() <= 1e-9, "{hole:?}");
    }
}

#[test]
fn planar_volume_is_exact_for_every_edited_box() {
    let cases = [
        (solid(&box_points(), &BOX_FACES), 48.0),
        (solid(&taper_points(), &BOX_FACES), 28.0),
        (ridged(5.0), 64.0),
        (chamfered(), 134.0 / 3.0),
        (stepped(), 56.0),
        (cut_courtyard(), 36.0),
        (holed_courtyard(), 36.0),
        (archway(), 32.0),
    ];
    for (body, expected) in cases {
        let volume = planar_volume(&body).unwrap();
        assert!((volume - expected).abs() <= 1e-12 * expected, "{volume}");
    }
}

#[test]
fn planar_volume_stays_exact_far_from_the_origin() {
    let points = taper_points()
        .iter()
        .map(|[x, y, z]| [x + 500_000.1, y + 40.3, z - 700_000.7])
        .collect::<Vec<_>>();
    let volume = planar_volume(&solid(&points, &BOX_FACES)).unwrap();
    assert!((volume - 28.0).abs() <= 1e-10, "{volume}");
}

#[test]
fn height_bounds_are_the_lowest_and_highest_corner() {
    for (body, top) in [(ridged(5.0), 5.0), (stepped(), 4.0), (chamfered(), 3.0)] {
        let bounds = height_bounds(&body).unwrap();
        assert_eq!([bounds.lo, bounds.hi], [0.0, top]);
    }
}

#[test]
fn face_list_carries_each_name_normal_area_and_corner() {
    let body = solid(&box_points(), &BOX_FACES);
    let faces = polyhedron_faces(&body).unwrap();
    let expected = [
        ([0.0, -1.0, 0.0], 16.0),
        ([0.0, 1.0, 0.0], 16.0),
        ([0.0, 0.0, -1.0], 12.0),
        ([1.0, 0.0, 0.0], 12.0),
        ([0.0, 0.0, 1.0], 12.0),
        ([-1.0, 0.0, 0.0], 12.0),
    ];
    assert_eq!(faces.len(), expected.len());
    for (index, (face, (normal, area))) in faces.iter().zip(expected).enumerate() {
        assert_eq!(face.name, format!("face-{index}"));
        let mut agrees = face.normal.iter().zip(normal);
        assert!(agrees.all(|(got, want)| (got - want).abs() <= 1e-12));
        assert!((face.area - area).abs() <= 1e-12);
        let ring = BOX_FACES[index].iter().rev().copied().collect::<Vec<_>>();
        assert_eq!(face.corners, ring);
        assert!(face.holes.is_empty());
    }
}

#[test]
fn face_list_gives_the_courtyard_top_its_hole_and_its_net_area() {
    let body = holed_courtyard();
    let faces = polyhedron_faces(&body).unwrap();
    let level = |corner: &u32| body.topology.vertices[*corner as usize].position[1];
    let tops = faces
        .iter()
        .filter(|face| face.normal[1] > 0.5)
        .collect::<Vec<_>>();
    assert_eq!(tops.len(), 1);
    assert_eq!(tops[0].corners.len(), 4);
    assert_eq!(tops[0].holes.len(), 1);
    assert_eq!(tops[0].holes[0].len(), 4);
    assert!((tops[0].area - 12.0).abs() <= 1e-12);
    let rings = std::iter::once(&tops[0].corners).chain(&tops[0].holes);
    assert!(rings.flatten().all(|corner| level(corner) == 3.0));
}

#[test]
fn a_curved_body_and_a_height_that_is_not_a_number_are_refused() {
    let accuracy = Accuracy::STANDARD;
    let round = cylinder("round".into(), Frame3::IDENTITY, 1.0, 2.0, accuracy).unwrap();
    let refusals = [
        section_at_height(&round, 1.0, accuracy).err(),
        plan_outline(&round, accuracy).err(),
        height_bounds(&round).err(),
        planar_volume(&round).err(),
        polyhedron_faces(&round).err(),
    ];
    for refusal in refusals {
        assert!(matches!(
            refusal,
            Some(GeometryError::UnsupportedGeometry(_))
        ));
    }
    let body = solid(&box_points(), &BOX_FACES);
    assert!(section_at_height(&body, f64::NAN, accuracy).is_err());
}
