use super::handler_id::HandlerId;
use super::trace::{record_handler, record_optional, Trace};
use crate::brep::{BrepEnvelope, GeometryError, SurfaceGeometry};
use crate::operations::modifying::boolean::general::general_boolean;
use crate::operations::modifying::boolean::handlers::{
    boolean_cylinders, boolean_planar_extrusions, boolean_planar_polyhedra, boolean_spheres,
    conic_box_containment, conic_containment_boolean, cylinder_box_boolean,
    cylinder_conic_containment, generic_multiple_closed_loops_boolean,
    generic_non_intersecting_boolean, generic_single_closed_loop_boolean,
    generic_two_sided_cutter_band_subtraction, prismatic_curved_boolean, sphere_box_boolean,
    sphere_conic_containment, sphere_cylinder_boolean, sphere_torus_containment,
    subtract_arc_extrusion_from_planar_solid, subtract_half_space_from_arc_extrusion,
    subtract_layered_extrusions, subtract_vertical_arc_extrusion, torus_box_containment,
    torus_conic_containment, torus_containment_boolean, torus_cylinder_containment,
};
use crate::operations::modifying::boolean::handlers::{
    prevalidated_boolean_boxes, prevalidated_boolean_rectilinear,
};
use crate::operations::modifying::boolean::operands::all_planar;
use crate::operations::modifying::boolean::types::{BooleanOp, BooleanResult};

#[derive(Clone, Copy, PartialEq, Eq)]
enum OperandFamily {
    Sphere,
    Cylinder,
    Torus,
    Cone,
    Planar,
    Other,
}

fn operand_family(body: &BrepEnvelope) -> OperandFamily {
    match body.geometry.surfaces.first() {
        Some(SurfaceGeometry::Sphere { .. }) => OperandFamily::Sphere,
        Some(SurfaceGeometry::Cylinder { .. }) => OperandFamily::Cylinder,
        Some(SurfaceGeometry::Torus { .. }) => OperandFamily::Torus,
        Some(SurfaceGeometry::Cone { .. }) => OperandFamily::Cone,
        Some(_) if all_planar(body) => OperandFamily::Planar,
        _ => OperandFamily::Other,
    }
}

type BooleanHandler =
    fn(&BrepEnvelope, &BrepEnvelope, BooleanOp, String) -> Result<BooleanResult, GeometryError>;

struct FamilyHandler {
    pair: [OperandFamily; 2],
    symmetric: bool,
    name: HandlerId,
    call: BooleanHandler,
}

const FAMILY_HANDLERS: &[FamilyHandler] = &[
    FamilyHandler {
        pair: [OperandFamily::Sphere, OperandFamily::Cylinder],
        symmetric: true,
        name: HandlerId::SphereCylinderBoolean,
        call: sphere_cylinder_boolean,
    },
    FamilyHandler {
        pair: [OperandFamily::Sphere, OperandFamily::Cone],
        symmetric: true,
        name: HandlerId::SphereConicContainment,
        call: sphere_conic_containment,
    },
    FamilyHandler {
        pair: [OperandFamily::Cylinder, OperandFamily::Cone],
        symmetric: true,
        name: HandlerId::CylinderConicContainment,
        call: cylinder_conic_containment,
    },
    FamilyHandler {
        pair: [OperandFamily::Cone, OperandFamily::Planar],
        symmetric: true,
        name: HandlerId::ConicBoxContainment,
        call: conic_box_containment,
    },
    FamilyHandler {
        pair: [OperandFamily::Sphere, OperandFamily::Torus],
        symmetric: true,
        name: HandlerId::SphereTorusContainment,
        call: sphere_torus_containment,
    },
    FamilyHandler {
        pair: [OperandFamily::Cylinder, OperandFamily::Torus],
        symmetric: true,
        name: HandlerId::TorusCylinderContainment,
        call: torus_cylinder_containment,
    },
    FamilyHandler {
        pair: [OperandFamily::Planar, OperandFamily::Torus],
        symmetric: true,
        name: HandlerId::TorusBoxContainment,
        call: torus_box_containment,
    },
    FamilyHandler {
        pair: [OperandFamily::Cone, OperandFamily::Torus],
        symmetric: true,
        name: HandlerId::TorusConicContainment,
        call: torus_conic_containment,
    },
    FamilyHandler {
        pair: [OperandFamily::Torus, OperandFamily::Torus],
        symmetric: false,
        name: HandlerId::TorusContainmentBoolean,
        call: torus_containment_boolean,
    },
    FamilyHandler {
        pair: [OperandFamily::Cone, OperandFamily::Cone],
        symmetric: false,
        name: HandlerId::ConicContainmentBoolean,
        call: conic_containment_boolean,
    },
    FamilyHandler {
        pair: [OperandFamily::Sphere, OperandFamily::Planar],
        symmetric: true,
        name: HandlerId::SphereBoxBoolean,
        call: sphere_box_boolean,
    },
    FamilyHandler {
        pair: [OperandFamily::Cylinder, OperandFamily::Planar],
        symmetric: true,
        name: HandlerId::CylinderBoxBoolean,
        call: cylinder_box_boolean,
    },
    FamilyHandler {
        pair: [OperandFamily::Cylinder, OperandFamily::Cylinder],
        symmetric: false,
        name: HandlerId::BooleanCylinders,
        call: boolean_cylinders,
    },
];

