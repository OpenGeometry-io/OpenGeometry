use super::smooth::{neighbour, oriented_normal};
use crate::brep::{BrepEnvelope, Face, GeometryError, HalfEdge, Orientation};
use crate::math::{add, cross, dot, norm, scale, sub, Point3};

const CANCELLED: f64 = 1e-9;

pub(super) struct CornerNormals<'a> {
    pub(super) brep: &'a BrepEnvelope,
    pub(super) samples: &'a [Vec<Point3>],
    smooth: &'a [u8],
    known: Vec<Option<Point3>>,
}

impl<'a> CornerNormals<'a> {
    pub(super) fn new(
        brep: &'a BrepEnvelope,
        samples: &'a [Vec<Point3>],
        smooth: &'a [u8],
    ) -> Self {
        Self {
            brep,
            samples,
            smooth,
            known: vec![None; brep.topology.halfedges.len()],
        }
    }

    pub(super) fn at_start(
        &mut self,
        start: &HalfEdge,
        p: Point3,
        normal: Point3,
    ) -> Result<Point3, GeometryError> {
        if let Some(known) = self.known[start.id as usize] {
            return Ok(known);
        }
        let fan = self.smooth_fan(start);
        let mut normals = Vec::with_capacity(fan.len());
        for h in &fan {
            normals.push(match h.face {
                Some(id) if h.id != start.id => {
                    oriented_normal(self.brep, &self.brep.topology.faces[id as usize], p)?
                }
                _ => normal,
            });
        }
        let shared = if normals.iter().all(|&n| n == normal) {
            None
        } else {
            let sum = fan.iter().zip(&normals).fold([0.0; 3], |sum, (h, &n)| {
                add(sum, scale(n, self.angle(h, p, n)))
            });
            Some(norm(sum))
                .filter(|&length| length > CANCELLED)
                .map(|length| scale(sum, 1.0 / length))
        };
        for (h, n) in fan.iter().zip(normals) {
            self.known[h.id as usize] = Some(shared.unwrap_or(n));
        }
        Ok(shared.unwrap_or(normal))
    }

    pub(super) fn along_edge(
        &self,
        face: &Face,
        edge: u32,
        p: Point3,
        normal: Point3,
    ) -> Result<Point3, GeometryError> {
        let across = neighbour(self.brep, &self.brep.topology.edges[edge as usize], face.id);
        let Some(other) = across.filter(|_| self.smooth[edge as usize] == 1) else {
            return Ok(normal);
        };
        let n = oriented_normal(self.brep, other, p)?;
        if n == normal {
            return Ok(normal);
        }
        let sum = add(normal, n);
        Ok(scale(sum, 1.0 / norm(sum)))
    }

    fn smooth_fan(&self, start: &'a HalfEdge) -> Vec<&'a HalfEdge> {
        let halfedges = &self.brep.topology.halfedges;
        let across = |h: &HalfEdge| {
            h.twin
                .filter(|_| self.smooth[h.edge as usize] == 1)
                .map(|twin| &halfedges[twin as usize])
                .filter(|twin| twin.face.is_some())
        };
        let left = |h: &HalfEdge| h.prev.and_then(|prev| across(&halfedges[prev as usize]));
        let right = |h: &HalfEdge| {
            across(h)
                .and_then(|twin| twin.next)
                .map(|next| &halfedges[next as usize])
        };
        let mut fan = vec![start];
        let mut current = start;
        while let Some(h) = left(current) {
            if h.id == start.id {
                return fan;
            }
            fan.push(h);
            current = h;
        }
        current = start;
        while let Some(h) = right(current) {
            fan.push(h);
            current = h;
        }
        fan
    }

    fn angle(&self, h: &HalfEdge, p: Point3, normal: Point3) -> f64 {
        let Some(prev) = h.prev else {
            return 0.0;
        };
        let out = sub(self.beside_start(h, true), p);
        let back = sub(
            self.beside_start(&self.brep.topology.halfedges[prev as usize], false),
            p,
        );
        let angle = dot(cross(out, back), normal).atan2(dot(out, back));
        if angle < 0.0 {
            angle + std::f64::consts::TAU
        } else {
            angle
        }
    }

    fn beside_start(&self, h: &HalfEdge, leaving: bool) -> Point3 {
        let points = &self.samples[h.edge as usize];
        let last = points.len() - 1;
        if (h.geometry_use.sense == Orientation::Forward) == leaving {
            points[last.min(1)]
        } else {
            points[last.saturating_sub(1)]
        }
    }
}
