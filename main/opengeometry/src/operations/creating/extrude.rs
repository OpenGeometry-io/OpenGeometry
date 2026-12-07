use super::holes::{check_annular, check_circle_hole, check_layout};
use super::profile::{check_lines, edges, profile_frame, ProfileLoop};
use crate::brep::{Accuracy, BrepEnvelope, BuiltFaceId, Frame3};
use crate::math::{add, cross, dot, norm, scale, sub, Point3};
use crate::operations::{invalid, OperationError};
use crate::primitives;

pub(crate) struct ExtrusionFaces {
    pub(crate) start_cap: BuiltFaceId,
    pub(crate) end_cap: BuiltFaceId,
    pub(crate) rings: Vec<Option<primitives::ExtrusionRingFaces>>,
}

pub(crate) fn build(
    id: String,
    outer: ProfileLoop,
    holes: Vec<ProfileLoop>,
    distance: f64,
    accuracy: Accuracy,
) -> Result<BrepEnvelope, OperationError> {
    build_with_faces(id, outer, holes, distance, accuracy, false).map(|(brep, _)| brep)
}

pub(crate) fn build_with_faces(
    id: String,
    outer: ProfileLoop,
    holes: Vec<ProfileLoop>,
    distance: f64,
    accuracy: Accuracy,
    record_sides: bool,
) -> Result<(BrepEnvelope, ExtrusionFaces), OperationError> {
    if !distance.is_finite() || distance.abs() <= 4.0 * accuracy.geometric {
        return Err(invalid("extrusion distance is below geometric resolution"));
    }
    let mut frame = profile_frame(&outer, accuracy.geometric)?;
    check_lines(&outer, frame, accuracy.geometric)?;
    check_holes(&outer, &holes, frame, accuracy)?;
    let original_origin = frame.origin;
    if distance < 0.0 {
        frame.origin = add(frame.origin, scale(frame.z, distance));
    }
    let (brep, caps, sides) = build_profile_solid(
        id,
        &outer,
        &holes,
        frame,
        original_origin,
        distance.abs(),
        accuracy,
        record_sides,
    )?;

    let mut faces = ExtrusionFaces {
        start_cap: caps.bottom,
        end_cap: caps.top,
        rings: Vec::new(),
    };
    if distance < 0.0 {
        std::mem::swap(&mut faces.start_cap, &mut faces.end_cap);
    }
    if record_sides {
        let mut sides = sides.into_iter();
        faces.rings = std::iter::once(&outer)
            .chain(&holes)
            .map(|profile| {
                let ring = sides.next();
                match profile {
                    ProfileLoop::Circle { .. } => None,
                    _ => ring,
                }
            })
            .collect();
    }
    Ok((brep, faces))
}

fn build_profile_solid(
    id: String,
    outer: &ProfileLoop,
    holes: &[ProfileLoop],
    frame: Frame3,
    original_origin: Point3,
    height: f64,
    accuracy: Accuracy,
    record_sides: bool,
) -> Result<primitives::ExtrusionBuild, OperationError> {
    Ok(match (outer, holes) {
        (ProfileLoop::Circle { radius, .. }, []) => {
            let (brep, bottom, top) =
                primitives::cylinder_with_caps(id, frame, *radius, height, accuracy)?;
            (brep, primitives::ExtrusionCaps { bottom, top }, Vec::new())
        }
        (
            ProfileLoop::Circle { radius, .. },
            [ProfileLoop::Circle {
                frame: inner_frame,
                radius: inner_radius,
            }],
        ) if norm(sub(inner_frame.origin, original_origin)) <= 4.0 * accuracy.geometric => {
            let (brep, caps) = primitives::cylinder_with_circular_hole_with_caps(
                id,
                frame,
                frame,
                *inner_radius,
                *radius,
                height,
                accuracy,
            )?;
            (brep, caps, Vec::new())
        }
        (ProfileLoop::Lines(outer_points), _)
            if holes
                .iter()
                .all(|hole| matches!(hole, ProfileLoop::Lines(_))) =>
        {
            let mapped = |points: &[Point3]| {
                points
                    .iter()
                    .map(|point| {
                        let local = frame.local(*point);
                        [local[0], local[1]]
                    })
                    .collect()
            };
            primitives::linear_extrusion_with_faces(
                id,
                frame,
                mapped(outer_points),
                holes
                    .iter()
                    .filter_map(|hole| match hole {
                        ProfileLoop::Lines(points) => Some(mapped(points)),
                        _ => None,
                    })
                    .collect(),
                height,
                accuracy,
                record_sides,
            )?
        }
        _ => primitives::arc_edged_extrusion_with_faces(
            id,
            frame,
            edges(outer, frame),
            holes.iter().map(|hole| edges(hole, frame)).collect(),
            height,
            accuracy,
            record_sides,
        )?,
    })
}

fn check_holes(
    outer: &ProfileLoop,
    holes: &[ProfileLoop],
    frame: Frame3,
    accuracy: Accuracy,
) -> Result<(), OperationError> {
    for hole in holes {
        check_lines(hole, frame, accuracy.geometric)?;
        match hole {
            ProfileLoop::Circle {
                frame: circle,
                radius,
            } => check_circle_hole(*circle, *radius, frame, accuracy.geometric)?,
            ProfileLoop::Lines(points) => {
                for point in points {
                    if dot(sub(*point, frame.origin), frame.z).abs() > 4.0 * accuracy.geometric {
                        return Err(invalid("hole is not coplanar"));
                    }
                }
            }
            ProfileLoop::Curves(edges) => {
                let resolution = 4.0 * accuracy.geometric;
                if edges.iter().any(|edge| {
                    dot(sub(edge.from, frame.origin), frame.z).abs() > resolution
                        || edge.arc.is_some_and(|arc| {
                            arc.radius * norm(cross(arc.axis, frame.z)) > resolution
                        })
                }) {
                    return Err(invalid("hole is not coplanar"));
                }
            }
        }
    }
    check_annular(outer, holes, accuracy.geometric)?;
    check_layout(outer, holes, frame, accuracy.geometric)
}
