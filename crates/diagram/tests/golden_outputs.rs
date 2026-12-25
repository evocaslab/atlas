//! Byte-exact goldens of the self-contained HTML page and the `PlantUML` export of one fixed model.
//!
//! Rewrite them with `UPDATE_GOLDEN=1 cargo test -p evocaslab-atlas-diagram --test golden_outputs` and read the diff.

use std::path::{Path, PathBuf};

use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::{html, layout, plantuml, svg};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn model() -> Model {
    Model::load(&fixture("model.diagram.yaml")).unwrap()
}

/// Compare `got` with the golden fixture `name`; `UPDATE_GOLDEN` rewrites the file first.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn assert_golden(name: &str, got: &str) {
    let path = fixture(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, got).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert!(
        got == want,
        "{name} changed; rerun with UPDATE_GOLDEN=1 and read the diff"
    );
}

#[test]
fn golden_html_page() {
    let m = model();
    let l = layout::layout(&m, "operators").unwrap();
    let page = html::page(&m, &l, &svg::render(&l), html::Documents::All);
    assert_eq!(
        page,
        html::page(&m, &l, &svg::render(&l), html::Documents::All),
        "the page is deterministic"
    );
    assert_golden("golden-page-operators.html", &page);
}

/// Ten sources, three with a colour of their own and seven `color: auto`: the colour of each is pinned here.
#[test]
#[expect(clippy::unwrap_used, reason = "test helper")]
fn golden_auto_colours() {
    let m = Model::load(&fixture("auto-colour.diagram.yaml")).unwrap();
    let chosen: String = m
        .divisions
        .iter()
        .map(|d| format!("{} {}\n", d.id, d.color))
        .collect();
    let want = std::fs::read_to_string(fixture("golden-auto-colour.txt")).unwrap();
    // `assert_eq!`, so a failing run on CI shows the new list.
    assert_eq!(chosen, want);
}

#[test]
fn golden_plantuml() {
    let puml = plantuml::render(&model(), "full").unwrap();
    assert_golden("golden-full.puml", &puml);
}
