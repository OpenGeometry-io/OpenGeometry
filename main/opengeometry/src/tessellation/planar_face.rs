use super::corner_normals::CornerNormals;
use super::mesh::Tessellation;
use crate::brep::{Face, GeometryError, Orientation, Surface};
use crate::math::{cross, dot, norm, scale, sub, Point3};

#[derive(Default)]
struct Boundary {
    points: Vec<Point3>,
    normals: Vec<Point3>,
    uv: Vec<f64>,
    holes: Vec<usize>,
}

pub(super) fn planar_face(
    corners: &mut CornerNormals,
    face: &Face,
    mesh: &mut Tessellation,
    max_triangles: usize,
) -> Result<(), GeometryError> {
    let brep = corners.brep;
    let surface = brep.geometry.surface(face.surface)?;
    let normal = scale(surface.normal_at([0.0; 2])?, face.sense.multiplier());
    let mut boundary = Boundary::default();
    for (i, &loop_id) in std::iter::once(&face.trim.outer)
        .chain(&face.trim.holes)
        .enumerate()
    {
        if i > 0 {
            boundary.holes.push(boundary.points.len());
        }
        add_loop(corners, face, loop_id, normal, &mut boundary)?;
        let loop_start = if i == 0 { 0 } else { boundary.holes[i - 1] };
        if boundary.points.len() - loop_start < 3 {
            return Err(GeometryError::InvalidTopology(
                "insufficient tessellated planar boundary".into(),
            ));
        }
    }
    let Boundary {
        points,
        normals,
        uv: uv_flat,
        holes,
    } = boundary;
    let mut triangles = earcutr::earcut(&uv_flat, &holes, 2);
    if triangles.is_empty() && points.len() >= 3 {
        return Err(GeometryError::InvalidTopology(
            "planar triangulation failed".into(),
        ));
    }
    flip_collinear_ears(&mut triangles, &points, normal, brep.accuracy.geometric);
    let mut ids = Vec::with_capacity(points.len());
    for (&p, n) in points.iter().zip(normals) {
        ids.push(mesh.vertex(p, n)?);
    }
    for tri in triangles.chunks_exact(3) {
        let a = *ids
            .get(tri[0])
            .ok_or_else(|| GeometryError::InvalidTopology("triangulation index".into()))?;
        let b = *ids
            .get(tri[1])
            .ok_or_else(|| GeometryError::InvalidTopology("triangulation index".into()))?;
        let c = *ids
            .get(tri[2])
            .ok_or_else(|| GeometryError::InvalidTopology("triangulation index".into()))?;
        let [pa, pb, pc] = [a, b, c].map(|id| mesh.point(id));
        if dot(cross(sub(pb, pa), sub(pc, pa)), normal) == 0.0 {
            continue;
        }
        mesh.triangle([a, b, c], face.id, normal, max_triangles)?;
    }
    Ok(())
}

fn add_loop(
    corners: &mut CornerNormals,
    face: &Face,
    loop_id: u32,
    normal: Point3,
    boundary: &mut Boundary,
) -> Result<(), GeometryError> {
    let brep = corners.brep;
    let surface = brep.geometry.surface(face.surface)?;
    let start = brep.topology.loops[loop_id as usize].start_halfedge;
    let mut current = start;
    loop {
        let h = &brep.topology.halfedges[current as usize];
        let source = &corners.samples[h.edge as usize];
        if source.len() > 1 {
            let n = source.len() - 1;
            for j in 0..n {
                let p = source[if h.geometry_use.sense == Orientation::Forward {
                    j
                } else {
                    n - j
                }];
                boundary.normals.push(if j == 0 {
                    corners.at_start(h, p, normal)?
                } else {
                    corners.along_edge(face, h.edge, p, normal)?
                });
                boundary.uv.extend(surface.project(p, None)?);
                boundary.points.push(p);
            }
        }
        current = h
            .next
            .ok_or_else(|| GeometryError::InvalidTopology("open planar face loop".into()))?;
        if current == start {
            return Ok(());
        }
    }
}

fn flip_collinear_ears(triangles: &mut [usize], points: &[Point3], normal: Point3, tolerance: f64) {
    let twice = |[a, b, c]: [usize; 3]| {
        dot(
            cross(sub(points[b], points[a]), sub(points[c], points[a])),
            normal,
        )
    };
    let mut waiting = std::collections::BTreeMap::new();
    let mut ready = Vec::new();
    let mut initial = 0..triangles.len() / 3;
    while let Some(t) = initial.next().or_else(|| ready.pop()) {
        let tri = [triangles[3 * t], triangles[3 * t + 1], triangles[3 * t + 2]];
        let lengths =
            [0, 1, 2].map(|k| norm(sub(points[tri[(k + 2) % 3]], points[tri[(k + 1) % 3]])));
        let k = (0..3)
            .max_by(|&i, &j| lengths[i].total_cmp(&lengths[j]))
            .unwrap_or(0);
        if twice(tri).abs() > tolerance * lengths[k] {
            continue;
        }
        let [b, c, a] = [tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]];
        let Some((u, d)) = (0..triangles.len() / 3).filter(|&u| u != t).find_map(|u| {
            (0..3)
                .find(|&j| triangles[3 * u + j] == a && triangles[3 * u + (j + 1) % 3] == c)
                .map(|j| (u, triangles[3 * u + (j + 2) % 3]))
        }) else {
            continue;
        };
        let side = twice([a, c, d]);
        if side.abs() <= tolerance * lengths[k] {
            waiting.insert((a, c), t);
            continue;
        }
        if twice([a, b, d]) * side > 0.0 && twice([b, c, d]) * side > 0.0 {
            triangles[3 * t..3 * t + 3].copy_from_slice(&[a, b, d]);
            triangles[3 * u..3 * u + 3].copy_from_slice(&[b, c, d]);
            for chord in [(a, b), (b, c)] {
                if let Some(ear) = waiting.remove(&chord) {
                    ready.push(ear);
                }
            }
        }
    }
}
