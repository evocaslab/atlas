//! The portrait layout (`Orientation::Bands`): roles as horizontal bands, lines routed through the gaps between rows.

use std::path::Path;

use evocaslab_atlas_diagram::layout::{self, Density, Layout, Orientation, Rect};
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};
use evocaslab_atlas_diagram::svg;

/// The width a phone layout may use (the target is about 760 px).
const BUDGET: i32 = 780;

const SMALL: &str = r##"
title: "T"
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: b, kind: source, label: "B", color: "#0072B2"}
  - {id: d1, kind: document, role: collector, label: "D1", sources: [a], when: "щодня"}
  - {id: d2, kind: document, role: collector, label: "D2", sources: [a, b], when: "по факту"}
  - {id: d3, kind: document, role: collector, label: "D3", unknown: true}
  - {id: d4, kind: document, role: collector, label: "D4", sources: [b]}
  - {id: o1, kind: program, role: output, label: "O1"}
  - {id: o2, kind: program, role: output, label: "O2"}
  - {id: c1, kind: operation, role: consumer, label: "C1"}
edges:
  - {from: d1, to: o1, label: "x"}
  - {from: d1, to: o2, label: "x"}
  - {from: d2, to: o1, label: "y"}
  - {from: d3, to: o2, label: "z"}
  - {from: d4, to: c1, label: "skip"}
  - {from: o2, to: d1, label: "back"}
  - {from: o1, to: o2, label: "same"}
"##;

