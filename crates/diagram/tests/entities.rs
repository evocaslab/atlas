//! Entity and class boxes: a compartment of member rows under the title, cardinality texts at the line ends.

use std::path::Path;

use evocaslab_atlas_diagram::layout::{self, Density, Orientation};
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};
use evocaslab_atlas_diagram::svg;

const FIXTURE: &str = "tests/fixtures/entities.diagram.yaml";
const GENERATED: &str = "tests/fixtures/schema.diagram.yaml";

fn path(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn drawn(rel: &str, orientation: Orientation) -> (layout::Layout, String) {
    let m = Model::load(&path(rel)).unwrap();
    let l = layout::layout_in(&m, FULL_VIEW, Density::Normal, orientation).unwrap();
    let out = svg::render(&l);
    (l, out)
}

#[test]
fn members_grow_the_box_and_draw_rows_and_a_separator() {
    for o in [
        Orientation::Columns,
        Orientation::Bands,
        Orientation::Layers,
    ] {
        let (l, out) = drawn(FIXTURE, o);
        let h = |id: &str| l.nodes.iter().find(|n| n.id == id).map(|n| n.rect.h);
        assert!(
            h("user") > h("plain"),
            "{o:?}: three rows make the box taller"
        );
        assert_eq!(
            out.matches(r#"class="mem""#).count(),
            8,
            "{o:?}: one text per row"
        );
        assert_eq!(
            out.matches(r#"class="cmp""#).count(),
            3,
            "{o:?}: one separator per box with rows"
        );
        assert!(out.contains("username: TEXT"), "{o:?}");
        assert!(out.contains("a_very_long"), "{o:?}");
        assert!(
            !out.contains("cannot_fit: TEXT"),
            "{o:?}: a row too wide for the box is cut"
        );
        assert!(out.contains('…'), "{o:?}: with an ellipsis");
    }
}

#[test]
fn cardinalities_are_written_at_both_line_ends() {
    for o in [
        Orientation::Columns,
        Orientation::Bands,
        Orientation::Layers,
    ] {
        let (_, out) = drawn(FIXTURE, o);
        assert_eq!(out.matches(r#"class="card""#).count(), 4, "{o:?}");
        assert!(out.contains(">0..*<") && out.contains(">0..1<"), "{o:?}");
    }
}

#[test]
fn a_model_without_members_or_cardinalities_draws_none() {
    let m =
        Model::parse("title: T\nnodes:\n  - {id: a, kind: program, label: A}\n").expect("parses");
    let l =
        layout::layout_in(&m, FULL_VIEW, Density::Normal, Orientation::Columns).expect("lays out");
    let out = svg::render(&l);
    assert!(
        !out.contains(r#"class="mem""#)
            && !out.contains(r#"class="cmp""#)
            && !out.contains(r#"class="card""#)
    );
}

#[test]
fn the_generated_schema_model_validates_and_renders_the_same_every_time() {
    let (l, a) = drawn(GENERATED, Orientation::Layers);
    assert_eq!(a, drawn(GENERATED, Orientation::Layers).1);
    assert!(
        l.nodes
            .iter()
            .any(|n| n.id == "user" && !n.members.is_empty())
    );
    assert!(a.contains(r#"class="card""#));
}

#[test]
fn golden_entities_svg() {
    let (_, out) = drawn(FIXTURE, Orientation::Layers);
    let golden = path("tests/fixtures/golden-entities-layers.svg");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &out).expect("writes the golden");
    }
    let want = std::fs::read_to_string(&golden).expect("reads the golden");
    assert_eq!(
        out, want,
        "layout changed; rerun with UPDATE_GOLDEN=1 and look at the SVG"
    );
}
