use opengeometry::brep::BrepEnvelope;
use opengeometry::math::Point3;
use opengeometry::primitives::{
    edit_polyhedron, EditReport, FaceId, PolyhedronEdit, PolyhedronShape,
};
use opengeometry::query::{
    height_bounds, plan_outline, planar_volume, polyhedron_faces, section_at_height, Region2,
};
use opengeometry::world_graph::{
    EditScope, ErrorCode, ErrorDetails, MirrorPlane, Primitive, Transform, WorldGraph,
};
use opengeometry_test_support::world_graph::{graph, named};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Probe {
    name: String,
    shape: Value,
    volume: f64,
    heights: [f64; 2],
    outline: Expected,
    sections: Vec<Cut>,
}

#[derive(Deserialize)]
struct Expected {
    area: f64,
    corners: usize,
    holes: usize,
}

#[derive(Deserialize)]
struct Cut {
    height: f64,
    #[serde(flatten)]
    region: Expected,
}

#[derive(Deserialize)]
struct Sequence {
    name: String,
    start: String,
    steps: Vec<Step>,
    result: String,
}

#[derive(Deserialize)]
struct Step {
    edit: PolyhedronEdit,
    report: Value,
}

fn sequences() -> Vec<Sequence> {
    serde_json::from_str(include_str!("fixtures/polyhedron/edits.json")).unwrap()
}

fn probe(name: &str) -> Probe {
    let mut probes = probes().into_iter();
    probes.find(|probe| probe.name == name).unwrap()
}

fn edited(world: &mut WorldGraph, edit: &PolyhedronEdit) -> EditReport {
    let edited = world.edit_polyhedron("probe", edit, EditScope::Node);
    edited.unwrap().1
}

fn state(world: &WorldGraph) -> (u64, u64, String, Value) {
    let body = world.brep("probe").unwrap();
    (
        world.revision(),
        world.shape("probe").unwrap().revision,
        serde_json::to_string(&*body).unwrap(),
        saved(world),
    )
}

fn probes() -> Vec<Probe> {
    serde_json::from_str(include_str!("fixtures/polyhedron/probe-solids.json")).unwrap()
}

fn world_from(saved: &Value) -> WorldGraph {
    let mut primitive = saved.clone();
    primitive["kind"] = json!("Polyhedron");
    let primitive: Primitive = serde_json::from_str(&primitive.to_string()).unwrap();
    let mut world = graph();
    world.create_primitive(primitive, named("probe")).unwrap();
    world
}

fn stored(world: &WorldGraph) -> &PolyhedronShape {
    world.shape("probe").unwrap().polyhedron.as_deref().unwrap()
}

fn saved(world: &WorldGraph) -> Value {
    serde_json::from_str(&serde_json::to_string(stored(world)).unwrap()).unwrap()
}

fn corners_by_id(shape: &PolyhedronShape) -> BTreeMap<u64, Point3> {
    let ids = shape.corner_ids.iter().map(|id| id.0);
    ids.zip(shape.points.iter().copied()).collect()
}

fn corner_ids_by_face(shape: &PolyhedronShape) -> BTreeMap<u64, BTreeSet<u64>> {
    let rings = shape.faces.iter().zip(&shape.holes);
    shape
        .face_ids
        .iter()
        .zip(rings)
        .map(|(id, (outer, holes))| {
            let corners = std::iter::once(outer).chain(holes).flatten();
            let ids = corners.map(|&corner| shape.corner_ids[corner as usize].0);
            (id.0, ids.collect())
        })
        .collect()
}

fn face_names(body: &BrepEnvelope) -> Vec<String> {
    let faces = polyhedron_faces(body).unwrap();
    faces.into_iter().map(|face| face.name).collect()
}

fn ring_area(ring: &[[f64; 2]]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(from, to)| (from[0] * to[1] - to[0] * from[1]) / 2.0)
        .sum()
}

