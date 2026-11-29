//! Regression net for the renderers: goldens of the fixed model set in every orientation, determinism (also across
//! threads), accessible names in the SVG, and a timing run of a generated large graph (`--ignored`).
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use evocaslab_atlas_diagram::layout::{self, Density, Orientation};
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};
use evocaslab_atlas_diagram::svg;

fn path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn load(rel: &str) -> Model {
    Model::load(&path(rel)).unwrap()
}

fn svg_in(m: &Model, ori: Orientation) -> String {
    svg::render(&layout::layout_in(m, FULL_VIEW, Density::Normal, ori).unwrap())
}

const SET: [(&str, &str); 2] = [
    ("pilot", "tests/fixtures/model.diagram.yaml"),
    ("pipeline", "tests/fixtures/pipeline/model.diagram.yaml"),
];
const ORIENTATIONS: [(&str, Orientation); 3] = [
    ("columns", Orientation::Columns),
    ("bands", Orientation::Bands),
    ("layers", Orientation::Layers),
];

/// One golden per model and orientation. `golden-full.svg` and `golden-layers-library.svg` are older goldens kept in
/// `render.rs` and `layers.rs`; the pilot in columns is therefore not repeated here.
#[test]
fn goldens_of_the_fixed_models_in_every_orientation() {
    for (name, rel) in SET {
        let m = load(rel);
        for (oname, ori) in ORIENTATIONS {
            if name == "pilot" && oname == "columns" {
                continue;
            }
            let got = svg_in(&m, ori);
            let golden = path(&format!("tests/fixtures/golden-{name}-{oname}.svg"));
            if std::env::var_os("UPDATE_GOLDEN").is_some() {
                std::fs::write(&golden, &got).unwrap();
            }
            let want = std::fs::read_to_string(&golden).unwrap();
            assert_eq!(
                got, want,
                "{name} {oname} changed; rerun with UPDATE_GOLDEN=1 and look at the SVG"
            );
        }
    }
}

#[test]
fn every_orientation_gives_the_same_svg_twice() {
    for (name, rel) in SET {
        let m = load(rel);
        for (oname, ori) in ORIENTATIONS {
            assert_eq!(svg_in(&m, ori), svg_in(&m, ori), "{name} {oname}");
        }
    }
}

/// Std's `HashMap` seeds each map per thread and per process; a layout that leaned on its iteration order would differ
/// between threads. Four fresh threads load and lay out on their own.
#[test]
fn the_layout_does_not_depend_on_map_order_or_thread() {
    for (name, rel) in SET {
        for (oname, ori) in ORIENTATIONS {
            let here = svg_in(&load(rel), ori);
            let handles: Vec<_> =
                std::iter::repeat_with(|| std::thread::spawn(move || svg_in(&load(rel), ori)))
                    .take(4)
                    .collect();
            for h in handles {
                assert_eq!(h.join().unwrap(), here, "{name} {oname}");
            }
        }
    }
}

#[test]
fn every_box_has_a_name_and_a_description_for_screen_readers() {
    let svg = svg_in(&load(SET[1].1), Orientation::Columns);
    let boxes = svg.matches(r#"<g class="node""#).count();
    assert!(boxes > 10);
    let with_desc = svg
        .split(r#"<g class="node""#)
        .skip(1)
        .filter(|g| {
            let head = g.split("</g>").next().unwrap_or("");
            head.contains("aria-label=") && head.contains("<title>") && head.contains("<desc>")
        })
        .count();
    assert_eq!(with_desc, boxes);
    assert!(
        svg.contains(r#"<desc id="svg-desc">"#),
        "the view has a description"
    );
}

/// A generated model: `n` boxes in the collector, result and consumer columns, each linked to two earlier boxes.
fn big_model(n: usize) -> Model {
    let mut y = String::from("title: Big\nnodes:\n");
    for s in 0..6 {
        let color = 0x20_40_60 + s * 0x10_20_30;
        writeln!(
            y,
            "  - {{id: s{s}, kind: source, label: Source {s}, color: \"#{color:06X}\"}}"
        )
        .unwrap();
    }
    let roles = ["collector", "output", "consumer"];
    for i in 0..n {
        let role = roles[i * 3 / n];
        let kind = if role == "consumer" {
            "operation"
        } else {
            "document"
        };
        let src = if role == "collector" {
            format!(", sources: [s{}]", i % 6)
        } else {
            String::new()
        };
        writeln!(
            y,
            "  - {{id: n{i}, kind: {kind}, role: {role}, label: Node number {i}{src}}}"
        )
        .unwrap();
    }
    y.push_str("edges:\n");
    for i in n / 3..n {
        let role_start = (i * 3 / n) * n / 3;
        for k in [1_usize, 7] {
            let from = (i * k) % role_start.max(1);
            writeln!(y, "  - {{from: n{from}, to: n{i}}}").unwrap();
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("big.diagram.yaml");
    std::fs::write(&file, y).unwrap();
    Model::load(&file).unwrap()
}

/// `cargo test -p evocaslab-atlas-diagram --test quality -- --ignored --nocapture` prints the time and the peak memory of a
/// 300-box graph in each orientation.
#[test]
#[ignore = "benchmark: run by hand with --ignored --nocapture"]
fn large_graph_timing() {
    let m = big_model(300);
    for (oname, ori) in ORIENTATIONS {
        let t = Instant::now();
        let l = layout::layout_in(&m, FULL_VIEW, Density::Normal, ori).unwrap();
        let laid = t.elapsed();
        let out = svg::render(&l);
        println!(
            "{oname}: {} boxes, {} lines, layout {laid:?}, layout+svg {:?}, svg {} KB, peak RSS {} KB",
            l.nodes.len(),
            l.edges.len(),
            t.elapsed(),
            out.len() / 1024,
            peak_rss_kb()
        );
    }
}

/// `VmHWM` from `/proc/self/status` (Linux); 0 elsewhere.
fn peak_rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("VmHWM:"))
                .and_then(|v| v.split_whitespace().next().map(str::to_owned))
        })
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}
