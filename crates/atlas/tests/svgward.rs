//! The static SVG this repo writes passes svgward's allowlist (no script, handler, external fetch or entity).
//!
//! Left out on purpose: `--interactive` output, which carries a `<script>` by design (HQ `practices/svg.md`).

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use std::fs;
use std::path::{Path, PathBuf};

use evocaslab_atlas::load;
use evocaslab_atlas::render::{Format, Options, render_view_with};
use evocaslab_atlas_diagram::flow::Theme;

/// What svgward says about one SVG: its findings, or why it refuses the text.
fn findings(svg: &str) -> Vec<String> {
    svgward::inspect(svg).unwrap_or_else(|refused| vec![format!("refused: {refused}")])
}

fn here(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// Every `.svg` file under `dir`.
fn svg_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            svg_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "svg") {
            found.push(path);
        }
    }
}

#[test]
fn every_view_of_the_samples_renders_clean() {
    let mut checked = 0;
    let mut bad = Vec::new();
    for sample in fs::read_dir(here("tests/samples")).unwrap() {
        let path = sample.unwrap().path();
        let Ok((ws, _)) = load::load(&path) else {
            continue;
        };
        for view in &ws.views {
            let view = &view.value.id;
            for theme in [Theme::Auto, Theme::Light, Theme::Dark] {
                for id_prefix in [None, Some(String::new())] {
                    let options = Options {
                        theme,
                        id_prefix,
                        title: true,
                        ..Options::default()
                    };
                    // A view that cannot be drawn is other tests' business.
                    let Ok((svg, _)) = render_view_with(&ws, view, Format::Svg, &options) else {
                        continue;
                    };
                    checked += 1;
                    let found = findings(&svg);
                    if !found.is_empty() {
                        bad.push(format!("{view} {theme:?}: {found:?}"));
                    }
                }
            }
        }
    }
    assert!(checked >= 30, "only {checked} pictures were drawn");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_committed_picture_is_clean() {
    let mut files = Vec::new();
    for dir in ["tests", "../diagram/tests", "../../branding"] {
        svg_files(&here(dir), &mut files);
    }
    assert!(files.len() >= 20, "only {} files found", files.len());
    let bad: Vec<String> = files
        .iter()
        .filter_map(|file| {
            let found = findings(&fs::read_to_string(file).unwrap());
            (!found.is_empty()).then(|| format!("{}: {found:?}", file.display()))
        })
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_check_does_find_a_script() {
    let svg =
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><script>0</script></svg>"#;
    let found = findings(svg);
    assert!(found.iter().any(|f| f.contains("script")), "{found:?}");
}