#[expect(clippy::unwrap_used, reason = "test helper")]
fn small() -> Model {
    Model::parse(SMALL).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn pipeline() -> Model {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pipeline/model.diagram.yaml");
    Model::load(&path).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn bands(m: &Model, density: Density) -> Layout {
    layout::layout_in(m, FULL_VIEW, density, Orientation::Bands).unwrap()
}

/// One line: its name, its origin box and its polyline.
type Line = (String, String, Vec<(i32, i32)>);

/// Every line: the flow lines and each branch of a source trunk.
fn lines(l: &Layout) -> Vec<Line> {
    let mut out: Vec<Line> = l
        .edges
        .iter()
        .map(|e| {
            (
                format!("{}->{}", e.from, e.to),
                e.from.clone(),
                e.points.clone(),
            )
        })
        .collect();
    for t in &l.trunks {
        for b in &t.branches {
            out.push((
                format!("{}=>{}", t.id, b.id),
                t.id.clone(),
                b.points.clone(),
            ));
        }
    }
    out
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn rect(l: &Layout, id: &str) -> Rect {
    l.nodes.iter().find(|n| n.id == id).map(|n| n.rect).unwrap()
}

/// The closed segment `p..q` (orthogonal) meets the closed rectangle.
fn meets(p: (i32, i32), q: (i32, i32), r: Rect) -> bool {
    let (x0, x1) = (p.0.min(q.0), p.0.max(q.0));
    let (y0, y1) = (p.1.min(q.1), p.1.max(q.1));
    x1 >= r.x && x0 <= r.x + r.w && y1 >= r.y && y0 <= r.y + r.h
}

fn check(l: &Layout) {
    assert!(l.width <= BUDGET, "width {} over the budget", l.width);
    // Boxes inside the canvas and apart.
    for (i, a) in l.nodes.iter().enumerate() {
        let r = a.rect;
        assert!(
            r.x >= 0 && r.x + r.w <= l.width,
            "{} outside the canvas",
            a.id
        );
        for b in &l.nodes[i + 1..] {
            let s = b.rect;
            let apart =
                r.x + r.w <= s.x || s.x + s.w <= r.x || r.y + r.h <= s.y || s.y + s.h <= r.y;
            assert!(apart, "{} overlaps {}", a.id, b.id);
        }
    }
    let all = lines(l);
    assert_ne!(all.len(), 0);
    for (name, origin, pts) in &all {
        assert!(pts.len() >= 2, "{name}: no points");
        for w in pts.windows(2) {
            let (p, q) = (w[0], w[1]);
            assert!(p != q, "{name}: zero-length piece at {p:?}");
            assert!(
                p.0 == q.0 || p.1 == q.1,
                "{name}: not orthogonal {p:?} {q:?}"
            );
        }
        let from = rect(l, origin);
        // The line starts on the bottom side of its origin box and ends just above the target's top side.
        let start = pts[0];
        assert_eq!(
            start.1,
            from.y + from.h,
            "{name}: does not start on the bottom side"
        );
        assert!(
            start.0 > from.x && start.0 < from.x + from.w,
            "{name}: start off the box"
        );
        for (k, w) in pts.windows(2).enumerate() {
            for n in &l.nodes {
                if meets(w[0], w[1], n.rect) {
                    let leaves = k == 0 && n.id == *origin && w[1].1 > start.1 && w[0].0 == w[1].0;
                    assert!(
                        leaves,
                        "{name}: piece {k} {:?}-{:?} touches box {}",
                        w[0], w[1], n.id
                    );
                }
            }
        }
    }
    for e in &l.edges {
        let to = rect(l, &e.to);
        let end = e.points.last().copied().unwrap_or_default();
        assert_eq!(
            end.1,
            to.y - 2,
            "{}->{} does not end on the top side",
            e.from,
            e.to
        );
        assert!(end.0 > to.x && end.0 < to.x + to.w);
    }
}

#[test]
fn bands_lay_the_small_model_out_cleanly() {
    let l = bands(&small(), Density::Normal);
    check(&l);
    // Sources on top, then collectors, outputs, consumers.
    let top = |id: &str| rect(&l, id).y;
    assert!(top("a") < top("d1") && top("d1") < top("o1") && top("o1") < top("c1"));
    assert_eq!(
        l.col_heads,
        vec!["Джерела", "Вхідні дані", "Результати", "Споживачі"]
    );
    assert_eq!(l.col_heads.len(), l.col_y.len());
    assert!(l.col_y.windows(2).all(|w| w[0] < w[1]), "headings go down");
    // The two lines of d1 share their first lane (a bus) and split with a dot.
    let of = |from: &str, to: &str| {
        l.edges
            .iter()
            .find(|e| e.from == from && e.to == to)
            .unwrap_or_else(|| panic!("no line {from}->{to}"))
    };
    assert_eq!(of("d1", "o1").points[1], of("d1", "o2").points[1]);
    assert_ne!(of("d1", "o1").joints.len(), 0);
    assert!(of("o2", "d1").back);
    assert!(
        l.edges
            .iter()
            .all(|e| e.label_turn == layout::LabelTurn::Flat)
    );
    // A source with two targets has one trunk with two branches.
    let a = l.trunks.iter().find(|t| t.id == "a").expect("trunk a");
    assert_eq!(a.branches.len(), 2);
}

#[test]
fn a_label_too_long_for_the_canvas_is_centred() {
    let long = "x".repeat(200);
    let text = SMALL.replace(
        r#"{from: d2, to: o1, label: "y"}"#,
        &format!(r#"{{from: d2, to: o1, label: "{long}"}}"#),
    );
    let m = Model::parse(&text).unwrap_or_else(|e| panic!("{e}"));
    let l = bands(&m, Density::Normal);
    let e = l.edges.iter().find(|e| e.label == long);
    assert_eq!(e.map(|e| e.label_at.0), Some(l.width / 2));
    assert!(svg::render(&l).contains(&long));
}

#[test]
fn bands_lay_the_pipeline_model_out_cleanly() {
    let m = pipeline();
    for d in [Density::Normal, Density::Compact] {
        let l = bands(&m, d);
        check(&l);
        assert_eq!(
            l.nodes.len(),
            layout::layout(&m, FULL_VIEW).expect("columns").nodes.len(),
            "{d:?}"
        );
    }
}

#[test]
fn bands_wrap_into_rows_and_fold_still_works() {
    let m = pipeline();
    let l = bands(&m, Density::Normal);
    let mut tops: Vec<i32> = l.nodes.iter().map(|n| n.rect.y).collect();
    tops.sort_unstable();
    tops.dedup();
    assert!(tops.len() > 4, "boxes wrap into rows");
    let folded = evocaslab_atlas_diagram::fold::fold(&m, &["reports".to_owned()]).expect("folds");
    check(&bands(&folded, Density::Normal));
}

#[test]
fn bands_render_the_same_svg_every_time() {
    let m = pipeline();
    let a = svg::render(&bands(&m, Density::Normal));
    let b = svg::render(&bands(&m, Density::Normal));
    assert_eq!(a, b);
    assert!(a.contains(r#"class="trunk""#) && a.contains(r#"class="edge""#));
    assert!(a.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 760 "#));
    assert_ne!(
        a,
        svg::render(&layout::layout(&m, FULL_VIEW).expect("columns"))
    );
}

#[test]
fn columns_stay_the_default() {
    let m = small();
    let a = svg::render(&layout::layout(&m, FULL_VIEW).expect("lays out"));
    let b = svg::render(
        &layout::layout_in(&m, FULL_VIEW, Density::Normal, Orientation::Columns).expect("lays out"),
    );
    assert_eq!(a, b);
}

#[test]
fn the_page_starts_in_the_orientation_it_was_rendered_in() {
    let m = small();
    for (ori, name) in [
        (Orientation::Bands, "bands"),
        (Orientation::Columns, "columns"),
    ] {
        let l = layout::layout_in(&m, FULL_VIEW, Density::Normal, ori).expect("lays out");
        assert_eq!(l.orientation, ori);
        let svg_text = svg::render(&l);
        let page = evocaslab_atlas_diagram::html::page(
            &m,
            &l,
            &svg_text,
            evocaslab_atlas_diagram::html::Documents::All,
        );
        assert!(page.contains(&format!("const ORI0=\"{name}\";const WARN0=[];")));
    }
}

/// One source of four collectors: the fourth wraps onto a second row of the same band.
const WRAPPED: &str = r##"
title: "T"
groups:
  - {id: g, label: "Billing"}
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: d1, kind: document, role: collector, label: "D1", sources: [a], group: g}
  - {id: d2, kind: document, role: collector, label: "D2", sources: [a], group: g}
  - {id: d3, kind: document, role: collector, label: "D3", sources: [a], group: g}
  - {id: d4, kind: document, role: collector, label: "D4", sources: [a], group: g}
edges: []
"##;

#[test]
#[expect(clippy::unwrap_used, reason = "test")]
fn a_line_into_a_wrapped_row_keeps_room_for_its_head() {
    let l = bands(&Model::parse(WRAPPED).unwrap(), Density::Compact);
    for (name, _, pts) in lines(&l) {
        let (p, q) = (pts[pts.len() - 2], pts[pts.len() - 1]);
        assert!((q.1 - p.1).abs() >= 9, "{name}: {pts:?}");
    }
}

#[test]
#[expect(clippy::unwrap_used, reason = "test")]
fn a_container_without_an_icon_draws_the_folder() {
    let l = bands(&Model::parse(WRAPPED).unwrap(), Density::Compact);
    assert_ne!(l.groups.len(), 0);
    assert!(l.groups.iter().all(|g| g.icon.as_deref() == Some("📁")));
}
