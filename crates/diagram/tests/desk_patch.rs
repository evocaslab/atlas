//! Patches of edge frames and of lists written at column 0.
#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas_diagram::patch::{Op, apply};

fn op(json: &str) -> Op {
    serde_json::from_str(json).unwrap()
}

/// Edges that name a group as the frame their line starts or ends on.
const FRAMES: &str = concat!(
    "title: \"T\"\n",
    "groups:\n  - {id: top, label: \"Top\"}\n  - {id: g, label: \"G\", parent: top}\n",
    "  - {id: h, label: \"H\"}\n",
    "nodes:\n",
    "  - {id: s, kind: source, label: \"S\", color: \"#E69F00\"}\n",
    "  - {id: n1, kind: document, role: collector, label: \"One\", sources: [s], group: g}\n",
    "  - {id: n2, kind: program, role: output, label: \"Two\", group: h}\n",
    "edges:\n  - {from: n1, to: n2, from_frame: g, to_frame: h}\n",
);

fn checked(text: &str) -> evocaslab_atlas_diagram::model::Model {
    let model = evocaslab_atlas_diagram::model::Model::parse(text).unwrap();
    assert_eq!(
        evocaslab_atlas_diagram::validate::validate(&model),
        vec![],
        "{text}"
    );
    model
}

#[test]
fn renaming_a_group_renames_the_frames_of_edges() {
    for (id, json) in [
        ("g", r#"{"op":"rename","id":"g","to":"z"}"#),
        ("h", r#"{"op":"rename","id":"h","to":"z"}"#),
    ] {
        let out = apply(FRAMES, &op(json)).unwrap();
        let edge = &checked(&out).edges[0];
        let frames = [edge.from_frame.as_deref(), edge.to_frame.as_deref()];
        assert!(frames.contains(&Some("z")), "{out}");
        assert!(!frames.contains(&Some(id)), "{out}");
    }
}

/// The frame moves to the deleted group's parent, and is dropped when there is none.
#[test]
fn deleting_a_group_takes_the_frames_of_edges_along() {
    for (json, from, to) in [
        (r#"{"op":"delete","id":"g"}"#, Some("top"), Some("h")),
        (r#"{"op":"delete","id":"h"}"#, Some("g"), None),
    ] {
        let out = apply(FRAMES, &op(json)).unwrap();
        let edge = &checked(&out).edges[0];
        assert_eq!(edge.from_frame.as_deref(), from, "{out}");
        assert_eq!(edge.to_frame.as_deref(), to, "{out}");
    }
}

/// A list may start at column 0 under its key: its items do not end the section.
#[test]
fn edits_work_on_a_list_written_at_column_0() {
    let y = concat!(
        "title: \"T\"\n",
        "groups:\n",
        "- {id: g, label: \"G\"}\n",
        "nodes:\n",
        "- {id: s, kind: source, label: \"S\", color: \"#E69F00\"}\n",
        "- {id: n1, kind: document, role: collector, label: \"One\", sources: [s]}\n",
        "- {id: n2, kind: program, role: output, label: \"Two\"}\n",
        "- id: n3\n  kind: document\n  role: collector\n  label: Three\n  sources: [s]\n",
        "edges:\n",
        "- {from: n1, to: n2, label: \"x\"}\n",
        "- {from: n3, to: n2}\n",
    );
    for json in [
        r#"{"op":"set","id":"n2","key":"label","value":"New"}"#,
        r#"{"op":"set","id":"n3","key":"label","value":"New"}"#,
        r#"{"op":"delete","id":"n2"}"#,
        r#"{"op":"rename","id":"n2","to":"z"}"#,
        r#"{"op":"move","id":"n2","group":"g"}"#,
        r#"{"op":"order","id":"n2","before":"n1"}"#,
        r#"{"op":"edge_set","from":"n1","to":"n2","key":"label","value":"y"}"#,
        r#"{"op":"disconnect","from":"n1","to":"n2"}"#,
        r#"{"op":"connect","from":"n1","to":"n3","label":""}"#,
        r#"{"op":"add","section":"nodes","fields":{"id":"n4","kind":"document","role":"collector","label":"Four","unknown":true}}"#,
    ] {
        let out = apply(y, &op(json)).unwrap_or_else(|e| panic!("{json}: {e}"));
        assert_ne!(out, y, "{json}");
        checked(&out);
    }
}
