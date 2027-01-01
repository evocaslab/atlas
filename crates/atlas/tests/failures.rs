//! Tests of the failure table generated from a workflow model (elements tagged `failure`).

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::failures;
use evocaslab_atlas::load::{self, Workspace};

fn ws() -> Workspace {
    let files: Vec<(String, String)> = vec![
        ("atlas.yaml".into(), "format: atlas/0\nworkspace: t\n".into()),
        (
            "elements/f.1.yaml".into(),
            "id: f.1\nkind: component\nname: \"Gate red\"\ntags: [failure]\nat: \"4 Build, 6 Land\"\ndescription: \"Fix the | step\"\n".into(),
        ),
        (
            "elements/f.2.yaml".into(),
            "id: f.2\nkind: component\nname: \"Killed\"\ntags: [failure]\nat: \"6 Land\"\ndescription: \"Rerun\"\n".into(),
        ),
        (
            "elements/x.yaml".into(),
            "id: x\nkind: component\nname: \"Step\"\n".into(),
        ),
    ];
    load::load_texts(&files).unwrap().0
}

const PAGE: &str =
    "intro\n<!-- atlas:failures begin -->\nold\n<!-- atlas:failures end -->\noutro\n";

#[test]
fn table_lists_failure_elements_in_id_order() {
    let t = failures::table(&ws());
    assert_eq!(
        t,
        "| Where | Failure | Loop |\n| --- | --- | --- |\n| 4 Build, 6 Land | Gate red | Fix the \\| step |\n| 6 Land | Killed | Rerun |\n"
    );
}

#[test]
fn write_replaces_the_block_and_check_notices_drift() {
    let w = ws();
    let drift = failures::check_doc(&w, "p.md", PAGE);
    assert_eq!(drift.len(), 1);
    let message = &drift[0].message;
    assert!(
        message.contains("`evocaslab-atlas failures <workspace> --page <file> --write`"),
        "{message}"
    );
    let fresh = failures::write_doc(&w, PAGE).unwrap();
    assert!(fresh.starts_with("intro\n<!-- atlas:failures begin -->\n\n| Where"));
    assert!(fresh.ends_with("<!-- atlas:failures end -->\noutro\n"));
    assert_eq!(failures::check_doc(&w, "p.md", &fresh).len(), 0);
}

#[test]
fn missing_markers_are_an_error() {
    let err = failures::write_doc(&ws(), "no markers").unwrap_err();
    assert!(err.contains("missing"), "{err}");
}
