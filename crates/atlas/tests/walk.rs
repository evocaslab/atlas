//! `atlas walk` and the flow lint rules of `atlas validate`: a failing and a passing fixture for each.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::load::{self, Severity, Workspace};
use evocaslab_atlas::{validate, walk};

fn element(id: &str, name: &str, tag: &str) -> (String, String) {
    (
        format!("elements/{id}.yaml"),
        format!("id: {id}\nkind: component\nname: \"{name}\"\ntags: [{tag}]\n"),
    )
}

fn relation(from: &str, to: &str, guard: Option<&str>) -> (String, String) {
    let g = guard.map_or_else(String::new, |g| format!("guard: \"{g}\"\n"));
    (
        format!("relations/{from}--then--{to}.yaml"),
        format!("id: {from}--then--{to}\nfrom: {from}\nto: {to}\n{g}"),
    )
}

fn ws(extra: Vec<(String, String)>) -> Workspace {
    let mut files: Vec<(String, String)> = vec![
        (
            "atlas.yaml".into(),
            "format: atlas/0\nworkspace: t\n".into(),
        ),
        (
            "elements/f.yaml".into(),
            "id: f\nkind: component\nname: F\n".into(),
        ),
        (
            "views/flow.yaml".into(),
            "id: flow\ntitle: F\ninclude: [\"parent = f\"]\nstyle: flow\n".into(),
        ),
    ];
    files.extend(extra);
    load::load_texts(&files).unwrap().0
}

fn with_parent(files: Vec<(String, String)>) -> Vec<(String, String)> {
    files
        .into_iter()
        .map(|(p, t)| {
            if p.starts_with("elements/") {
                (p, format!("{t}parent: f\n"))
            } else {
                (p, t)
            }
        })
        .collect()
}

/// start -> build -> gate? -(no)-> fix -> gate; gate -(yes)-> done
fn good() -> Workspace {
    ws(with_parent(vec![
        element("f.start", "Request", "initial"),
        element("f.build", "Build", "step"),
        element("f.gate", "Gate green?", "decision"),
        element("f.fix", "Fix", "step"),
        element("f.done", "Done", "final"),
        relation("f.start", "f.build", None),
        relation("f.build", "f.gate", None),
        relation("f.gate", "f.fix", Some("no")),
        relation("f.fix", "f.build", None),
        relation("f.gate", "f.done", Some("yes")),
    ]))
}

fn messages(ws: &Workspace) -> Vec<String> {
    validate::validate(ws)
        .into_iter()
        .inspect(|f| assert_eq!(f.severity, Severity::Error, "flow lint findings are errors"))
        .map(|f| f.message)
        .collect()
}

#[test]
fn walk_without_initial_node_is_an_error() {
    let w = ws(with_parent(vec![
        element("f.build", "Build", "step"),
        element("f.done", "Done", "final"),
        relation("f.build", "f.done", None),
    ]));
    let err = walk::walk(&w, "flow", &walk::Answers::new()).unwrap_err();
    assert_eq!(
        err,
        "view `flow` has no node tagged `initial` to start from"
    );
}

#[test]
fn a_sound_flow_has_no_findings() {
    assert_eq!(messages(&good()), Vec::<String>::new());
}

#[test]
fn a_step_that_is_not_final_and_leads_nowhere_is_found() {
    let w = ws(with_parent(vec![
        element("f.start", "Request", "initial"),
        element("f.stuck", "Stuck here", "step"),
        relation("f.start", "f.stuck", None),
    ]));
    let found = messages(&w);
    assert!(
        found
            .iter()
            .any(|m| m.contains("Stuck here") && m.contains("no outgoing")),
        "{found:?}"
    );
}

#[test]
fn a_decision_with_one_outcome_drawn_is_found() {
    let w = ws(with_parent(vec![
        element("f.start", "Request", "initial"),
        element("f.ask", "Ready?", "decision"),
        element("f.done", "Done", "final"),
        relation("f.start", "f.ask", None),
        relation("f.ask", "f.done", Some("yes")),
    ]));
    let found = messages(&w);
    assert!(
        found
            .iter()
            .any(|m| m.contains("Ready?") && m.contains("outcome")),
        "{found:?}"
    );
}

