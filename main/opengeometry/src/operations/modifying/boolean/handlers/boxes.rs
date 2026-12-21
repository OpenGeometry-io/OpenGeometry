use super::rectilinear::boolean_grid;
use crate::brep::{BrepEnvelope, GeometryError};
use crate::operations::modifying::boolean::operands::{full_box, prevalidated_full_box, BoxInput};
use crate::operations::modifying::boolean::types::{BooleanOp, BooleanResult};

type BoxParser = fn(&BrepEnvelope) -> Result<BoxInput<'_>, GeometryError>;

pub fn boolean_boxes(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<BooleanResult, GeometryError> {
    boxes_from(a, b, operation, id, full_box)
}

pub(crate) fn prevalidated_boolean_boxes(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<BooleanResult, GeometryError> {
    boxes_from(a, b, operation, id, prevalidated_full_box)
}

fn boxes_from(
    a: &BrepEnvelope,
    b: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
    parse: BoxParser,
) -> Result<BooleanResult, GeometryError> {
    let a = parse(a)?;
    let b = parse(b)?;
    boolean_grid(a, b, operation, id, true)
}
