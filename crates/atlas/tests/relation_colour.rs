//! A relation's colour in a box view: set with `color:`, or by a `kind` that says how it went (green, red, orange; the
//! view's `kind-tones` sets it). The label's frame and the head take the line's colour, so the label reads as part of
//! its own line.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::load::{self, Workspace};
use evocaslab_atlas::render::{Format, Options, render_view_with};
use evocaslab_atlas::validate;

/// A three-box chain `a -> b -> c`; `first` and `second` are extra lines of the two relations, `view` of the view.
fn chain(first: &str, second: &str, view: &str) -> Workspace {
    let element = |id: &str| {
        (
            format!("elements/m.{id}.yaml"),
            format!("id: m.{id}\nkind: component\nname: \"Box {id}\"\nparent: m\n"),
        )
    };
    let relation = |from: &str, to: &str, extra: &str| {
        (
            format!("relations/m.{from}--feeds--m.{to}.yaml"),
            format!(
                "id: m.{from}--feeds--m.{to}\nfrom: m.{from}\nto: m.{to}\nlabel: \"{from} to {to}\"\n{extra}"
            ),
        )
    };
    let files = vec![
        (
            "atlas.yaml".to_owned(),
            "format: atlas/0\nworkspace: m\n".to_owned(),
        ),
        (
            "elements/m.yaml".to_owned(),
            "id: m\nkind: component\nname: M\n".to_owned(),
        ),
        (
            "views/v.yaml".to_owned(),
            format!("id: v\ntitle: V\ninclude: [\"parent = m\"]\ndirection: LR\n{view}"),
        ),
        element("a"),
        element("b"),
        element("c"),
        relation("a", "b", first),
        relation("b", "c", second),
    ];
    load::load_texts(&files).unwrap().0
}

fn svg(ws: &Workspace) -> String {
    render_view_with(ws, "v", Format::Svg, &Options::default())
        .unwrap()
        .0
}

/// The `stroke` of the line from `from` to `to`.
fn line_stroke(svg: &str, from: &str, to: &str) -> String {
    let group = edge_group(svg, from, to);
    let path = group.split_once(r#"class="ln""#).unwrap().1;
    let value = path.split_once(r#"stroke=""#).unwrap().1;
    value.split_once('"').unwrap().0.to_owned()
}

/// The edge group from `from` to `to`, up to the start of the next edge (or the end of the picture).
fn edge_group<'a>(svg: &'a str, from: &str, to: &str) -> &'a str {
    let after = svg
        .split_once(&format!(r#"data-from="m.{from}" data-to="m.{to}""#))
        .unwrap()
        .1;
    after
        .split_once(r#"class="edge""#)
        .map_or(after, |(own, _)| own)
}

#[test]
fn an_explicit_color_paints_the_line() {
    let out = svg(&chain("color: \"#8A2A6B\"\n", "", ""));
    assert_eq!(line_stroke(&out, "a", "b"), "#8A2A6B");
    assert_ne!(line_stroke(&out, "b", "c"), "#8A2A6B");
}

#[test]
fn a_kind_that_says_how_it_went_paints_the_line() {
    let out = svg(&chain("kind: pass\n", "kind: blocked\n", ""));
    assert_eq!(line_stroke(&out, "a", "b"), "#00694E");
    assert_eq!(line_stroke(&out, "b", "c"), "#B3261E");
}

#[test]
fn the_view_kind_tones_decide_what_a_kind_means() {
    let out = svg(&chain(
        "kind: deploy\n",
        "",
        "kind-tones: {deploy: warning}\n",
    ));
    assert_eq!(line_stroke(&out, "a", "b"), "#9A4D00");
}

#[test]
fn an_explicit_color_wins_over_a_kind() {
    let out = svg(&chain("kind: pass\ncolor: \"#0B5CAD\"\n", "", ""));
    assert_eq!(line_stroke(&out, "a", "b"), "#0B5CAD");
}

#[test]
fn the_label_frame_and_the_head_follow_the_line() {
    let out = svg(&chain("color: \"#8A2A6B\"\n", "", ""));
    let group = edge_group(&out, "a", "b");
    // Line, start dot, label frame and arrow head: all in the line's colour, none in the default one.
    assert!(group.matches("#8A2A6B").count() >= 4, "{group}");
    assert!(group.contains("a to b"), "{group}");
}

#[test]
fn a_kind_that_paints_a_line_also_gives_it_a_pattern_and_a_key_line() {
    let out = svg(&chain("kind: pass\n", "kind: blocked\n", ""));
    assert!(
        !edge_group(&out, "a", "b").contains("stroke-dasharray"),
        "{out}"
    );
    assert!(
        edge_group(&out, "b", "c").contains("stroke-dasharray"),
        "{out}"
    );
    assert!(out.contains(">pass</text>"), "{out}");
    assert!(out.contains(">blocked</text>"), "{out}");
    // The key names the kind, so it does not also explain a bare "dashed line".
    assert!(!out.contains("Dashed line"), "{out}");
}

#[test]
fn a_kind_without_a_colour_of_its_own_gets_no_key_line() {
    let out = svg(&chain(
        "kind: deploy\n",
        "kind: pass\ncolor: \"#0B5CAD\"\n",
        "",
    ));
    assert!(!out.contains(">deploy</text>"), "{out}");
    assert!(!out.contains(">pass</text>"), "{out}");
}

#[test]
fn a_color_that_is_not_hex_is_found() {
    let ws = chain("color: red\n", "", "");
    let found = validate::validate(&ws);
    assert!(
        found
            .iter()
            .any(|f| f.code.as_str() == "relation-color" && f.message.contains("red")),
        "{found:?}"
    );
}
