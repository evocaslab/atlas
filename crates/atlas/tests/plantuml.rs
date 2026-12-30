//! `atlas export plantuml`: a flow with a multi-way decision becomes a state diagram, a box view nested boxes.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::export;
use evocaslab_atlas::load::{self, Workspace};

fn element(id: &str, name: &str, extra: &str) -> (String, String) {
    (
        format!("elements/{id}.yaml"),
        format!("id: {id}\nkind: component\nname: \"{name}\"\nparent: f\n{extra}"),
    )
}

fn relation(from: &str, to: &str, extra: &str) -> (String, String) {
    (
        format!("relations/{from}--then--{to}.yaml"),
        format!("id: {from}--then--{to}\nfrom: {from}\nto: {to}\n{extra}"),
    )
}

/// A parcel goes by one of three ways, chosen by its size.
fn depot(view_extra: &str) -> Workspace {
    let files = vec![
        (
            "atlas.yaml".to_owned(),
            "format: atlas/0\nworkspace: t\n".to_owned(),
        ),
        (
            "elements/f.yaml".into(),
            "id: f\nkind: component\nname: F\n".into(),
        ),
        (
            "views/flow.yaml".into(),
            format!("id: flow\ntitle: Parcel\ninclude: [\"parent = f\"]\n{view_extra}"),
        ),
        element("f.start", "Start", "tags: [initial]\nlane: Counter\n"),
        element(
            "f.size",
            "Parcel \\\"size\\\"?",
            "tags: [decision]\nlane: Counter\ndecision:\n  pick: first\n  on: weight\n  cases: [letter, small]\n",
        ),
        element("f.post", "Post", "tags: [step]\nlane: Road\n"),
        element("f.van", "Van", "tags: [step]\nlane: Road\n"),
        element("f.freight", "Freight", "tags: [final]\nlane: Road\n"),
        relation("f.start", "f.size", ""),
        relation("f.size", "f.post", "guard: letter\n"),
        relation("f.size", "f.van", "guard: small\n"),
        relation("f.size", "f.freight", "default: true\n"),
    ];
    load::load_texts(&files).unwrap().0
}

#[test]
fn a_flow_with_a_multi_way_decision_is_its_question_and_a_choice_point() {
    let out = export::plantuml(&depot("style: flow\n"), Some("flow")).unwrap();
    assert!(out.starts_with("@startuml flow\ntitle Parcel\n"), "{out}");
    assert!(out.ends_with("@enduml\n"), "{out}");
    for line in [
        "state \"Counter\" as lane_Counter {",
        "  state n_f__start <<start>>",
        "  state \"Parcel ''size''?\" as n_f__size",
        "  n_f__size : on weight",
        "  state n_f__size_pick <<choice>>",
        "  state n_f__freight <<end>>",
        "n_f__start --> n_f__size",
        "n_f__size --> n_f__size_pick",
    ] {
        assert!(out.lines().any(|l| l == line), "{line}\n{out}");
    }
    let outcomes: Vec<&str> = out
        .lines()
        .filter(|l| l.starts_with("n_f__size_pick --> "))
        .collect();
    assert_eq!(outcomes.len(), 3, "{out}");
    assert!(outcomes.iter().all(|l| l.contains(" : ")), "{out}");
}

#[test]
fn a_box_view_is_nested_boxes_and_arrows() {
    let out = export::plantuml(&depot("style: c4\n"), None).unwrap();
    for line in ["left to right direction", "rectangle \"Post\" as n_f__post"] {
        assert!(out.lines().any(|l| l == line), "{line}\n{out}");
    }
    assert!(out.contains("n_f__size --> n_f__van : "), "{out}");
}
