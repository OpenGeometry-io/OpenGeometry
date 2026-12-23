use super::facet::{directed_edges, largest, Facet, Rings};
use super::report::EditReport;
use super::straight::remove_straight_corner;
use crate::math::{add, dot, find, norm, scale, sub, union, Point3};
use crate::primitives::polyhedron::{lies_flat, ring_area, FaceId, PolyhedronShape};
use std::collections::{BTreeMap, BTreeSet};

struct Member {
    id: FaceId,
    source: FaceId,
    is_original: bool,
    area: f64,
    order: usize,
}

struct Patch {
    rings: Rings,
    members: Vec<Member>,
    touched: bool,
}

struct Joined {
    rings: Rings,
    seam: BTreeSet<u32>,
}

pub(super) fn merged(
    before: &PolyhedronShape,
    points: &[Point3],
    facets: Vec<Facet>,
    g: f64,
    report: &mut EditReport,
) -> Vec<Facet> {
    let ends = collapsed_corners(before, points, &facets, g);
    let known = before.face_ids.iter().copied().collect::<BTreeSet<_>>();
    let mut patches = facets
        .into_iter()
        .enumerate()
        .filter_map(|(order, facet)| {
            let is_original = known.contains(&facet.id);
            let touched = !is_original
                || facet
                    .rings
                    .iter()
                    .flatten()
                    .any(|&corner| points[corner as usize] != before.points[corner as usize]);
            let rings = welded(facet.rings, &ends)?;
            let member = Member {
                id: facet.id,
                source: facet.source,
                is_original,
                area: norm(rings_area(points, &rings)),
                order,
            };
            Some(Patch {
                rings,
                members: vec![member],
                touched,
            })
        })
        .collect::<Vec<_>>();
    let mut seams = BTreeSet::new();
    while let Some((first, second, joined)) = next_join(before, points, &patches, g) {
        let absorbed = patches.remove(second);
        let kept = &mut patches[first];
        kept.rings = joined.rings;
        kept.members.extend(absorbed.members);
        kept.touched = true;
        seams.extend(joined.seam);
    }
    let mut facets = patches
        .into_iter()
        .map(|patch| surviving(patch, report))
        .collect::<Vec<_>>();
    facets.sort_by_key(|(order, _)| *order);
    let mut facets = facets
        .into_iter()
        .map(|(_, facet)| facet)
        .collect::<Vec<_>>();
    for corner in seams {
        remove_straight_corner(points, &mut facets, corner, g);
    }
    facets
}

fn surviving(patch: Patch, report: &mut EditReport) -> (usize, Facet) {
    let mut members = patch.members;
    members.sort_by_key(|member| (!member.is_original, member.id));
    let originals = members.iter().filter(|member| member.is_original).count();
    let candidates = if originals > 0 {
        originals
    } else {
        members.len()
    };
    let areas = members[..candidates]
        .iter()
        .map(|member| member.area)
        .collect::<Vec<_>>();
    let survivor = members.remove(largest(&areas).next().unwrap_or(0));
    let absorbed = members.iter().map(|member| (survivor.id, member.id));
    report.merged.extend(absorbed);
    let facet = Facet {
        id: survivor.id,
        source: survivor.source,
        rings: patch.rings,
    };
    (survivor.order, facet)
}

fn collapsed_corners(
    shape: &PolyhedronShape,
    points: &[Point3],
    facets: &[Facet],
    g: f64,
) -> Vec<u32> {
    let mut parents = (0..points.len()).collect::<Vec<_>>();
    for (from, to) in facets.iter().flat_map(|facet| directed_edges(&facet.rings)) {
        let [from, to] = [from as usize, to as usize];
        if norm(sub(points[from], points[to])) <= 4.0 * g {
            let [from, to] = [from, to].map(|corner| find(&mut parents, corner));
            if shape.corner_ids[from] < shape.corner_ids[to] {
                union(&mut parents, from, to);
            } else {
                union(&mut parents, to, from);
            }
        }
    }
    (0..points.len())
        .map(|corner| find(&mut parents, corner) as u32)
        .collect()
}

fn welded(rings: Rings, ends: &[u32]) -> Option<Rings> {
    let mut rings = rings.into_iter().map(|ring| {
        let ring = ring.into_iter().map(|corner| ends[corner as usize]);
        without_spurs(ring.collect())
    });
    let outline = rings.next().filter(|ring| ring.len() > 2)?;
    let holes = rings.filter(|ring| ring.len() > 2);
    Some(std::iter::once(outline).chain(holes).collect())
}

