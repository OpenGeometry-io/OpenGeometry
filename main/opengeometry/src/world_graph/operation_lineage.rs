use super::node::Node;
use super::shape_store::Shape;
use crate::brep::{BrepEnvelope, Face, FaceRole, FaceSource};
use crate::operations::modifying::boolean::{
    BooleanLineage, FaceOrigin, OperandSlot, UnsupportedLineage,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ModifyingOperation {
    Union,
    Subtract,
    Intersect,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperateLineage {
    pub schema_version: u32,
    pub operation: ModifyingOperation,
    pub inputs: Vec<LineageInput>,
    pub output: LineageOutput,
    pub faces: Vec<LineageFace>,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageInput {
    pub slot: OperandSlot,
    pub og_id: String,
    pub handle: u32,
    pub generation: u32,
    pub shape_id: String,
    pub shape_revision: u64,
    pub mapped_brep_id: String,
    pub mapped_brep_revision: u64,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageOutput {
    pub og_id: String,
    pub handle: u32,
    pub generation: u32,
    pub shape_id: String,
    pub shape_revision: u64,
    pub brep_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageFaceRef {
    pub id: u32,
    pub key: String,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageFace {
    pub face: LineageFaceRef,
    pub origins: Vec<LineageOrigin>,
    pub unresolved: bool,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageOrigin {
    pub slot: OperandSlot,
    pub mapped_face: LineageFaceRef,
    pub authored_face: LineageFaceRef,
    pub introduced: FaceRole,
    pub latest: FaceRole,
}

pub(super) struct BoundInput {
    input: LineageInput,
    faces: Vec<(LineageFaceRef, LineageFaceRef)>,
}

impl BoundInput {
    pub(super) fn new(
        slot: OperandSlot,
        node: &Node,
        shape_id: &str,
        shape: &Shape,
        mapped: &BrepEnvelope,
    ) -> Self {
        Self {
            input: LineageInput {
                slot,
                og_id: node.og_id.clone(),
                handle: node.handle,
                generation: node.generation,
                shape_id: shape_id.into(),
                shape_revision: shape.revision,
                mapped_brep_id: mapped.id.clone(),
                mapped_brep_revision: mapped.revision,
            },
            faces: mapped
                .topology
                .faces
                .iter()
                .zip(&shape.brep.topology.faces)
                .map(|(mapped, authored)| (face_ref(mapped), face_ref(authored)))
                .collect(),
        }
    }

    fn origin(&self, origin: FaceOrigin) -> Option<LineageOrigin> {
        let (mapped, authored) = self.faces.get(origin.source.face as usize)?;
        let id = &self.input.mapped_brep_id;
        (self.input.slot == origin.slot
            && self.input.mapped_brep_revision == origin.source_revision
            && matches_source(mapped, &origin.source, id)
            && mapped.id == authored.id)
            .then(|| LineageOrigin {
                slot: origin.slot,
                mapped_face: mapped.clone(),
                authored_face: authored.clone(),
                introduced: origin.introduced,
                latest: origin.latest,
            })
    }
}

pub(super) struct PendingLineage {
    pub(super) inputs: Vec<BoundInput>,
    pub(super) kernel: BooleanLineage,
}

impl PendingLineage {
    pub(super) fn committed(
        self,
        operation: ModifyingOperation,
        node: &Node,
        shape_id: String,
        shape: &Shape,
    ) -> Result<OperateLineage, UnsupportedLineage> {
        let brep = &shape.brep;
        if self.kernel.output_id != brep.id || self.kernel.faces.len() != brep.topology.faces.len()
        {
            return Err(UnsupportedLineage::MissingStage);
        }
        let faces = self
            .kernel
            .faces
            .into_iter()
            .zip(&brep.topology.faces)
            .map(|(lineage, face)| {
                let face = face_ref(face);
                if !matches_source(&face, &lineage.face, &brep.id) {
                    return Err(UnsupportedLineage::MissingStage);
                }
                let mut unresolved = lineage.unresolved;
                let origins = lineage
                    .origins
                    .into_iter()
                    .filter_map(|origin| {
                        let index = match origin.slot {
                            OperandSlot::Stock => 0,
                            OperandSlot::Tool(index) => index + 1,
                        };
                        let bound = self
                            .inputs
                            .get(index)
                            .and_then(|input| input.origin(origin));
                        unresolved |= bound.is_none();
                        bound
                    })
                    .collect();
                Ok(LineageFace {
                    face,
                    origins,
                    unresolved,
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(OperateLineage {
            schema_version: 1,
            operation,
            inputs: self.inputs.into_iter().map(|input| input.input).collect(),
            output: LineageOutput {
                og_id: node.og_id.clone(),
                handle: node.handle,
                generation: node.generation,
                shape_id,
                shape_revision: shape.revision,
                brep_id: brep.id.clone(),
            },
            faces,
        })
    }
}

fn face_ref(face: &Face) -> LineageFaceRef {
    LineageFaceRef {
        id: face.id,
        key: face.key.clone(),
    }
}

fn matches_source(face: &LineageFaceRef, source: &FaceSource, brep_id: &str) -> bool {
    face.id == source.face
        && face.key == source.key
        && source.entity == brep_id
        && source.body == brep_id
}