fn assert_region(regions: &[Region2], expected: &Expected, name: &str) {
    assert_eq!(regions.len(), 1, "{name}: {regions:?}");
    let Region2 { outer, holes } = &regions[0];
    assert_eq!(outer.len(), expected.corners, "{name}: {outer:?}");
    assert_eq!(holes.len(), expected.holes, "{name}: {holes:?}");
    assert!(ring_area(outer) > 0.0, "{name}");
    assert!(holes.iter().all(|hole| ring_area(hole) < 0.0), "{name}");
    let area = ring_area(outer) + holes.iter().map(|hole| ring_area(hole)).sum::<f64>();
    assert!((area - expected.area).abs() <= 1e-9, "{name}: {area}");
}

fn assert_answers(world: &WorldGraph, probe: &Probe) {
    let name = &probe.name;
    let body = world.brep("probe").unwrap();
    let volume = planar_volume(&body).unwrap();
    assert!((volume - probe.volume).abs() <= 1e-9, "{name}: {volume}");
    let heights = height_bounds(&body).unwrap();
    assert_eq!([heights.lo, heights.hi], probe.heights, "{name}");
    let outline = plan_outline(&body, body.accuracy).unwrap();
    assert_region(&outline, &probe.outline, name);
    for cut in &probe.sections {
        let section = section_at_height(&body, cut.height, body.accuracy).unwrap();
        assert_region(&section, &cut.region, name);
    }
}

#[test]
fn every_probe_solid_answers_volume_heights_outline_and_sections() {
    for probe in probes() {
        assert_answers(&world_from(&probe.shape), &probe);
    }
}

#[test]
fn every_probe_solid_lists_its_faces_under_their_saved_ids() {
    for probe in probes() {
        let world = world_from(&probe.shape);
        let body = world.brep("probe").unwrap();
        let faces = polyhedron_faces(&body).unwrap();
        let shape = stored(&world);
        assert_eq!(faces.len(), shape.face_ids.len(), "{}", probe.name);
        for (index, face) in faces.iter().enumerate() {
            assert_eq!(face.name, format!("face-{}", shape.face_ids[index].0));
            assert_eq!(face.corners, shape.faces[index]);
            assert_eq!(face.holes, shape.holes[index]);
        }
        let [across, up, along] = [0, 1, 2].map(|axis| {
            let shares = faces.iter().map(|face| face.normal[axis] * face.area);
            shares.sum::<f64>()
        });
        assert!(across.abs().max(up.abs()).max(along.abs()) <= 1e-9);
    }
}

#[test]
fn a_saved_probe_solid_reads_back_to_the_same_shape_and_body() {
    for probe in probes() {
        let world = world_from(&probe.shape);
        assert_eq!(saved(&world), probe.shape, "{}", probe.name);
        let reopened = world_from(&saved(&world));
        assert_eq!(stored(&reopened), stored(&world), "{}", probe.name);
        assert_eq!(
            serde_json::to_string(&*reopened.brep("probe").unwrap()).unwrap(),
            serde_json::to_string(&*world.brep("probe").unwrap()).unwrap()
        );
    }
}

