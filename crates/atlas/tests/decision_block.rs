//! The `decision:` block (`pick`, `on`, `cases`): a failing and a passing fixture per finding, and the export.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::load::{self, Workspace};
use evocaslab_atlas::{export, validate, walk};
use evocaslab_atlas_diagram::flow::render;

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

fn picture(ws: &Workspace) -> String {
    render(&export::flow_chart(ws, "flow", None, false).unwrap())
}

#[test]
fn the_picture_says_under_the_question_what_is_tested_and_how_it_picks() {
    let svg = picture(&depot(FIRST, "decision"));
    for tag in svg.split("<text ").skip(1) {
        let attrs = tag.split_once('>').unwrap().0;
        assert_eq!(attrs.matches("class=").count(), 1, "{attrs}");
    }
    assert!(svg.contains(">on weight and girth</text>"), "{svg}");
    assert!(svg.contains(">first match of 3</text>"), "{svg}");
}

#[test]
fn two_outcomes_and_a_default_render_and_convert() {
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
        element("f.paid", "Paid?", "decision", "decision:\n  pick: one\n"),
        element("f.ship", "Ship", "final", ""),
        element("f.wait", "Wait", "final", ""),
        relation("f.paid", "f.ship", "guard: yes\n"),
        relation("f.paid", "f.wait", "default: true\n"),
    ];
    let ws = load::load_texts(&files).unwrap().0;
    let svg = picture(&ws);
    assert!(svg.contains(">one of 2</text>"), "{svg}");
    let text = export::mermaid(&ws, Some("flow")).unwrap();
    assert!(text.contains("one of 2"), "{text}");
    assert!(text.contains("[yes]") && text.contains("[else]"), "{text}");
}

#[test]
fn a_default_arrow_with_a_label_does_not_repeat_else() {
    let files = vec![
        (
            "atlas.yaml".to_owned(),
            "format: atlas/0\nworkspace: t\n".to_owned(),
        ),
        (
            "views/flow.yaml".to_owned(),
            "id: flow\ntitle: F\ninclude: [\"parent = f\"]\nstyle: flow\n".to_owned(),
        ),
        element("f.check", "Check", "decision", "decision:\n  pick: one\n"),
        element("f.ok", "Ok", "final", ""),
        element("f.fix", "Fix", "final", ""),
        relation("f.check", "f.ok", "guard: yes\n"),
        relation(
            "f.check",
            "f.fix",
            "default: true\nlabel: \"refused: fix\"\n",
        ),
    ];
    let ws = load::load_texts(&files).unwrap().0;
    let text = export::mermaid(&ws, Some("flow")).unwrap();
    assert!(text.contains("refused: fix"), "{text}");
    assert!(!text.contains("[else]"), "{text}");
}

#[test]
fn the_box_export_writes_each_outcome_on_its_arrow() {
    let text = export::likec4(&depot(FIRST, "decision"), Some("flow")).unwrap();
    assert!(text.contains("'[1. letter]'"), "{text}");
    assert!(text.contains("'[2. small]'"), "{text}");
    assert!(text.contains("'[else]'"), "{text}");
}

fn answers(list: &str) -> walk::Answers {
    walk::parse_answers(&[format!("size={list}")]).unwrap()
}

#[test]
fn walk_takes_a_numbered_guard_of_a_first_decision_by_its_name() {
    let got = walk::walk(&depot(FIRST, "decision"), "flow", &answers("small")).unwrap();
    assert_eq!(got.end, walk::End::Final("Van".to_owned()), "{got:?}");
}

#[test]
fn walk_fans_out_every_answer_of_an_any_decision() {
    let any = depot("decision:\n  pick: any\n", "decision");
    let got = walk::walk(&any, "flow", &answers("letter,small")).unwrap();
    assert!(
        got.lines
            .iter()
            .any(|l| l == "Parcel size? -> letter + small"),
        "{got:?}"
    );
    assert!(got.lines.iter().any(|l| l == "Post"), "{got:?}");
    assert!(got.lines.iter().any(|l| l == "Van"), "{got:?}");
    let none = walk::walk(&any, "flow", &answers("pallet")).unwrap();
    assert_eq!(none.end, walk::End::Final("Freight".to_owned()), "{none:?}");
}
