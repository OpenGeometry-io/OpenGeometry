#[derive(Clone, Copy, Debug)]
pub(crate) struct Pt2 {
    pub(crate) x: f64,
    pub(crate) z: f64,
}

impl Pt2 {
    pub(crate) fn new(x: f64, z: f64) -> Self {
        Self { x, z }
    }
}

#[inline]
pub(super) fn cross2(a: Pt2, b: Pt2) -> f64 {
    a.x * b.z - a.z * b.x
}

#[inline]
pub(super) fn dot2(a: Pt2, b: Pt2) -> f64 {
    a.x * b.x + a.z * b.z
}

pub(crate) fn signed_area2(ring: &[Pt2]) -> f64 {
    let Some(&origin) = ring.first() else {
        return 0.0;
    };
    let from_origin = |point: Pt2| Pt2::new(point.x - origin.x, point.z - origin.z);
    ring.windows(2)
        .map(|pair| cross2(from_origin(pair[0]), from_origin(pair[1])))
        .sum::<f64>()
        / 2.0
}

pub(crate) fn segments_cross2(a1: Pt2, a2: Pt2, b1: Pt2, b2: Pt2, eps: f64) -> bool {
    let d1 = Pt2::new(a2.x - a1.x, a2.z - a1.z);
    let d2 = Pt2::new(b2.x - b1.x, b2.z - b1.z);
    let denom = cross2(d1, d2);
    if denom.abs() < eps {
        return false;
    }
    let diff = Pt2::new(b1.x - a1.x, b1.z - a1.z);
    let t = cross2(diff, d2) / denom;
    let s = cross2(diff, d1) / denom;
    t > eps && t < 1.0 - eps && s > eps && s < 1.0 - eps
}

pub(crate) fn self_intersects2(ring: &[Pt2], eps: f64) -> bool {
    let m = ring.len();
    for i in 0..m {
        for j in (i + 1)..m {
            if j == i + 1 || (i == 0 && j == m - 1) {
                continue;
            }
            if segments_cross2(ring[i], ring[(i + 1) % m], ring[j], ring[(j + 1) % m], eps) {
                return true;
            }
        }
    }
    false
}

pub(super) fn dedupe_ring(ring: &[Pt2], eps: f64) -> Vec<Pt2> {
    let mut out: Vec<Pt2> = Vec::with_capacity(ring.len());
    for p in ring {
        match out.last() {
            Some(last) if (last.x - p.x).hypot(last.z - p.z) <= eps => {}
            _ => out.push(*p),
        }
    }
    if out.len() > 1 {
        let first = out[0];
        let last = out[out.len() - 1];
        if (first.x - last.x).hypot(first.z - last.z) <= eps {
            out.pop();
        }
    }
    out
}

