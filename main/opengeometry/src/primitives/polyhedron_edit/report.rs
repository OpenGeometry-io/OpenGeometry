use crate::primitives::polyhedron::FaceId;
use serde::Serialize;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct EditReport {
    pub created: Vec<FaceId>,
    pub removed: Vec<FaceId>,
    pub merged: Vec<(FaceId, FaceId)>,
    pub folded: Vec<(FaceId, Vec<FaceId>)>,
}
