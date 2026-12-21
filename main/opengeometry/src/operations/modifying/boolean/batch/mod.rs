mod prismatic_profile;

use super::assembly::{analytic_face_mappings, append_analytic_input};
use super::dispatch::lineage::Capture;
use super::dispatch::{boolean_brep_outcome_with_trace, record_handler, HandlerId, Trace};
use super::handlers::{
    boolean_rectilinear, subtract_half_spaces_from_arc_extrusion,
    subtract_vertical_arc_extrusion_batch,
};
use super::operands::{all_planar, full_cylinder, unique_sources};
use super::types::{BooleanOp, BooleanResult};
use crate::brep::{
    unsupported_conoid, unsupported_wrapped, Accuracy, BrepEnvelope, GeometryError, PatchBounds,
    SurfaceGeometry,
};
use prismatic_profile::subtract_prismatic_profile_batch;

pub(super) use prismatic_profile::profile_edges;

pub fn subtract_planar_cutters(
    host: &BrepEnvelope,
    cutters: &[BrepEnvelope],
    id: String,
) -> Result<BooleanResult, GeometryError> {
    subtract_planar_cutters_with_handlers(host, cutters, id).map(|result| result.0)
}

pub fn subtract_planar_cutters_with_handlers(
    host: &BrepEnvelope,
    cutters: &[BrepEnvelope],
    id: String,
) -> Result<(BooleanResult, Vec<String>), GeometryError> {
    let (result, handlers) = subtract_planar_cutters_outcome_with_handlers(host, cutters, id);
    result.map(|result| (result, handlers))
}

pub fn subtract_planar_cutters_outcome_with_handlers(
    host: &BrepEnvelope,
    cutters: &[BrepEnvelope],
    id: String,
) -> (Result<BooleanResult, GeometryError>, Vec<String>) {
    let (result, trace) = subtract_planar_cutters_outcome(host, cutters, id, None);
    (result, trace.handlers)
}

pub(super) fn subtract_planar_cutters_outcome(
    host: &BrepEnvelope,
    cutters: &[BrepEnvelope],
    id: String,
    capture: Option<&mut Capture>,
) -> (Result<BooleanResult, GeometryError>, Trace) {
    let mut trace = Trace::default();
    let result = subtract_planar_cutters_inner(host, cutters, id, &mut trace, capture);
    (result, trace)
}

fn subtract_planar_cutters_inner(
    host: &BrepEnvelope,
    cutters: &[BrepEnvelope],
    id: String,
    trace: &mut Trace,
    capture: Option<&mut Capture>,
) -> Result<BooleanResult, GeometryError> {
    if host.geometry.has_wrapped() || cutters.iter().any(|c| c.geometry.has_wrapped()) {
        return Err(unsupported_wrapped("booleans"));
    }
    if host.geometry.has_conoid() || cutters.iter().any(|c| c.geometry.has_conoid()) {
        return Err(unsupported_conoid("booleans"));
    }
    let mut nested = Trace::default();
    let result = record_handler(trace, HandlerId::SubtractPlanarCutters, || {
        planar_cutters_boolean(host, cutters, id, &mut nested, capture)
    });
    trace.add_attempts(&mut nested);
    let result = result?;
    trace.handlers.append(&mut nested.handlers);
    Ok(result)
}

