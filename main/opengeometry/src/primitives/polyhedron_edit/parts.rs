use super::facet::{directed_edges, facets_of};
use crate::brep::GeometryError;
use crate::primitives::polyhedron::{invalid, CornerId, FaceId, PolyhedronShape};

pub(super) fn face_position(shape: &PolyhedronShape, face: FaceId) -> Result<usize, GeometryError> {
    let position = shape.face_ids.iter().position(|id| *id == face);
    position.ok_or_else(|| invalid(format!("polyhedron has no face {}", face.0)))
}

pub(super) fn corner_position(
    shape: &PolyhedronShape,
    corner: CornerId,
) -> Result<u32, GeometryError> {
    let position = shape.corner_ids.iter().position(|id| *id == corner);
    position
        .map(|position| position as u32)
        .ok_or_else(|| invalid(format!("polyhedron has no corner {}", corner.0)))
}

pub(super) fn edge_positions(
    shape: &PolyhedronShape,
    edge: [CornerId; 2],
) -> Result<[u32; 2], GeometryError> {
    let ends = [
        corner_position(shape, edge[0])?,
        corner_position(shape, edge[1])?,
    ];
    let is_edge = facets_of(shape)
        .iter()
        .any(|facet| directed_edges(&facet.rings).any(|(from, to)| [from, to] == ends));
    if is_edge {
        return Ok(ends);
    }
    Err(invalid(format!(
        "polyhedron has no edge from corner {} to corner {}",
        edge[0].0, edge[1].0
    )))
}
