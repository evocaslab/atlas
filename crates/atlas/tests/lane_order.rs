//! Swimlanes follow the flow: the default order starts at the `initial` node even when the flow loops back to it,
//! `lane-order` states an order, and `lane-title` names the group of lanes.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::load::{self, Workspace};
use evocaslab_atlas::render::{Format, Options, render_view_with};
use evocaslab_atlas::validate;

fn element(id: &str, name: &str, tag: &str, lane: &str) -> (String, String) {
    (
        format!("elements/d.{id}.yaml"),
        format!(
            "id: d.{id}\nkind: component\nname: \"{name}\"\ntags: [{tag}]\nlane: {lane}\nparent: d\n"
        ),
    )
}

fn relation(from: &str, to: &str) -> (String, String) {
    (
        format!("relations/d.{from}--then--d.{to}.yaml"),
        format!("id: d.{from}--then--d.{to}\nfrom: d.{from}\nto: d.{to}\n"),
    )
}

/// A parcel round trip: order -> pack -> load -> van, and the van's report leads back to the order. The element that
/// sorts first (`d.load`) is in the middle of the flow.
fn depot(view_extra: &str) -> Workspace {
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
            "views/flow.yaml".into(),
            format!(
                "id: flow\ntitle: Round\ninclude: [\"parent = d\"]\nstyle: flow\ndirection: LR\nlegend: true\n{view_extra}"
            ),
        ),
        element("start", "Order", "initial", "Counter"),
        element("pack", "Pack", "step", "Bench"),
        element("load", "Load", "step", "Dock"),
        element("van", "Deliver", "step", "Road"),
        relation("start", "pack"),
        relation("pack", "load"),
        relation("load", "van"),
        relation("van", "start"),
    ];
    load::load_texts(&files).unwrap().0
}

fn svg(ws: &Workspace) -> String {
    render_view_with(ws, "flow", Format::Svg, &Options::default())
        .unwrap()
        .0
}

/// The lane names in the order of their headings, top to bottom.
fn lanes(svg: &str) -> Vec<&str> {
    let mut found: Vec<(usize, &str)> = ["Counter", "Bench", "Dock", "Road"]
        .into_iter()
        .map(|n| (svg.find(&format!(">{n}<")).unwrap(), n))
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, n)| n).collect()
}

#[test]
fn lanes_start_at_the_initial_node_of_a_flow_that_loops_back() {
    assert_eq!(
        lanes(&svg(&depot(""))),
        ["Counter", "Bench", "Dock", "Road"]
    );
}

#[test]
fn lane_order_states_the_order_and_the_other_lanes_follow() {
    let out = svg(&depot("lane-order: [Road, Dock]\n"));
    assert_eq!(lanes(&out), ["Road", "Dock", "Counter", "Bench"]);
}

#[test]
fn a_lane_title_heads_the_lanes_and_replaces_the_legend_words() {
    let plain = svg(&depot(""));
    assert!(plain.contains(">who does it<"), "{plain}");
    let named = svg(&depot("lane-title: Station\n"));
    assert!(!named.contains("who does it"), "{named}");
    assert_eq!(
        named.matches(">Station<").count(),
        2,
        "the heading and the legend: {named}"
    );
}

#[test]
fn a_name_in_lane_order_that_no_lane_has_is_found() {
    let found = validate::validate(&depot("lane-order: [Roof]\n"));
    assert!(
        found
            .iter()
            .any(|f| f.code.as_str() == "lane-order" && f.message.contains("Roof")),
        "{found:?}"
    );
}

#[test]
fn a_kind_tone_that_no_arrow_has_is_found() {
    let found = validate::validate(&depot("kind-tones: {lost: bad}\n"));
    assert!(
        found
            .iter()
            .any(|f| f.code.as_str() == "kind-tone" && f.message.contains("lost")),
        "{found:?}"
    );
}

#[test]
fn lane_icons_are_drawn_in_the_lane_headings() {
    assert!(!svg(&depot("")).contains("ico-tag"));
    let out = svg(&depot("lane-icons: {Bench: pencil, Dock: tag}\n"));
    for name in ["ico-pencil", "ico-tag"] {
        assert_eq!(out.matches(name).count(), 1, "{name}: {out}");
    }
}

#[test]
fn a_lane_icon_for_no_lane_or_without_a_drawing_is_found() {
    let found = validate::validate(&depot("lane-icons: {Roof: tag, Dock: unicorn}\n"));
    for (code, word) in [("lane-order", "Roof"), ("icon", "unicorn")] {
        assert!(
            found
                .iter()
                .any(|f| f.code.as_str() == code && f.message.contains(word)),
            "{code}: {found:?}"
        );
    }
}

/// A timer nothing leads to feeds the delivery: its lane stands beside that step, not at the top with the start.
#[test]
fn a_side_input_has_its_lane_beside_the_step_it_feeds() {
    let mut files = vec![
        (
            "atlas.yaml".to_owned(),
            "format: atlas/0\nworkspace: d\n".to_owned(),
        ),
        (
            "elements/d.yaml".into(),
            "id: d\nkind: component\nname: D\n".into(),
        ),
        (
            "views/flow.yaml".into(),
            "id: flow\ntitle: Round\ninclude: [\"parent = d\"]\nstyle: flow\ndirection: LR\n"
                .into(),
        ),
        element("start", "Order", "initial", "Counter"),
        element("pack", "Pack", "step", "Bench"),
        element("load", "Load", "step", "Dock"),
        element("van", "Deliver", "step", "Road"),
        element("alarm", "Timer", "step", "Night"),
    ];
    for (from, to) in [
        ("start", "pack"),
        ("pack", "load"),
        ("load", "van"),
        ("alarm", "van"),
    ] {
        files.push(relation(from, to));
    }
    let out = svg(&load::load_texts(&files).unwrap().0);
    let mut found: Vec<(usize, &str)> = ["Counter", "Bench", "Dock", "Night", "Road"]
        .into_iter()
        .map(|n| (out.find(&format!(">{n}<")).unwrap(), n))
        .collect();
    found.sort_unstable();
    let names: Vec<&str> = found.into_iter().map(|(_, n)| n).collect();
    assert_eq!(names, ["Counter", "Bench", "Dock", "Night", "Road"]);
}
