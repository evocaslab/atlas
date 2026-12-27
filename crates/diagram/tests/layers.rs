//! The layered layout (`Orientation::Layers`): boxes in layers left to right by their longest path, lines routed
//! orthogonally through the gutters, long lines on tracks through the layers they skip.

use std::path::{Path, PathBuf};

use evocaslab_atlas_diagram::layout::{self, Density, Layout, Orientation, Rect};
use evocaslab_atlas_diagram::metrics;
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model, Pos};
use evocaslab_atlas_diagram::svg;

const ATLAS: &str = "../atlas/tests/golden/lib-containers.diagram.yaml";
const PIPELINE: &str = "tests/fixtures/pipeline/model.diagram.yaml";

/// A chain with a cycle (`c -> a`), a line that skips a layer (`a -> d`) and a container.
const SMALL: &str = r##"
title: "T"
lang: en
groups:
  - {id: g, label: "G"}
nodes:
  - {id: s, kind: source, label: "S", color: "#E69F00"}
  - {id: a, kind: program, role: collector, label: "A", sources: [s]}
  - {id: b, kind: program, role: collector, label: "B", group: g}
  - {id: c, kind: program, role: collector, label: "C", group: g}
  - {id: d, kind: program, role: output, label: "D"}
edges:
  - {from: a, to: b, label: "ab"}
  - {from: b, to: c, label: "bc"}
  - {from: c, to: a, label: "back"}
  - {from: a, to: d, label: "skip"}
  - {from: c, to: d, label: "cd"}
"##;

