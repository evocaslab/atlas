//! Line crossings in the Columns layout: the ordering of boxes and lanes must keep them low.
//!
//! The counts before the ordering existed (boxes in file order, lanes nested) are kept here, so a change that
//! brings crossings back fails.

use std::path::Path;

use evocaslab_atlas_diagram::layout;
use evocaslab_atlas_diagram::model::Model;

#[expect(clippy::unwrap_used, reason = "test helper")]
fn layout_of(rel: &str, view: &str) -> layout::Layout {
    let m = Model::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap();
    layout::layout(&m, view).unwrap()
}

fn crossings_of(rel: &str, view: &str) -> usize {
    layout::crossings(&layout_of(rel, view))
}

const PIPELINE: &str = "tests/fixtures/pipeline/model.diagram.yaml";
const PILOT: &str = "tests/fixtures/model.diagram.yaml";

#[test]
fn pipeline_crosses_less_than_file_order() {
    // File order: 170 crossings in every view.
    for view in ["full", "management", "operators"] {
        let n = crossings_of(PIPELINE, view);
        assert!(
            n <= 73,
            "{view}: {n} crossings, was 73 when recorded (170 in file order)"
        );
    }
}

#[test]
fn pilot_crosses_less_than_file_order() {
    let n = crossings_of(PILOT, "full");
    assert!(
        n <= 10,
        "{n} crossings, was 10 when recorded (28 in file order)"
    );
}

#[test]
fn ordering_is_deterministic() {
    let a = layout_of(PIPELINE, "full");
    let b = layout_of(PIPELINE, "full");
    let ids = |l: &layout::Layout| {
        l.nodes
            .iter()
            .map(|n| (n.id.clone(), n.rect.x, n.rect.y))
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&a), ids(&b));
    assert_eq!(layout::crossings(&a), layout::crossings(&b));
}
