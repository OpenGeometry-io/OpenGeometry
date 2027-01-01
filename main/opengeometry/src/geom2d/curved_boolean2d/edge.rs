use crate::geom2d::poly2d::distance_to_segment;
use crate::geom2d::poly2d::Pt2;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum CurveEdge2 {
    Line {
        from: [f64; 2],
        to: [f64; 2],
    },
    Arc {
        center: [f64; 2],
        radius: f64,
        start_angle: f64,
        sweep_angle: f64,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CurveRegion2 {
    pub(crate) outer: Vec<CurveEdge2>,
    #[serde(default)]
    pub(crate) holes: Vec<Vec<CurveEdge2>>,
}

pub(super) fn canonicalize_ring(ring: &mut [CurveEdge2]) {
    if let Some((index, _)) = ring.iter().enumerate().min_by(|(_, first), (_, second)| {
        compare_points(first.point(0.0), second.point(0.0))
            .then_with(|| compare_points(first.point(0.5), second.point(0.5)))
            .then_with(|| compare_points(first.point(1.0), second.point(1.0)))
    }) {
        ring.rotate_left(index);
    }
}

pub(super) fn compare_points(a: Pt2, b: Pt2) -> std::cmp::Ordering {
    a.x.total_cmp(&b.x).then_with(|| a.z.total_cmp(&b.z))
}

impl CurveEdge2 {
    pub(crate) fn point(&self, t: f64) -> Pt2 {
        match self {
            Self::Line { from, to } => add(p(*from), scale(sub(p(*to), p(*from)), t)),
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => {
                let angle = start_angle + sweep_angle * t;
                Pt2::new(
                    center[0] + radius * angle.cos(),
                    center[1] + radius * angle.sin(),
                )
            }
        }
    }

    pub(crate) fn tangent(&self, t: f64) -> Pt2 {
        match self {
            Self::Line { from, to } => sub(p(*to), p(*from)),
            Self::Arc {
                radius,
                start_angle,
                sweep_angle,
                ..
            } => {
                let angle = start_angle + sweep_angle * t;
                Pt2::new(
                    -radius * sweep_angle * angle.sin(),
                    radius * sweep_angle * angle.cos(),
                )
            }
        }
    }

    pub(crate) fn length(&self) -> f64 {
        match self {
            Self::Line { .. } => distance(self.point(0.0), self.point(1.0)),
            Self::Arc {
                radius,
                sweep_angle,
                ..
            } => radius * sweep_angle.abs(),
        }
    }

    pub(crate) fn reversed(&self) -> Self {
        match self {
            Self::Line { from, to } => Self::Line {
                from: *to,
                to: *from,
            },
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => Self::Arc {
                center: *center,
                radius: *radius,
                start_angle: start_angle + sweep_angle,
                sweep_angle: -*sweep_angle,
            },
        }
    }

    pub(crate) fn slice(&self, a: f64, b: f64) -> Self {
        match self {
            Self::Line { .. } => Self::Line {
                from: arr(self.point(a)),
                to: arr(self.point(b)),
            },
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => Self::Arc {
                center: *center,
                radius: *radius,
                start_angle: start_angle + sweep_angle * a,
                sweep_angle: sweep_angle * (b - a),
            },
        }
    }

    pub(crate) fn parameter(&self, point: Pt2, eps: f64) -> Option<f64> {
        match self {
            Self::Line { from, to } => {
                let d = sub(p(*to), p(*from));
                let len2 = dot(d, d);
                if len2 <= eps * eps {
                    return None;
                }
                let t = dot(sub(point, p(*from)), d) / len2;
                (t >= -eps / len2.sqrt()
                    && t <= 1.0 + eps / len2.sqrt()
                    && distance(self.point(t), point) <= eps)
                    .then_some(t.clamp(0.0, 1.0))
            }
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => {
                let radial = sub(point, p(*center));
                if (radial.x.hypot(radial.z) - radius).abs() > eps {
                    return None;
                }
                let angle = radial.z.atan2(radial.x);
                let travel = if *sweep_angle > 0.0 {
                    (angle - start_angle).rem_euclid(TAU)
                } else {
                    (start_angle - angle).rem_euclid(TAU)
                };
                let delta = eps / radius;
                if travel <= sweep_angle.abs() + delta {
                    Some((travel / sweep_angle.abs()).clamp(0.0, 1.0))
                } else if TAU - travel <= delta {
                    Some(0.0)
                } else {
                    None
                }
            }
        }
    }

    pub(super) fn distance_to(&self, point: Pt2) -> f64 {
        match self {
            Self::Line { from, to } => distance_to_segment(point, p(*from), p(*to)),
            Self::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => {
                let radial = sub(point, p(*center));
                let angle = radial.z.atan2(radial.x);
                let travel = if *sweep_angle > 0.0 {
                    (angle - start_angle).rem_euclid(TAU)
                } else {
                    (start_angle - angle).rem_euclid(TAU)
                };
                if travel <= sweep_angle.abs() {
                    (radial.x.hypot(radial.z) - radius).abs()
                } else {
                    distance(point, self.point(0.0)).min(distance(point, self.point(1.0)))
                }
            }
        }
    }

    pub(super) fn bounds(&self, margin: f64) -> [f64; 4] {
        let (a, b) = (self.point(0.0), self.point(1.0));
        match self {
            Self::Line { .. } => [
                a.x.min(b.x) - margin,
                a.z.min(b.z) - margin,
                a.x.max(b.x) + margin,
                a.z.max(b.z) + margin,
            ],
            Self::Arc { center, radius, .. } => [
                center[0] - radius - margin,
                center[1] - radius - margin,
                center[0] + radius + margin,
                center[1] + radius + margin,
            ],
        }
    }

    fn twice_area_about(&self, origin: Pt2) -> f64 {
        let from_origin = |point: Pt2| Pt2::new(point.x - origin.x, point.z - origin.z);
        let a = from_origin(self.point(0.0));
        let b = from_origin(self.point(1.0));
        match self {
            Self::Line { .. } => cross(a, b),
            Self::Arc {
                center,
                radius,
                sweep_angle,
                ..
            } => {
                let middle = from_origin(Pt2::new(center[0], center[1]));
                radius * radius * sweep_angle + middle.x * (b.z - a.z) - middle.z * (b.x - a.x)
            }
        }
    }
}

pub(crate) fn ring_area(ring: &[CurveEdge2]) -> f64 {
    let Some(origin) = ring.first().map(|edge| edge.point(0.0)) else {
        return 0.0;
    };
    ring.iter()
        .map(|edge| edge.twice_area_about(origin))
        .sum::<f64>()
        * 0.5
}

pub(crate) struct Boxes {
    boxes: Vec<[f64; 4]>,
    order: Vec<usize>,
    wide: Vec<usize>,
    widest: f64,
}

impl Boxes {
    pub(super) fn new(boxes: Vec<[f64; 4]>) -> Self {
        let mut widths: Vec<f64> = boxes.iter().map(|b| b[2] - b[0]).collect();
        widths.sort_by(f64::total_cmp);
        let limit = widths
            .get(widths.len() * 3 / 4)
            .map_or(0.0, |width| 4.0 * width);
        let (mut order, wide): (Vec<usize>, Vec<usize>) =
            (0..boxes.len()).partition(|&index| boxes[index][2] - boxes[index][0] <= limit);
        order.sort_by(|a, b| boxes[*a][0].total_cmp(&boxes[*b][0]));
        let widest = order
            .iter()
            .map(|&index| boxes[index][2] - boxes[index][0])
            .fold(0.0, f64::max);
        Self {
            boxes,
            order,
            wide,
            widest,
        }
    }

    pub(super) fn of(&self, index: usize) -> [f64; 4] {
        self.boxes[index]
    }

    pub(super) fn touching(&self, query: [f64; 4]) -> impl Iterator<Item = usize> + '_ {
        let low = self
            .order
            .partition_point(|&index| self.boxes[index][0] < query[0] - 2.0 * self.widest);
        let high = self
            .order
            .partition_point(|&index| self.boxes[index][0] <= query[2]);
        let meets = move |&index: &usize| {
            let bounds = self.boxes[index];
            bounds[2] >= query[0] && bounds[1] <= query[3] && bounds[3] >= query[1]
        };
        self.order[low..high.max(low)]
            .iter()
            .copied()
            .filter(meets)
            .chain(
                self.wide
                    .iter()
                    .copied()
                    .filter(move |&index| self.boxes[index][0] <= query[2])
                    .filter(meets),
            )
    }
}

pub(super) fn add(a: Pt2, b: Pt2) -> Pt2 {
    Pt2::new(a.x + b.x, a.z + b.z)
}

pub(super) fn p(a: [f64; 2]) -> Pt2 {
    Pt2::new(a[0], a[1])
}

pub(super) fn scale(a: Pt2, s: f64) -> Pt2 {
    Pt2::new(a.x * s, a.z * s)
}

fn sub(a: Pt2, b: Pt2) -> Pt2 {
    Pt2::new(a.x - b.x, a.z - b.z)
}

pub(super) fn distance(a: Pt2, b: Pt2) -> f64 {
    sub(a, b).x.hypot(sub(a, b).z)
}

fn arr(a: Pt2) -> [f64; 2] {
    [a.x, a.z]
}

pub(super) fn dot(a: Pt2, b: Pt2) -> f64 {
    a.x * b.x + a.z * b.z
}
pub(super) fn cross(a: Pt2, b: Pt2) -> f64 {
    a.x * b.z - a.z * b.x
}

pub(crate) fn reversed_ring(ring: &[CurveEdge2]) -> Vec<CurveEdge2> {
    ring.iter().rev().map(CurveEdge2::reversed).collect()
}

pub(crate) fn intersections(a: &CurveEdge2, b: &CurveEdge2, eps: f64) -> Vec<Pt2> {
    let mut candidates = Vec::new();
    intersections_into(a, b, eps, &mut candidates);
    candidates
}

pub(super) fn intersections_into(
    a: &CurveEdge2,
    b: &CurveEdge2,
    eps: f64,
    candidates: &mut Vec<Pt2>,
) {
    candidates.clear();
    let mut offer = |hit: Pt2| {
        if a.parameter(hit, eps).is_some()
            && b.parameter(hit, eps).is_some()
            && !candidates.iter().any(|prior| distance(*prior, hit) <= eps)
        {
            candidates.push(hit);
        }
    };
    match (a, b) {
        (CurveEdge2::Line { from, to }, CurveEdge2::Line { from: bf, to: bt }) => {
            let d = sub(p(*to), p(*from));
            let e = sub(p(*bt), p(*bf));
            let denom = cross(d, e);
            if denom.abs() > eps * d.x.hypot(d.z) * e.x.hypot(e.z) {
                offer(add(
                    p(*from),
                    scale(d, cross(sub(p(*bf), p(*from)), e) / denom),
                ));
            }
        }
        (CurveEdge2::Line { from, to }, CurveEdge2::Arc { center, radius, .. })
        | (CurveEdge2::Arc { center, radius, .. }, CurveEdge2::Line { from, to }) => {
            let d = sub(p(*to), p(*from));
            let f = sub(p(*from), p(*center));
            let aa = dot(d, d);
            if aa <= eps * eps {
                return;
            }
            let bb = 2.0 * dot(f, d);
            let cc = dot(f, f) - radius * radius;
            let disc = bb * bb - 4.0 * aa * cc;
            if disc.abs() <= 8.0 * aa * radius * eps {
                offer(add(p(*from), scale(d, -bb / (2.0 * aa))));
            } else if disc > 0.0 {
                let root = disc.sqrt();
                for t in [(-bb - root) / (2.0 * aa), (-bb + root) / (2.0 * aa)] {
                    offer(add(p(*from), scale(d, t)));
                }
            }
        }
        (
            CurveEdge2::Arc {
                center: ca,
                radius: ra,
                ..
            },
            CurveEdge2::Arc {
                center: cb,
                radius: rb,
                ..
            },
        ) => {
            let centre_delta = sub(p(*cb), p(*ca));
            let d = centre_delta.x.hypot(centre_delta.z);
            if d > eps && d <= ra + rb + eps && d + ra.min(*rb) + eps >= ra.max(*rb) {
                let along = (ra * ra - rb * rb + d * d) / (2.0 * d);
                let height2 = ra * ra - along * along;
                if height2 >= -eps * eps {
                    let u = scale(centre_delta, 1.0 / d);
                    let base = add(p(*ca), scale(u, along));
                    let normal = Pt2::new(-u.z, u.x);
                    let h = height2.max(0.0).sqrt();
                    offer(add(base, scale(normal, h)));
                    offer(add(base, scale(normal, -h)));
                }
            }
        }
    }
    for endpoint in [a.point(0.0), a.point(1.0), b.point(0.0), b.point(1.0)] {
        offer(endpoint);
    }
}