fn path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn load(rel: &str) -> Model {
    Model::load(&path(rel)).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn layers(m: &Model) -> Layout {
    layout::layout_in(m, FULL_VIEW, Density::Normal, Orientation::Layers).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn rect(l: &Layout, id: &str) -> Rect {
    l.nodes.iter().find(|n| n.id == id).map(|n| n.rect).unwrap()
}

/// A line: name, origin, target and polyline.
type Line = (String, String, String, Vec<(i32, i32)>);

/// Every line: name, origin, target and polyline (flow lines and source branches).
fn lines(l: &Layout) -> Vec<Line> {
    let mut out: Vec<_> = l
        .edges
        .iter()
        .map(|e| {
            let name = format!("{}->{}", e.from, e.to);
            (name, e.from.clone(), e.to.clone(), e.points.clone())
        })
        .collect();
    for t in &l.trunks {
        for b in &t.branches {
            let name = format!("{}=>{}", t.id, b.id);
            out.push((name, t.id.clone(), b.id.clone(), b.points.clone()));
        }
    }
    out
}

const fn apart(r: Rect, s: Rect) -> bool {
    r.x + r.w <= s.x || s.x + s.w <= r.x || r.y + r.h <= s.y || s.y + s.h <= r.y
}

/// The open interior of `r` meets the orthogonal segment `p..q`.
fn crosses(p: (i32, i32), q: (i32, i32), r: Rect) -> bool {
    let (x0, x1) = (p.0.min(q.0), p.0.max(q.0));
    let (y0, y1) = (p.1.min(q.1), p.1.max(q.1));
    x1 > r.x && x0 < r.x + r.w && y1 > r.y && y0 < r.y + r.h
}

/// The rectangle of an edge label pill (as `svg.rs` draws it).
fn label_rect(e: &layout::PlacedEdge) -> Rect {
    let w = metrics::width(&e.label, 11, false) + 12;
    Rect {
        x: e.label_at.0 - w / 2,
        y: e.label_at.1 - 12,
        w,
        h: 16,
    }
}

/// Boxes apart and inside the canvas, labels off every box and every other label, lines orthogonal, never through
/// a box, starting on the right side of their first box and ending at the left side of the last one (or mirrored
/// for a back line).
fn check(l: &Layout) {
    for (i, a) in l.nodes.iter().enumerate() {
        let r = a.rect;
        assert!(
            r.x >= 0 && r.x + r.w <= l.width && r.y + r.h <= l.key_y,
            "{} off the canvas",
            a.id
        );
        for b in &l.nodes[i + 1..] {
            assert!(apart(r, b.rect), "{} overlaps {}", a.id, b.id);
        }
    }
    let labelled: Vec<&layout::PlacedEdge> =
        l.edges.iter().filter(|e| !e.label.is_empty()).collect();
    for (i, e) in labelled.iter().enumerate() {
        let lr = label_rect(e);
        for n in &l.nodes {
            assert!(
                apart(lr, n.rect),
                "label {:?} overlaps box {}",
                e.label,
                n.id
            );
        }
        for f in &labelled[i + 1..] {
            assert!(
                apart(lr, label_rect(f)),
                "label {:?} overlaps label {:?}",
                e.label,
                f.label
            );
        }
    }
    for (name, from, to, pts) in lines(l) {
        assert!(pts.len() >= 2, "{name}: no points");
        for w in pts.windows(2) {
            assert!(w[0] != w[1], "{name}: zero-length piece");
            assert!(
                w[0].0 == w[1].0 || w[0].1 == w[1].1,
                "{name}: not orthogonal"
            );
            for n in &l.nodes {
                assert!(
                    !crosses(w[0], w[1], n.rect),
                    "{name}: runs through box {}",
                    n.id
                );
            }
        }
        let (f, t) = (rect(l, &from), rect(l, &to));
        let (start, end) = (pts[0], pts[pts.len() - 1]);
        let back = l
            .edges
            .iter()
            .any(|e| e.back && e.from == from && e.to == to);
        if back {
            assert_eq!(
                start.0, f.x,
                "{name}: back line does not start on the left side"
            );
            assert_eq!(
                end.0,
                t.x + t.w + 2,
                "{name}: back line ends off the right side"
            );
        } else {
            assert_eq!(
                start.0,
                f.x + f.w,
                "{name}: does not start on the right side"
            );
            assert_eq!(end.0, t.x - 2, "{name}: does not end at the left side");
        }
        assert!(
            start.1 > f.y && start.1 < f.y + f.h,
            "{name}: start off the box"
        );
        assert!(end.1 > t.y && end.1 < t.y + t.h, "{name}: end off the box");
    }
}

#[test]
fn layers_follow_the_longest_path_and_break_the_cycle() {
    let l = layers(&Model::parse(SMALL).expect("parses"));
    check(&l);
    let x = |id: &str| rect(&l, id).x;
    assert!(x("s") < x("a") && x("a") < x("b") && x("b") < x("c") && x("c") < x("d"));
    let back: Vec<String> = l
        .edges
        .iter()
        .filter(|e| e.back)
        .map(|e| format!("{}->{}", e.from, e.to))
        .collect();
    assert_eq!(back, vec!["c->a"]);
    // The skipping line runs level through the layers between, past the boxes there.
    let skip = l
        .edges
        .iter()
        .find(|e| e.from == "a" && e.to == "d")
        .expect("a->d");
    assert!(skip.points.len() >= 2);
    // The container frames both its members.
    let g = l.groups.iter().find(|g| g.id == "g").expect("frame");
    for id in ["b", "c"] {
        let r = rect(&l, id);
        assert!(
            g.rect.x < r.x
                && r.x + r.w < g.rect.x + g.rect.w
                && g.rect.y < r.y
                && r.y + r.h < g.rect.y + g.rect.h,
            "{id} outside the frame"
        );
    }
    // The small key: the shapes in use and the flow line only.
    assert_eq!(
        layout::key_entries(&l.nodes, &l.trunks, &l.edges, &l.key_divisions),
        vec![
            layout::KeyEntry::Shape(layout::Shape::Source, 0),
            layout::KeyEntry::Shape(layout::Shape::Program, 3),
            layout::KeyEntry::Flow,
            layout::KeyEntry::SourceProse
        ]
    );
}

#[test]
fn layers_lay_the_atlas_and_pipeline_models_out_cleanly() {
    for rel in [ATLAS, PIPELINE] {
        let m = load(rel);
        check(&layers(&m));
        let compact = layout::layout_in(&m, FULL_VIEW, Density::Compact, Orientation::Layers)
            .expect("lays out");
        check(&compact);
    }
}

#[test]
fn layers_keep_crossings_low() {
    let atlas = layout::crossings(&layers(&load(ATLAS)));
    let pl = layout::crossings(&layers(&load(PIPELINE)));
    assert!(
        atlas == 0,
        "atlas: {atlas} crossings, was 0 when recorded (10 in file order)"
    );
    assert!(
        pl <= 11,
        "pipeline: {pl} crossings, was 11 when recorded (51 in file order)"
    );
}

#[test]
fn layers_render_the_same_svg_every_time() {
    for rel in [ATLAS, PIPELINE] {
        let m = load(rel);
        let a = svg::render(&layers(&m));
        assert_eq!(a, svg::render(&layers(&m)), "{rel}");
    }
    // Only a model with sources has another layout to differ from.
    let m = load(PIPELINE);
    let columns =
        layout::layout_in(&m, FULL_VIEW, Density::Normal, Orientation::Columns).expect("columns");
    assert_ne!(svg::render(&layers(&m)), svg::render(&columns));
}

#[test]
fn golden_layers_svg() {
    let svg = svg::render(&layers(&load(ATLAS)));
    let golden = path("tests/fixtures/golden-layers-library.svg");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &svg).expect("writes the golden");
    }
    let want = std::fs::read_to_string(&golden).expect("reads the golden");
    assert_eq!(
        svg, want,
        "layout changed; rerun with UPDATE_GOLDEN=1 and look at the SVG"
    );
}

