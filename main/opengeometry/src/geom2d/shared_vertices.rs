use super::poly2d::{
    crossing_margin, dot2, edge_box, nearby_boxes, point_on_edge_t, segment_cross_t2, Edge2, Pt2,
};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub(super) struct VertexWeld {
    reach: f64,
    vertices: Vec<Pt2>,
    cells: KeyMap<(i64, i64), Vec<usize>>,
}

pub(super) type KeyMap<K, V> = HashMap<K, V, BuildHasherDefault<KeyHasher>>;

#[derive(Default)]
pub(super) struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_i64(&mut self, value: i64) {
        self.write_u64(value as u64);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

impl VertexWeld {
    pub(super) fn new(reach: f64) -> Self {
        Self {
            reach,
            vertices: Vec::new(),
            cells: KeyMap::default(),
        }
    }

    pub(super) fn weld(&mut self, point: Pt2) -> usize {
        let (cx, cz) = self.cell(point);
        let mut found: Option<usize> = None;
        for key in [-1, 0, 1]
            .into_iter()
            .flat_map(|dx| [-1, 0, 1].map(|dz| (cx.saturating_add(dx), cz.saturating_add(dz))))
        {
            for &id in self
                .cells
                .get(&key)
                .map(|ids| ids.as_slice())
                .unwrap_or(&[])
            {
                let vertex = self.vertices[id];
                if (vertex.x - point.x).hypot(vertex.z - point.z) <= self.reach
                    && found.is_none_or(|best| id < best)
                {
                    found = Some(id);
                }
            }
        }
        found.unwrap_or_else(|| {
            self.vertices.push(point);
            self.cells
                .entry((cx, cz))
                .or_default()
                .push(self.vertices.len() - 1);
            self.vertices.len() - 1
        })
    }

    pub(super) fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    pub(super) fn into_vertices(self) -> Vec<Pt2> {
        self.vertices
    }

    fn cell(&self, point: Pt2) -> (i64, i64) {
        (
            (point.x / self.reach).floor() as i64,
            (point.z / self.reach).floor() as i64,
        )
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Crossings {
    OnEachEdge,
    OnePoint,
}

pub(super) fn edge_cuts(edges: &[Edge2], eps: f64, crossings: Crossings) -> Vec<Vec<(Pt2, f64)>> {
    let boxes = edges.iter().map(|&edge| edge_box(edge)).collect::<Vec<_>>();
    let near = nearby_boxes(&boxes, crossing_margin(edges.iter().copied(), eps));

    let mut edge_cuts = Vec::with_capacity(edges.len());
    for (i, &(ea, eb)) in edges.iter().enumerate() {
        let mut cuts = Vec::new();
        for j in near.of(i) {
            let (fa, fb) = edges[j];
            let crossing = match crossings {
                Crossings::OnEachEdge => {
                    segment_cross_t2(ea, eb, fa, fb, eps).map(|(point, t, _)| (point, t))
                }
                Crossings::OnePoint if meet_at_an_end(edges[i], edges[j], eps) => None,
                Crossings::OnePoint => {
                    let ((a1, a2), (b1, b2)) = (edges[i.min(j)], edges[i.max(j)]);
                    segment_cross_t2(a1, a2, b1, b2, eps)
                        .map(|(point, _, _)| (point, share_along(ea, eb, point)))
                }
            };
            cuts.extend(crossing);
        }
        for v in near.of(i).flat_map(|j| [edges[j].0, edges[j].1]) {
            if let Some(cut) = point_on_edge_t(ea, eb, v, eps) {
                cuts.push(cut);
            }
        }
        cuts.sort_by(|(_, a), (_, b)| a.total_cmp(b));
        edge_cuts.push(cuts);
    }
    edge_cuts
}

fn meet_at_an_end(first: Edge2, second: Edge2, eps: f64) -> bool {
    let reaches = |end: Pt2, (a, b): Edge2| {
        point_on_edge_t(a, b, end, eps).is_some()
            || [a, b]
                .iter()
                .any(|other| (other.x - end.x).hypot(other.z - end.z) <= eps)
    };
    reaches(first.0, second)
        || reaches(first.1, second)
        || reaches(second.0, first)
        || reaches(second.1, first)
}

fn share_along(a: Pt2, b: Pt2, point: Pt2) -> f64 {
    let along = Pt2::new(b.x - a.x, b.z - a.z);
    dot2(Pt2::new(point.x - a.x, point.z - a.z), along) / dot2(along, along)
}

pub(super) fn touching_rings(ring: &[Pt2]) -> Vec<Vec<Pt2>> {
    let mut rings = Vec::new();
    let mut open: Vec<Pt2> = Vec::new();
    for &point in ring {
        if let Some(first) = open
            .iter()
            .position(|seen| seen.x == point.x && seen.z == point.z)
        {
            rings.push(open.split_off(first));
        }
        open.push(point);
    }
    rings.push(open);
    rings
}

pub(super) fn shared_vertex_edges(edges: &[Edge2], eps: f64, join: f64) -> Option<Vec<Edge2>> {
    let mut weld = VertexWeld::new(eps);
    for &(a, b) in edges {
        weld.weld(a);
        weld.weld(b);
    }
    let chains = edges
        .iter()
        .zip(edge_cuts(edges, eps, Crossings::OnEachEdge))
        .map(|(&(a, b), cuts)| {
            std::iter::once(a)
                .chain(cuts.into_iter().map(|(point, _)| point))
                .chain(std::iter::once(b))
                .map(|point| (weld.weld(point), point))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();

    let mut shared = (0..weld.vertex_count()).collect::<Vec<_>>();
    let root = |shared: &[usize], mut vertex: usize| {
        while shared[vertex] != vertex {
            vertex = shared[vertex];
        }
        vertex
    };
    for pair in chains.iter().flat_map(|chain| chain.windows(2)) {
        let ((first, from), (second, to)) = (pair[0], pair[1]);
        if (from.x - to.x).hypot(from.z - to.z) <= join {
            let (first, second) = (root(&shared, first), root(&shared, second));
            shared[first.max(second)] = first.min(second);
        }
    }

    let stays_near = |vertex: usize| {
        let (from, to) = (weld.vertices[vertex], weld.vertices[root(&shared, vertex)]);
        (from.x - to.x).hypot(from.z - to.z) <= 2.0 * join
    };
    (0..weld.vertex_count()).all(stays_near).then(|| {
        chains
            .iter()
            .flat_map(|chain| chain.windows(2))
            .map(|pair| (root(&shared, pair[0].0), root(&shared, pair[1].0)))
            .filter(|(from, to)| from != to)
            .map(|(from, to)| (weld.vertices[from], weld.vertices[to]))
            .collect()
    })
}

pub(super) struct WeldedBoundary {
    pub(super) edges: Vec<Edge2>,
    pub(super) ends: Vec<(usize, usize)>,
    pub(super) vertices: Vec<Pt2>,
}

pub(super) fn welded_boundary(mut edges: Vec<Edge2>, eps: f64) -> WeldedBoundary {
    let mut weld = VertexWeld::new(eps.max(f64::EPSILON));
    let mut seen: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    let mut ends: Vec<(usize, usize)> = Vec::new();
    edges.retain(|&(a, b)| {
        let key = (weld.weld(a), weld.weld(b));
        let fresh = key.0 != key.1 && seen.insert(key);
        if fresh {
            ends.push(key);
        }
        fresh
    });
    WeldedBoundary {
        edges,
        ends,
        vertices: weld.into_vertices(),
    }
}