fn planar_cutters_boolean(
    host: &BrepEnvelope,
    cutters: &[BrepEnvelope],
    id: String,
    trace: &mut Trace,
    capture: Option<&mut Capture>,
) -> Result<BooleanResult, GeometryError> {
    if cutters.is_empty() || cutters.len() > 100 {
        return Err(GeometryError::InvalidGeometry(
            "planar batch subtraction requires between one and 100 cutters".into(),
        ));
    }
    if cutters.len() == 1 {
        let (result, mut nested) =
            boolean_brep_outcome_with_trace(host, &cutters[0], BooleanOp::Subtraction, id);
        trace.add_attempts(&mut nested);
        let result = result?;
        if let Some(capture) = capture {
            capture.pair(host, &cutters[0], 0, &result, &nested.handlers);
        }
        trace.handlers.extend(nested.handlers);
        return Ok(result);
    }
    let (accuracy, bounds) = accuracy_and_bounds(host, cutters)?;
    let planar = cutters
        .iter()
        .enumerate()
        .filter_map(|(slot, cutter)| all_planar(cutter).then_some(slot))
        .collect::<Vec<_>>();
    let cylinders = if planar.len() == cutters.len() {
        Vec::new()
    } else {
        cutters
            .iter()
            .enumerate()
            .filter_map(|(slot, cutter)| full_cylinder(cutter).is_ok().then_some(slot))
            .collect::<Vec<_>>()
    };
    if !cylinders.is_empty() && planar.len() + cylinders.len() == cutters.len() {
        if let Some(result) = subtract_prismatic_profile_batch(host, cutters, id.clone())? {
            let handlers = &mut trace.handlers;
            handlers.push(HandlerId::SubtractPrismaticProfileBatch.as_str().into());
            if let Some(capture) = capture {
                capture.direct_batch(host, cutters, &result);
            }
            return Ok(result);
        }
    }
    if !planar.is_empty()
        && !cylinders.is_empty()
        && planar.len() + cylinders.len() == cutters.len()
    {
        return mixed_cutters_boolean(host, cutters, planar, cylinders, id, trace, capture);
    }
    if let Some(result) = arc_extrusion_batch(host, cutters, &id, trace)? {
        if let Some(capture) = capture {
            capture.direct_batch(host, cutters, &result);
        }
        return Ok(result);
    }
    check_disjoint_cutters(cutters, &bounds, accuracy)?;
    let mut combined = BrepEnvelope::new(format!("{id}:cutters"), accuracy)?;
    let mut aliases = capture.as_ref().map(|_| Vec::with_capacity(cutters.len()));
    for cutter in cutters {
        let mappings = append_analytic_input(&mut combined, cutter)?;
        if let Some(aliases) = &mut aliases {
            aliases.push(mappings);
        }
    }
    combined.orient_loops()?;
    combined.validate()?;
    let result = boolean_rectilinear(host, &combined, BooleanOp::Subtraction, id)?;
    if let Some((capture, aliases)) = capture.zip(aliases) {
        capture.combined_batch(host, &combined, cutters, aliases, &result);
    }
    let handlers = &mut trace.handlers;
    handlers.push(HandlerId::BooleanRectilinear.as_str().into());
    Ok(result)
}