#[test]
fn layers_fold_hide_and_nudge() {
    let m = load(PIPELINE);
    let folded = evocaslab_atlas_diagram::fold::fold(&m, &["reports".to_owned()]).expect("folds");
    check(&layers(&folded));
    let hidden = evocaslab_atlas_diagram::select::hide(&m, &["people".to_owned()]).expect("hides");
    check(&layers(&hidden));
    // A manual offset moves the box and the lines follow it.
    let base = layers(&m);
    let target = base.nodes.last().expect("a box").id.clone();
    let before = rect(&base, &target);
    let mut moved = m;
    if let Some(n) = moved.nodes.iter_mut().find(|n| n.id == target) {
        n.pos = Some(Pos { dx: 48, dy: 0 });
    }
    let l = layers(&moved);
    let after = rect(&l, &target);
    assert_eq!(
        (after.x, after.y),
        (before.x + 48, before.y),
        "{:?}",
        l.warnings
    );
    for (name, _, to, pts) in lines(&l) {
        if to == target && !l.edges.iter().any(|e| e.back && e.to == to) {
            assert_eq!(
                pts.last().map(|p| p.0),
                Some(after.x - 2),
                "{name} does not follow the box"
            );
        }
    }
}

#[test]
fn the_page_starts_in_layers_when_rendered_so() {
    let m = load(ATLAS);
    let l = layers(&m);
    let page = evocaslab_atlas_diagram::html::page(
        &m,
        &l,
        &svg::render(&l),
        evocaslab_atlas_diagram::html::Documents::All,
    );
    assert!(page.contains("const ORI0=\"layers\";"));
}

#[test]
fn the_model_orientation_sets_the_start_state() {
    let mut m = load(ATLAS);
    // Without the field a model starts in Columns; with it the default layout and the page start in that layout.
    m.orientation = None;
    let l = layout::layout(&m, FULL_VIEW).expect("lays out");
    assert_eq!(l.orientation, Orientation::Columns);
    m.orientation = Some(Orientation::Layers);
    let l = layout::layout(&m, FULL_VIEW).expect("lays out");
    assert_eq!(l.orientation, Orientation::Layers);
    let page = evocaslab_atlas_diagram::html::page(
        &m,
        &l,
        &svg::render(&l),
        evocaslab_atlas_diagram::html::Documents::All,
    );
    assert!(page.contains("const ORI0=\"layers\";"));
}

