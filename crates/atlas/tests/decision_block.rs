//! The `decision:` block (`pick`, `on`, `cases`): a failing and a passing fixture per finding, and the export.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::load::{self, Workspace};
use evocaslab_atlas::{export, validate};

fn element(id: &str, name: &str, tag: &str, extra: &str) -> (String, String) {
    (
        format!("elements/{id}.yaml"),
        format!("id: {id}\nkind: component\nname: \"{name}\"\ntags: [{tag}]\nparent: f\n{extra}"),
    )
}

fn relation(from: &str, to: &str, extra: &str) -> (String, String) {
    (
        format!("relations/{from}--then--{to}.yaml"),
        format!("id: {from}--then--{to}\nfrom: {from}\nto: {to}\n{extra}"),
    )
}

/// A synthetic parcel depot: a size decision with the given block, sending letters, small and large parcels on.
fn depot(block: &str, tag: &str) -> Workspace {
    let files = vec![
        (
            "atlas.yaml".to_owned(),
            "format: atlas/0\nworkspace: t\n".to_owned(),
        ),
        (
            "elements/f.yaml".to_owned(),
            "id: f\nkind: component\nname: F\n".to_owned(),
        ),
        (
            "views/flow.yaml".to_owned(),
            "id: flow\ntitle: F\ninclude: [\"parent = f\"]\nstyle: flow\n".to_owned(),
        ),
        element("f.start", "Parcel", "initial", ""),
        element("f.size", "Parcel size?", tag, block),
        element("f.post", "Post", "final", ""),
        element("f.van", "Van", "final", ""),
        element("f.freight", "Freight", "final", ""),
        relation("f.start", "f.size", ""),
        relation("f.size", "f.post", "guard: letter\n"),
        relation("f.size", "f.van", "guard: small\n"),
        relation("f.size", "f.freight", "default: true\n"),
    ];
    load::load_texts(&files).unwrap().0
}

fn codes(ws: &Workspace) -> Vec<String> {
    validate::validate(ws)
        .into_iter()
        .filter(|f| f.code.as_str().starts_with("decision-"))
        .map(|f| format!("{}: {}", f.code.as_str(), f.message))
        .collect()
}

const FIRST: &str = "decision:\n  pick: first\n  on: weight and girth\n  cases: [letter, small]\n";

#[test]
fn a_block_that_agrees_with_its_arrows_is_clean() {
    assert_eq!(codes(&depot(FIRST, "decision")), Vec::<String>::new());
}

#[test]
fn a_block_on_an_element_that_is_not_a_decision_is_found() {
    let found = codes(&depot(FIRST, "step"));
    assert!(
        found.iter().any(|f| f.starts_with("decision-pick")),
        "{found:?}"
    );
}

#[test]
fn first_without_cases_is_found() {
    let found = codes(&depot("decision:\n  pick: first\n", "decision"));
    assert!(
        found.iter().any(|f| f.contains("lists no `cases`")),
        "{found:?}"
    );
}

#[test]
fn a_case_with_no_arrow_and_an_arrow_outside_the_cases_are_found() {
    let found = codes(&depot("decision:\n  cases: [letter, parcel]\n", "decision"));
    assert!(
        found.iter().any(|f| f.contains("case `parcel`")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|f| f.contains("guard `small` is not one of")),
        "{found:?}"
    );
}

#[test]
fn an_outcome_with_neither_guard_nor_default_is_a_warning() {
    let files = vec![
        (
            "atlas.yaml".to_owned(),
            "format: atlas/0\nworkspace: t\n".to_owned(),
        ),
        (
            "elements/f.yaml".to_owned(),
            "id: f\nkind: component\nname: F\n".to_owned(),
        ),
        element("f.size", "Size?", "decision", "decision:\n  pick: one\n"),
        element("f.a", "A", "final", ""),
        element("f.b", "B", "final", ""),
        relation("f.size", "f.a", "guard: yes\n"),
        relation("f.size", "f.b", ""),
    ];
    let ws = load::load_texts(&files).unwrap().0;
    let found: Vec<_> = validate::validate(&ws)
        .into_iter()
        .filter(|f| f.code.as_str() == "decision-guard")
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, load::Severity::Warning);
}

#[test]
fn any_without_a_default_is_a_warning_and_with_one_is_clean() {
    let found = codes(&depot("decision:\n  pick: any\n", "decision"));
    assert_eq!(found, Vec::<String>::new(), "this depot has a default");
    let files = vec![
        (
            "atlas.yaml".to_owned(),
            "format: atlas/0\nworkspace: t\n".to_owned(),
        ),
        (
            "elements/f.yaml".to_owned(),
            "id: f\nkind: component\nname: F\n".to_owned(),
        ),
        element("f.size", "Size?", "decision", "decision:\n  pick: any\n"),
        element("f.a", "A", "final", ""),
        element("f.b", "B", "final", ""),
        relation("f.size", "f.a", "guard: x\n"),
        relation("f.size", "f.b", "guard: y\n"),
    ];
    let ws = load::load_texts(&files).unwrap().0;
    let found = codes(&ws);
    assert!(found.iter().any(|f| f.contains("picks `any`")), "{found:?}");
}

#[test]
fn first_numbers_the_guards_in_the_order_of_cases_in_the_mermaid_text() {
    let text = export::mermaid(&depot(FIRST, "decision"), Some("flow")).unwrap();
    assert!(text.contains("[1. letter]"), "{text}");
    assert!(text.contains("[2. small]"), "{text}");
    assert!(text.contains("[else]"), "{text}");
}

#[test]
fn one_leaves_the_guards_unnumbered() {
    let text =
        export::mermaid(&depot("decision:\n  pick: one\n", "decision"), Some("flow")).unwrap();
    assert!(text.contains("[letter]"), "{text}");
    assert!(!text.contains("1. letter"), "{text}");
}
