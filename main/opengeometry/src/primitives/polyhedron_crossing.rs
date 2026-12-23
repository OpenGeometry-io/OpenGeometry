use crate::brep::{point_segment_distance, Frame3};
use crate::geom2d::{point_in_ring2, segments_cross2, Pt2};
use crate::math::{add, scale, sub, Point3};
use std::collections::BTreeMap;

struct Bounds {
    low: Point3,
    high: Point3,
}

struct Ring<'a> {
    corners: &'a [u32],
    points: Vec<Point3>,
    flat: Vec<Pt2>,
}

struct Region<'a> {
    frame: Frame3,
    rings: Vec<Ring<'a>>,
    bounds: Bounds,
    g: f64,
}

struct Edge {
    corners: [u32; 2],
    ends: [Point3; 2],
    faces: [usize; 2],
    bounds: Bounds,
}

pub(super) fn crossing_faces(
    points: &[Point3],
    faces: &[Vec<u32>],
    holes: &[Vec<Vec<u32>>],
    frames: impl Iterator<Item = Frame3>,
    g: f64,
) -> Option<[usize; 2]> {
    let regions = frames
        .zip(faces.iter().zip(holes))
        .map(|(frame, (outline, holes))| {
            let rings = std::iter::once(outline).chain(holes);
            Region::new(points, rings, frame, g)
        })
        .collect::<Vec<_>>();
    let edges = edges(points, &regions);
    edge_crossing(points.len(), &regions, &edges)
        .or_else(|| chord_crossing(points, &regions, &edges))
}

fn edges(points: &[Point3], regions: &[Region]) -> Vec<Edge> {
    let mut faces_of = BTreeMap::<[u32; 2], [usize; 2]>::new();
    for (face, region) in regions.iter().enumerate() {
        for ring in &region.rings {
            for side in ring.sides() {
                let corners = side.map(|position| ring.corners[position]);
                faces_of
                    .entry(ordered(corners))
                    .and_modify(|faces| faces[1] = face)
                    .or_insert([face, face]);
            }
        }
    }
    faces_of
        .into_iter()
        .map(|(corners, faces)| {
            let ends = corners.map(|corner| points[corner as usize]);
            Edge {
                corners,
                ends,
                faces,
                bounds: Bounds::of(&ends),
            }
        })
        .collect()
}

fn edge_crossing(corners: usize, regions: &[Region], edges: &[Edge]) -> Option<[usize; 2]> {
    let mut last_face = vec![usize::MAX; corners];
    for (face, region) in regions.iter().enumerate() {
        for &corner in region.corners() {
            last_face[corner as usize] = face;
        }
        for edge in edges {
            if edge.faces.contains(&face) || !region.bounds.near(&edge.bounds, region.g) {
                continue;
            }
            let shared = edge
                .corners
                .map(|corner| last_face[corner as usize] == face);
            if region.meets(edge, shared) {
                return Some(ordered([edge.faces[0], face]));
            }
        }
    }
    None
}

fn chord_crossing(points: &[Point3], regions: &[Region], edges: &[Edge]) -> Option<[usize; 2]> {
    let mut faces_at = vec![Vec::new(); points.len()];
    for (face, region) in regions.iter().enumerate() {
        if region.corners().count() > 3 {
            for &corner in region.corners() {
                faces_at[corner as usize].push(face);
            }
        }
    }
    let mut shared = BTreeMap::<[usize; 2], Vec<u32>>::new();
    for (corner, faces) in (0..).zip(&faces_at) {
        for (position, &first) in faces.iter().enumerate() {
            for &second in &faces[position + 1..] {
                shared.entry([first, second]).or_default().push(corner);
            }
        }
    }
    let is_edge = |chord: [u32; 2]| {
        edges
            .binary_search_by(|edge| edge.corners.cmp(&chord))
            .is_ok()
    };
    shared
        .into_iter()
        .find(|(faces, corners)| {
            corners.iter().enumerate().any(|(position, &from)| {
                corners[position + 1..].iter().any(|&to| {
                    let middle = midpoint([from, to].map(|corner| points[corner as usize]));
                    !is_edge([from, to]) && faces.iter().all(|&face| regions[face].inside(middle))
                })
            })
        })
        .map(|(faces, _)| faces)
}

fn ordered<T: Ord>([a, b]: [T; 2]) -> [T; 2] {
    if a <= b {
        [a, b]
    } else {
        [b, a]
    }
}

fn midpoint([from, to]: [Point3; 2]) -> Point3 {
    along([from, to], 0.5)
}

fn along([from, to]: [Point3; 2], fraction: f64) -> Point3 {
    add(from, scale(sub(to, from), fraction))
}

