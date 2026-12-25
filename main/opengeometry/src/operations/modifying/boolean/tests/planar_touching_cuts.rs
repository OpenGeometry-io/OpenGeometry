use super::support::volume;
use crate::brep::{Accuracy, BrepEnvelope, Frame3, GeometryError};
use crate::math::Point3;
use crate::operations::modifying::boolean::multi_tool::multi_tool_boolean;
use crate::operations::modifying::boolean::types::BooleanOp;
use crate::primitives;
use crate::query::{classify_point, PointClassification};

const FLUSH: [f64; 2] = [0.0, 0.2];
const PAST_BOTH_SIDES: [f64; 2] = [-1.0, 1.0];

struct Cut {
    x: [f64; 2],
    z: [f64; 2],
}

const fn cut(x0: f64, x1: f64, z0: f64, z1: f64) -> Cut {
    Cut {
        x: [x0, x1],
        z: [z0, z1],
    }
}

fn prism(
    id: &str,
    frame: Frame3,
    height: f64,
    outer: &[[f64; 2]],
    holes: &[Vec<[f64; 2]>],
    unit: f64,
) -> BrepEnvelope {
    let ring = |ring: &[[f64; 2]]| ring.iter().map(|point| point.map(|v| v * unit)).collect();
    primitives::linear_extrusion(
        id.into(),
        Frame3 {
            origin: frame.origin.map(|v| v * unit),
            ..frame
        },
        ring(outer),
        holes.iter().map(|hole| ring(hole)).collect(),
        height * unit,
        Accuracy {
            geometric: 1.0e-9,
            intersection: 1.0e-10,
            tessellation: 0.01,
            exchange: 1.0e-5,
        },
    )
    .unwrap()
}

fn upright(outer: &[[f64; 2]], holes: &[Vec<[f64; 2]>], unit: f64) -> BrepEnvelope {
    prism("host", Frame3::IDENTITY, 3.0, outer, holes, unit)
}

fn slanted_end(unit: f64) -> BrepEnvelope {
    let plan = [[0.0, 0.0], [4.0, 0.0], [3.8, 0.2], [0.0, 0.2]];
    upright(&plan, &[], unit)
}

fn slanted_start(unit: f64) -> BrepEnvelope {
    let plan = [[0.0, 0.0], [4.0, 0.0], [4.0, 0.2], [0.2, 0.2]];
    upright(&plan, &[], unit)
}

fn boxes(cuts: &[Cut], depth: [f64; 2], unit: f64) -> Vec<BrepEnvelope> {
    cuts.iter()
        .enumerate()
        .map(|(index, Cut { x, z })| {
            let frame = Frame3 {
                origin: [0.0, 0.0, z[0]],
                ..Frame3::IDENTITY
            };
            let plan = [
                [x[0], depth[0]],
                [x[1], depth[0]],
                [x[1], depth[1]],
                [x[0], depth[1]],
            ];
            prism(
                &format!("cut-{index}"),
                frame,
                z[1] - z[0],
                &plan,
                &[],
                unit,
            )
        })
        .collect()
}

fn subtract(host: &BrepEnvelope, cuts: &[BrepEnvelope]) -> Result<BrepEnvelope, GeometryError> {
    multi_tool_boolean(host, cuts, BooleanOp::Subtraction, "cut".into())
        .result
        .map(|result| result.brep)
}

fn assert_one_opening(host: &BrepEnvelope, mut cuts: Vec<BrepEnvelope>, seams: &[Point3]) {
    let removed: f64 = cuts.iter().map(|cut| volume(cut).abs()).sum();
    assert_cut(host, &cuts, seams, removed);
    cuts.reverse();
    assert_cut(host, &cuts, seams, removed);
}

fn assert_cut(host: &BrepEnvelope, cuts: &[BrepEnvelope], seams: &[Point3], removed: f64) {
    let together = subtract(host, cuts).unwrap();
    let in_turn = cuts.iter().fold(host.clone(), |current, cut| {
        subtract(&current, std::slice::from_ref(cut)).unwrap()
    });
    let whole = volume(host).abs();
    for result in [together, in_turn] {
        result.validate().unwrap();
        assert_eq!(result.solids.len(), 1);
        assert_eq!(result.topology.shells.len(), 1);
        assert!(result.topology.shells[0].is_closed);
        assert!((volume(&result).abs() - (whole - removed)).abs() < 1.0e-8 * whole);
        for seam in seams {
            assert_eq!(
                classify_point(&result, *seam).unwrap(),
                PointClassification::Outside
            );
        }
    }
}

