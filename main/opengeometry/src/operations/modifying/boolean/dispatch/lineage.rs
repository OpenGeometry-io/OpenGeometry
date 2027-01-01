use super::super::operands::{brep_face_source, rectilinear_face_source};
use super::super::types::{BooleanResult, FaceMapping};
use super::handler_id::HandlerId;
use crate::brep::{BrepEnvelope, FaceRole, FaceSource};
use serde::Serialize;
use std::collections::{hash_map::Entry, HashMap};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OperandSlot {
    Stock,
    Tool(usize),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FaceOrigin {
    pub(crate) slot: OperandSlot,
    pub(crate) source: FaceSource,
    pub(crate) source_revision: u64,
    pub(crate) introduced: FaceRole,
    pub(crate) latest: FaceRole,
}

#[derive(Debug)]
pub(crate) struct FaceLineage {
    pub(crate) face: FaceSource,
    pub(crate) origins: Vec<FaceOrigin>,
    pub(crate) unresolved: bool,
}

#[derive(Debug)]
pub(crate) struct BooleanLineage {
    pub(crate) output_id: String,
    pub(crate) output_revision: u64,
    pub(crate) faces: Vec<FaceLineage>,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UnsupportedLineage {
    PairHandlers(Vec<String>),
    MissingStage,
}

#[derive(Default)]
pub(crate) struct Capture {
    current: Option<BooleanLineage>,
    unsupported: Option<UnsupportedLineage>,
}

impl Capture {
    pub(crate) fn finish(self) -> Result<BooleanLineage, UnsupportedLineage> {
        match self.unsupported {
            Some(reason) => Err(reason),
            None => self.current.ok_or(UnsupportedLineage::MissingStage),
        }
    }

    pub(crate) fn pair(
        &mut self,
        host: &BrepEnvelope,
        tool: &BrepEnvelope,
        slot: usize,
        result: &BooleanResult,
        handlers: &[String],
    ) {
        if self.unsupported.is_some() {
            return;
        }
        match handlers {
            [handler]
                if [
                    HandlerId::SubtractPlanarPolyhedra,
                    HandlerId::BooleanPlanarPolyhedra,
                    HandlerId::SeparateBoolean,
                    HandlerId::BooleanPlanarExtrusions,
                    HandlerId::SubtractLayeredExtrusions,
                    HandlerId::SubtractVerticalArcExtrusion,
                    HandlerId::CoincidentBoolean,
                    HandlerId::SubtractHalfSpaceFromArcExtrusion,
                    HandlerId::GenericTwoSidedCutterBandSubtraction,
                    HandlerId::GenericNonIntersectingBoolean,
                ]
                .iter()
                .any(|id| handler == id.as_str()) =>
            {
                let mut inputs = self.host_faces(host, brep_face_source);
                inputs.add_operand(tool, slot, brep_face_source);
                self.record(inputs, result);
            }
            [handler]
                if [HandlerId::BooleanRectilinear, HandlerId::BooleanBoxes]
                    .iter()
                    .any(|id| handler == id.as_str()) =>
            {
                let mut inputs = self.host_faces(host, rectilinear_face_source);
                inputs.add_operand(tool, slot, rectilinear_face_source);
                self.record(inputs, result);
            }
            _ => self.unsupported = Some(UnsupportedLineage::PairHandlers(handlers.to_vec())),
        }
    }

    pub(crate) fn direct_batch(
        &mut self,
        host: &BrepEnvelope,
        tools: &[BrepEnvelope],
        result: &BooleanResult,
    ) {
        let mut inputs = self.host_faces(host, brep_face_source);
        for (slot, tool) in tools.iter().enumerate() {
            inputs.add_operand(tool, slot, brep_face_source);
        }
        self.record(inputs, result);
    }

    pub(crate) fn combined_batch(
        &mut self,
        host: &BrepEnvelope,
        combined: &BrepEnvelope,
        tools: &[BrepEnvelope],
        aliases: Vec<Vec<FaceMapping>>,
        result: &BooleanResult,
    ) {
        let mut inputs = self.host_faces(host, rectilinear_face_source);
        for (slot, (tool, mappings)) in tools.iter().zip(aliases).enumerate() {
            for mapping in mappings {
                for combined_face in mapping.result_faces {
                    inputs.add(
                        rectilinear_face_source(combined, combined_face),
                        InputFace::Original {
                            slot: OperandSlot::Tool(slot),
                            source: mapping.source.clone(),
                            revision: tool.revision,
                        },
                    );
                }
            }
        }
        self.record(inputs, result);
    }

    pub(crate) fn remap_tool_slots(&mut self, original_slots: &[usize]) {
        if let Some(stage) = &mut self.current {
            for origin in stage.faces.iter_mut().flat_map(|face| &mut face.origins) {
                if let OperandSlot::Tool(slot) = &mut origin.slot {
                    *slot = original_slots[*slot];
                }
            }
        }
    }

    fn host_faces(
        &self,
        host: &BrepEnvelope,
        emitted_source: fn(&BrepEnvelope, u32) -> FaceSource,
    ) -> InputFaces {
        let mut inputs = InputFaces::default();
        for face in &host.topology.faces {
            let source = brep_face_source(host, face.id);
            let input = match &self.current {
                Some(previous)
                    if previous.output_id == host.id
                        && previous.output_revision == host.revision =>
                {
                    InputFace::Previous(source)
                }
                Some(_) => InputFace::Unknown,
                None => InputFace::Original {
                    slot: OperandSlot::Stock,
                    source,
                    revision: host.revision,
                },
            };
            inputs.add(emitted_source(host, face.id), input);
        }
        inputs
    }

    fn record(&mut self, inputs: InputFaces, result: &BooleanResult) {
        let mut mappings: HashMap<u32, Vec<&FaceSource>> = HashMap::new();
        for mapping in &result.report.face_mappings {
            for &face in &mapping.result_faces {
                mappings.entry(face).or_default().push(&mapping.source);
            }
        }
        let brep = &result.brep;
        let faces = brep
            .topology
            .faces
            .iter()
            .map(|face| {
                let mut lineage = FaceLineage {
                    face: brep_face_source(brep, face.id),
                    origins: Vec::new(),
                    unresolved: face.provenance.sources.is_empty(),
                };
                let reported = mappings.get(&face.id).map_or(&[][..], Vec::as_slice);
                for source in face
                    .provenance
                    .sources
                    .iter()
                    .chain(reported.iter().copied())
                {
                    let agreed =
                        reported.contains(&source) && face.provenance.sources.contains(source);
                    let input = inputs.0.get(source).filter(|_| agreed);
                    lineage.add(input, self.current.as_ref(), face.provenance.role);
                }
                lineage
                    .origins
                    .sort_by_key(|origin| (origin.slot, origin.source.face));
                lineage
            })
            .collect();
        self.current = Some(BooleanLineage {
            output_id: brep.id.clone(),
            output_revision: brep.revision,
            faces,
        });
    }
}

impl FaceLineage {
    fn add(
        &mut self,
        input: Option<&InputFace>,
        previous: Option<&BooleanLineage>,
        latest: FaceRole,
    ) {
        match input {
            Some(InputFace::Original {
                slot,
                source,
                revision,
            }) => self.add_origin(FaceOrigin {
                slot: *slot,
                source: source.clone(),
                source_revision: *revision,
                introduced: latest,
                latest,
            }),
            Some(InputFace::Previous(face)) => {
                let prior = previous
                    .and_then(|stage| stage.faces.get(face.face as usize))
                    .filter(|prior| prior.face == *face);
                if let Some(prior) = prior {
                    for origin in &prior.origins {
                        self.add_origin(FaceOrigin {
                            latest,
                            ..origin.clone()
                        });
                    }
                    self.unresolved |= prior.unresolved;
                } else {
                    self.unresolved = true;
                }
            }
            _ => self.unresolved = true,
        }
    }

    fn add_origin(&mut self, origin: FaceOrigin) {
        if !self.origins.contains(&origin) {
            self.origins.push(origin);
        }
    }
}

enum InputFace {
    Original {
        slot: OperandSlot,
        source: FaceSource,
        revision: u64,
    },
    Previous(FaceSource),
    Unknown,
}

#[derive(Default)]
struct InputFaces(HashMap<FaceSource, InputFace>);

impl InputFaces {
    fn add(&mut self, emitted: FaceSource, input: InputFace) {
        match self.0.entry(emitted) {
            Entry::Vacant(entry) => {
                entry.insert(input);
            }
            Entry::Occupied(mut entry) => {
                entry.insert(InputFace::Unknown);
            }
        }
    }

    fn add_operand(
        &mut self,
        operand: &BrepEnvelope,
        slot: usize,
        emitted_source: fn(&BrepEnvelope, u32) -> FaceSource,
    ) {
        for face in &operand.topology.faces {
            self.add(
                emitted_source(operand, face.id),
                InputFace::Original {
                    slot: OperandSlot::Tool(slot),
                    source: brep_face_source(operand, face.id),
                    revision: operand.revision,
                },
            );
        }
    }
}
