use super::poly2d::{edge_box, nearby_boxes, probe_reach, Edge2, Pt2};
use super::shared_vertices::{welded_boundary, WeldedBoundary};

pub(super) fn face_boundary(
    split: &[Edge2],
    limit: f64,
    filled: impl Fn(Pt2) -> bool,
) -> Option<WeldedBoundary> {
    let WeldedBoundary {
        ends: mut sides,
        vertices,
        ..
    } = welded_boundary(split.to_vec(), limit);
    let mut seen = std::collections::HashSet::new();
    sides.retain(|&(from, to)| seen.insert((from.min(to), from.max(to))));
    sides = sides
        .into_iter()
        .flat_map(|(from, to)| [(from, to), (to, from)])
        .collect();

    let next = next_sides(&sides, &vertices);
    let edges = sides
        .iter()
        .map(|&(from, to)| (vertices[from], vertices[to]))
        .collect::<Vec<_>>();
    let reaches = side_reaches(&edges);
    let beside = |side: usize| {
        let ((a, b), reach) = (edges[side], reaches[side / 2]);
        let share = reach / (b.x - a.x).hypot(b.z - a.z);
        filled(Pt2::new(
            (a.x + b.x) / 2.0 - (b.z - a.z) * share,
            (a.z + b.z) / 2.0 + (b.x - a.x) * share,
        ))
    };
    let mut inside: Vec<Option<bool>> = vec![None; sides.len()];
    for start in 0..sides.len() {
        if inside[start].is_some() {
            continue;
        }
        let mut face = vec![start];
        let mut side = next[start];
        while side != start {
            face.push(side);
            side = next[side];
        }
        let widest = face.iter().copied().fold(start, |best, side| {
            if reaches[side / 2] > reaches[best / 2] {
                side
            } else {
                best
            }
        });
        let kept = beside(widest);
        if face
            .iter()
            .any(|&side| reaches[side / 2] > limit && beside(side) != kept)
        {
            return None;
        }
        for side in face {
            inside[side] = Some(kept);
        }
    }

    let kept = (0..sides.len())
        .filter(|&side| inside[side] == Some(true) && inside[side ^ 1] == Some(false))
        .collect::<Vec<_>>();
    Some(WeldedBoundary {
        edges: kept.iter().map(|&side| edges[side]).collect(),
        ends: kept.iter().map(|&side| sides[side]).collect(),
        vertices,
    })
}

fn next_sides(sides: &[(usize, usize)], vertices: &[Pt2]) -> Vec<usize> {
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); vertices.len()];
    for (side, &(from, _)) in sides.iter().enumerate() {
        around[from].push(side);
    }
    let mut next = vec![0; sides.len()];
    for leaving in &mut around {
        let direction = |side: usize| {
            let (from, to) = (vertices[sides[side].0], vertices[sides[side].1]);
            (to.z - from.z).atan2(to.x - from.x)
        };
        leaving.sort_by(|&first, &second| direction(first).total_cmp(&direction(second)));
        for (place, &side) in leaving.iter().enumerate() {
            next[side ^ 1] = leaving[(place + leaving.len() - 1) % leaving.len()];
        }
    }
    next
}

fn side_reaches(edges: &[Edge2]) -> Vec<f64> {
    let whole = edges.iter().copied().step_by(2).collect::<Vec<_>>();
    let boxes = whole.iter().map(|&edge| edge_box(edge)).collect::<Vec<_>>();
    let most = 1.0e-4;
    let near = nearby_boxes(&boxes, 4.0 * most);
    whole
        .iter()
        .enumerate()
        .map(|(index, &(a, b))| {
            let middle = Pt2::new((a.x + b.x) / 2.0, (a.z + b.z) / 2.0);
            let nearby = near.of(index).map(|other| whole[other]).collect::<Vec<_>>();
            let length = (b.x - a.x).hypot(b.z - a.z);
            probe_reach(middle, length, most, &nearby, 0.0)
        })
        .collect()
}
