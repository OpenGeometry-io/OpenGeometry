use crate::brep::{
    dimensions, Accuracy, BrepEnvelope, BuiltFaceId, Frame3, GeometryError, SurfaceGeometry,
};
use crate::primitives::revolved_section::{section_with_caps, SectionExtent};

pub fn cylinder(
    id: String,
    frame: Frame3,
    radius: f64,
    height: f64,
    accuracy: Accuracy,
) -> Result<BrepEnvelope, GeometryError> {
    cylinder_with_caps(id, frame, radius, height, accuracy).map(|(brep, _, _)| brep)
}

pub(crate) fn cylinder_with_caps(
    id: String,
    frame: Frame3,
    radius: f64,
    height: f64,
    accuracy: Accuracy,
) -> Result<(BrepEnvelope, BuiltFaceId, BuiltFaceId), GeometryError> {
    dimensions(&[radius, height])?;
    let (brep, bottom, top) = section_with_caps(
        id,
        frame,
        SurfaceGeometry::Cylinder { frame, radius },
        &SectionExtent {
            r0: radius,
            r1: radius,
            z0: 0.0,
            z1: height,
        },
        accuracy,
    )?;
    let bottom =
        bottom.ok_or_else(|| GeometryError::InvalidTopology("missing cylinder cap".into()))?;
    Ok((brep, bottom, top))
}
