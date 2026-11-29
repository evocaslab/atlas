//! Byte-exact goldens for the outputs `render.rs` does not pin: the one-file HTML page, the `PlantUML` export and the
//! `diff` text and picture of one fixed model pair. Rewrite them with
//! `UPDATE_GOLDEN=1 cargo test -p evocaslab-atlas-diagram --test golden` and read the diff of the files before committing.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::path::{Path, PathBuf};
use std::process::Command;

use evocaslab_atlas_diagram::diff;
use evocaslab_atlas_diagram::layout::Orientation;
use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::{plantuml, svg};

const WASM: &[u8] = include_bytes!("../assets/diagram.wasm");
const BASE: &str = include_str!("fixtures/model.diagram.yaml");

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn check(name: &str, got: &str) {
    let path = golden(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, got).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert!(
        got == want,
        "{name} changed; rerun with UPDATE_GOLDEN=1 and read the diff of the file"
    );
}

/// The fixture with a few edits: a box gone, a box new, a label and a line label changed, two lines gone.
fn mutated() -> String {
    let mut out = Vec::new();
    for l in BASE.lines() {
        if l.contains("id: groups")
            || l.contains("{from: bulk,")
            || l.contains("{from: digest,  to: plan")
        {
            continue;
        }
        let l = l
            .replace("Ticket tracker (Excel)", "Ticket tracker 2 (Excel)")
            .replace(
                r#"{from: tracker, to: plan, label: "summary"}"#,
                r#"{from: tracker, to: plan, label: "rollup"}"#,
            );
        out.push(l);
    }
    let text = out.join("\n");
    let (head, tail) = text.split_once("edges:").unwrap();
    format!(
        "{head}  - {{id: fresh, kind: document, role: collector, label: \"New report\", sources: [rn]}}\nedges:\n  - {{from: fresh, to: engine, label: \"new\"}}{tail}"
    )
}

#[test]
fn golden_plantuml() {
    let model = Model::parse(BASE).unwrap();
    check(
        "golden-full.puml",
        &plantuml::render(&model, "full").unwrap(),
    );
}

#[test]
fn golden_diff_text() {
    let d = diff::diff(
        &Model::parse(BASE).unwrap(),
        &Model::parse(&mutated()).unwrap(),
    );
    check("golden-diff.txt", &d.text());
}

#[test]
fn golden_diff_svg() {
    let (old, new) = (
        Model::parse(BASE).unwrap(),
        Model::parse(&mutated()).unwrap(),
    );
    let (_, placed, _) = diff::layout_marked(&old, &new, "full", Orientation::Columns).unwrap();
    check("golden-diff.svg", &svg::render(&placed));
}

/// The page of `model` (a `*.diagram.yaml` path), rendered by the CLI. It carries the wasm module as base64 (a
/// megabyte); the golden keeps a marker instead, so it stays readable and does not change when only the module is
/// rebuilt (its own size budget is in `page.rs`).
fn html_page(model: &Path) -> String {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("page.html");
    let status = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .arg("render")
        .arg(model)
        .args(["--format", "html", "-o"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let page = std::fs::read_to_string(&out).unwrap();
    let b64 = evocaslab_atlas_diagram::html::base64(WASM);
    assert!(page.contains(&b64), "the page embeds the committed wasm");
    page.replace(&b64, "<WASM-BASE64>")
}

/// A model without `lang:` gets the English page: `lang="en"`, English captions and headings in the picture.
#[test]
fn golden_html_page() {
    let page = html_page(&golden("model.diagram.yaml"));
    assert!(
        page.starts_with("<!doctype html><html lang=\"en\">"),
        "no `lang` is English"
    );
    check("golden-page.html", &page);
}

/// The same model with `lang: uk` keeps the Ukrainian page (the default before English became it).
#[test]
fn golden_html_page_uk() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("model.diagram.yaml");
    std::fs::write(&model, format!("lang: uk\n{BASE}")).unwrap();
    let examples = dir.path().join("examples");
    std::fs::create_dir_all(&examples).unwrap();
    for f in std::fs::read_dir(golden("examples")).unwrap() {
        let f = f.unwrap().path();
        std::fs::copy(&f, examples.join(f.file_name().unwrap())).unwrap();
    }
    let page = html_page(&model);
    assert!(
        page.starts_with("<!doctype html><html lang=\"uk\">"),
        "`lang: uk` is Ukrainian"
    );
    check("golden-page-uk.html", &page);
}
