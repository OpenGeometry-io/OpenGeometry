mod assembly;
mod bounds;
mod candidate;
mod change_log;
mod commit;
mod creating;
mod error;
mod export;
mod export_ifc;
mod extrusion_receipt;
mod graph;
mod hierarchy;
mod instancing;
mod journal;
mod measure;
mod mirror;
mod modifying;
mod node;
mod operands;
mod operation_lineage;
mod placement;
mod primitive;
mod queries;
mod shape_store;
mod shelling;
#[cfg(test)]
mod tests;
mod tree_walk;

pub use crate::operations::modifying::boolean::{OperandSlot, UnsupportedLineage};
pub use change_log::{ChangeSet, NodeChange};
pub use creating::CreatingOperation;
pub use error::{ErrorCode, ErrorContext, ErrorDetails, GraphError};
pub use export::StepOptions;
pub use extrusion_receipt::{
    ExtrusionReceipt, ExtrusionRingDirection, ExtrusionRingReceipt, ExtrusionSides,
    ExtrusionSourceUse,
};
pub use graph::WorldGraph;
pub use instancing::CopyOptions;
pub use journal::MarkStats;
pub use mirror::MirrorPlane;
pub(crate) use node::NodeKind;
pub use node::{EditScope, MarkId, Node};
pub use operation_lineage::{
    LineageFace, LineageFaceRef, LineageInput, LineageOrigin, LineageOutput, ModifyingOperation,
    OperateLineage,
};
pub use placement::{Placement, Transform};
pub use primitive::{CreateOptions, Plane, Primitive};
pub use shape_store::{Reserved, Shape};
