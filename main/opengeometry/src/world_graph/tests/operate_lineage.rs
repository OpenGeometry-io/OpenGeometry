use super::support::{cuboid, graph, named};
use crate::world_graph::{EditScope, ErrorCode, ModifyingOperation, Transform};

#[test]
fn a_late_publication_failure_returns_no_lineage_and_keeps_the_live_shape() {
    let mut world = graph();
    for id in ["host", "tool"] {
        world.create_primitive(cuboid(), named(id)).unwrap();
    }
    world
        .transform(
            "tool",
            Transform::Translate {
                offset: [0.5, 0.0, 0.0],
            },
        )
        .unwrap();

    let tools = ["tool".into()];
    let target = world.brep("host").unwrap();
    let mark = world.mark().unwrap();
    let journal_before = world.journal.len();
    let revision_before = world.revision();
    world.revision = u64::MAX;
    let ordinary = world
        .operate(
            "host",
            ModifyingOperation::Subtract,
            &tools,
            EditScope::Node,
        )
        .unwrap_err();
    let opted_in = world
        .operate_with_lineage(
            "host",
            ModifyingOperation::Subtract,
            &tools,
            EditScope::Node,
        )
        .unwrap_err();
    assert_eq!(opted_in.error_code(), ErrorCode::LimitExceeded);
    assert_eq!(opted_in.message(), ordinary.message());
    assert!(opted_in.message().contains("graph revision overflow"));
    assert_eq!(opted_in.details(), ordinary.details());
    assert_eq!(world.journal.len(), journal_before);
    assert!(std::sync::Arc::ptr_eq(
        &world.brep("host").unwrap(),
        &target
    ));
    assert!(world.report("host").unwrap().is_none());

    world.revision = revision_before;
    let (_, receipt) = world
        .operate_with_lineage(
            "host",
            ModifyingOperation::Subtract,
            &tools,
            EditScope::Node,
        )
        .unwrap();
    assert_eq!(receipt.unwrap().output.shape_revision, 1);
    world.release(mark).unwrap();
}
