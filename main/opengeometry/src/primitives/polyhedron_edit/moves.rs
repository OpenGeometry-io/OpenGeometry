use super::parts::{corner_position, edge_positions, face_position};
use super::report::EditReport;
use super::reshape::reshaped;
use crate::brep::{Accuracy, GeometryError};
use crate::math::{add, scale, Point3};
use crate::primitives::polyhedron::{CornerId, FaceId, FacePlane, PolyhedronShape};

pub fn move_face(
    shape: &PolyhedronShape,
    face: FaceId,
    distance: f64,
    accuracy: Accuracy,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    let planes = shape.checked(accuracy)?;
    let face = face_position(shape, face)?;
    let corners = shape.rings(face).flatten().copied().collect::<Vec<_>>();
    let offset = scale(planes[face].frame.z, distance);
    moved(shape, &planes, &corners, offset, accuracy)
}

pub fn move_edge(
    shape: &PolyhedronShape,
    edge: [CornerId; 2],
    offset: Point3,
    accuracy: Accuracy,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    let planes = shape.checked(accuracy)?;
    let corners = edge_positions(shape, edge)?;
    moved(shape, &planes, &corners, offset, accuracy)
}

pub fn move_corner(
    shape: &PolyhedronShape,
    corner: CornerId,
    offset: Point3,
    accuracy: Accuracy,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    let planes = shape.checked(accuracy)?;
    let corner = corner_position(shape, corner)?;
    moved(shape, &planes, &[corner], offset, accuracy)
}

fn moved(
    shape: &PolyhedronShape,
    planes: &[FacePlane],
    corners: &[u32],
    offset: Point3,
    accuracy: Accuracy,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    let mut points = shape.points.clone();
    for &corner in corners {
        let point = &mut points[corner as usize];
        *point = add(*point, offset);
    }
    reshaped(shape, planes, &points, accuracy)
}
