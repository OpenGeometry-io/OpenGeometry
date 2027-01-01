use super::super::trim_quality::restore;
use super::super::trimmed_face::earcut_triangles;
use crate::brep::{coarse_accuracy, GROUND};
use crate::operations::creating::{sweep, ProfileLoop};
use crate::tessellation::tessellate;
use std::collections::HashMap;

#[test]
fn circular_sweep_midpoints_reuse_boundary_points_for_bitwise_watertight_seams() {
    let profile = ProfileLoop::Circle {
        frame: GROUND,
        radius: 0.5,
    };
    let path = sweep::SweepPath {
        points: vec![[0.0, 0.0, 0.0], [0.0, 3.0, 0.0], [3.0, 3.0, 0.0]],
        bends: vec![None; 2],
        closed: false,
    };
    let body = sweep::build("solid".into(), profile, path, true, coarse_accuracy(1e-6)).unwrap();
    let mesh = tessellate(&body, 0.02, 1_000_000).unwrap();
    let bits = |index: u32| -> Vec<u64> {
        let start = index as usize * 3;
        mesh.positions[start..start + 3]
            .iter()
            .map(|value| value.to_bits())
            .collect()
    };
    let mut uses: HashMap<Vec<Vec<u64>>, usize> = HashMap::new();
    for corner in 0..mesh.indices.len() {
        let next = corner - corner % 3 + (corner + 1) % 3;
        let mut key = vec![bits(mesh.indices[corner]), bits(mesh.indices[next])];
        key.sort();
        *uses.entry(key).or_default() += 1;
    }
    assert!(!uses.is_empty());
    assert!(uses.values().all(|&count| count == 2));
}

#[test]
fn aligned_corners_across_a_chart_keep_their_interior_diagonal() {
    let uv = [[0., 0.], [1., 0.], [2., 0.], [2., 1.], [1., 1.], [0., 1.]];
    let mut triangles = vec![[1, 4, 0], [4, 1, 2]];
    restore(&uv, &[], &mut triangles);
    assert_eq!(triangles, [[1, 4, 0], [4, 1, 2]]);
}

#[test]
fn a_cylinder_hole_keeps_each_collinear_shared_segment_after_bridging() {
    let uv = [
        [0., 0.],
        [8., 0.],
        [8., 8.],
        [0., 8.],
        [1., 1.],
        [1., 2.],
        [1., 3.],
        [2., 3.],
        [2., 1.],
        [3., 1.],
        [3., 2.],
        [4., 2.],
        [4., 1.],
    ];
    let holes = [4, 9];
    let mut triangles = earcut_triangles(&uv, &holes).unwrap();
    restore(&uv, &holes, &mut triangles);
    let contains = |a, b| {
        triangles
            .iter()
            .any(|triangle| triangle.contains(&a) && triangle.contains(&b))
    };
    assert!(contains(4, 5) && contains(5, 6));
    assert!(!contains(4, 6));
}