#[test]
fn equal_boxes_touching_along_a_face_cut_one_opening() {
    for unit in [1.0, 1000.0, 0.001] {
        for host in [slanted_end(unit), slanted_start(unit)] {
            for spans in [
                [cut(1.0, 2.0, 1.0, 2.0), cut(2.0, 3.0, 1.0, 2.0)],
                [cut(1.0, 2.0, 1.0, 2.0), cut(2.0, 3.0, 1.0, 2.5)],
                [cut(1.0, 2.0, 1.0, 2.0), cut(2.0, 3.0, 0.5, 2.0)],
            ] {
                assert_one_opening(
                    &host,
                    boxes(&spans, FLUSH, unit),
                    &[[2.0, 0.1, 1.5].map(|v| v * unit)],
                );
            }
        }
    }
}

#[test]
fn touching_boxes_of_unequal_width_or_in_a_cuboid_cut_one_opening() {
    let seam = [[2.0, 0.1, 1.5]];
    let unequal = [cut(1.0, 2.0, 1.0, 2.0), cut(2.0, 2.8, 1.0, 2.0)];
    assert_one_opening(&slanted_end(1.0), boxes(&unequal, FLUSH, 1.0), &seam);
    let cuboid = upright(&[[0.0, 0.0], [4.0, 0.0], [4.0, 0.2], [0.0, 0.2]], &[], 1.0);
    let equal = [cut(1.0, 2.0, 1.0, 2.0), cut(2.0, 3.0, 1.0, 2.0)];
    assert_one_opening(&cuboid, boxes(&equal, FLUSH, 1.0), &seam);
}

fn row<const N: usize>(starts: [f64; N], width: f64) -> Vec<Cut> {
    starts
        .iter()
        .map(|start| cut(*start, start + width, 1.0, 2.0))
        .collect()
}

#[test]
fn boxes_touching_in_a_row_or_a_grid_cut_one_opening() {
    let grid = vec![
        cut(1.0, 2.0, 0.5, 1.5),
        cut(2.0, 3.0, 0.5, 1.5),
        cut(1.0, 2.0, 1.5, 2.5),
        cut(2.0, 3.0, 1.5, 2.5),
    ];
    for (cuts, removed, seams) in [
        (row([0.5, 1.5, 2.5], 1.0), 0.6, vec![1.5, 2.5]),
        (row([0.5, 2.5, 1.5], 1.0), 0.6, vec![1.5, 2.5]),
        (row([1.5, 0.5, 2.5], 1.0), 0.6, vec![1.5, 2.5]),
        (
            row([0.5, 1.25, 2.0, 2.75], 0.75),
            0.6,
            vec![1.25, 2.0, 2.75],
        ),
        (grid, 0.8, vec![1.5, 2.0, 2.5]),
    ] {
        let seams = seams.iter().map(|x| [*x, 0.1, 1.5]).collect::<Vec<_>>();
        for depth in [FLUSH, PAST_BOTH_SIDES] {
            let cuts = boxes(&cuts, depth, 1.0);
            assert_cut(&slanted_end(1.0), &cuts, &seams, removed);
        }
    }
}

#[test]
fn a_cap_sampled_on_the_seam_of_two_coplanar_host_faces_lists_both() {
    let split = 2.0 / 3.0;
    let accuracy = slanted_end(1.0).accuracy;
    let host = primitives::polyhedron(
        "host".into(),
        &[
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [3.8, 0.2, 0.0],
            [0.0, 0.2, 0.0],
            [0.0, 0.0, 1.0],
            [split, 0.0, 1.0],
            [2.0, 0.0, 1.0],
            [2.0, 0.2, 1.0],
            [split, 0.2, 1.0],
            [0.0, 0.2, 1.0],
            [2.0, 0.0, 3.0],
            [4.0, 0.0, 3.0],
            [3.8, 0.2, 3.0],
            [2.0, 0.2, 3.0],
        ],
        &[
            vec![3, 2, 1, 0],
            vec![0, 1, 11, 10, 6, 5, 4],
            vec![1, 2, 12, 11],
            vec![2, 3, 9, 8, 7, 13, 12],
            vec![3, 0, 4, 9],
            vec![4, 5, 8, 9],
            vec![5, 6, 7, 8],
            vec![7, 6, 10, 13],
            vec![10, 11, 12, 13],
        ],
        accuracy,
    )
    .unwrap();
    let cuts = boxes(&[cut(2.5, 3.5, 1.5, 2.5)], FLUSH, 1.0);
    assert_cut(&host, &cuts, &[], 0.2);
    let result = subtract(&host, &cuts).unwrap();
    assert_eq!(flat_face_source_counts(&result, 1.0), [2]);
}