impl Bounds {
    fn of(points: &[Point3]) -> Self {
        points.iter().fold(
            Self {
                low: [f64::INFINITY; 3],
                high: [f64::NEG_INFINITY; 3],
            },
            |bounds, point| Self {
                low: std::array::from_fn(|axis| bounds.low[axis].min(point[axis])),
                high: std::array::from_fn(|axis| bounds.high[axis].max(point[axis])),
            },
        )
    }

    fn near(&self, other: &Self, g: f64) -> bool {
        (0..3).all(|axis| {
            self.low[axis] <= other.high[axis] + g && other.low[axis] <= self.high[axis] + g
        })
    }
}

impl Ring<'_> {
    fn sides(&self) -> impl Iterator<Item = [usize; 2]> {
        let count = self.corners.len();
        (0..count).map(move |position| [position, (position + 1) % count])
    }
}

impl<'a> Region<'a> {
    fn new(
        points: &[Point3],
        rings: impl Iterator<Item = &'a Vec<u32>>,
        frame: Frame3,
        g: f64,
    ) -> Self {
        let rings = rings
            .map(|corners| {
                let points = corners
                    .iter()
                    .map(|&corner| points[corner as usize])
                    .collect::<Vec<_>>();
                Ring {
                    corners,
                    flat: points.iter().map(|&point| flat(frame, point)).collect(),
                    points,
                }
            })
            .collect::<Vec<_>>();
        Self {
            frame,
            bounds: Bounds::of(&rings[0].points),
            rings,
            g,
        }
    }

    fn corners(&self) -> impl Iterator<Item = &u32> {
        self.rings.iter().flat_map(|ring| ring.corners)
    }

    fn meets(&self, edge: &Edge, shared: [bool; 2]) -> bool {
        let heights: [f64; 2] = std::array::from_fn(|end| {
            if shared[end] {
                0.0
            } else {
                self.frame.local(edge.ends[end])[2]
            }
        });
        let [low, high] = [heights[0].min(heights[1]), heights[0].max(heights[1])];
        if low > self.g || high < -self.g {
            return false;
        }
        let level = heights.map(|height| height.abs() <= self.g);
        if (0..2).any(|end| level[end] && !shared[end] && self.holds(edge.ends[end])) {
            return true;
        }
        if level == [true, true] {
            return self.meets_level_edge(edge, shared);
        }
        let fraction = heights[0] / (heights[0] - heights[1]);
        low < 0.0 && high > 0.0 && self.holds(along(edge.ends, fraction))
    }

    fn meets_level_edge(&self, edge: &Edge, shared: [bool; 2]) -> bool {
        let [from, to] = edge.ends;
        let [start, end] = edge.ends.map(|point| flat(self.frame, point));
        self.rings.iter().any(|ring| {
            ring.sides().any(|[near, far]| {
                let loose =
                    [near, far].map(|position| !edge.corners.contains(&ring.corners[position]));
                let side = [ring.flat[near], ring.flat[far]];
                (loose[0] && point_segment_distance(ring.points[near], from, to) <= self.g)
                    || (loose == [true, true]
                        && !nearly_parallel([start, end], side, self.g)
                        && segments_cross2(start, end, side[0], side[1], 0.0))
            })
        }) || (shared == [true, true] && self.holds(midpoint(edge.ends)))
    }

    fn holds(&self, point: Point3) -> bool {
        self.on_outline(point) || self.encloses(point)
    }

    fn inside(&self, point: Point3) -> bool {
        self.encloses(point) && !self.on_outline(point)
    }

    fn encloses(&self, point: Point3) -> bool {
        let point = flat(self.frame, point);
        let around = self
            .rings
            .iter()
            .filter(|ring| point_in_ring2(point, &ring.flat));
        around.count() % 2 == 1
    }

    fn on_outline(&self, point: Point3) -> bool {
        self.rings.iter().any(|ring| {
            ring.sides().any(|side| {
                let [from, to] = side.map(|position| ring.points[position]);
                point_segment_distance(point, from, to) <= self.g
            })
        })
    }
}

fn nearly_parallel(first: [Pt2; 2], second: [Pt2; 2], g: f64) -> bool {
    let [[ax, az], [bx, bz]] = [first, second].map(|[from, to]| [to.x - from.x, to.z - from.z]);
    (ax * bz - az * bx).abs() <= g * ax.hypot(az).max(bx.hypot(bz))
}

fn flat(frame: Frame3, point: Point3) -> Pt2 {
    let [x, y, _] = frame.local(point);
    Pt2::new(x, y)
}