#[test]
fn a_box_model_that_starts_in_layers_offers_no_other_layout() {
    let m = load(ATLAS);
    let want =
        layout::layout_in(&m, FULL_VIEW, Density::Normal, Orientation::Layers).expect("lays out");
    for asked in [Orientation::Columns, Orientation::Bands] {
        let l = layout::layout_in(&m, FULL_VIEW, Density::Normal, asked).expect("lays out");
        assert_eq!(l.orientation, Orientation::Layers, "{asked:?}");
        assert_eq!(svg::render(&l), svg::render(&want), "{asked:?}");
        assert!(
            l.warnings.iter().any(|w| w.contains("drawn in layers")),
            "{asked:?}: {:?}",
            l.warnings
        );
    }
    let page = evocaslab_atlas_diagram::html::page(
        &m,
        &want,
        &svg::render(&want),
        evocaslab_atlas_diagram::html::Documents::All,
    );
    assert!(page.contains("\"oneLayout\":true"));
    // A model with sources and roles keeps every layout.
    let lineage = load(PIPELINE);
    let l = layout::layout_in(&lineage, FULL_VIEW, Density::Normal, Orientation::Bands)
        .expect("lays out");
    assert_eq!(l.orientation, Orientation::Bands);
}

#[test]
fn the_orientation_field_parses_and_a_bad_value_is_refused() {
    let ok = "title: t\norientation: bands\nnodes:\n  - {id: a, kind: program, role: collector, label: A}\n";
    assert_eq!(
        Model::parse(ok).expect("parses").orientation,
        Some(Orientation::Bands)
    );
    let err = Model::parse(&ok.replace("bands", "diagonal")).expect_err("refused");
    assert!(err.to_string().contains("diagonal"), "{err}");
}

/// A label sits on a straight horizontal run of its own line, away from both ends of the run, and not at its start.
#[test]
fn labels_sit_inside_a_straight_run_of_their_line() {
    for rel in [ATLAS, PIPELINE] {
        let l = layers(&load(rel));
        check(&l);
        for e in l.edges.iter().filter(|e| !e.label.is_empty()) {
            let w = metrics::width(&e.label, 11, false) + 12;
            let (lx, y) = (e.label_at.0, e.label_at.1 - 4);
            let run = e.points.windows(2).any(|p| {
                p[0].1 == y
                    && p[1].1 == y
                    && lx - w / 2 >= p[0].0.min(p[1].0) + 4
                    && lx + w / 2 <= p[0].0.max(p[1].0) - 4
            });
            assert!(
                run,
                "{rel}: label {:?} is not inside a run of its line",
                e.label
            );
        }
    }
}

#[test]
fn a_line_with_a_frame_end_stops_at_the_frame_border() {
    let text = SMALL
        .replace(
            "edges:\n",
            "edges:\n  - {from: e, to: b, label: \"into\", to_frame: g}\n  - {from: c, to: d, label: \"out\", from_frame: g}\n",
        )
        .replace(
            "nodes:\n",
            "nodes:\n  - {id: e, kind: program, role: collector, label: \"E\"}\n",
        );
    let m = Model::parse(&text).unwrap();
    // (SMALL is not a valid lineage model; only the frame ends matter here.)
    let problems = evocaslab_atlas_diagram::validate::validate(&m);
    assert!(
        problems.iter().all(|p| !p.message.contains("_frame")),
        "{problems:?}"
    );
    let l = layers(&m);
    let g = l.groups.iter().find(|g| g.id == "g").unwrap().rect;
    let into = l.edges.iter().find(|e| e.from == "e").unwrap();
    let end = into.points.last().unwrap();
    assert_eq!(end.0, g.x, "the line ends on the frame's left border");
    let out = l.edges.iter().find(|e| e.label == "out").unwrap();
    assert_eq!(
        out.points.first().unwrap().0,
        g.x + g.w,
        "and starts on the right border"
    );
}

#[test]
fn a_frame_end_that_is_not_around_the_box_is_refused() {
    let text = SMALL.replace(
        "{from: a, to: b, label: \"ab\"}",
        "{from: a, to: b, label: \"ab\", to_frame: nope}",
    );
    let m = Model::parse(&text).unwrap();
    let problems = evocaslab_atlas_diagram::validate::validate(&m);
    assert!(problems.iter().any(|p| p.message.contains("to_frame")));
}

#[test]
fn a_frame_heading_draws_its_icon_and_needs_no_emoji_font() {
    let svg = svg::render(&layers(&Model::parse(SMALL).unwrap()));
    assert!(
        svg.contains("ico-folder"),
        "the default frame icon is drawn"
    );
    assert!(
        !svg.contains('\u{1F4C1}'),
        "no folder emoji is left as text"
    );
}
