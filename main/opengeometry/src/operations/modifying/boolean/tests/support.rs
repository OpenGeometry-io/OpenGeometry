use crate::brep::{Accuracy, BrepEnvelope, Frame3, Orientation, SurfaceGeometry};
use crate::math::{add, cross, dot, norm, scale, sub, Point3};
use crate::operations::modifying::boolean::dispatch::boolean_brep_with_handlers;
use crate::operations::modifying::boolean::types::BooleanOp;
use crate::primitives;
use crate::tessellation::tessellate;

pub(super) fn sphere(id: &str, center: Point3, radius: f64) -> BrepEnvelope {
    primitives::sphere(
        id.into(),
        Frame3 {
            origin: center,
            ..Frame3::IDENTITY
        },
        radius,
        Accuracy {
            geometric: 1e-9,
            intersection: 1e-10,
            tessellation: 0.01,
            exchange: 1e-5,
        },
    )
    .unwrap()
}

pub(super) fn cylinder(id: &str, origin_z: f64, height: f64, reverse: bool) -> BrepEnvelope {
    let frame = if reverse {
        Frame3 {
            origin: [0.0, 0.0, origin_z],
            x: [1.0, 0.0, 0.0],
            y: [0.0, -1.0, 0.0],
            z: [0.0, 0.0, -1.0],
        }
    } else {
        Frame3 {
            origin: [0.0, 0.0, origin_z],
            ..Frame3::IDENTITY
        }
    };
    primitives::cylinder(
        id.into(),
        frame,
        1.0,
        height,
        Accuracy {
            geometric: 1e-9,
            intersection: 1e-10,
            tessellation: 0.01,
            exchange: 1e-5,
        },
    )
    .unwrap()
}

pub(super) fn ring_against_normal(brep: &BrepEnvelope) -> Option<String> {
    let topology = &brep.topology;
    topology.faces.iter().find_map(|face| {
        let SurfaceGeometry::Plane { frame } = brep.geometry.surface(face.surface).unwrap() else {
            return None;
        };
        let sense = if face.sense == Orientation::Forward {
            1.0
        } else {
            -1.0
        };
        let rings = std::iter::once((face.trim.outer, sense))
            .chain(face.trim.holes.iter().map(|&hole| (hole, -sense)));
        rings.into_iter().find_map(|(ring, turn)| {
            let start = topology.loops[ring as usize].start_halfedge;
            let mut points = Vec::new();
            let mut index = start;
            loop {
                let halfedge = &topology.halfedges[index as usize];
                points.push(topology.vertices[halfedge.from as usize].position);
                index = halfedge.next.unwrap();
                if index == start {
                    break;
                }
            }
            let area = points.windows(2).fold([0.0; 3], |sum, pair| {
                add(sum, cross(sub(pair[0], points[0]), sub(pair[1], points[0])))
            });
            let agreement = dot(area, scale(frame.z, turn)) / norm(area);
            (agreement.is_nan() || agreement < 1.0 - 1.0e-6)
                .then(|| format!("face {}: agreement {agreement}, {points:?}", face.key))
        })
    })
}

pub(super) fn volume(brep: &BrepEnvelope) -> f64 {
    volume_at_deflection(brep, 0.02)
}

pub(super) fn volume_at_deflection(brep: &BrepEnvelope, deflection: f64) -> f64 {
    let mesh = tessellate(brep, deflection, 2_000_000).unwrap();
    mesh.indices
        .chunks_exact(3)
        .map(|ids| {
            let points: [Point3; 3] = std::array::from_fn(|i| {
                let start = ids[i] as usize * 3;
                [
                    mesh.positions[start],
                    mesh.positions[start + 1],
                    mesh.positions[start + 2],
                ]
            });
            dot(points[0], cross(points[1], points[2])) / 6.0
        })
        .sum()
}

pub(super) fn extrusion(id: &str, outer: Vec<[f64; 2]>, holes: Vec<Vec<[f64; 2]>>) -> BrepEnvelope {
    extrusion_span(id, 0.0, 3.0, outer, holes)
}

pub(super) fn extrusion_span(
    id: &str,
    origin_z: f64,
    height: f64,
    outer: Vec<[f64; 2]>,
    holes: Vec<Vec<[f64; 2]>>,
) -> BrepEnvelope {
    primitives::linear_extrusion(
        id.into(),
        Frame3 {
            origin: [0.0, 0.0, origin_z],
            ..Frame3::IDENTITY
        },
        outer,
        holes,
        height,
        Accuracy {
            geometric: 1.0e-9,
            intersection: 1.0e-10,
            tessellation: 0.01,
            exchange: 1.0e-5,
        },
    )
    .unwrap()
}

pub(super) fn assert_prismatic_volume(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    expected: f64,
) {
    let (result, handlers) =
        boolean_brep_with_handlers(a, b, operation, "prismatic".into()).unwrap();
    assert_eq!(handlers, ["prismatic_curved_boolean"]);
    result.brep.validate().unwrap();
    assert_eq!(result.brep.solids.len(), 1);
    assert!(result
        .brep
        .topology
        .shells
        .iter()
        .all(|shell| shell.is_closed));
    let measured = volume_at_deflection(&result.brep, 1e-4).abs();
    assert!(
        (measured - expected).abs() <= 1e-3 * expected,
        "{measured} != {expected}"
    );
}
