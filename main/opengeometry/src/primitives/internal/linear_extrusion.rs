use super::extruded_loop::{
    add_plane_side, ExtrudedLoop, ExtrusionBuild, ExtrusionCaps, ExtrusionRingFaces, SideFace,
};
use crate::brep::{
    dimensions, padded_uv_bounds, plane_boundary, unit, Accuracy, BrepEnvelope, Builder,
    CurveGeometry, Frame3, GeometryError, Orientation, SurfaceGeometry, Use,
};
use crate::geom2d::{crossing_margin, nearby_boxes, Nearby, Pt2};
use crate::math::{norm, scale, sub, Interval};
use crate::primitives::profile::{
    loops_touch, orient_profile_loop, profile_point_inside, validate_profile_loop,
};

pub fn linear_extrusion(
    id: String,
    frame: Frame3,
    outer: Vec<[f64; 2]>,
    holes: Vec<Vec<[f64; 2]>>,
    height: f64,
    accuracy: Accuracy,
) -> Result<BrepEnvelope, GeometryError> {
    linear_extrusion_with_faces(id, frame, outer, holes, height, accuracy, false)
        .map(|(brep, _, _)| brep)
}

pub(crate) fn linear_extrusion_with_faces(
    id: String,
    frame: Frame3,
    outer: Vec<[f64; 2]>,
    holes: Vec<Vec<[f64; 2]>>,
    height: f64,
    accuracy: Accuracy,
    record_sides: bool,
) -> Result<ExtrusionBuild, GeometryError> {
    frame.validate()?;
    accuracy.validate()?;
    dimensions(&[height])?;
    if height <= 4.0 * accuracy.geometric {
        return Err(GeometryError::UnresolvedIntersection(
            "extrusion height is below geometric resolution".into(),
        ));
    }
    check_loops(&outer, &holes, accuracy.geometric)?;
    let mut sides = Vec::new();
    let mut loops = std::iter::once(outer).chain(holes).collect::<Vec<_>>();
    for (index, points) in loops.iter_mut().enumerate() {
        let reversed = orient_profile_loop(points, index == 0);
        if record_sides {
            sides.push(ExtrusionRingFaces::new(points.len(), reversed));
        }
    }
    let mut builder = Builder::new(id, accuracy)?;
    let built = add_extrusion_loops(&mut builder, frame, &loops, height)?;

    let top_bounds = padded_uv_bounds(loops.iter().flatten(), accuracy.geometric);
    let bottom_bounds = [top_bounds[0], [-top_bounds[1][1], -top_bounds[1][0]]];
    let mut top_frame = frame;
    top_frame.origin = frame.point([0.0, 0.0, height]);
    let bottom_frame = Frame3 {
        y: scale(frame.y, -1.0),
        z: scale(frame.z, -1.0),
        ..frame
    };
    let caps = add_cap_faces(
        &mut builder,
        &loops,
        &built,
        top_frame,
        bottom_frame,
        top_bounds,
        bottom_bounds,
    )?;
    add_side_faces(
        &mut builder,
        &loops,
        &built,
        frame,
        height,
        accuracy,
        &mut sides,
    )?;
    Ok((builder.finish_solid()?, caps, sides))
}

fn check_loops(outer: &[[f64; 2]], holes: &[Vec<[f64; 2]>], g: f64) -> Result<(), GeometryError> {
    validate_profile_loop(outer, g, "outer profile")?;
    for (index, hole) in holes.iter().enumerate() {
        validate_profile_loop(hole, g, &format!("profile hole {index}"))?;
        if !profile_point_inside(hole[0], outer) || loops_touch(outer, hole, g) {
            return Err(GeometryError::InvalidGeometry(format!(
                "profile hole {index} is not strictly inside the outer profile"
            )));
        }
    }
    let near = hole_neighbours(holes, g);
    for first in 0..holes.len() {
        for second in near.of(first).filter(|&second| second > first) {
            if loops_touch(&holes[first], &holes[second], g)
                || profile_point_inside(holes[first][0], &holes[second])
                || profile_point_inside(holes[second][0], &holes[first])
            {
                return Err(GeometryError::InvalidGeometry(format!(
                    "profile holes {first} and {second} overlap or nest"
                )));
            }
        }
    }
    Ok(())
}

fn add_extrusion_loops(
    builder: &mut Builder,
    frame: Frame3,
    loops: &[Vec<[f64; 2]>],
    height: f64,
) -> Result<Vec<ExtrudedLoop>, GeometryError> {
    let mut built = Vec::with_capacity(loops.len());
    for points in loops {
        let bottom_vertices = points
            .iter()
            .map(|point| builder.vertex(frame.point([point[0], point[1], 0.0])))
            .collect::<Vec<_>>();
        let top_vertices = points
            .iter()
            .map(|point| builder.vertex(frame.point([point[0], point[1], height])))
            .collect::<Vec<_>>();
        let mut bottom_edges = Vec::with_capacity(points.len());
        let mut top_edges = Vec::with_capacity(points.len());
        let mut vertical_edges = Vec::with_capacity(points.len());
        for index in 0..points.len() {
            let next = (index + 1) % points.len();
            let direction = unit(sub(
                builder.brep.topology.vertices[bottom_vertices[next] as usize].position,
                builder.brep.topology.vertices[bottom_vertices[index] as usize].position,
            ))?;
            let length = norm(sub(
                builder.brep.topology.vertices[bottom_vertices[next] as usize].position,
                builder.brep.topology.vertices[bottom_vertices[index] as usize].position,
            ));
            bottom_edges.push(builder.edge(
                CurveGeometry::Line {
                    origin:
                        builder.brep.topology.vertices[bottom_vertices[index] as usize].position,
                    direction,
                },
                Interval::new(0.0, length)?,
                false,
            ));
            top_edges.push(builder.edge(
                CurveGeometry::Line {
                    origin: builder.brep.topology.vertices[top_vertices[index] as usize].position,
                    direction,
                },
                Interval::new(0.0, length)?,
                false,
            ));
            vertical_edges.push(builder.edge(
                CurveGeometry::Line {
                    origin:
                        builder.brep.topology.vertices[bottom_vertices[index] as usize].position,
                    direction: frame.z,
                },
                Interval::new(0.0, height)?,
                false,
            ));
        }
        built.push(ExtrudedLoop {
            bottom_vertices,
            top_vertices,
            bottom_edges,
            top_edges,
            vertical_edges,
        });
    }
    Ok(built)
}

