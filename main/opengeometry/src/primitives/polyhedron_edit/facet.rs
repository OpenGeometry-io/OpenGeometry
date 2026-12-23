use crate::brep::GeometryError;
use crate::primitives::polyhedron::{invalid, FaceId, PolyhedronShape, MAX_ID};

pub(super) type Rings = Vec<Vec<u32>>;

pub(super) struct Facet {
    pub(super) id: FaceId,
    pub(super) source: FaceId,
    pub(super) rings: Rings,
}

pub(super) fn facets_of(shape: &PolyhedronShape) -> Vec<Facet> {
    (0..shape.faces.len())
        .map(|face| Facet {
            id: shape.face_ids[face],
            source: shape.face_ids[face],
            rings: shape.rings(face).cloned().collect(),
        })
        .collect()
}

pub(super) fn numbered<Item>(
    items: impl IntoIterator<Item = Item>,
    used: impl Iterator<Item = u64>,
) -> Result<Vec<(Item, u64)>, GeometryError> {
    let mut unused = (used.max().unwrap_or(0)..=MAX_ID).skip(1);
    items
        .into_iter()
        .map(|item| {
            let id = unused.next();
            let id = id.ok_or_else(|| invalid("polyhedron has no unused id left".into()))?;
            Ok((item, id))
        })
        .collect()
}

pub(super) fn largest(areas: &[f64]) -> impl Iterator<Item = usize> + '_ {
    let highest = areas.iter().copied().fold(0.0, f64::max);
    (0..areas.len()).filter(move |&at| areas[at] >= highest * (1.0 - 1e-9))
}

pub(super) fn directed_edges(rings: &[Vec<u32>]) -> impl Iterator<Item = (u32, u32)> + '_ {
    rings.iter().flat_map(|ring| {
        let next = ring.iter().cycle().skip(1);
        ring.iter().copied().zip(next.copied())
    })
}
