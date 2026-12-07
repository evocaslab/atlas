//! The interactive page around a flowchart: fold a lane into one box and expand it again, click a box to light up
//! everything upstream and downstream of it.
//!
//! The page embeds the chart as JSON and the WebAssembly build of the bridge: folding asks the same Rust (`fold`, the
//! layout, the SVG) as the CLI for a new picture, so a folded page matches `flow::render(&flow::fold(..))` byte for
//! byte. Highlighting reads the `data-from`/`data-to` marks the picture carries ([`FlowChart::marks`]) and needs no
//! module. Without a module the page still highlights; the fold buttons stay disabled. The static export is the
//! unmarked picture and never changes.

use crate::flow::{self, FlowChart};
use crate::html;

const TEMPLATE: &str = include_str!("flow_page.html");

/// The page for `chart` (titled `title`): the marked picture, the controls and the script. Give the page generator the
/// module first ([`html::set_wasm`]) to enable folding.
#[must_use]
pub fn page(chart: &FlowChart, title: &str) -> String {
    let marked = FlowChart {
        marks: true,
        ..chart.clone()
    };
    let svg = flow::render(&marked);
    let json = serde_json::to_string(&marked)
        .unwrap_or_else(|_| "{}".to_owned())
        .replace('<', "\\u003c");
    let wasm = html::wasm_base64().unwrap_or_default();
    let uk = chart.lang.as_deref() == Some("uk");
    let consts = format!(
        "const CHART={json};const SVG_SUM=\"{}\";const WASM=\"{wasm}\";",
        html::checksum(&svg)
    );
    TEMPLATE
        .replace("@@LANG@@", if uk { "uk" } else { "en" })
        .replace("@@CSP@@", html::CSP)
        .replace("@@TITLE@@", &escape(title))
        .replace("@@SVG@@", &svg)
        .replace("@@CONSTS@@", &consts)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::{FlowEdge, FlowLane, FlowNode};

    fn chart() -> FlowChart {
        let node = |id: &str, lane: &str| FlowNode {
            id: id.into(),
            text: format!("Text {id}"),
            lane: Some(lane.into()),
            ..FlowNode::default()
        };
        let edge = |a: &str, b: &str| FlowEdge {
            from: a.into(),
            to: b.into(),
            ..FlowEdge::default()
        };
        FlowChart {
            lanes: vec![
                FlowLane {
                    id: "a".into(),
                    title: "Left".into(),
                    icon: None,
                },
                FlowLane {
                    id: "b".into(),
                    title: "Right".into(),
                    icon: None,
                },
            ],
            nodes: vec![node("one", "a"), node("two", "a"), node("three", "b")],
            edges: vec![edge("one", "two"), edge("two", "three")],
            ..FlowChart::default()
        }
    }

    #[test]
    fn the_page_carries_a_marked_picture_and_the_chart() {
        let page = page(&chart(), "A <view>");
        assert!(page.contains("<title>A &lt;view&gt;</title>"));
        assert!(page.contains(r#"data-lane="a""#) && page.contains(r#"data-n="three""#));
        assert!(page.contains(r#"data-from="two" data-to="three""#));
        assert!(page.contains("const CHART={") && !page.contains("@@"));
    }

    #[test]
    fn the_static_picture_has_no_marks() {
        let svg = flow::render(&chart());
        assert!(!svg.contains("data-") && !svg.contains("tabindex"));
    }

    #[test]
    fn folding_a_lane_makes_one_box_and_moves_the_rest_up() {
        let full = chart();
        let folded = flow::fold(&full, &["a".to_owned()]);
        let ids: Vec<&str> = folded.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["fold-a", "three"]);
        assert_eq!(folded.nodes[0].text, "Left · 2");
        assert_eq!(folded.edges.len(), 1, "the arrow inside the lane is gone");
        assert_eq!(
            (&*folded.edges[0].from, &*folded.edges[0].to),
            ("fold-a", "three")
        );
        // Expanded again: the same bytes as the chart that was never folded.
        assert_eq!(
            flow::render(&flow::fold(&full, &[])),
            flow::render(&full),
            "no fold is the plain picture"
        );
        assert_ne!(flow::render(&folded), flow::render(&full));
    }

    #[test]
    fn the_bridge_folds_a_flow_request() {
        let mut marked = chart();
        marked.marks = true;
        let json = serde_json::to_string(&marked).expect("serializes");
        let got: serde_json::Value = serde_json::from_str(&crate::bridge::render_json(&format!(
            "{{\"flow\":{json},\"fold\":[\"a\"]}}"
        )))
        .expect("json");
        let want = flow::render(&flow::fold(&marked, &["a".to_owned()]));
        assert_eq!(got["svg"].as_str(), Some(want.as_str()));
        assert!(want.contains(r#"data-n="fold-a""#));
    }
}