fn add_cap_faces(
    builder: &mut Builder,
    loops: &[Vec<[f64; 2]>],
    built: &[ExtrudedLoop],
    top_frame: Frame3,
    bottom_frame: Frame3,
    top_bounds: [[f64; 2]; 2],
    bottom_bounds: [[f64; 2]; 2],
) -> Result<ExtrusionCaps, GeometryError> {
    let top_outer = cap_uses(builder, &loops[0], &built[0], true, top_frame, bottom_frame)?;
    let top_holes = loops[1..]
        .iter()
        .zip(&built[1..])
        .map(|(points, profile)| cap_uses(builder, points, profile, true, top_frame, bottom_frame))
        .collect::<Result<Vec<_>, _>>()?;
    let top = builder.face_with_holes_id(
        "top",
        SurfaceGeometry::Plane { frame: top_frame },
        top_bounds,
        top_outer,
        top_holes,
    )?;
    let bottom_outer = cap_uses(
        builder,
        &loops[0],
        &built[0],
        false,
        top_frame,
        bottom_frame,
    )?;
    let bottom_holes = loops[1..]
        .iter()
        .zip(&built[1..])
        .map(|(points, profile)| cap_uses(builder, points, profile, false, top_frame, bottom_frame))
        .collect::<Result<Vec<_>, _>>()?;
    let bottom = builder.face_with_holes_id(
        "bottom",
        SurfaceGeometry::Plane {
            frame: bottom_frame,
        },
        bottom_bounds,
        bottom_outer,
        bottom_holes,
    )?;
    Ok(ExtrusionCaps { bottom, top })
}

fn cap_uses(
    builder: &Builder,
    points: &[[f64; 2]],
    profile: &ExtrudedLoop,
    top: bool,
    top_frame: Frame3,
    bottom_frame: Frame3,
) -> Result<Vec<Use>, GeometryError> {
    let count = points.len();
    (0..count)
        .map(|offset| {
            let index = if top { offset } else { count - 1 - offset };
            let next = (index + 1) % count;
            if top {
                plane_boundary(
                    builder,
                    top_frame,
                    profile.top_edges[index],
                    profile.top_vertices[index],
                    profile.top_vertices[next],
                    Orientation::Forward,
                )
            } else {
                plane_boundary(
                    builder,
                    bottom_frame,
                    profile.bottom_edges[index],
                    profile.bottom_vertices[next],
                    profile.bottom_vertices[index],
                    Orientation::Reverse,
                )
            }
        })
        .collect()
}

fn add_side_faces(
    builder: &mut Builder,
    loops: &[Vec<[f64; 2]>],
    built: &[ExtrudedLoop],
    frame: Frame3,
    height: f64,
    accuracy: Accuracy,
    sides: &mut [ExtrusionRingFaces],
) -> Result<(), GeometryError> {
    for (loop_index, (points, profile)) in loops.iter().zip(built).enumerate() {
        for index in 0..points.len() {
            let next = (index + 1) % points.len();
            let bottom_from = profile.bottom_vertices[index];
            let bottom_to = profile.bottom_vertices[next];
            let top_from = profile.top_vertices[index];
            let top_to = profile.top_vertices[next];
            let side = SideFace {
                frame,
                height,
                g: accuracy.geometric,
                loop_index,
                index,
                next,
                bottom_from,
                bottom_to,
                top_from,
                top_to,
            };
            let face = add_plane_side(builder, profile, &side)?;
            if let Some(ring) = sides.get_mut(loop_index) {
                ring.faces.push(face);
            }
        }
        if let Some(ring) = sides.get_mut(loop_index) {
            if ring.direction == Orientation::Reverse {
                ring.faces.reverse();
                ring.faces.rotate_left(1);
            }
        }
    }
    Ok(())
}

fn hole_neighbours(holes: &[Vec<[f64; 2]>], tolerance: f64) -> Nearby {
    let boxes = holes
        .iter()
        .map(|hole| {
            let (xs, ys) = (
                hole.iter().map(|point| point[0]),
                hole.iter().map(|point| point[1]),
            );
            [
                xs.clone().fold(f64::INFINITY, f64::min),
                xs.fold(f64::NEG_INFINITY, f64::max),
                ys.clone().fold(f64::INFINITY, f64::min),
                ys.fold(f64::NEG_INFINITY, f64::max),
            ]
        })
        .collect::<Vec<_>>();
    let edges = holes.iter().flat_map(|hole| {
        hole.iter()
            .zip(hole.iter().cycle().skip(1))
            .map(|(from, to)| (Pt2::new(from[0], from[1]), Pt2::new(to[0], to[1])))
    });
    nearby_boxes(&boxes, crossing_margin(edges, tolerance))
}
