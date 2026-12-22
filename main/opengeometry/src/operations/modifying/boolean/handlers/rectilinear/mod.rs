mod grid;

pub(super) use grid::boolean_grid;

use crate::brep::{BrepEnvelope, Frame3, GeometryError, SurfaceGeometry};
use crate::operations::modifying::boolean::operands::{
    coverage, prevalidated_rectilinear_input, rectilinear_input, BoxInput,
};
use crate::operations::modifying::boolean::types::{BooleanOp, BooleanResult};

type RectilinearParser = fn(&BrepEnvelope, Frame3) -> Result<BoxInput<'_>, GeometryError>;

pub(crate) fn boolean_rectilinear(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<BooleanResult, GeometryError> {
    rectilinear_from(a, b, operation, id, rectilinear_input)
}

pub(crate) fn prevalidated_boolean_rectilinear(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<BooleanResult, GeometryError> {
    rectilinear_from(a, b, operation, id, prevalidated_rectilinear_input)
}

fn rectilinear_from(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
    parse: RectilinearParser,
) -> Result<BooleanResult, GeometryError> {
    let axes = match b.geometry.surfaces.first() {
        Some(SurfaceGeometry::Plane { frame }) => *frame,
        _ => return Err(coverage()),
    };
    let a = parse(a, axes)?;
    let b = parse(b, axes)?;
    boolean_grid(a, b, operation, id, false)
}
