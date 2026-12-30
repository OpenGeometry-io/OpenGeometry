use crate::digest::{bits, sha256_words, triples};
use crate::kernel::{tessellate, BrepEnvelope, Tessellation};
use crate::record::Record;

pub(crate) const VOLUME_DEFLECTION: f64 = 0.01;
const DEFLECTIONS: [f64; 2] = [VOLUME_DEFLECTION, 0.05];
const MAX_TRIANGLES: usize = 2_000_000;

pub(crate) fn record_tessellations(
    record: &mut Record,
    label: &str,
    brep: &BrepEnvelope,
) -> Option<Tessellation> {
    let mut volume_mesh = None;
    for deflection in DEFLECTIONS {
        let title = format!("{label}.tessellate@{deflection}");
        match tessellate(brep, deflection, MAX_TRIANGLES) {
            Ok(mesh) => {
                write_mesh(record, &title, &mesh);
                if deflection.to_bits() == VOLUME_DEFLECTION.to_bits() {
                    volume_mesh = Some(mesh);
                }
            }
            Err(error) => record.error(&title, error),
        }
    }
    volume_mesh
}

fn write_mesh(record: &mut Record, title: &str, mesh: &Tessellation) {
    record.section(title);
    record.field("revision", mesh.revision);
    record.field("achieved_deflection", bits(mesh.achieved_deflection));
    record.field("vertices", mesh.positions.len() / 3);
    record.field("triangles", mesh.triangle_face_ids.len());
    record.field("outline_segments", mesh.outline_edge_ids.len());
    record.field("positions.sha256", sha256_words(&mesh.positions));
    record.field("normals.sha256", sha256_words(&mesh.normals));
    record.field("indices.sha256", sha256_words(&mesh.indices));
    record.field(
        "triangle_face_ids.sha256",
        sha256_words(&mesh.triangle_face_ids),
    );
    record.field(
        "outline_positions.sha256",
        sha256_words(&mesh.outline_positions),
    );
    record.field(
        "outline_edge_ids.sha256",
        sha256_words(&mesh.outline_edge_ids),
    );
    record.block(&format!("{title}.positions"), &triples(&mesh.positions));
}

pub(crate) fn check_closed_meshes(body: &BrepEnvelope) {
    check_meshes(body, false);
}

pub(super) fn check_corner_normals(body: &BrepEnvelope) {
    check_meshes(body, true);
}

fn check_meshes(body: &BrepEnvelope, check_normals: bool) {
    use crate::kernel::{display_buffers, static_bucket};
    use std::collections::BTreeSet;

    let faces = body
        .topology
        .faces
        .iter()
        .map(|f| f.id)
        .collect::<BTreeSet<_>>();
    assert!(!faces.is_empty());
    let mut opposed = Vec::new();
    for deflection in DEFLECTIONS {
        let mesh = tessellate(body, deflection, 2_000_000).unwrap();
        assert_eq!(
            mesh.triangle_face_ids
                .iter()
                .copied()
                .collect::<BTreeSet<_>>(),
            faces
        );
        assert_closed_mesh(
            &mesh.positions,
            &mesh.indices,
            deflection,
            &mesh.normals,
            &mut opposed,
        );
    }
    let bucket = static_bucket(body).unwrap();
    for level in [bucket, bucket / 2.0, bucket * 2.0] {
        let buffers = display_buffers(body, level, 2_000_000).unwrap();
        let mut covered = BTreeSet::new();
        for range in buffers.face_ranges.chunks_exact(3) {
            assert!(range[2] > 0);
            covered.insert(range[0]);
        }
        assert_eq!(covered, faces);
        assert_closed_mesh(
            &buffers.positions,
            &buffers.indices,
            level,
            &buffers.normals,
            &mut opposed,
        );
    }
    if check_normals {
        assert!(opposed.is_empty(), "opposed corners by level {opposed:?}");
    }
}

fn assert_closed_mesh<T: Into<f64> + Copy>(
    positions: &[T],
    indices: &[u32],
    level: f64,
    normals: &[f32],
    opposed: &mut Vec<(f64, usize)>,
) {
    use std::collections::{BTreeMap, BTreeSet};

    let mut count = 0;
    let mut triangles = BTreeSet::new();
    let mut edges = BTreeMap::new();
    for triangle in indices.chunks_exact(3) {
        let corners = [triangle[0], triangle[1], triangle[2]].map(|id| {
            let start = id as usize * 3;
            std::array::from_fn::<_, 3, _>(|axis| positions[start + axis].into())
        });
        let [a, b, c] = corners;
        let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cross = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        assert!(cross.iter().all(|x| x.is_finite()) && cross != [0.0; 3]);
        let length = cross.iter().map(|x| x * x).sum::<f64>().sqrt();
        for &index in triangle {
            let start = index as usize * 3;
            let dot = (0..3)
                .map(|i| cross[i] / length * f64::from(normals[start + i]))
                .sum::<f64>();
            if !dot.is_finite() || dot <= 0.0 {
                count += 1;
            }
        }
        let mut points = corners.map(|p| p.map(|x| if x == 0.0 { 0 } else { x.to_bits() }));
        let [a, b, c] = points;
        points.sort_unstable();
        triangles.insert(points);
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let edge = (from.min(to), from.max(to));
            let (uses, balance) = edges.entry(edge).or_insert((0, 0));
            *uses += 1;
            *balance += if from < to { 1 } else { -1 };
        }
    }
    if count > 0 {
        opposed.push((level, count));
    }
    let duplicates = indices.len() / 3 - triangles.len();
    let four_uses = edges.values().filter(|&&(uses, _)| uses == 4).count();
    assert_eq!((duplicates, four_uses), (0, 0), "deflection {level}");
    let unmatched = edges.values().filter(|&&usage| usage != (2, 0)).count();
    assert!(!edges.is_empty());
    assert_eq!(unmatched, 0, "unpaired or misoriented edges at {level}");
}
