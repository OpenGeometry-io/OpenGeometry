use super::extrude::extrude_face;
use super::moves::{move_corner, move_edge, move_face};
use super::report::EditReport;
use super::split::{split_face, CornerOrEdgePoint};
use crate::brep::{Accuracy, GeometryError};
use crate::math::Point3;
use crate::primitives::polyhedron::{CornerId, FaceId, PolyhedronShape};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum PolyhedronEdit {
    MoveFace {
        face: FaceId,
        distance: f64,
    },
    ExtrudeFace {
        face: FaceId,
        distance: f64,
    },
    MoveEdge {
        edge: [CornerId; 2],
        offset: Point3,
    },
    MoveCorner {
        corner: CornerId,
        offset: Point3,
    },
    SplitFace {
        face: FaceId,
        from: CornerOrEdgePoint,
        to: CornerOrEdgePoint,
    },
}

pub fn edit_polyhedron(
    shape: &PolyhedronShape,
    edit: &PolyhedronEdit,
    accuracy: Accuracy,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    match *edit {
        PolyhedronEdit::MoveFace { face, distance } => move_face(shape, face, distance, accuracy),
        PolyhedronEdit::ExtrudeFace { face, distance } => {
            extrude_face(shape, face, distance, accuracy)
        }
        PolyhedronEdit::MoveEdge { edge, offset } => move_edge(shape, edge, offset, accuracy),
        PolyhedronEdit::MoveCorner { corner, offset } => {
            move_corner(shape, corner, offset, accuracy)
        }
        PolyhedronEdit::SplitFace { face, from, to } => split_face(shape, face, from, to, accuracy),
    }
}
