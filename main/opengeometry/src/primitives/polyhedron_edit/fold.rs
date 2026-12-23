use super::cut::{corner_at, edge_between, neighbours, places, FlatFace, Place};
use super::facet::{directed_edges, facets_of, largest, numbered, Facet, Rings};
use super::report::EditReport;
use crate::brep::GeometryError;
use crate::math::Point3;
use crate::primitives::polyhedron::{invalid, lies_flat, FaceId, FacePlane, PolyhedronShape};
use std::collections::{BTreeMap, BTreeSet};

struct Fold<'a> {
    shape: &'a PolyhedronShape,
    points: &'a [Point3],
    flat: FlatFace,
    edges: &'a mut BTreeSet<[u32; 2]>,
    g: f64,
}

pub(super) fn folded(
    shape: &PolyhedronShape,
    planes: &[FacePlane],
    points: &[Point3],
    g: f64,
    report: &mut EditReport,
) -> Result<Vec<Facet>, GeometryError> {
    let mut facets = facets_of(shape);
    let mut edges = facets
        .iter()
        .flat_map(|facet| directed_edges(&facet.rings))
        .map(|(from, to)| edge_between(from, to))
        .collect::<BTreeSet<_>>();
    for (face, plane) in planes.iter().enumerate() {
        if lies_flat(points, &facets[face].rings, g) {
            continue;
        }
        let mut fold = Fold {
            shape,
            points,
            flat: FlatFace::new(&shape.points, &facets[face].rings, plane.frame, g),
            edges: &mut edges,
            g,
        };
        let rings = std::mem::take(&mut facets[face].rings);
        let mut pieces = fold
            .pieces(rings)
            .ok_or_else(|| invalid(format!("face {} cannot be folded", facets[face].id.0)))?;
        let areas = pieces
            .iter()
            .map(|piece| fold.flat.area(piece))
            .collect::<Vec<_>>();
        let kept = largest(&areas)
            .min_by_key(|&piece| !fold.moved(&pieces[piece]).is_empty())
            .unwrap_or(0);
        facets[face].rings = pieces.remove(kept);
        let pieces = numbered(pieces, facets.iter().map(|facet| facet.id.0))?;
        if !pieces.is_empty() {
            let ids = pieces.iter().map(|(_, id)| FaceId(*id)).collect();
            report.folded.push((facets[face].id, ids));
        }
        let source = facets[face].id;
        facets.extend(pieces.into_iter().map(|(rings, id)| Facet {
            id: FaceId(id),
            source,
            rings,
        }));
    }
    Ok(facets)
}

fn repeated(rings: &[Vec<u32>]) -> Option<[Place; 2]> {
    let mut seen = BTreeMap::new();
    places(rings).find_map(|place| {
        let first = seen.insert(corner_at(rings, place), place)?;
        Some([first, place])
    })
}

impl Fold<'_> {
    fn pieces(&mut self, rings: Rings) -> Option<Vec<Rings>> {
        let mut cuts_left = 2 * rings.iter().map(Vec::len).sum::<usize>();
        let mut open = vec![rings];
        let mut settled = Vec::new();
        while let Some(rings) = open.pop() {
            if self.settled(&rings) {
                settled.push(rings);
                continue;
            }
            cuts_left = cuts_left.checked_sub(1)?;
            let [from, to] = self.cut(&rings)?;
            let ends = [from, to].map(|place| corner_at(&rings, place));
            self.edges.insert(edge_between(ends[0], ends[1]));
            open.extend(self.flat.divided(rings, [from, to]));
        }
        Some(settled)
    }

    fn settled(&self, rings: &[Vec<u32>]) -> bool {
        repeated(rings).is_none() && !self.bent(rings)
    }

    fn bent(&self, rings: &[Vec<u32>]) -> bool {
        let is_triangle = rings.len() == 1 && rings[0].len() == 3;
        !is_triangle && !self.moved(rings).is_empty() && !lies_flat(self.points, rings, self.g)
    }

    fn moved(&self, rings: &[Vec<u32>]) -> Vec<Place> {
        let mut moved = places(rings)
            .filter(|&place| {
                let corner = corner_at(rings, place) as usize;
                self.points[corner] != self.shape.points[corner]
            })
            .collect::<Vec<_>>();
        moved.sort_by_key(|&place| self.shape.corner_ids[corner_at(rings, place) as usize]);
        moved
    }

    fn cut(&self, rings: &[Vec<u32>]) -> Option<[Place; 2]> {
        if !self.bent(rings) {
            let [first, second] = repeated(rings)?;
            let between = |place: Place| place.at > first.at && place.at < second.at;
            let loops = places(rings).filter(|place| place.ring == first.ring);
            let (inner, outer) = loops
                .filter(|place| corner_at(rings, *place) != corner_at(rings, first))
                .partition::<Vec<_>, _>(|&place| between(place));
            return self.shortest_cut(rings, &inner, &outer);
        }
        let moved = self.moved(rings);
        let ears = moved.iter().map(|&place| neighbours(rings, place));
        ears.into_iter()
            .find(|&cut| self.flat.is_clear(rings, cut, self.edges))
            .or_else(|| self.shortest_cut(rings, &moved, &places(rings).collect::<Vec<_>>()))
    }

    fn shortest_cut(&self, rings: &[Vec<u32>], from: &[Place], to: &[Place]) -> Option<[Place; 2]> {
        let mut cuts = from
            .iter()
            .flat_map(|&from| to.iter().map(move |&to| [from, to]))
            .map(|cut| {
                let ends = cut.map(|place| corner_at(rings, place));
                let ids = ends.map(|corner| self.shape.corner_ids[corner as usize]);
                (self.flat.length(ends), ids, cut)
            })
            .collect::<Vec<_>>();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        cuts.into_iter()
            .map(|(_, _, cut)| cut)
            .find(|&cut| self.flat.is_clear(rings, cut, self.edges))
    }
}
