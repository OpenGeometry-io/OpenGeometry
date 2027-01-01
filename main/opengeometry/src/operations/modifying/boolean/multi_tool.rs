use super::batch::subtract_planar_cutters_outcome;
use super::dispatch::lineage::{BooleanLineage, Capture, UnsupportedLineage};
use super::dispatch::{boolean_brep_outcome_with_trace, Trace};
use super::types::{BooleanOp, BooleanResult};
use crate::brep::{BrepEnvelope, GeometryError};

pub struct MultiToolOutcome {
    pub result: Result<BooleanResult, GeometryError>,
    pub handlers: Vec<String>,
    pub attempted: Vec<String>,
    pub families: Option<[String; 2]>,
    pub tool_index: usize,
}

pub fn multi_tool_boolean(
    host: &BrepEnvelope,
    tools: &[BrepEnvelope],
    operation: BooleanOp,
    id: String,
) -> MultiToolOutcome {
    multi_tool_boolean_inner(host, tools, operation, id, None)
}

pub(crate) fn multi_tool_boolean_with_lineage(
    host: &BrepEnvelope,
    tools: &[BrepEnvelope],
    operation: BooleanOp,
    id: String,
) -> (
    MultiToolOutcome,
    Option<Result<BooleanLineage, UnsupportedLineage>>,
) {
    let mut capture = Capture::default();
    let outcome = multi_tool_boolean_inner(host, tools, operation, id, Some(&mut capture));
    let lineage = outcome.result.is_ok().then(|| capture.finish());
    (outcome, lineage)
}

fn multi_tool_boolean_inner(
    host: &BrepEnvelope,
    tools: &[BrepEnvelope],
    operation: BooleanOp,
    id: String,
    mut capture: Option<&mut Capture>,
) -> MultiToolOutcome {
    if tools.len() == 1 {
        let (result, trace) = boolean_brep_outcome_with_trace(host, &tools[0], operation, id);
        if let (Ok(result), Some(capture)) = (&result, capture) {
            capture.pair(host, &tools[0], 0, result, &trace.handlers);
        }
        return outcome(result, trace, 0);
    }
    if operation != BooleanOp::Subtraction {
        let count = tools.len();
        return serial_outcome(host, tools, operation, Trace::default(), capture, |index| {
            if index + 1 == count {
                id.clone()
            } else {
                format!("{id}:part:{index}")
            }
        });
    }
    let (result, trace) =
        subtract_planar_cutters_outcome(host, tools, id.clone(), capture.as_deref_mut());
    match result {
        Err(GeometryError::CoverageGap { families })
            if !families[0].contains("mixed cutter batch") =>
        {
            serial_outcome(host, tools, operation, trace, capture, |index| {
                format!("{id}:part:{index}")
            })
        }
        result => outcome(result, trace, 0),
    }
}

fn outcome(
    result: Result<BooleanResult, GeometryError>,
    trace: Trace,
    tool_index: usize,
) -> MultiToolOutcome {
    MultiToolOutcome {
        result,
        handlers: trace.handlers,
        attempted: trace.attempted,
        families: trace.families,
        tool_index,
    }
}

fn serial_outcome(
    host: &BrepEnvelope,
    tools: &[BrepEnvelope],
    operation: BooleanOp,
    mut trace: Trace,
    mut capture: Option<&mut Capture>,
    step_id: impl Fn(usize) -> String,
) -> MultiToolOutcome {
    let mut current: Option<BooleanResult> = None;
    for (index, tool) in tools.iter().enumerate() {
        let base = current.as_ref().map_or(host, |result| &result.brep);
        let (result, step) = boolean_brep_outcome_with_trace(base, tool, operation, step_id(index));
        if let (Ok(result), Some(capture)) = (&result, capture.as_deref_mut()) {
            capture.pair(base, tool, index, result, &step.handlers);
        }
        trace.handlers.extend(step.handlers);
        trace.attempted.extend(step.attempted);
        trace.families = step.families;
        match result {
            Ok(result)
                if result.brep.solids.is_empty() && result.brep.topology.faces.is_empty() =>
            {
                current = Some(result);
                break;
            }
            Ok(result) => current = Some(result),
            Err(error) => return outcome(Err(error), trace, index),
        }
    }
    let result = current.ok_or_else(|| {
        GeometryError::InvalidGeometry("multi-tool boolean requires at least one tool".into())
    });
    outcome(result, trace, 0)
}
