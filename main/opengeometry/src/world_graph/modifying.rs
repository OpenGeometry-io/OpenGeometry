use super::change_log::ChangeSet;
use super::error::{ErrorCode, ErrorContext, ErrorDetails, GraphError};
use super::graph::WorldGraph;
use super::node::EditScope;
use super::operation_lineage::{BoundInput, ModifyingOperation, OperateLineage, PendingLineage};
use super::placement::is_identity;
use super::shape_store::ShapeId;
use crate::brep::{prevalidated_placed, BodyType, BrepEnvelope, GeometryError, GeometryQuality};
use crate::operations::modifying::boolean::{
    multi_tool_boolean, multi_tool_boolean_with_lineage, BooleanOp, BooleanResult,
    MultiToolOutcome, OperandSlot, UnsupportedLineage,
};
use std::collections::BTreeSet;
use std::sync::Arc;

struct Operated {
    result: BooleanResult,
    handlers: Vec<String>,
    revision: u64,
    shape_id: ShapeId,
    lineage: Result<PendingLineage, UnsupportedLineage>,
}

struct ToolFailure {
    tool_index: usize,
    error: GeometryError,
    handlers: Vec<String>,
    attempted: Vec<String>,
    families: Option<Box<[String; 2]>>,
}

impl WorldGraph {
    pub fn report(&self, og_id: &str) -> Result<Option<&serde_json::Value>, GraphError> {
        Ok(self.shape(og_id)?.report.as_ref())
    }

    pub fn operate(
        &mut self,
        target: &str,
        operation: ModifyingOperation,
        tools: &[String],
        scope: EditScope,
    ) -> Result<ChangeSet, GraphError> {
        self.operate_inner(target, operation, tools, scope, false)
            .map(|(changes, _)| changes)
    }

    pub fn operate_with_lineage(
        &mut self,
        target: &str,
        operation: ModifyingOperation,
        tools: &[String],
        scope: EditScope,
    ) -> Result<(ChangeSet, Result<OperateLineage, UnsupportedLineage>), GraphError> {
        self.operate_inner(target, operation, tools, scope, true)
    }

    fn operate_inner(
        &mut self,
        target: &str,
        operation: ModifyingOperation,
        tools: &[String],
        scope: EditScope,
        capture: bool,
    ) -> Result<(ChangeSet, Result<OperateLineage, UnsupportedLineage>), GraphError> {
        let Operated {
            result,
            handlers,
            revision,
            shape_id,
            lineage,
        } = self
            .operated(target, operation, tools, scope, capture)
            .map_err(|error| error.in_context(ErrorContext::Operate))?;
        let changes = self
            .replace_shape(&shape_id, result, handlers, revision)
            .map_err(|error| error.in_context(ErrorContext::Operate))?;
        let lineage = lineage.and_then(|pending| {
            let node = self
                .node(target)
                .map_err(|_| UnsupportedLineage::MissingStage)?;
            let shape = &self.shapes.shapes[&shape_id];
            pending.committed(operation, node, shape_id, shape)
        });
        Ok((changes, lineage))
    }

    pub(super) fn replace_shape(
        &mut self,
        shape_id: &ShapeId,
        result: BooleanResult,
        handlers: Vec<String>,
        revision: u64,
    ) -> Result<ChangeSet, GraphError> {
        let report = serde_json::json!({ "report": result.report, "handlers": handlers, "revision": revision });
        self.mutate(|draft| {
            let shape = draft.shapes.get_mut(shape_id).ok_or_else(|| {
                GraphError::code(ErrorCode::InvalidTopology, "target shape is missing")
            })?;
            shape.brep = Arc::new(result.brep);
            shape.revision = revision;
            shape.edge_keys.clear();
            shape.polyhedron = None;
            shape.report = Some(report);
            draft.note_validated(shape_id);
            Ok(())
        })
    }