fn arc_extrusion_batch(
    host: &BrepEnvelope,
    cutters: &[BrepEnvelope],
    id: &str,
    trace: &mut Trace,
) -> Result<Option<BooleanResult>, GeometryError> {
    if host
        .geometry
        .surfaces
        .iter()
        .any(|surface| matches!(surface, SurfaceGeometry::Cylinder { .. }))
        && cutters.iter().all(all_planar)
    {
        match subtract_vertical_arc_extrusion_batch(
            host,
            &cutters.iter().collect::<Vec<_>>(),
            id.to_string(),
        ) {
            Ok(result) => {
                let handlers = &mut trace.handlers;
                handlers.push(HandlerId::SubtractVerticalArcExtrusionBatch.as_str().into());
                return Ok(Some(result));
            }
            Err(GeometryError::CoverageGap { .. }) => {}
            Err(error) => return Err(error),
        }
        match subtract_half_spaces_from_arc_extrusion(
            host,
            &cutters.iter().collect::<Vec<_>>(),
            id.to_string(),
        ) {
            Ok(result) => {
                let name = HandlerId::SubtractHalfSpaceFromArcExtrusion.as_str();
                trace.handlers.extend(cutters.iter().map(|_| name.into()));
                return Ok(Some(result));
            }
            Err(GeometryError::CoverageGap { .. }) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

fn accuracy_and_bounds(
    host: &BrepEnvelope,
    cutters: &[BrepEnvelope],
) -> Result<(Accuracy, Vec<PatchBounds>), GeometryError> {
    let mut accuracy = host.accuracy;
    let mut bounds = Vec::with_capacity(cutters.len());
    for cutter in cutters {
        cutter.validate()?;
        accuracy = Accuracy::combined(accuracy, cutter.accuracy);
        bounds.push(
            cutter.bounds()?.ok_or_else(|| {
                GeometryError::InvalidGeometry("planar cutter has no bounds".into())
            })?,
        );
    }
    Ok((accuracy, bounds))
}

fn mixed_cutters_boolean(
    host: &BrepEnvelope,
    cutters: &[BrepEnvelope],
    planar: Vec<usize>,
    cylinders: Vec<usize>,
    id: String,
    trace: &mut Trace,
    mut capture: Option<&mut Capture>,
) -> Result<BooleanResult, GeometryError> {
    let planar_cutters = planar
        .iter()
        .map(|&slot| cutters[slot].clone())
        .collect::<Vec<_>>();
    let mut result = subtract_planar_cutters_inner(
        host,
        &planar_cutters,
        format!("{id}:planar"),
        trace,
        capture.as_deref_mut(),
    )
    .map_err(|error| match error {
        GeometryError::CoverageGap { .. } => GeometryError::CoverageGap {
            families: ["mixed cutter batch".into(), "planar stage".into()],
        },
        other => other,
    })?;
    if let Some(capture) = capture.as_deref_mut() {
        capture.remap_tool_slots(&planar);
    }
    let count = cylinders.len();
    for (index, slot) in cylinders.into_iter().enumerate() {
        let cylinder = &cutters[slot];
        let prior = result;
        let (next, mut nested) = boolean_brep_outcome_with_trace(
            &prior.brep,
            cylinder,
            BooleanOp::Subtraction,
            if index + 1 == count {
                id.clone()
            } else {
                format!("{id}:round-{index}")
            },
        );
        trace.add_attempts(&mut nested);
        let mut next = next.map_err(|error| match error {
            GeometryError::CoverageGap { .. } => GeometryError::CoverageGap {
                families: ["mixed cutter batch".into(), "cylindrical stage".into()],
            },
            other => other,
        })?;
        if let Some(capture) = capture.as_deref_mut() {
            capture.pair(&prior.brep, cylinder, slot, &next, &nested.handlers);
        }
        trace.handlers.extend(nested.handlers);
        set_lineage_provenance(&mut next.brep, &prior.brep)?;
        next.brep.validate()?;
        result = next;
    }
    result.report.face_mappings =
        analytic_face_mappings(&result.brep, std::iter::once(host).chain(cutters.iter()));
    Ok(result)
}

fn set_lineage_provenance(
    next: &mut BrepEnvelope,
    prior: &BrepEnvelope,
) -> Result<(), GeometryError> {
    for face in &mut next.topology.faces {
        let mut lineage = Vec::new();
        for source in std::mem::take(&mut face.provenance.sources) {
            if source.entity == prior.id && source.body == prior.id {
                let previous = prior
                    .topology
                    .faces
                    .get(source.face as usize)
                    .ok_or_else(|| {
                        GeometryError::InvalidTopology("mixed cut source face is missing".into())
                    })?;
                if previous.provenance.sources.is_empty() {
                    lineage.push(source);
                } else {
                    lineage.extend(previous.provenance.sources.iter().cloned());
                }
            } else {
                lineage.push(source);
            }
        }
        face.provenance.sources = unique_sources(lineage);
    }
    Ok(())
}

fn check_disjoint_cutters(
    cutters: &[BrepEnvelope],
    bounds: &[PatchBounds],
    accuracy: Accuracy,
) -> Result<(), GeometryError> {
    for first in 0..cutters.len() {
        for second in first + 1..cutters.len() {
            if (0..3).all(|axis| {
                bounds[first].axes[axis]
                    .hi
                    .min(bounds[second].axes[axis].hi)
                    - bounds[first].axes[axis]
                        .lo
                        .max(bounds[second].axes[axis].lo)
                    > 4.0 * accuracy.geometric
            }) {
                return Err(GeometryError::CoverageGap {
                    families: [
                        "overlapping planar batch cutters".into(),
                        "overlapping planar batch cutters".into(),
                    ],
                });
            }
        }
    }
    Ok(())
}
