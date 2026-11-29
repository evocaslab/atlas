//! The `PlantUML` export: shapes, nesting, line styles, views and determinism.

use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::{RenderError, plantuml};

const SMALL: &str = r##"
title: "T \"q\""
views:
  - {id: v, label: "V"}
  - {id: w, label: "W"}
groups:
  - {id: outer, label: "Outer"}
  - {id: inner-1, label: "Inner", parent: outer}
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: d, kind: document, role: collector, label: "D \"x\"", sources: [a], group: inner-1}
  - {id: m, kind: datum, role: collector, label: "M", unknown: true, views: [v]}
  - {id: x, kind: datum, role: collector, label: "X", unknown: true, views: [w]}
  - {id: o, kind: program, role: output, label: "O"}
  - {id: c, kind: operation, role: consumer, label: "C"}
edges:
  - {from: d, to: o, label: "x"}
  - {from: m, to: o, label: "y", style: dashed, width: 4}
  - {from: o, to: c, label: "z", style: dotted}
  - {from: d, to: c, covered: false}
"##;

#[expect(clippy::unwrap_used, reason = "test helper")]
fn small() -> Model {
    Model::parse(SMALL).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn puml(view: &str) -> String {
    plantuml::render(&small(), view).unwrap()
}

#[test]
fn shapes_groups_and_edges() {
    let out = puml("full");
    for line in [
        "@startuml",
        "title T \\\"q\\\"",
        "actor \"A\" as s_a #E69F00",
        "package \"Outer\" as g_outer {",
        "  package \"Inner\" as g_inner_1 {",
        "    artifact \"D \\\"x\\\"\" as n_d",
        "database \"M\" as n_m",
        "component \"O\" as n_o",
        "component \"C\" as n_c",
        "s_a --> n_d",
        "n_d --> n_o : x",
        "n_m -[dashed,thickness=4]-> n_o : y",
        "n_o -[dotted]-> n_c : z",
        "n_d -[dotted]-> n_c",
        "@enduml",
    ] {
        assert!(
            out.lines().any(|l| l == line),
            "missing line `{line}` in\n{out}"
        );
    }
}

#[test]
fn view_leaves_out_other_nodes() {
    let out = puml("w");
    assert!(!out.contains("n_m"), "{out}");
    assert!(!out.contains("m -["), "{out}");
    assert!(out.contains("n_x"), "{out}");
    assert!(out.contains("n_d --> n_o : x"), "{out}");
}

#[test]
fn unknown_view_fails() {
    assert!(matches!(
        plantuml::render(&small(), "nope"),
        Err(RenderError::UnknownView(_))
    ));
}

#[test]
fn output_is_deterministic() {
    assert_eq!(puml("full"), puml("full"));
}

#[test]
fn kinds_set_shapes_stereotypes_and_line_defaults() {
    let text = format!(
        "{SMALL}\nkinds:\n  document: {{shape: note, stereotype: true, line_style: dashed, line_width: 3}}\n  datum: {{shape: database}}\n  source: {{shape: rounded}}\n"
    );
    let out = plantuml::render(&Model::parse(&text).unwrap(), "full").unwrap();
    assert!(out.contains("note \"D \\\"x\\\"\" as"), "{out}");
    assert!(out.contains("<<document>>"), "{out}");
    assert!(out.contains("rectangle \"A\" as s_a"), "{out}");
    assert!(out.contains("-[dashed,thickness=3]->"), "{out}");
}

#[test]
fn arrow_styles_pick_the_tail() {
    for (arrow, tail) in [
        ("none", "--"),
        ("open", "-->>"),
        ("diamond", "--*"),
        ("filled", "-->"),
    ] {
        let text = SMALL.replace(r#"label: "x""#, &format!(r#"label: "x", arrow: {arrow}"#));
        let out = plantuml::render(&Model::parse(&text).unwrap(), "full").unwrap();
        assert!(
            out.lines().any(|l| l.contains(tail) && l.contains(": x")),
            "{arrow}: {out}"
        );
    }
}
