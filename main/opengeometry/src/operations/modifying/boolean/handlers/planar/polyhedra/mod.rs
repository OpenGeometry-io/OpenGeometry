mod keep;
mod merge;
mod sections;

use super::facets::{coverage, finish, one_point, PlanarFacets};
use crate::brep::{Accuracy, BrepEnvelope, FaceProvenance, FaceRole, Frame3, GeometryError};
use crate::geom2d::{edges_enclose2, regions_from_edges_by, ring_edges, Edge2, Pt2, RingRegion};
use crate::math::Point3;
use crate::operations::modifying::boolean::handlers::containment::analytic_containment_boolean;
use crate::operations::modifying::boolean::handlers::disjoint::separate_boolean;
use crate::operations::modifying::boolean::operands::brep_face_source;
use crate::operations::modifying::boolean::types::{BooleanOp, BooleanResult};
use crate::query::{Classifier, PointClassification};
use keep::{cutter_frame, open_boundary_gap, piece_role, turns_cutter, Keeper};
use merge::merged_coplanar;
use sections::{
    faces_in_one_plane, local_ring, planar_faces, planar_section_loops, ring_vertex_candidates,
    split_planar_ring, PlanarFace, PlanarFacet, PlaneSide,
};

pub(crate) fn boolean_planar_polyhedra(
    host: &BrepEnvelope,
    cutter: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<BooleanResult, GeometryError> {
    planar_polyhedra(host, cutter, operation, id)
        .map_err(|error| open_boundary_gap(operation, error))
}

fn planar_polyhedra(
    host: &BrepEnvelope,
    cutter: &BrepEnvelope,
    operation: BooleanOp,
    id: String,
) -> Result<BooleanResult, GeometryError> {
    let accuracy = Accuracy::combined(host.accuracy, cutter.accuracy);
    let Some(host_faces) = planar_faces(host, accuracy.intersection)? else {
        return Err(coverage());
    };
    let Some(cutter_faces) = planar_faces(cutter, accuracy.intersection)? else {
        return Err(coverage());
    };
    check_not_nested(host, cutter)?;
    let keeper = Keeper::new(operation);
    let [in_host, in_cutter] = [host, cutter].map(Classifier::new);
    let mut in_one_plane = faces_in_one_plane(&host_faces, &cutter_faces, one_point(accuracy));
    let mut pieces = Vec::new();
    for face in &host_faces {
        let base = face_rings(face);
        let section = |side| planar_section_loops(&cutter_faces, face, side, &in_one_plane);
        let sections = [section(keeper.host_side())];
        let across = section(keeper.host_side().other());
        let regions = kept_regions(&base, &sections, accuracy, |point, [inside]| {
            if inside {
                let position = face.frame.point([point.x, point.z, 0.0]);
                keeper.note_overlap(!edges_enclose2(point, &across), &in_cutter, position);
            }
            keeper.host(inside)
        })?;
        for region in regions {
            let role = piece_role(operation, false, &region, &base, accuracy.geometric);
            pieces.push(host_piece(host, face, &region, role));
        }
    }
    in_one_plane.iter_mut().for_each(|pair| pair.reverse());
    for face in &cutter_faces {
        let base = face_rings(face);
        let sections = [PlaneSide::Below, PlaneSide::Above]
            .map(|side| planar_section_loops(&host_faces, face, side, &in_one_plane));
        let regions = kept_regions(&base, &sections, accuracy, |point, sides| {
            if sides == [true; 2] {
                let position = face.frame.point([point.x, point.z, 0.0]);
                keeper.note_overlap(false, &in_host, position);
            }
            keeper.cutter(sides)
        })?;
        for region in regions {
            let role = piece_role(operation, true, &region, &base, accuracy.geometric);
            pieces.push(cutter_piece(cutter, face, operation, &region, role));
        }
    }
    if operation != BooleanOp::Subtraction && !keeper.shares_volume_or_face() {
        return match operation {
            BooleanOp::Intersection => separate_boolean(host, cutter, operation, id, Vec::new()),
            _ => Err(coverage()),
        };
    }
    if pieces.is_empty() {
        return match operation {
            BooleanOp::Intersection => separate_boolean(host, cutter, operation, id, Vec::new()),
            BooleanOp::Subtraction => {
                analytic_containment_boolean(host, cutter, false, operation, id)
            }
            _ => Err(coverage()),
        };
    }
    if operation != BooleanOp::Subtraction {
        pieces = merged_coplanar(
            pieces,
            [(host, &host_faces), (cutter, &cutter_faces)],
            accuracy,
        )?;
    }
    let facets = welded_facets(pieces, id, accuracy)?;
    let mut result = finish(facets, host, cutter, operation)?;
    result.report.coincident = false;
    Ok(result)
}

fn welded_facets(
    pieces: Vec<PlanarFacet>,
    id: String,
    accuracy: Accuracy,
) -> Result<PlanarFacets, GeometryError> {
    let vertices = pieces
        .iter()
        .flat_map(|piece| {
            piece
                .outer
                .iter()
                .chain(piece.holes.iter().flatten())
                .copied()
        })
        .collect::<Vec<_>>();
    let tolerance = one_point(accuracy);
    let rings = pieces
        .iter()
        .flat_map(|piece| std::iter::once(&piece.outer).chain(&piece.holes))
        .map(Vec::as_slice)
        .collect::<Vec<_>>();
    let near = ring_vertex_candidates(&rings, &vertices, tolerance);
    let mut offset = 0;
    let mut split = |ring: &[Point3]| {
        offset += ring.len();
        split_planar_ring(ring, &vertices, &near, offset - ring.len(), tolerance)
    };
    let mut facets = PlanarFacets::new(id, accuracy)?;
    for piece in pieces {
        let outer = split(&piece.outer);
        let holes = piece.holes.iter().map(|ring| split(ring)).collect();
        facets.face(&piece.key, piece.frame, outer, holes, piece.provenance)?;
    }
    Ok(facets)
}

fn face_rings(face: &PlanarFace) -> Vec<Vec<Pt2>> {
    std::iter::once(&face.polygon)
        .chain(&face.holes)
        .map(|ring| local_ring(ring, face.frame))
        .collect()
}

fn check_not_nested(host: &BrepEnvelope, cutter: &BrepEnvelope) -> Result<(), GeometryError> {
    let (in_host, in_cutter) = (Classifier::new(host), Classifier::new(cutter));
    if cutter.topology.vertices.iter().all(|vertex| {
        matches!(
            in_host.classify(vertex.position),
            Ok(PointClassification::Inside)
        )
    }) || host.topology.vertices.iter().all(|vertex| {
        matches!(
            in_cutter.classify(vertex.position),
            Ok(PointClassification::Inside)
        )
    }) {
        return Err(coverage());
    }
    Ok(())
}

fn kept_regions<const N: usize>(
    base: &[Vec<Pt2>],
    sections: &[Vec<Edge2>; N],
    accuracy: Accuracy,
    keeps: impl Fn(Pt2, [bool; N]) -> bool,
) -> Result<Vec<RingRegion>, GeometryError> {
    let outline = base
        .iter()
        .flat_map(|ring| ring_edges(ring))
        .collect::<Vec<_>>();
    let edges = sections
        .iter()
        .chain([&outline])
        .flatten()
        .copied()
        .collect::<Vec<_>>();
    Ok(regions_from_edges_by(
        &edges,
        one_point(accuracy),
        |point| {
            edges_enclose2(point, &outline)
                && keeps(
                    point,
                    std::array::from_fn(|index| edges_enclose2(point, &sections[index])),
                )
        },
    )?)
}

fn host_piece(
    host: &BrepEnvelope,
    face: &PlanarFace,
    region: &RingRegion,
    role: FaceRole,
) -> PlanarFacet {
    PlanarFacet {
        key: format!("planar-host-{}", face.id),
        frame: face.frame,
        outer: lifted_ring(&region.outer, face.frame, false),
        holes: region
            .holes
            .iter()
            .map(|ring| lifted_ring(ring, face.frame, false))
            .collect(),
        provenance: FaceProvenance {
            sources: vec![brep_face_source(host, face.id)],
            role,
            reversed: false,
        },
    }
}

fn cutter_piece(
    cutter: &BrepEnvelope,
    face: &PlanarFace,
    operation: BooleanOp,
    region: &RingRegion,
    role: FaceRole,
) -> PlanarFacet {
    let reversed = turns_cutter(operation);
    PlanarFacet {
        key: format!("planar-cut-{}", face.id),
        frame: cutter_frame(operation, face.frame),
        outer: lifted_ring(&region.outer, face.frame, reversed),
        holes: region
            .holes
            .iter()
            .map(|ring| lifted_ring(ring, face.frame, reversed))
            .collect(),
        provenance: FaceProvenance {
            sources: vec![brep_face_source(cutter, face.id)],
            role,
            reversed,
        },
    }
}

fn lifted_ring(ring: &[Pt2], frame: Frame3, reversed: bool) -> Vec<Point3> {
    let mut points = ring
        .iter()
        .map(|point| frame.point([point.x, point.z, 0.0]))
        .collect::<Vec<_>>();
    if reversed {
        points.reverse();
    }
    points
}
