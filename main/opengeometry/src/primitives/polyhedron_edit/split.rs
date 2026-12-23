use super::cut::{corner_at, edge_between, places, FlatFace};
use super::facet::{directed_edges, facets_of, largest, numbered, Facet};
use super::parts::face_position;
use super::report::EditReport;
use super::reshape::finished;
use crate::brep::{Accuracy, GeometryError};
use crate::math::{add, norm, scale, sub};
use crate::primitives::polyhedron::{invalid, CornerId, FaceId, PolyhedronShape};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum CornerOrEdgePoint {
    Corner(CornerId),
    Edge {
        corners: [CornerId; 2],
        distance: f64,
    },
}

struct Split {
    shape: PolyhedronShape,
    facets: Vec<Facet>,
    face: usize,
    g: f64,
}

pub fn split_face(
    shape: &PolyhedronShape,
    face: FaceId,
    from: CornerOrEdgePoint,
    to: CornerOrEdgePoint,
    accuracy: Accuracy,
) -> Result<(PolyhedronShape, EditReport), GeometryError> {
    let planes = shape.checked(accuracy)?;
    let mut split = Split {
        shape: shape.clone(),
        facets: facets_of(shape),
        face: face_position(shape, face)?,
        g: accuracy.geometric,
    };
    let ends = [split.end(from)?, split.end(to)?];
    let Split {
        shape,
        mut facets,
        face: position,
        g,
    } = split;
    let rings = facets[position].rings.clone();
    let flat = FlatFace::new(&shape.points, &rings, planes[position].frame, g);
    let edges = facets
        .iter()
        .flat_map(|facet| directed_edges(&facet.rings))
        .map(|(from, to)| edge_between(from, to))
        .collect::<BTreeSet<_>>();
    let not_crossed = || invalid(format!("the split does not cross face {}", face.0));
    let place = |end: u32| places(&rings).find(|&place| corner_at(&rings, place) == end);
    let cut = [
        place(ends[0]).ok_or_else(not_crossed)?,
        place(ends[1]).ok_or_else(not_crossed)?,
    ];
    if !flat.is_clear(&rings, cut, &edges) {
        return Err(not_crossed());
    }
    let mut pieces = flat.divided(rings.clone(), cut);
    if pieces.len() < 2 {
        return Err(not_crossed());
    }
    pieces.sort_by_key(|piece| piece.iter().flatten().copied().min());
    let areas = pieces
        .iter()
        .map(|piece| flat.area(piece))
        .collect::<Vec<_>>();
    let kept = largest(&areas).next().unwrap_or(0);
    facets[position].rings = pieces.remove(kept);
    let pieces = numbered(pieces, shape.face_ids.iter().map(|id| id.0))?;
    facets.extend(pieces.into_iter().map(|(rings, id)| Facet {
        id: FaceId(id),
        source: face,
        rings,
    }));
    finished(
        &shape,
        &shape.points,
        facets,
        accuracy,
        EditReport::default(),
    )
}

impl Split {
    fn end(&mut self, end: CornerOrEdgePoint) -> Result<u32, GeometryError> {
        match end {
            CornerOrEdgePoint::Corner(corner) => self.corner(corner),
            CornerOrEdgePoint::Edge { corners, distance } => self.edge_point(corners, distance),
        }
    }

    fn corner(&self, corner: CornerId) -> Result<u32, GeometryError> {
        let mut corners = self.facets[self.face].rings.iter().flatten().copied();
        corners
            .find(|&at| self.shape.corner_ids[at as usize] == corner)
            .ok_or_else(|| {
                invalid(format!(
                    "corner {} is not on face {}",
                    corner.0, self.shape.face_ids[self.face].0
                ))
            })
    }

    fn edge_point(&mut self, edge: [CornerId; 2], distance: f64) -> Result<u32, GeometryError> {
        let ends = [self.corner(edge[0])?, self.corner(edge[1])?];
        let is_edge =
            |(from, to): (u32, u32)| edge_between(from, to) == edge_between(ends[0], ends[1]);
        if !directed_edges(&self.facets[self.face].rings).any(is_edge) {
            return Err(invalid(format!(
                "face {} has no edge from corner {} to corner {}",
                self.shape.face_ids[self.face].0, edge[0].0, edge[1].0
            )));
        }
        let [start, end] = ends.map(|corner| self.shape.points[corner as usize]);
        let along = sub(end, start);
        let length = norm(along);
        let resolution = 4.0 * self.g;
        if !(distance > resolution && distance < length - resolution) {
            return Err(invalid(format!(
                "a split point {distance} m along an edge of {length} m is not between its corners"
            )));
        }
        let point = add(start, scale(along, distance / length));
        let added = self.shape.points.len() as u32;
        for (point, id) in numbered([point], self.shape.corner_ids.iter().map(|id| id.0))? {
            self.shape.points.push(point);
            self.shape.corner_ids.push(CornerId(id));
        }
        for ring in self.facets.iter_mut().flat_map(|facet| &mut facet.rings) {
            let count = ring.len();
            let at = (0..count).find(|&at| is_edge((ring[at], ring[(at + 1) % count])));
            if let Some(at) = at {
                ring.insert(at + 1, added);
            }
        }
        Ok(added)
    }
}