#[test]
fn a_cycle_with_no_way_out_is_found() {
    let w = ws(with_parent(vec![
        element("f.start", "Request", "initial"),
        element("f.a", "Spin", "step"),
        element("f.b", "Spin more", "step"),
        relation("f.start", "f.a", None),
        relation("f.a", "f.b", None),
        relation("f.b", "f.a", None),
    ]));
    let found = messages(&w);
    assert!(found.iter().any(|m| m.contains("cycle")), "{found:?}");
}

#[test]
fn the_walk_prints_the_path_with_the_given_answers() {
    let answers = walk::parse_answers(&["gate=no,no,yes".to_owned()]).unwrap();
    let out = walk::walk(&good(), "flow", &answers).unwrap();
    assert_eq!(out.end, walk::End::Final("Done".into()));
    let text = out.lines.join("\n");
    assert_eq!(text.matches("Fix").count(), 2, "{text}");
    assert_eq!(text.matches("Gate green? -> no").count(), 2, "{text}");
    assert!(text.ends_with("Done"), "{text}");
}

#[test]
fn the_walk_stops_where_an_answer_is_missing() {
    let answers = walk::parse_answers(&["gate=no".to_owned()]).unwrap();
    let out = walk::walk(&good(), "flow", &answers).unwrap();
    assert_eq!(out.end, walk::End::NeedsAnswer("f.gate".into()));
}

#[test]
fn an_answer_that_matches_no_arrow_is_an_error() {
    let answers = walk::parse_answers(&["gate=maybe".to_owned()]).unwrap();
    let err = walk::walk(&good(), "flow", &answers).unwrap_err();
    assert!(err.contains("maybe") && err.contains("yes"), "{err}");
}

#[test]
fn an_answer_names_the_guard_of_a_labelled_arrow() {
    let labelled = |from: &str, to: &str, guard: &str| {
        let (path, text) = relation(from, to, Some(guard));
        (path, format!("{text}label: send\n"))
    };
    let w = ws(with_parent(vec![
        element("f.start", "Request", "initial"),
        element("f.ask", "Ready?", "decision"),
        element("f.done", "Done", "final"),
        element("f.stop", "Stop", "final"),
        relation("f.start", "f.ask", None),
        labelled("f.ask", "f.done", "approved"),
        labelled("f.ask", "f.stop", "refused"),
    ]));
    let answers = |a: &str| walk::parse_answers(&[format!("ask={a}")]).unwrap();
    let out = walk::walk(&w, "flow", &answers("approved")).unwrap();
    assert_eq!(out.end, walk::End::Final("Done".into()), "{:?}", out.lines);
    let err = walk::walk(&w, "flow", &answers("maybe")).unwrap_err();
    assert!(
        err.contains("approved") && err.contains("refused") && !err.contains(']'),
        "{err}"
    );
}

#[test]
fn a_label_that_several_arrows_share_is_not_an_answer_for_else() {
    let labelled = |to: &str, guard: &str| {
        let (path, text) = relation("f.ask", to, Some(guard));
        (path, format!("{text}label: send\n"))
    };
    let (path, text) = relation("f.ask", "f.hold", None);
    let w = ws(with_parent(vec![
        element("f.start", "Request", "initial"),
        element("f.ask", "Ready?", "decision"),
        element("f.done", "Done", "final"),
        element("f.stop", "Stop", "final"),
        element("f.hold", "Hold", "final"),
        relation("f.start", "f.ask", None),
        labelled("f.done", "approved"),
        labelled("f.stop", "refused"),
        (path, format!("{text}default: true\n")),
    ]));
    let answers = walk::parse_answers(&["ask=send".to_owned()]).unwrap();
    let err = walk::walk(&w, "flow", &answers).unwrap_err();
    assert!(err.contains("has no arrow `send`"), "{err}");
}