fn flat_face_source_counts(brep: &BrepEnvelope, level: f64) -> Vec<usize> {
    let topology = &brep.topology;
    topology
        .faces
        .iter()
        .filter(|face| {
            topology
                .halfedges
                .iter()
                .filter(|edge| edge.face == Some(face.id))
                .all(|edge| topology.vertices[edge.from as usize].position[2] == level)
        })
        .map(|face| face.provenance.sources.len())
        .collect()
}

#[test]
fn touching_boxes_at_the_end_face_of_the_host_cut_one_opening() {
    let cuts = [cut(3.0, 4.0, 1.0, 2.0), cut(2.0, 3.0, 1.0, 2.0)];
    assert_one_opening(
        &slanted_start(1.0),
        boxes(&cuts, FLUSH, 1.0),
        &[[3.0, 0.1, 1.5]],
    );
}

#[test]
fn boxes_overlapping_by_the_tolerance_cut_one_opening() {
    let cuts = [cut(1.0, 2.0 + 1.0e-9, 1.0, 2.0), cut(2.0, 3.0, 1.0, 2.0)];
    assert_one_opening(
        &slanted_end(1.0),
        boxes(&cuts, FLUSH, 1.0),
        &[[2.0, 0.1, 1.5]],
    );
}

#[test]
fn touching_boxes_cut_a_host_with_a_slanted_top() {
    let across = Frame3 {
        origin: [0.0, 0.2, 0.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 0.0, 1.0],
        z: [0.0, -1.0, 0.0],
    };
    let section = [[0.0, 0.0], [4.0, 0.0], [4.0, 3.4], [0.0, 3.0]];
    let host = prism("host", across, 0.2, &section, &[], 1.0);
    let cuts = [cut(1.0, 2.0, 1.0, 2.0), cut(2.0, 3.0, 1.0, 2.0)];
    assert_one_opening(&host, boxes(&cuts, FLUSH, 1.0), &[[2.0, 0.1, 1.5]]);
}

#[test]
fn touching_boxes_cut_a_host_beside_and_across_a_hole() {
    let plan = [[0.0, 0.0], [4.0, 0.0], [3.6, 2.0], [0.0, 2.0]];
    let ring = |x0: f64, x1: f64| vec![[x0, 0.8], [x1, 0.8], [x1, 1.2], [x0, 1.2]];
    let cuts = || {
        let spans = [cut(1.0, 2.0, 1.0, 2.0), cut(2.0, 3.0, 1.0, 2.0)];
        boxes(&spans, [0.0, 2.0], 1.0)
    };
    let seams = [[2.0, 0.1, 1.5], [2.0, 1.0, 1.5], [2.0, 1.9, 1.5]];
    assert_one_opening(&upright(&plan, &[ring(0.3, 0.6)], 1.0), cuts(), &seams);
    let host = upright(&plan, &[ring(1.5, 2.5)], 1.0);
    assert_cut(&host, &cuts(), &seams, 4.0 - 0.4);
}

#[test]
fn the_lower_and_the_upper_cap_shared_by_two_cuts_are_one_sourced_face_each() {
    let cuts = [cut(1.0, 2.0, 1.0, 2.0), cut(2.0, 3.0, 1.0, 2.0)];
    let result = subtract(&slanted_end(1.0), &boxes(&cuts, FLUSH, 1.0)).unwrap();
    for level in [1.0, 2.0] {
        assert_eq!(flat_face_source_counts(&result, level), [1]);
    }
}

#[test]
fn boxes_touching_only_along_an_edge_are_refused() {
    let cuts = [cut(1.0, 2.0, 1.0, 2.0), cut(2.0, 3.0, 2.0, 2.8)];
    let error = subtract(&slanted_end(1.0), &boxes(&cuts, FLUSH, 1.0)).unwrap_err();
    assert!(matches!(error, GeometryError::InvalidTopology(_)));
}
