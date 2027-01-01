use super::extrude::{build, build_with_faces};
use super::{LoopArc, LoopEdge, ProfileLoop};
use crate::brep::{BrepEnvelope, BuiltFaceId, Frame3, Orientation, SurfaceGeometry, GROUND};
use crate::{brep::Accuracy, math::Point3};

const OUTER_CLOCKWISE: [[f64; 2]; 4] = [[0., 0.], [0., 6.], [9., 6.], [9., 0.]];
const HOLE_COUNTERCLOCKWISE: [[f64; 2]; 4] = [[2., 2.], [5., 2.], [5., 4.], [2., 4.]];

fn on_plane(point: [f64; 2], y: f64) -> Point3 {
    GROUND.point([point[0], point[1], y])
}

fn lines(points: [[f64; 2]; 4]) -> ProfileLoop {
    ProfileLoop::Lines(points.map(|point| on_plane(point, 0.)).to_vec())
}

fn arc_outline(reversed: bool) -> ProfileLoop {
    let mut outline = OUTER_CLOCKWISE;
    if !reversed {
        outline.reverse();
    }
    let arc_index = if reversed { 0 } else { 2 };
    ProfileLoop::Curves(
        outline
            .into_iter()
            .enumerate()
            .map(|(i, point)| LoopEdge {
                from: on_plane(point, 0.),
                arc: (i == arc_index).then_some(LoopArc {
                    center: on_plane([0., 3.], 0.),
                    axis: GROUND.z,
                    radius: 3.,
                    counter_clockwise: !reversed,
                }),
            })
            .collect(),
    )
}

fn circle(point: [f64; 2], radius: f64) -> ProfileLoop {
    ProfileLoop::Circle {
        frame: Frame3 {
            origin: on_plane(point, 0.),
            ..GROUND
        },
        radius,
    }
}

fn has_directed_edge(body: &BrepEnvelope, face: BuiltFaceId, from: Point3, to: Point3) -> bool {
    let near = |a: Point3, b: Point3| a.iter().zip(b).all(|(a, b)| (*a - b).abs() < 1e-8);
    body.topology.halfedges.iter().any(|edge| {
        edge.face == Some(face.0)
            && near(body.topology.vertices[edge.from as usize].position, from)
            && near(body.topology.vertices[edge.to as usize].position, to)
    })
}

fn cap_y(body: &BrepEnvelope, face: BuiltFaceId) -> f64 {
    let face = &body.topology.faces[face.0 as usize];
    let SurfaceGeometry::Plane { frame } = &body.geometry.surfaces[face.surface as usize] else {
        panic!("reported cap is not planar");
    };
    frame.origin[1]
}

#[test]
fn both_winding_paths_report_each_declared_side() {
    for mixed in [false, true] {
        for reversed in [false, true] {
            let mut outside = OUTER_CLOCKWISE;
            let mut inside = HOLE_COUNTERCLOCKWISE;
            if !reversed {
                outside.reverse();
                inside.reverse();
            }
            let outer = if mixed {
                arc_outline(reversed)
            } else {
                lines(outside)
            };
            let holes = vec![lines(inside)];
            let (body, mapping) = build_with_faces(
                "solid".into(),
                outer.clone(),
                holes.clone(),
                2.,
                Accuracy::STANDARD,
                true,
            )
            .unwrap();
            let legacy = build("solid".into(), outer, holes, 2., Accuracy::STANDARD).unwrap();
            assert_eq!(body.to_json().unwrap(), legacy.to_json().unwrap());
            for (source, mapped) in [outside, inside].into_iter().zip(mapping.rings) {
                let ring = mapped.unwrap();
                let direction = if reversed {
                    Orientation::Reverse
                } else {
                    Orientation::Forward
                };
                assert_eq!(ring.direction, direction);
                assert_eq!(ring.faces.len(), source.len());
                for (edge, face) in ring.faces.into_iter().enumerate() {
                    let from = on_plane(source[edge], 0.);
                    let to = on_plane(source[(edge + 1) % source.len()], 0.);
                    let (from, to) = if reversed { (to, from) } else { (from, to) };
                    assert!(has_directed_edge(&body, face, from, to));
                }
            }
        }
    }
}

#[test]
fn signed_caps_and_analytic_circle_coverage() {
    let square = lines(OUTER_CLOCKWISE);
    let choices = [
        (square.clone(), vec![], vec![true]),
        (
            arc_outline(true),
            vec![circle([4., 3.], 0.5)],
            vec![true, false],
        ),
        (circle([4., 3.], 3.), vec![], vec![false]),
        (
            circle([4., 3.], 3.),
            vec![circle([4., 3.], 1.)],
            vec![false, false],
        ),
    ];
    for (outer, holes, expected_rings) in choices {
        for distance in [-3., 3.] {
            let (body, mapping) = build_with_faces(
                "solid".into(),
                outer.clone(),
                holes.clone(),
                distance,
                Accuracy::STANDARD,
                true,
            )
            .unwrap();
            assert_eq!(cap_y(&body, mapping.start_cap), 0.);
            assert_eq!(cap_y(&body, mapping.end_cap), distance);
            assert_eq!(
                mapping
                    .rings
                    .iter()
                    .map(Option::is_some)
                    .collect::<Vec<_>>(),
                expected_rings
            );
        }
    }
}
