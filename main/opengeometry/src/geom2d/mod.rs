mod boolean2d;
mod curved_boolean2d;
mod face_boundary;
mod near_corners;
mod offset;
mod poly2d;
mod shared_vertices;
#[cfg(test)]
mod tests;
pub(super) use boolean2d::{
    boolean_oriented_regions, regions_from_edges_by, PlanarBooleanOp, RingRegion,
};
pub(super) use curved_boolean2d::{
    boolean_curved_regions, intersections, reversed_ring, ring_area, winding, CurveEdge2,
    CurveRegion2,
};
pub(super) use offset::{
    inset_curved_region, inset_tolerance, offset_curved_ring_variable, offset_from, offset_path,
    offset_polyline_regions, offset_ring_variable, oriented_ring, pinched, OffsetError, OffsetHole,
    OffsetOptions,
};
pub(super) use poly2d::{
    crossing_margin, edges_enclose2, nearby_boxes, point_in_ring2, probe_reach, ring_edges,
    segments_cross2, self_intersects2, signed_area2, Edge2, Nearby, Pt2,
};
