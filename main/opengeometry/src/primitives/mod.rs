mod box_boundary;
mod circle;
mod cuboid;
mod cylinder;
mod internal;
mod polyhedron;
mod polyhedron_crossing;
mod polyhedron_edit;
mod polyline;
mod profile;
mod profile_wire;
mod rectangle;
mod revolved_section;
#[cfg(test)]
mod tests;
mod wire_points;

pub(super) use box_boundary::{
    add_box_corners, box_face_boundary, box_face_layout, BoxCorners, BoxFaceLayout,
};
pub use circle::arc_wire;
pub use cuboid::cuboid;
pub use cylinder::cylinder;
pub(crate) use cylinder::cylinder_with_caps;
pub use internal::{
    annular_cylinder, arc_edged_extrusion, arc_edged_extrusion_with_holes, cone, cylinder_sector,
    cylinder_with_circular_hole, frustum, linear_extrusion, partially_revolved_profile, polysolid,
    revolved_profile, ring_sector_outline, rounded_rectangle_outline, slot_outline, sphere, torus,
    PolysolidError, PolysolidJustify, PolysolidPath,
};
pub(crate) use internal::{
    arc_edged_extrusion_with_faces, cylinder_with_circular_hole_with_caps,
    linear_extrusion_with_faces, ExtrusionBuild, ExtrusionCaps, ExtrusionRingFaces,
};
pub use polyhedron::{polyhedron, CornerId, FaceId, PolyhedronShape};
pub use polyhedron_edit::{
    edit_polyhedron, extrude_face, move_corner, move_edge, move_face, reshape, split_face,
    CornerOrEdgePoint, EditReport, PolyhedronEdit,
};
pub use polyline::{polyline, polyline_with_keys};
pub use profile::ProfileEdge;
pub(super) use profile::{
    loop_inside, loops_touch, profile_area_twice, profile_edge_intersections, profile_point_inside,
    profile_self_intersects,
};
pub(super) use profile_wire::profile_segment_edges;
pub use profile_wire::{profile_wire_with_keys, ProfileSegment, SegmentArc};
pub use rectangle::{rectangle, rectangle_with_keys};