struct BoxHandler {
    name: HandlerId,
    operations: &'static [BooleanOp],
    call: BooleanHandler,
}

const EVERY_OPERATION: &[BooleanOp] = &[
    BooleanOp::Union,
    BooleanOp::Intersection,
    BooleanOp::Subtraction,
];
const SUBTRACTION: &[BooleanOp] = &[BooleanOp::Subtraction];
const UNION_AND_INTERSECTION: &[BooleanOp] = &[BooleanOp::Union, BooleanOp::Intersection];

fn dispatch_boxes(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<BooleanResult, GeometryError> {
    prevalidated_boolean_boxes(a, b, operation, id)
}

fn dispatch_rectilinear(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<BooleanResult, GeometryError> {
    prevalidated_boolean_rectilinear(a, b, operation, id)
}

fn dispatch_layered(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    _: BooleanOp,
    id: String,
) -> Result<BooleanResult, GeometryError> {
    subtract_layered_extrusions(a, b, id)
}

const BOX_HANDLERS: &[BoxHandler] = &[
    BoxHandler {
        name: HandlerId::BooleanBoxes,
        operations: EVERY_OPERATION,
        call: dispatch_boxes,
    },
    BoxHandler {
        name: HandlerId::BooleanPlanarExtrusions,
        operations: EVERY_OPERATION,
        call: boolean_planar_extrusions,
    },
    BoxHandler {
        name: HandlerId::BooleanRectilinear,
        operations: EVERY_OPERATION,
        call: dispatch_rectilinear,
    },
    BoxHandler {
        name: HandlerId::SubtractLayeredExtrusions,
        operations: SUBTRACTION,
        call: dispatch_layered,
    },
    BoxHandler {
        name: HandlerId::SubtractPlanarPolyhedra,
        operations: SUBTRACTION,
        call: boolean_planar_polyhedra,
    },
    BoxHandler {
        name: HandlerId::BooleanPlanarPolyhedra,
        operations: UNION_AND_INTERSECTION,
        call: boolean_planar_polyhedra,
    },
];

pub(super) fn specialized_boolean(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
    trace: &mut Trace,
) -> Result<BooleanResult, GeometryError> {
    let pair = [operand_family(a), operand_family(b)];
    for entry in FAMILY_HANDLERS {
        if pair == entry.pair || (entry.symmetric && pair == [entry.pair[1], entry.pair[0]]) {
            return record_handler(trace, entry.name, || (entry.call)(a, b, operation, id));
        }
    }
    if pair == [OperandFamily::Planar, OperandFamily::Planar] {
        let mut gap = None;
        for entry in BOX_HANDLERS {
            if !entry.operations.contains(&operation) {
                continue;
            }
            match record_handler(trace, entry.name, || {
                (entry.call)(a, b, operation, id.clone())
            }) {
                Ok(result) => return Ok(result),
                Err(error @ GeometryError::CoverageGap { .. }) => gap = Some(error),
                Err(error) => return Err(error),
            }
        }
        return Err(gap.unwrap_or_else(|| GeometryError::CoverageGap {
            families: ["planar solid".into(), "planar solid".into()],
        }));
    }
    record_handler(trace, HandlerId::BooleanSpheres, || {
        boolean_spheres(a, b, operation, id)
    })
}

type OptionalBooleanHandler = fn(
    &BrepEnvelope,
    &BrepEnvelope,
    BooleanOp,
    String,
) -> Result<Option<BooleanResult>, GeometryError>;

struct GenericHandler {
    name: HandlerId,
    call: OptionalBooleanHandler,
}

fn maybe_vertical_arc_extrusion(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<Option<BooleanResult>, GeometryError> {
    maybe_arc_extrusion_cut(a, b, operation, || {
        subtract_vertical_arc_extrusion(a, b, id)
    })
}

fn maybe_half_space_arc_extrusion(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<Option<BooleanResult>, GeometryError> {
    if all_planar(a) {
        return maybe_arc_extrusion_cut(b, a, operation, || {
            subtract_arc_extrusion_from_planar_solid(a, b, id)
        });
    }
    maybe_arc_extrusion_cut(a, b, operation, || {
        subtract_half_space_from_arc_extrusion(a, b, id)
    })
}

fn maybe_arc_extrusion_cut(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    cut: impl FnOnce() -> Result<BooleanResult, GeometryError>,
) -> Result<Option<BooleanResult>, GeometryError> {
    if operation != BooleanOp::Subtraction
        || !all_planar(b)
        || !a
            .geometry
            .surfaces
            .iter()
            .any(|surface| matches!(surface, SurfaceGeometry::Cylinder { .. }))
    {
        return Ok(None);
    }
    match cut() {
        Ok(result) => Ok(Some(result)),
        Err(GeometryError::CoverageGap { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

const GENERIC_HANDLERS: &[GenericHandler] = &[
    GenericHandler {
        name: HandlerId::SubtractVerticalArcExtrusion,
        call: maybe_vertical_arc_extrusion,
    },
    GenericHandler {
        name: HandlerId::SubtractHalfSpaceFromArcExtrusion,
        call: maybe_half_space_arc_extrusion,
    },
    GenericHandler {
        name: HandlerId::GenericTwoSidedCutterBandSubtraction,
        call: generic_two_sided_cutter_band_subtraction,
    },
    GenericHandler {
        name: HandlerId::GenericMultipleClosedLoopsBoolean,
        call: generic_multiple_closed_loops_boolean,
    },
    GenericHandler {
        name: HandlerId::GenericSingleClosedLoopBoolean,
        call: generic_single_closed_loop_boolean,
    },
    GenericHandler {
        name: HandlerId::GenericNonIntersectingBoolean,
        call: generic_non_intersecting_boolean,
    },
    GenericHandler {
        name: HandlerId::PrismaticCurvedBoolean,
        call: prismatic_curved_boolean,
    },
];

pub(super) fn generic_boolean(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
    trace: &mut Trace,
) -> Result<BooleanResult, GeometryError> {
    let last = GENERIC_HANDLERS.len() - 1;
    for (index, entry) in GENERIC_HANDLERS.iter().enumerate() {
        match record_optional(trace, entry.name, || {
            (entry.call)(a, b, operation, id.clone())
        }) {
            Ok(Some(result)) => return Ok(result),
            Ok(None) => {}
            Err(error) if index < last => {
                return prismatic_after_error(a, b, operation, id, trace, error)
            }
            Err(error) => return Err(error),
        }
    }
    match record_handler(trace, HandlerId::GeneralBoolean, || {
        general_boolean(a, b, operation, id)
    }) {
        Err(GeometryError::CoverageGap { .. } | GeometryError::UnresolvedIntersection(_)) => {
            Err(GeometryError::CoverageGap {
                families: [
                    "generic analytic solid".into(),
                    "intersecting analytic solid".into(),
                ],
            })
        }
        result => result,
    }
}

fn prismatic_after_error(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
    trace: &mut Trace,
    error: GeometryError,
) -> Result<BooleanResult, GeometryError> {
    match record_optional(trace, HandlerId::PrismaticCurvedBoolean, || {
        prismatic_curved_boolean(a, b, operation, id)
    }) {
        Ok(Some(result)) => Ok(result),
        Ok(None) | Err(_) => Err(error),
    }
}
