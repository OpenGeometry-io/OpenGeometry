use super::trim::trimmed_surface_edge_deviation;
use crate::brep::{GeometryError, Surface, SurfaceGeometry};
use crate::math::{cross, dot, sub, Point3};
use std::collections::HashMap;
use std::ops::Range;

fn border_step(
    uv: &[[f64; 2]],
    ring: &Range<usize>,
    axis: usize,
    start: usize,
    end: usize,
) -> Option<usize> {
    let next = |i: usize, step: usize| ring.start + (i - ring.start + step) % ring.len();
    if !ring.contains(&end)
        || uv[start][axis] != uv[end][axis]
        || next(start, 1) == end
        || next(end, 1) == start
    {
        return None;
    }
    let along = 1 - axis;
    let direction = uv[end][along] - uv[start][along];
    [1, ring.len() - 1].into_iter().find(|&step| {
        let mut i = start;
        while i != end {
            let j = next(i, step);
            if uv[j][axis] != uv[start][axis] || (uv[j][along] - uv[i][along]) * direction <= 0.0 {
                return false;
            }
            i = j;
        }
        true
    })
}

pub(super) fn restore(uv: &[[f64; 2]], holes: &[usize], triangles: &mut Vec<[usize; 3]>) {
    for axis in [0, 1] {
        let mut next = Vec::with_capacity(triangles.len());
        for [a, b, c] in triangles.drain(..) {
            let side = [(a, b, c), (b, c, a), (c, a, b)]
                .into_iter()
                .find_map(|(s, t, u)| {
                    let index = holes.partition_point(|&start| start <= s);
                    let start = if index == 0 { 0 } else { holes[index - 1] };
                    let end = holes.get(index).copied().unwrap_or(uv.len());
                    let ring = start..end;
                    border_step(uv, &ring, axis, s, t).map(|step| (s, t, u, step, ring))
                });
            let Some((start, end, opposite, step, ring)) = side else {
                next.push([a, b, c]);
                continue;
            };
            let mut i = start;
            while i != end {
                let j = ring.start + (i - ring.start + step) % ring.len();
                next.push([i, j, opposite]);
                i = j;
            }
        }
        *triangles = next;
    }
}

fn should_flip(points: &[[f64; 2]], [a, b, c, d]: [usize; 4]) -> bool {
    let sub = |a: usize, b: usize| [points[a][0] - points[b][0], points[a][1] - points[b][1]];
    let det = |a: usize, b: usize, c: usize| {
        let s = sub(a, c);
        let t = sub(b, c);
        s[0] * t[1] - s[1] * t[0]
    };
    let squared = [a, b, c].map(|i| {
        let v = sub(i, d);
        v[0] * v[0] + v[1] * v[1]
    });
    let scale = squared.into_iter().fold(0.0, f64::max);
    let tolerance = 64.0 * f64::EPSILON * scale;
    if det(a, b, c) <= tolerance || det(c, d, b) <= tolerance || det(d, c, a) <= tolerance {
        return false;
    }
    let incircle =
        squared[0] * det(b, c, d) + squared[1] * det(c, a, d) + squared[2] * det(a, b, d);
    incircle > tolerance * scale
}

pub(super) fn improve(uv: &[[f64; 2]], triangles: &mut [[usize; 3]], metric: f64) {
    flip_edges(uv, triangles, metric, |_| true);
}

pub(super) fn align_opening(
    uv: &[[f64; 2]],
    points: &[Point3],
    triangles: &mut [[usize; 3]],
    surface: &SurfaceGeometry,
    error: f64,
    bounds_opening: impl FnOnce() -> bool,
) -> Result<(), GeometryError> {
    let SurfaceGeometry::Cylinder { radius, .. } = surface else {
        return Ok(());
    };
    let normals = uv
        .iter()
        .map(|&p| surface.normal_at(p))
        .collect::<Result<Vec<_>, _>>()?;
    let opposed = |&[a, b, c]: &[usize; 3]| {
        let winding = cross(sub(points[b], points[a]), sub(points[c], points[a]));
        [a, b, c].into_iter().any(|i| {
            let alignment = dot(winding, normals[i]);
            !alignment.is_finite() || alignment <= 0.0
        })
    };
    if triangles.iter().any(opposed) && bounds_opening() {
        let mut affected = vec![false; uv.len()];
        for triangle in triangles.iter().filter(|t| opposed(t)) {
            for &i in triangle {
                affected[i] = true;
            }
        }
        flip_edges(uv, triangles, *radius, |[a, b, c, d]| {
            [a, b, c, d].into_iter().any(|i| affected[i])
                && trimmed_surface_edge_deviation(surface, uv, c, d) <= 2.0 * error
        });
        if triangles.iter().any(opposed) {
            return Err(GeometryError::UnresolvedTessellation(
                "cylinder trim winding fails to align with a corner normal".into(),
            ));
        }
    }
    Ok(())
}

fn flip_edges(
    uv: &[[f64; 2]],
    triangles: &mut [[usize; 3]],
    metric: f64,
    allowed: impl Fn([usize; 4]) -> bool,
) {
    const MAX_SWEEPS: usize = 80;
    let points = uv.iter().map(|p| [p[0] * metric, p[1]]).collect::<Vec<_>>();
    let mut seen = HashMap::with_capacity(3 * triangles.len());
    let mut dirty = vec![false; triangles.len()];
    for _ in 0..MAX_SWEEPS {
        seen.clear();
        dirty.fill(false);
        for current in 0..triangles.len() {
            let [a, b, c] = triangles[current];
            for (a, b, c) in [(a, b, c), (b, c, a), (c, a, b)] {
                seen.insert((a, b), (current, c));
                let Some((other, d)) = seen.get(&(b, a)).copied() else {
                    continue;
                };
                if dirty[other] || !should_flip(&points, [a, b, c, d]) || !allowed([a, b, c, d]) {
                    continue;
                }
                triangles[current] = [c, d, b];
                triangles[other] = [d, c, a];
                dirty[other] = true;
                dirty[current] = true;
                break;
            }
        }
        if !dirty.contains(&true) {
            break;
        }
    }
}

pub(super) fn splits_boundary(loops: &[Vec<([f64; 2], Point3)>], grid: &[Vec<f64>; 2]) -> bool {
    loops.iter().any(|ring| {
        ring.iter()
            .zip(ring.iter().cycle().skip(1))
            .any(|((a, _), (b, _))| {
                grid.iter().enumerate().any(|(axis, values)| {
                    let low = a[axis].min(b[axis]);
                    let high = a[axis].max(b[axis]);
                    let tolerance = 256.0 * f64::EPSILON * low.abs().max(high.abs()).max(1.0);
                    let next = values.partition_point(|v| *v <= low + tolerance);
                    values.get(next).is_some_and(|v| *v < high - tolerance)
                })
            })
    })
}

pub(super) fn has_split_generator(ring: &[([f64; 2], Point3)]) -> bool {
    let count = ring.len();
    (0..count).any(|i| {
        let [a, b, c] = [0, 1, 2].map(|offset| ring[(i + offset) % count].0);
        a[0] == b[0] && b[0] == c[0] && (b[1] - a[1]) * (c[1] - b[1]) > 0.0
    })
}