    fn operated(
        &self,
        target: &str,
        operation: ModifyingOperation,
        tools: &[String],
        scope: EditScope,
        capture: bool,
    ) -> Result<Operated, GraphError> {
        if tools.is_empty() || tools.len() > 100 {
            return Err(GraphError::code(
                ErrorCode::LimitExceeded,
                "boolean requires 1..=100 tools",
            ));
        }
        let target_shape = self.ensure_editable(target, scope)?;
        check_stored_solid(&target_shape.brep)?;
        let target_node = self.node(target)?;
        let shape_id = target_node
            .shape
            .clone()
            .ok_or_else(|| GraphError::code(ErrorCode::InvalidOperand, "target is not a body"))?;
        let revision = self.reserve(0, std::slice::from_ref(&shape_id))?.revisions[0].1;
        let mut inputs = capture.then(|| {
            let mut inputs = Vec::with_capacity(tools.len() + 1);
            inputs.push(BoundInput::new(
                OperandSlot::Stock,
                target_node,
                &shape_id,
                target_shape,
                &target_shape.brep,
            ));
            inputs
        });
        let mapped = self.mapped_tools(target, tools, &shape_id, inputs.as_mut())?;
        let kernel_op = match operation {
            ModifyingOperation::Union => BooleanOp::Union,
            ModifyingOperation::Subtract => BooleanOp::Subtraction,
            ModifyingOperation::Intersect => BooleanOp::Intersection,
        };
        let (outcome, lineage) = if let Some(inputs) = inputs {
            let (outcome, kernel) = multi_tool_boolean_with_lineage(
                &target_shape.brep,
                &mapped,
                kernel_op,
                shape_id.clone(),
            );
            let lineage = kernel
                .unwrap_or(Err(UnsupportedLineage::MissingStage))
                .map(|kernel| PendingLineage { inputs, kernel });
            (outcome, lineage)
        } else {
            (
                multi_tool_boolean(&target_shape.brep, &mapped, kernel_op, shape_id.clone()),
                Err(UnsupportedLineage::MissingStage),
            )
        };
        let (mut result, handlers) =
            boolean_result(outcome).map_err(|error| error.graph_error(target, tools))?;
        if result.brep.solids.is_empty() && result.brep.topology.faces.is_empty() {
            return Err(GraphError::code(
                ErrorCode::EmptyResult,
                "boolean result is empty",
            ));
        }
        validate_solid(&result.brep)?;
        result.brep.revision = revision;
        Ok(Operated {
            result,
            handlers,
            revision,
            shape_id,
            lineage,
        })
    }

    fn mapped_tools(
        &self,
        target: &str,
        tools: &[String],
        shape_id: &ShapeId,
        mut inputs: Option<&mut Vec<BoundInput>>,
    ) -> Result<Vec<BrepEnvelope>, GraphError> {
        let mut listed = BTreeSet::new();
        if !tools.iter().all(|tool| listed.insert(tool)) {
            return Err(GraphError::code(
                ErrorCode::DuplicateNode,
                "tool is listed twice",
            ));
        }
        let mut mapped = Vec::with_capacity(tools.len());
        let mut mapped_shapes = BTreeSet::new();
        for (index, tool) in tools.iter().enumerate() {
            let tool_node = self.node(tool)?;
            if tool == target || tool_node.shape.as_ref() == Some(shape_id) {
                return Err(GraphError::code(
                    ErrorCode::ToolSharesTargetShape,
                    "tool shares target shape",
                ));
            }
            let shape = self.shape(tool)?;
            check_stored_solid(&shape.brep)?;
            let transform = self.relative_placement(tool, target)?;
            if transform.scale.to_bits() != 1.0f64.to_bits() {
                return Err(GraphError::code(
                    ErrorCode::InvalidOperand,
                    "tool has a relative scale",
                ));
            }
            let mut brep = if is_identity(transform) {
                (*shape.brep).clone()
            } else {
                prevalidated_placed(&shape.brep, transform.frame, 1.0)?
            };
            if !mapped_shapes.insert(tool_node.shape.clone()) {
                for face in &mut brep.topology.faces {
                    face.key = format!("{tool}:{}", face.key);
                }
            }
            if let (Some(inputs), Some(tool_shape_id)) = (inputs.as_deref_mut(), &tool_node.shape) {
                inputs.push(BoundInput::new(
                    OperandSlot::Tool(index),
                    tool_node,
                    tool_shape_id,
                    shape,
                    &brep,
                ));
            }
            mapped.push(brep);
        }
        Ok(mapped)
    }
}

pub(super) fn validate_solid(body: &BrepEnvelope) -> Result<(), GraphError> {
    body.validate()?;
    check_stored_solid(body)
}

fn check_stored_solid(body: &BrepEnvelope) -> Result<(), GraphError> {
    if body.prevalidated_body_type()? != BodyType::Solid {
        return Err(GraphError::code(
            ErrorCode::InvalidOperand,
            "boolean operand is not a solid",
        ));
    }
    if !matches!(body.quality, GeometryQuality::Analytic) {
        return Err(GraphError::code(
            ErrorCode::UnsupportedGeometry,
            "boolean operand is not analytic",
        ));
    }
    Ok(())
}

impl ToolFailure {
    fn graph_error(self, target: &str, tools: &[String]) -> GraphError {
        let families = match &self.error {
            GeometryError::CoverageGap { families } => {
                Some(self.families.unwrap_or_else(|| Box::new(families.clone())))
            }
            _ => None,
        };
        let source = GraphError::Geometry(self.error);
        GraphError::with_details(
            source.error_code(),
            source.message(),
            ErrorDetails::Operate {
                handlers: self.handlers,
                attempted: self.attempted,
                families,
                tool_index: self.tool_index,
                og_ids: std::iter::once(target.to_string())
                    .chain(tools.iter().cloned())
                    .collect(),
            },
        )
    }
}

fn boolean_result(outcome: MultiToolOutcome) -> Result<(BooleanResult, Vec<String>), ToolFailure> {
    let MultiToolOutcome {
        result,
        handlers,
        attempted,
        families,
        tool_index,
    } = outcome;
    match result {
        Ok(result) => Ok((result, handlers)),
        Err(error) => Err(ToolFailure {
            tool_index,
            error,
            handlers,
            attempted,
            families: families.map(Box::new),
        }),
    }
}
