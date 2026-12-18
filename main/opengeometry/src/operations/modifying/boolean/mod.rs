mod assembly;
mod batch;
mod dispatch;
mod general;
mod handlers;
mod multi_tool;
mod operands;
mod shell;
#[cfg(test)]
mod tests;
mod types;

pub use batch::{
    subtract_planar_cutters, subtract_planar_cutters_outcome_with_handlers,
    subtract_planar_cutters_with_handlers,
};
pub(crate) use dispatch::lineage::{BooleanLineage, FaceOrigin};
pub use dispatch::lineage::{OperandSlot, UnsupportedLineage};
pub use dispatch::{boolean_brep, boolean_brep_outcome_with_handlers, boolean_brep_with_handlers};
pub use handlers::{boolean_boxes, boolean_spheres};
pub(crate) use multi_tool::multi_tool_boolean_with_lineage;
pub use multi_tool::{multi_tool_boolean, MultiToolOutcome};
pub use shell::shell_brep;
pub use types::{BooleanOp, BooleanReport, BooleanResult};
