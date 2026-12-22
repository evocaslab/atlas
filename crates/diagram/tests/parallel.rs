//! Lines that join the same two boxes the same way draw as one with a count; the panel keeps each of them.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use evocaslab_atlas_diagram::flow::{self, FlowChart, FlowEdge, FlowNode, Shape};
use evocaslab_atlas_diagram::layout::{Density, Orientation, layout_in};
use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::svg;

const ORIENTATIONS: [Orientation; 3] = [
    Orientation::Columns,
    Orientation::Bands,
    Orientation::Layers,
];

const SHOP: &str = "title: Shop\nnodes:\n\
  - {id: till, role: collector, kind: document, label: Till, unknown: true}\n\
  - {id: ledger, role: output, kind: datum, label: Ledger}\n\
edges:\n";

fn picture(edges: &str, orientation: Orientation) -> String {
    let model = Model::parse(&format!("{SHOP}{edges}")).unwrap();
    svg::render(&layout_in(&model, "full", Density::Normal, orientation).unwrap())
}

fn lines(svg: &str) -> usize {
    svg.matches(r#"<g class="edge" data-from="till""#).count()
}

#[test]
fn lines_of_one_look_draw_as_one_with_their_count() {
    let edges = "  - {from: till, to: ledger, label: sales}\n  - {from: till, to: ledger, label: returns}\n";
    for o in ORIENTATIONS {
        let svg = picture(edges, o);
        assert_eq!(lines(&svg), 1, "{o:?}");
        assert_eq!(svg.matches(r#"class="line-count""#).count(), 1, "{o:?}");
        assert!(svg.contains(">2</text>"), "{o:?}");
        assert!(svg.contains(">sales, returns</text>"), "{o:?}");
        assert_eq!(svg, picture(edges, o), "same input, same bytes");
    }
}

#[test]
fn lines_of_different_looks_stay_apart_and_keep_their_own_style() {
    let edges = "  - {from: till, to: ledger, style: dashed}\n  - {from: till, to: ledger, style: dotted}\n";
    for o in ORIENTATIONS {
        let svg = picture(edges, o);
        assert_eq!(lines(&svg), 2, "{o:?}");
        assert!(!svg.contains("line-count"), "{o:?}");
        assert!(svg.contains(r#"stroke-dasharray="8 5"/><circle"#), "{o:?}");
        assert!(
            svg.contains(r#"stroke-dasharray="2 5" stroke-linecap="round"/><circle"#),
            "{o:?}"
        );
    }
}

#[test]
fn the_panel_still_lists_each_merged_line() {
    let dir = tempfile::tempdir().unwrap();
    let (file, out) = (dir.path().join("m.yaml"), dir.path().join("p.html"));
    let edges = "  - {from: till, to: ledger, label: sales}\n  - {from: till, to: ledger, label: returns}\n";
    std::fs::write(&file, format!("{SHOP}{edges}")).unwrap();
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .arg("render")
        .arg(&file)
        .args(["--format", "html", "-o"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let page = std::fs::read_to_string(&out).unwrap();
    assert!(page.contains(r#""line":"sales""#));
    assert!(page.contains(r#""line":"returns""#));
}

#[test]
fn a_flow_chart_counts_merged_arrows_on_the_label_or_on_the_line() {
    let node = |id: &str| FlowNode {
        id: id.into(),
        text: id.into(),
        shape: Shape::Step,
        ..FlowNode::default()
    };
    let chart = |labels: &[&str]| FlowChart {
        nodes: vec![node("pick"), node("pack")],
        edges: labels
            .iter()
            .map(|label| FlowEdge {
                from: "pick".into(),
                to: "pack".into(),
                label: (*label).into(),
                ..FlowEdge::default()
            })
            .collect(),
        ..FlowChart::default()
    };
    for labels in [["boxed", "bagged"], ["", ""]] {
        let svg = flow::render(&chart(&labels));
        assert_eq!(svg.matches(r#"class="line-count""#).count(), 1, "{svg}");
    }
    assert!(!flow::render(&chart(&["boxed"])).contains("line-count"));
}