pub(crate) fn point_in_ring2(p: Pt2, ring: &[Pt2]) -> bool {
    let mut inside = false;
    let n = ring.len();
    if n == 0 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let a = ring[i];
        let b = ring[j];
        if (a.z > p.z) != (b.z > p.z) && p.x < (b.x - a.x) * (p.z - a.z) / (b.z - a.z) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub(super) fn ring_inside2(inner: &[Pt2], outer: &[Pt2], eps: f64) -> bool {
    for p in inner {
        if !point_in_ring2(*p, outer) {
            return false;
        }
    }
    for i in 0..inner.len() {
        for j in 0..outer.len() {
            if segments_cross2(
                inner[i],
                inner[(i + 1) % inner.len()],
                outer[j],
                outer[(j + 1) % outer.len()],
                eps,
            ) {
                return false;
            }
        }
    }
    true
}

pub(super) fn segment_cross_t2(
    a1: Pt2,
    a2: Pt2,
    b1: Pt2,
    b2: Pt2,
    eps: f64,
) -> Option<(Pt2, f64, f64)> {
    let r = Pt2::new(a2.x - a1.x, a2.z - a1.z);
    let s = Pt2::new(b2.x - b1.x, b2.z - b1.z);
    let denom = cross2(r, s);
    let r_len = r.x.hypot(r.z);
    let s_len = s.x.hypot(s.z);
    if denom.abs() <= eps * r_len.min(s_len) {
        return None;
    }
    let qp = Pt2::new(b1.x - a1.x, b1.z - a1.z);
    let ta = cross2(qp, s) / denom;
    let tb = cross2(qp, r) / denom;
    let (r_end, s_end) = (eps / r_len, eps / s_len);
    let from_a2 = cross2(Pt2::new(a2.x - b1.x, a2.z - b1.z), s) / denom;
    let from_b2 = cross2(Pt2::new(a1.x - b2.x, a1.z - b2.z), r) / denom;
    if ta > r_end && from_a2 > r_end && tb > s_end && from_b2 > s_end {
        let point = split_point(a1, a2, r, ta, from_a2, eps);
        Some((point, ta, tb))
    } else {
        None
    }
}

pub(crate) fn winding_number2(p: Pt2, ring: &[Pt2]) -> i32 {
    let mut wn = 0;
    let count = ring.len();
    for i in 0..count {
        let a = ring[i];
        let b = ring[(i + 1) % count];
        let on_left = cross2(
            Pt2::new(b.x - a.x, b.z - a.z),
            Pt2::new(p.x - a.x, p.z - a.z),
        );
        if a.z <= p.z {
            if b.z > p.z && on_left > 0.0 {
                wn += 1;
            }
        } else if b.z <= p.z && on_left < 0.0 {
            wn -= 1;
        }
    }
    wn
}

pub(crate) type Edge2 = (Pt2, Pt2);

pub(crate) fn ring_edges(ring: &[Pt2]) -> impl Iterator<Item = Edge2> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

pub(crate) fn edges_enclose2(point: Pt2, edges: &[Edge2]) -> bool {
    edges
        .iter()
        .map(|&(from, to)| {
            let left = (to.x - from.x) * (point.z - from.z) - (to.z - from.z) * (point.x - from.x);
            if from.z <= point.z && point.z < to.z && left > 0.0 {
                1
            } else if to.z <= point.z && point.z < from.z && left < 0.0 {
                -1
            } else {
                0
            }
        })
        .sum::<i32>()
        != 0
}

pub(super) fn point_on_edge_t(a: Pt2, b: Pt2, p: Pt2, eps: f64) -> Option<(Pt2, f64)> {
    let rx = b.x - a.x;
    let rz = b.z - a.z;
    let len2 = rx * rx + rz * rz;
    if len2 < eps * eps {
        return None;
    }
    let t = ((p.x - a.x) * rx + (p.z - a.z) * rz) / len2;
    let end = eps / len2.sqrt();
    let from_b = ((b.x - p.x) * rx + (b.z - p.z) * rz) / len2;
    if t <= end || from_b <= end {
        return None;
    }
    let projected = split_point(a, b, Pt2::new(rx, rz), t, from_b, eps);
    if (projected.x - p.x).hypot(projected.z - p.z) < eps {
        Some((projected, t))
    } else {
        None
    }
}

fn split_point(a: Pt2, b: Pt2, direction: Pt2, t: f64, from_b: f64, eps: f64) -> Pt2 {
    let point = Pt2::new(a.x + t * direction.x, a.z + t * direction.z);
    if (point.x - b.x).hypot(point.z - b.z) <= eps {
        Pt2::new(b.x - from_b * direction.x, b.z - from_b * direction.z)
    } else {
        point
    }
}

pub(crate) struct Nearby {
    pub(super) lists: Option<Vec<Vec<usize>>>,
    count: usize,
}

impl Nearby {
    pub(crate) fn of(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        let (listed, all) = match &self.lists {
            Some(lists) => (lists[index].as_slice(), 0..0),
            None => (&[][..], 0..self.count),
        };
        listed
            .iter()
            .copied()
            .chain(all.filter(move |&other| other != index))
    }
}

pub(crate) fn nearby_boxes(boxes: &[[f64; 4]], margin: f64) -> Nearby {
    Nearby {
        lists: margin
            .is_finite()
            .then(|| swept_boxes(boxes, margin))
            .flatten(),
        count: boxes.len(),
    }
}

fn swept_boxes(boxes: &[[f64; 4]], margin: f64) -> Option<Vec<Vec<usize>>> {
    let budget = 64 * boxes.len() + 4096;
    let mut pairs = 0;
    let mut order = (0..boxes.len()).collect::<Vec<_>>();
    order.sort_by(|&first, &second| boxes[first][0].total_cmp(&boxes[second][0]));
    let mut active: Vec<usize> = Vec::new();
    let mut near = vec![Vec::new(); boxes.len()];
    for index in order {
        let [lo_x, _, lo_z, hi_z] = boxes[index];
        active.retain(|&other| boxes[other][1] + margin >= lo_x);
        for &other in &active {
            if boxes[other][2] <= hi_z + margin && lo_z <= boxes[other][3] + margin {
                pairs += 2;
                if pairs > budget {
                    return None;
                }
                near[index].push(other);
                near[other].push(index);
            }
        }
        active.push(index);
    }
    for list in &mut near {
        list.sort_unstable();
    }
    Some(near)
}

pub(super) fn edge_box((a, b): Edge2) -> [f64; 4] {
    [a.x.min(b.x), a.x.max(b.x), a.z.min(b.z), a.z.max(b.z)]
}

pub(crate) fn crossing_margin(edges: impl Iterator<Item = Edge2>, eps: f64) -> f64 {
    let (length, extent) = edges.fold((0.0_f64, 0.0_f64), |(length, extent), (a, b)| {
        (
            length.max((b.x - a.x).abs() + (b.z - a.z).abs()),
            extent
                .max(a.x.abs())
                .max(a.z.abs())
                .max(b.x.abs())
                .max(b.z.abs()),
        )
    });
    let margin = eps
        + 64.0 * f64::EPSILON * (length * length * (4.0 * extent + length) / eps + length + extent);
    if margin.is_finite() && 16.0 * f64::EPSILON * length * length < 0.5 * eps {
        margin
    } else {
        f64::INFINITY
    }
}

pub(crate) fn probe_reach(mid: Pt2, len: f64, most: f64, sub_edges: &[Edge2], eps: f64) -> f64 {
    let mut clearance = 2.0 * (len * 0.25).min(most);
    for &(a, b) in sub_edges {
        if a.x.min(b.x) - mid.x >= clearance
            || mid.x - a.x.max(b.x) >= clearance
            || a.z.min(b.z) - mid.z >= clearance
            || mid.z - a.z.max(b.z) >= clearance
        {
            continue;
        }
        let distance = distance_to_segment(mid, a, b);
        if distance > eps && distance < clearance {
            clearance = distance;
        }
    }
    clearance * 0.5
}

pub(super) fn distance_to_segment(point: Pt2, a: Pt2, b: Pt2) -> f64 {
    let along = Pt2::new(b.x - a.x, b.z - a.z);
    let length_squared = dot2(along, along);
    let t = if length_squared > 0.0 {
        (dot2(Pt2::new(point.x - a.x, point.z - a.z), along) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.x + t * along.x - point.x).hypot(a.z + t * along.z - point.z)
}