#[test]
fn the_workflow_view_walks_gate_red_twice_then_green() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/workflow");
    let (ws, _) = load::load(&dir).unwrap();
    let args: Vec<String> = [
        "size=no",
        "slow=no",
        "green=no,no,yes",
        "claims=yes",
        "risky=no",
        "shipok=landed",
        "rel=no",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let out = walk::walk(&ws, "workflow", &walk::parse_answers(&args).unwrap()).unwrap();
    assert_eq!(out.end, walk::End::Final("Done".into()));
    let reds = out
        .lines
        .iter()
        .filter(|l| l.starts_with("Gate green? -> no"))
        .count();
    assert_eq!(reds, 2);
}

#[test]
fn the_walk_follows_every_branch_of_a_fork_and_lists_it() {
    let w = ws(with_parent(vec![
        element("f.start", "Request", "initial"),
        element("f.left", "Left job", "step"),
        element("f.right", "Right job", "step"),
        element("f.join", "Join", "step"),
        element("f.done", "Done", "final"),
        relation("f.start", "f.left", None),
        relation("f.start", "f.right", None),
        relation("f.left", "f.join", None),
        relation("f.right", "f.join", None),
        relation("f.join", "f.done", None),
    ]));
    let out = walk::walk(&w, "flow", &walk::Answers::new()).unwrap();
    assert_eq!(out.end, walk::End::Final("Done".into()), "{:?}", out.lines);
    assert_eq!(out.forks, ["Request: Left job, Right job"]);
    let text = out.lines.join("\n");
    assert!(
        text.contains("Left job") && text.contains("Right job"),
        "{text}"
    );
    assert!(text.contains("Join (joins an earlier branch)"), "{text}");
}

fn default_relation(from: &str, to: &str) -> (String, String) {
    let (path, text) = relation(from, to, None);
    (path, format!("{text}default: true\n"))
}

/// start -> size? -(letter)-> post; size? -(else)-> freight
fn with_default() -> Workspace {
    ws(with_parent(vec![
        element("f.start", "Parcel", "initial"),
        element("f.size", "Parcel size?", "decision"),
        element("f.post", "Post", "final"),
        element("f.freight", "Freight", "final"),
        relation("f.start", "f.size", None),
        relation("f.size", "f.post", Some("letter")),
        default_relation("f.size", "f.freight"),
    ]))
}

#[test]
fn an_answer_that_matches_no_guard_takes_the_default_arrow() {
    let mut answers = walk::Answers::new();
    answers.insert("size".into(), std::iter::once("crate".to_owned()).collect());
    let path = walk::walk(&with_default(), "flow", &answers).unwrap();
    assert_eq!(
        path.end,
        walk::End::Final("Freight".into()),
        "{:?}",
        path.lines
    );
    assert!(
        path.lines.iter().any(|l| l == "Parcel size? -> else"),
        "{:?}",
        path.lines
    );
}

#[test]
fn a_default_arrow_without_a_guard_reads_else_in_the_mermaid_text() {
    assert_eq!(messages(&with_default()), Vec::<String>::new());
    let text = evocaslab_atlas::export::mermaid(&with_default(), Some("flow")).unwrap();
    assert!(text.contains("|\"[else]\"|"), "{text}");
}

#[test]
fn two_defaults_out_of_one_decision_are_found() {
    let w = ws(with_parent(vec![
        element("f.start", "Parcel", "initial"),
        element("f.size", "Parcel size?", "decision"),
        element("f.post", "Post", "final"),
        element("f.freight", "Freight", "final"),
        relation("f.start", "f.size", None),
        default_relation("f.size", "f.post"),
        default_relation("f.size", "f.freight"),
    ]));
    let found = validate::validate(&w);
    assert!(
        found
            .iter()
            .any(|f| f.code.as_str() == "decision-default" && f.message.contains("f.size")),
        "{found:?}"
    );
}

#[test]
fn a_default_out_of_a_step_is_found() {
    let w = ws(with_parent(vec![
        element("f.start", "Parcel", "initial"),
        element("f.pack", "Pack", "step"),
        element("f.post", "Post", "final"),
        relation("f.start", "f.pack", None),
        default_relation("f.pack", "f.post"),
    ]));
    let found = validate::validate(&w);
    assert!(
        found
            .iter()
            .any(|f| f.code.as_str() == "decision-default" && f.message.contains("f.pack")),
        "{found:?}"
    );
}
