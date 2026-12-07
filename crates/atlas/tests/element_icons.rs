//! An element may name an icon; decisions in flow views carry one by default.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::load::{self, Workspace};
use evocaslab_atlas::render::{Format, Options, render_view_with};
use evocaslab_atlas::validate;

fn element(id: &str, tag: &str, extra: &str) -> (String, String) {
    (
        format!("elements/d.{id}.yaml"),
        format!("id: d.{id}\nkind: component\nname: \"{id}\"\ntags: [{tag}]\nparent: d\n{extra}"),
    )
}

fn relation(from: &str, to: &str, extra: &str) -> (String, String) {
    (
        format!("relations/d.{from}--then--d.{to}.yaml"),
        format!("id: d.{from}--then--d.{to}\nfrom: d.{from}\nto: d.{to}\n{extra}"),
    )
}

/// A parcel is weighed, then a decision sends it by van or by bike.
fn depot(style: &str, weigh: &str, ask: &str) -> Workspace {
    let files = vec![
        (
            "atlas.yaml".into(),
            "format: atlas/0\nworkspace: d\n".into(),
        ),
        (
            "elements/d.yaml".into(),
            "id: d\nkind: component\nname: D\n".into(),
        ),
        (
            "views/v.yaml".into(),
            format!("id: v\ntitle: Depot\ninclude: [\"parent = d\"]\n{style}"),
        ),
        element("start", "initial", ""),
        element("weigh", "step", weigh),
        element("heavy", "decision", ask),
        element("van", "final", ""),
        element("bike", "final", ""),
        relation("start", "weigh", ""),
        relation("weigh", "heavy", ""),
        relation("heavy", "van", "guard: \"yes\"\n"),
        relation("heavy", "bike", "guard: \"no\"\n"),
    ];
    load::load_texts(&files).unwrap().0
}

fn svg(ws: &Workspace) -> String {
    render_view_with(ws, "v", Format::Svg, &Options::default())
        .unwrap()
        .0
}

const FLOW: &str = "style: flow\n";

#[test]
fn a_step_draws_the_icon_it_names_by_word_or_emoji() {
    for value in ["clock", "\"⚙️\""] {
        let out = svg(&depot(FLOW, &format!("icon: {value}\n"), "icon: none\n"));
        let name = if value == "clock" { "clock" } else { "gear" };
        assert!(out.contains(&format!("ico-{name}")), "{out}");
    }
}

#[test]
fn a_decision_carries_a_question_icon_unless_it_names_another_or_none() {
    assert!(svg(&depot(FLOW, "", "")).contains("ico-question"));
    let named = svg(&depot(FLOW, "", "icon: clock\n"));
    assert!(named.contains("ico-clock") && !named.contains("ico-question"));
    assert!(!svg(&depot(FLOW, "", "icon: none\n")).contains("class=\"ico "));
}

#[test]
fn a_box_view_draws_the_named_icon_too() {
    let out = svg(&depot("", "icon: clock\n", ""));
    assert!(out.contains("ico-clock"), "{out}");
}

#[test]
fn an_icon_that_is_not_drawn_is_found() {
    let found = validate::validate(&depot(FLOW, "icon: unicorn\n", ""));
    assert!(
        found
            .iter()
            .any(|f| f.code.as_str() == "icon" && f.message.contains("unicorn")),
        "{found:?}"
    );
}