#[test]
fn a_mirrored_probe_solid_keeps_each_id_on_its_face_and_corner_after_a_save() {
    for probe in probes() {
        let mut world = world_from(&probe.shape);
        let before = stored(&world).clone();
        let plane = MirrorPlane {
            origin: [2.0, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
        };
        world.mirror("probe", plane, EditScope::Node).unwrap();
        let reopened = world_from(&saved(&world));
        let after = stored(&reopened);
        assert_eq!(corner_ids_by_face(after), corner_ids_by_face(&before));
        let mirrored = corners_by_id(after);
        assert_eq!(mirrored.len(), before.points.len());
        for (id, [x, y, z]) in corners_by_id(&before) {
            let [across, up, along] = mirrored[&id];
            assert!((across - (4.0 - x)).abs() <= 1e-12, "{}", probe.name);
            assert!((up - y).abs().max((along - z).abs()) <= 1e-12);
        }
        assert_answers(&reopened, &probe);
    }
}

#[test]
fn a_moved_and_turned_probe_solid_keeps_its_shape_and_names_its_placed_faces() {
    for probe in probes() {
        let mut world = world_from(&probe.shape);
        let names = face_names(&world.brep("probe").unwrap());
        for transform in [
            Transform::Translate {
                offset: [10.0, 20.0, 30.0],
            },
            Transform::Rotate {
                axis: [0.0, 1.0, 0.0],
                degrees: 30.0,
                pivot: None,
            },
        ] {
            world.transform("probe", transform).unwrap();
        }
        assert_eq!(saved(&world), probe.shape, "{}", probe.name);
        assert_answers(&world, &probe);
        let placed = world.placed_brep("probe").unwrap();
        assert_eq!(face_names(&placed), names);
        let volume = planar_volume(&placed).unwrap();
        assert!((volume - probe.volume).abs() <= 1e-9, "{volume}");
        let heights = height_bounds(&placed).unwrap();
        assert!((heights.lo - probe.heights[0] - 20.0).abs() <= 1e-9);
        assert!((heights.hi - probe.heights[1] - 20.0).abs() <= 1e-9);
    }
}

#[test]
fn edits_of_a_box_or_a_courtyard_make_each_probe_solid() {
    for sequence in sequences() {
        let expected = probe(&sequence.result);
        let mut world = world_from(&probe(&sequence.start).shape);
        for step in &sequence.steps {
            edited(&mut world, &step.edit);
        }
        assert_answers(&world, &expected);
        let faces = expected.shape["faces"].as_array().unwrap().len();
        let points = expected.shape["points"].as_array().unwrap().len();
        let shape = stored(&world);
        let counts = [shape.faces.len(), shape.points.len()];
        assert_eq!(counts, [faces, points], "{}", sequence.name);
        let reopened = world_from(&saved(&world));
        assert_eq!(stored(&reopened), stored(&world), "{}", sequence.name);
    }
}

#[test]
fn ids_survive_each_edit_and_the_report_names_every_change() {
    for sequence in sequences() {
        let mut world = world_from(&probe(&sequence.start).shape);
        for step in &sequence.steps {
            let before = stored(&world).clone();
            let accuracy = world.brep("probe").unwrap().accuracy;
            let plain = edit_polyhedron(&before, &step.edit, accuracy).unwrap();
            let report = edited(&mut world, &step.edit);
            assert_eq!((stored(&world), &report), (&plain.0, &plain.1));
            let named = serde_json::to_value(&report).unwrap();
            assert_eq!(named, step.report, "{}: {:?}", sequence.name, step.edit);
            let mut faces = before.face_ids.iter().copied().collect::<BTreeSet<_>>();
            assert!(report.removed.iter().all(|id| faces.remove(id)));
            assert!(report.created.iter().all(|&id| faces.insert(id)));
            let after = stored(&world).face_ids.iter().copied();
            assert_eq!(after.collect::<BTreeSet<FaceId>>(), faces);
        }
        let ends = [&probe(&sequence.start).shape, &saved(&world)].map(|shape| {
            let ids = shape["cornerIds"].as_array().unwrap().iter();
            ids.map(|id| id.as_u64().unwrap()).collect::<BTreeSet<_>>()
        });
        assert!(ends[0].is_subset(&ends[1]), "{}", sequence.name);
    }
}

#[test]
fn a_corner_pushed_to_or_through_the_floor_is_refused_and_changes_nothing() {
    for (down, crossed) in [(-3.0, [100, 121]), (-4.0, [100, 107])] {
        let mut world = world_from(&probe("box").shape);
        let before = state(&world);
        let edit = json!({"moveCorner": {"corner": 882, "offset": [-3.0, down, -3.0]}});
        let edit: PolyhedronEdit = serde_json::from_value(edit).unwrap();
        let error = world
            .edit_polyhedron("probe", &edit, EditScope::Node)
            .unwrap_err();
        assert_eq!(error.error_code(), ErrorCode::SelfIntersection);
        let ErrorDetails::SelfIntersection { faces } = error.details() else {
            panic!("{error}");
        };
        assert_eq!(faces, crossed);
        assert_eq!(state(&world), before);
        assert_answers(&world, &probe("box"));
    }
}
