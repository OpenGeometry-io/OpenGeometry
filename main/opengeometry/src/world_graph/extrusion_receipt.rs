use super::error::{ErrorCode, GraphError};
use super::graph::WorldGraph;
use super::operands::{extrusion_profiles, profile_loop_mapped, profile_mapping};
use crate::brep::{BrepEnvelope, Orientation};
use crate::operations::creating::{extrude, ProfileLoop};
use serde::Serialize;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtrusionReceipt {
    pub shape_id: String,
    pub shape_revision: u64,
    pub start_cap: u32,
    pub end_cap: u32,
    pub rings: Vec<ExtrusionRingReceipt>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtrusionRingReceipt {
    pub og_id: String,
    pub shape_id: String,
    pub shape_revision: u64,
    pub wire_id: u32,
    pub uses: Vec<ExtrusionSourceUse>,
    pub sides: ExtrusionSides,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtrusionSourceUse {
    pub halfedge_id: u32,
    pub edge_id: u32,
    pub edge_key: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "kind")]
pub enum ExtrusionSides {
    Declared {
        direction: ExtrusionRingDirection,
        faces: Vec<u32>,
    },
    CircleUnavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum ExtrusionRingDirection {
    AsDeclared,
    Reversed,
}

struct SourceRing {
    og_id: String,
    shape_id: String,
    shape_revision: u64,
    wire_id: u32,
    uses: Vec<ExtrusionSourceUse>,
    circle: bool,
}

pub(super) fn build_extrusion_receipt(
    graph: &WorldGraph,
    id: String,
    profile: &str,
    holes: &[String],
    distance: f64,
) -> Result<(BrepEnvelope, ExtrusionReceipt), GraphError> {
    let ((outer, source), holes) =
        extrusion_profiles(profile, holes, |id| trace_ring(graph, id, profile))?;
    let (holes, hole_sources): (Vec<_>, Vec<_>) = holes.into_iter().unzip();
    let ring_count = 1 + hole_sources.len();
    let sources = std::iter::once(source).chain(hole_sources);
    let (brep, faces) =
        extrude::build_with_faces(id.clone(), outer, holes, distance, graph.accuracy, true)?;
    if faces.rings.len() != ring_count {
        return Err(invalid(
            "extrusion face ring count does not match its inputs",
        ));
    }
    let rings = sources
        .zip(faces.rings)
        .map(|(source, ring)| {
            let sides = match (source.circle, ring) {
                (true, None) => ExtrusionSides::CircleUnavailable,
                (false, Some(ring)) if ring.faces.len() == source.uses.len() => {
                    ExtrusionSides::Declared {
                        direction: match ring.direction {
                            Orientation::Forward => ExtrusionRingDirection::AsDeclared,
                            Orientation::Reverse => ExtrusionRingDirection::Reversed,
                        },
                        faces: ring.faces.into_iter().map(|face| face.0).collect(),
                    }
                }
                _ => {
                    return Err(invalid(
                        "extrusion faces do not match the declared wire uses",
                    ))
                }
            };
            Ok(ExtrusionRingReceipt {
                og_id: source.og_id,
                shape_id: source.shape_id,
                shape_revision: source.shape_revision,
                wire_id: source.wire_id,
                uses: source.uses,
                sides,
            })
        })
        .collect::<Result<_, _>>()?;
    let receipt = ExtrusionReceipt {
        shape_id: id,
        shape_revision: brep.revision,
        start_cap: faces.start_cap.0,
        end_cap: faces.end_cap.0,
        rings,
    };
    Ok((brep, receipt))
}

fn trace_ring(
    graph: &WorldGraph,
    og_id: &str,
    anchor: &str,
) -> Result<(ProfileLoop, SourceRing), GraphError> {
    let mapping = profile_mapping(graph, og_id, anchor)?;
    let shape = graph.shape(og_id)?;
    let mut uses = Vec::new();
    let (profile, wire_id) = profile_loop_mapped(&shape.brep, mapping, |halfedge| {
        let edge_key = shape
            .edge_keys
            .get(halfedge.edge as usize)
            .ok_or_else(|| invalid("source wire edge key is missing"))?;
        uses.push(ExtrusionSourceUse {
            halfedge_id: halfedge.id,
            edge_id: halfedge.edge,
            edge_key: edge_key.clone(),
        });
        Ok(())
    })?;
    let source = SourceRing {
        og_id: og_id.to_owned(),
        shape_id: shape.brep.id.clone(),
        shape_revision: shape.revision,
        wire_id,
        uses,
        circle: matches!(profile, ProfileLoop::Circle { .. }),
    };
    Ok((profile, source))
}

fn invalid(message: &str) -> GraphError {
    GraphError::code(ErrorCode::InvalidTopology, message)
}
