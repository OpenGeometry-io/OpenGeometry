use super::facet::Facet;
use super::fold::folded;
use super::merge::merged;
use super::report::EditReport;
use crate::brep::{Accuracy, GeometryError};
use crate::math::Point3;
use crate::primitives::polyhedron::{invalid, FacePlane, PolyhedronShape};
use std::collections::{BTreeMap, BTreeSet};

pub fn reshape(
    shape: &PolyhedronShape,
    points: Vec<Point3>,
    accuracy: Accuracy,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    let planes = shape.checked(accuracy)?;
    if points.len() != shape.points.len() {
        return Err(invalid(format!(
            "polyhedron has {} points but {} were given",
            shape.points.len(),
            points.len()
        )));
    }
    reshaped(shape, &planes, &points, accuracy)
}

pub(super) fn reshaped(
    shape: &PolyhedronShape,
    planes: &[FacePlane],
    points: &[Point3],
    accuracy: Accuracy,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    let mut report = EditReport::default();
    if points == shape.points {
        return Ok((shape.clone(), report));
    }
    let g = accuracy.geometric;
    let facets = folded(shape, planes, points, g, &mut report)?;
    let facets = merged(shape, points, facets, g, &mut report);
    finished(shape, points, facets, accuracy, report)
}

pub(super) fn finished(
    shape: &PolyhedronShape,
    points: &[Point3],
    facets: Vec<Facet>,
    accuracy: Accuracy,
    mut report: EditReport,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    let sources = facets
        .iter()
        .map(|facet| (facet.id.0, facet.source.0))
        .collect::<BTreeMap<_, _>>();
    let result = compacted(shape, points, facets);
    result
        .checked(accuracy)
        .map_err(|error| named_by_source(error, &sources))?;
    let [before, after] =
        [shape, &result].map(|shape| shape.face_ids.iter().copied().collect::<BTreeSet<_>>());
    report.created = after.difference(&before).copied().collect();
    report.removed = before.difference(&after).copied().collect();
    report
        .merged
        .retain(|(_, absorbed)| before.contains(absorbed));
    for (_, pieces) in &mut report.folded {
        pieces.retain(|piece| after.contains(piece));
    }
    report.folded.retain(|(_, pieces)| !pieces.is_empty());
    Ok((result, report))
}

fn named_by_source(error: GeometryError, sources: &BTreeMap<u64, u64>) -> GeometryError {
    let GeometryError::SelfIntersection { faces } = error else {
        return error;
    };
    let mut faces = faces.map(|face| sources.get(&face).copied().unwrap_or(face));
    faces.sort_unstable();
    GeometryError::SelfIntersection { faces }
}

fn compacted(shape: &PolyhedronShape, points: &[Point3], facets: Vec<Facet>) -> PolyhedronShape {
    let used = facets
        .iter()
        .flat_map(|facet| facet.rings.iter().flatten())
        .map(|&corner| corner as usize)
        .collect::<BTreeSet<_>>();
    let mut ranks = vec![0; points.len()];
    for (rank, &corner) in used.iter().enumerate() {
        ranks[corner] = rank as u32;
    }
    let mut result = PolyhedronShape {
        points: used.iter().map(|&corner| points[corner]).collect(),
        faces: Vec::with_capacity(facets.len()),
        holes: Vec::with_capacity(facets.len()),
        face_ids: facets.iter().map(|facet| facet.id).collect(),
        corner_ids: used
            .iter()
            .map(|&corner| shape.corner_ids[corner])
            .collect(),
    };
    for facet in facets {
        let mut rings = facet.rings.into_iter().map(|ring| {
            ring.into_iter()
                .map(|corner| ranks[corner as usize])
                .collect()
        });
        result.faces.extend(rings.next());
        result.holes.push(rings.collect());
    }
    result
}
