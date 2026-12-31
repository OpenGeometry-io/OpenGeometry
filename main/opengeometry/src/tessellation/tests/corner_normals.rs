use crate::brep::{fine_accuracy, BrepEnvelope};
use crate::math::{add, cross, dot, norm, scale, sub, Point3};
use crate::primitives::{polyhedron, PolyhedronShape};
use crate::tessellation::tessellate_with_smooth_angle;

const APEX: Point3 = [0.0, 0.0, 1.0];

fn cap(ring: &[Point3]) -> BrepEnvelope {
    let n = ring.len() as u32;
    let mut points = vec![APEX];
    points.extend(ring);
    points.extend(ring.iter().map(|p| [p[0], p[1], -1.0]));
    let mut faces: Vec<Vec<u32>> = (0..n).map(|i| vec![0, 1 + i, 1 + (i + 1) % n]).collect();
    faces.extend((0..n).map(|i| {
        let j = (i + 1) % n;
        vec![1 + i, 1 + n + i, 1 + n + j, 1 + j]
    }));
    faces.push((0..n).rev().map(|i| 1 + n + i).collect());
    polyhedron("cap".into(), &points, &faces, fine_accuracy()).unwrap()
}

fn normals_at(brep: &BrepEnvelope, p: Point3, angle: f64) -> Vec<Point3> {
    let mesh = tessellate_with_smooth_angle(brep, 0.01, 1_000_000, angle).unwrap();
    (0..mesh.positions.len() / 3)
        .filter(|&i| mesh.point(i as u32) == p)
        .map(|i| std::array::from_fn(|k| f64::from(mesh.normals[3 * i + k])))
        .collect()
}

fn agree(a: Point3, b: Point3) -> bool {
    norm(sub(a, b)) < 1e-9
}

fn close(a: Point3, b: Point3) -> bool {
    norm(sub(a, b)) < 1e-6
}

fn unit(v: Point3) -> Point3 {
    scale(v, 1.0 / norm(v))
}

fn slope(ring: &[Point3], i: usize) -> Point3 {
    let next = ring[(i + 1) % ring.len()];
    unit(cross(sub(ring[i], APEX), sub(next, APEX)))
}

fn uneven_ring() -> Vec<Point3> {
    vec![
        [2.0, 0.0, 0.9],
        [1.0, 2.0, 0.8],
        [-1.0, 1.5, 0.85],
        [-2.0, -0.5, 0.7],
        [0.5, -2.0, 0.8],
    ]
}

#[test]
fn every_face_at_a_smooth_corner_gives_one_normal() {
    let normals = normals_at(&cap(&uneven_ring()), APEX, 20.0);
    assert_eq!(normals.len(), 5);
    assert!(normals.iter().all(|&n| agree(n, normals[0])));
}

#[test]
fn faces_weigh_by_their_angle_at_the_corner() {
    let ring = uneven_ring();
    let mut sum = [0.0; 3];
    for i in 0..ring.len() {
        let [a, b] = [ring[i], ring[(i + 1) % ring.len()]].map(|p| unit(sub(p, APEX)));
        let angle = norm(cross(a, b)).atan2(dot(a, b));
        sum = add(sum, scale(slope(&ring, i), angle));
    }
    for n in normals_at(&cap(&ring), APEX, 20.0) {
        assert!(close(n, unit(sum)));
    }
}

#[test]
fn a_face_split_by_an_edge_in_its_plane_keeps_the_normal() {
    let ring = uneven_ring();
    let mut split = ring.clone();
    split.insert(1, scale(add(ring[0], ring[1]), 0.5));
    let whole = normals_at(&cap(&ring), APEX, 20.0);
    let parts = normals_at(&cap(&split), APEX, 20.0);
    assert_eq!(parts.len(), 6);
    assert!(parts.iter().all(|&n| close(n, whole[0])));
}

#[test]
fn sharp_edges_divide_the_faces_at_a_corner() {
    let ring = [
        [2.0, 0.0, 0.0],
        [0.0, 2.0, 0.9],
        [-2.0, 0.0, 0.0],
        [0.0, -2.0, 0.9],
    ];
    let normals = normals_at(&cap(&ring), APEX, 20.0);
    let [right, left] = [true, false].map(|side| {
        normals
            .iter()
            .copied()
            .filter(|n| (n[0] > 0.0) == side)
            .collect::<Vec<_>>()
    });
    for (side, faces) in [(right, [0, 3]), (left, [1, 2])] {
        let mean = unit(add(slope(&ring, faces[0]), slope(&ring, faces[1])));
        assert_eq!(side.len(), 2);
        assert!(side.iter().all(|&n| agree(n, side[0]) && close(n, mean)));
    }
}

#[test]
fn a_corner_with_every_edge_sharp_keeps_each_face_normal() {
    let ring = uneven_ring();
    let normals = normals_at(&cap(&ring), APEX, 0.0);
    for i in 0..ring.len() {
        assert!(normals.iter().any(|&n| close(n, slope(&ring, i))));
    }
}

#[test]
fn a_hole_corner_counts_with_its_angle_over_a_half_turn() {
    let square = |r: f64, z: f64| [[-r, -r, z], [r, -r, z], [r, r, z], [-r, r, z]];
    let mut points = square(2.0, 0.0).to_vec();
    points.extend(square(1.0, 0.0));
    points.extend(square(2.0, -1.0));
    points.push([0.0, 0.0, 0.1]);
    let mut faces = vec![vec![0, 1, 2, 3], vec![11, 10, 9, 8]];
    for i in 0..4 {
        let j = (i + 1) % 4;
        faces.push(vec![4 + i, 4 + j, 12]);
        faces.push(vec![i, 8 + i, 8 + j, j]);
    }
    let mut shape = PolyhedronShape::new(points.clone(), faces);
    shape.holes[0] = vec![vec![7, 6, 5, 4]];
    let brep = shape.solid("hole".into(), fine_accuracy()).unwrap();
    let corner = points[4];
    let ridge = sub(points[12], corner);
    let mut sum = scale([0.0, 0.0, 1.0], 1.5 * std::f64::consts::PI);
    for side in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        let normal = cross(side, ridge);
        let angle = norm(normal).atan2(dot(side, ridge));
        sum = add(sum, scale(unit(normal), angle * normal[2].signum()));
    }
    let normals = normals_at(&brep, corner, 20.0);
    assert_eq!(normals.len(), 3);
    assert!(normals
        .iter()
        .all(|&n| agree(n, normals[0]) && close(n, unit(sum))));
}
