mod classification;
mod classify;
mod face_trim;
mod measure;
mod planar_section;
mod polyhedron;
mod ray_roots;
#[cfg(test)]
mod tests;

pub use classification::PointClassification;
pub use classify::classify_point;
pub(super) use classify::classify_point_in_shell;
pub(crate) use classify::Classifier;
pub(super) use face_trim::{face_contains_uv, FaceTrim};
pub use measure::{validity, Validity};
pub(super) use planar_section::{
    faces_in_one_plane, local_ring, outline_on_plane, planar_faces, planar_section_loops,
    PlanarFace, PlaneSide,
};
pub use polyhedron::{
    height_bounds, plan_outline, planar_volume, polyhedron_faces, section_at_height,
    PolyhedronFace, Region2,
};
