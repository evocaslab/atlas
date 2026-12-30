//! A relation's `description` in a box view is the hover text of its line; the drawn label stays short.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::load;
use evocaslab_atlas::render::{Format, Options, render_view_with};

/// The SVG of two boxes and one line from `a` to `b`; `extra` is more lines of the relation.
fn svg(extra: &str, lang: Option<&str>) -> String {
    let element = |id: &str| {
        (
            format!("elements/m.{id}.yaml"),
            format!("id: m.{id}\nkind: component\nname: \"Box {id}\"\nparent: m\n"),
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
            "id: v\ntitle: V\ninclude: [\"parent = m\"]\ndirection: LR\n".to_owned(),
        ),
        element("a"),
        element("b"),
        (
            "relations/m.a--feeds--m.b.yaml".to_owned(),
            format!("id: m.a--feeds--m.b\nfrom: m.a\nto: m.b\nlabel: \"feeds\"\n{extra}"),
        ),
    ];
    let ws = load::load_texts(&files).unwrap().0;
    let options = Options {
        lang: lang.map(str::to_owned),
        ..Options::default()
    };
    render_view_with(&ws, "v", Format::Svg, &options).unwrap().0
}

/// The group of the one line.
fn edge_group(svg: &str) -> &str {
    let after = svg.split_once(r#"class="edge""#).unwrap().1;
    after.split_once(r#"class="node""#).unwrap().0
}

#[test]
fn a_description_is_the_hover_text_of_the_line() {
    let out = svg("description: \"nightly <full> copy\"\n", None);
    assert!(
        edge_group(&out).contains("<title>nightly &lt;full&gt; copy</title>"),
        "{out}"
    );
    assert!(out.contains(">feeds</text>"), "the drawn label stays short");
}

#[test]
fn a_description_follows_the_language() {
    let out = svg(
        "description: \"nightly copy\"\ndescription-labels: {uk: \"нічна копія\"}\n",
        Some("uk"),
    );
    assert!(
        edge_group(&out).contains("<title>нічна копія</title>"),
        "{out}"
    );
}

#[test]
fn a_line_without_a_description_has_no_title() {
    let out = svg("", None);
    assert!(!edge_group(&out).contains("<title>"), "{out}");
}