fn without_spurs(mut ring: Vec<u32>) -> Vec<u32> {
    while let Some(at) = (0..ring.len()).find(|&at| {
        let count = ring.len();
        ring[at] == ring[(at + 1) % count] || ring[at] == ring[(at + 2) % count]
    }) {
        ring.remove((at + 1) % ring.len());
    }
    ring
}

fn rings_area(points: &[Point3], rings: &[Vec<u32>]) -> Point3 {
    let origin = points[rings[0][0] as usize];
    rings
        .iter()
        .map(|ring| ring_area(points, ring, origin))
        .fold([0.0; 3], add)
}

fn next_join(
    before: &PolyhedronShape,
    points: &[Point3],
    patches: &[Patch],
    g: f64,
) -> Option<(usize, usize, Joined)> {
    let mut owners = BTreeMap::new();
    for (index, patch) in patches.iter().enumerate() {
        owners.extend(directed_edges(&patch.rings).map(|edge| (edge, index)));
    }
    let mut tried = BTreeSet::new();
    owners.iter().find_map(|(&(from, to), &first)| {
        let second = *owners.get(&(to, from))?;
        if first >= second || !tried.insert((first, second)) {
            return None;
        }
        let pair = [&patches[first], &patches[second]];
        if !pair.iter().any(|patch| patch.touched) {
            return None;
        }
        let joined = joined_flat(points, pair.map(|patch| &patch.rings), g)?;
        let [first_members, second_members] = pair.map(|patch| &patch.members);
        let was_split = first_members.iter().any(|one| {
            let mut others = second_members.iter();
            others.any(|other| was_flat_split(before, [one.source, other.source], g))
        });
        (!was_split).then_some((first, second, joined))
    })
}

fn was_flat_split(before: &PolyhedronShape, ids: [FaceId; 2], g: f64) -> bool {
    if ids[0] == ids[1] {
        return false;
    }
    let faces = ids.map(|id| before.face_ids.iter().position(|other| *other == id));
    let [Some(first), Some(second)] = faces else {
        return false;
    };
    let [first, second] = [first, second].map(|face| before.rings(face).cloned().collect());
    joined_flat(&before.points, [&first, &second], g).is_some()
}

fn joined_flat(points: &[Point3], pair: [&Rings; 2], g: f64) -> Option<Joined> {
    let areas = pair.map(|rings| rings_area(points, rings));
    let area = add(areas[0], areas[1]);
    if dot(areas[0], areas[1]) <= 0.0 || !spans_one_plane(points, pair, area, g) {
        return None;
    }
    let edges = pair
        .iter()
        .flat_map(|rings| directed_edges(rings))
        .collect::<BTreeSet<_>>();
    let is_shared = |&(from, to): &(u32, u32)| edges.contains(&(to, from));
    let seam = edges
        .iter()
        .filter(|edge| is_shared(edge))
        .map(|edge| edge.0)
        .collect::<BTreeSet<_>>();
    let mut next = BTreeMap::new();
    for &(from, to) in edges.iter().filter(|edge| !is_shared(edge)) {
        if next.insert(from, to).is_some() {
            return None;
        }
    }
    let mut rings = Vec::new();
    while let Some((start, mut at)) = next.pop_first() {
        let mut ring = vec![start];
        while at != start {
            ring.push(at);
            at = next.remove(&at)?;
        }
        rings.push(ring);
    }
    let is_outline =
        |ring: &Vec<u32>| dot(ring_area(points, ring, points[ring[0] as usize]), area) > 0.0;
    rings.sort_by_key(|ring| !is_outline(ring));
    let outlines = rings.iter().filter(|ring| is_outline(ring)).count();
    let is_joined = !seam.is_empty() && outlines == 1 && lies_flat(points, &rings, g);
    is_joined.then_some(Joined { rings, seam })
}

fn spans_one_plane(points: &[Point3], pair: [&Rings; 2], area: Point3, g: f64) -> bool {
    let normal = scale(area, 1.0 / norm(area));
    let origin = points[pair[0][0][0] as usize];
    let mut span = [0.0_f64; 2];
    pair.iter().copied().flatten().flatten().all(|&corner| {
        let height = dot(normal, sub(points[corner as usize], origin));
        span = [span[0].min(height), span[1].max(height)];
        span[1] - span[0] <= 4.0 * g
    })
}
