//! Manual offsets (`pos: {dx, dy}`) in the columns layout: boxes move, lines follow, overlaps are refused.

use evocaslab_atlas_diagram::edits::Edits;
use evocaslab_atlas_diagram::layout::{self, Density, Layout, Orientation, Rect};
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model, Pos};
use evocaslab_atlas_diagram::{svg, validate};

const SMALL: &str = r##"
title: "T"
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: b, kind: source, label: "B", color: "#0072B2"}
  - {id: d1, kind: document, role: collector, label: "D1", sources: [a], when: "щодня"}
  - {id: d2, kind: document, role: collector, label: "D2", sources: [a, b], when: "по факту"}
  - {id: d4, kind: document, role: collector, label: "D4", sources: [b]}
  - {id: o1, kind: program, role: output, label: "O1"}
  - {id: o2, kind: program, role: output, label: "O2"}
  - {id: c1, kind: operation, role: consumer, label: "C1"}
edges:
  - {from: d1, to: o1, label: "x"}
  - {from: d1, to: o2, label: "x"}
  - {from: d2, to: o1, label: "y"}
  - {from: d4, to: c1, label: "skip"}
  - {from: o1, to: c1, label: "use"}
"##;

#[expect(clippy::unwrap_used, reason = "test helper")]
fn model(text: &str) -> Model {
    Model::parse(text).unwrap()
}

/// The small model with `pos` set on some boxes.
fn moved(pos: &[(&str, i32, i32)]) -> Model {
    let mut m = model(SMALL);
    for &(id, dx, dy) in pos {
        let p = Some(Pos { dx, dy });
        if let Some(n) = m.nodes.iter_mut().find(|n| n.id == id) {
            n.pos = p;
        } else if let Some(d) = m.divisions.iter_mut().find(|d| d.id == id) {
            d.pos = p;
        }
    }
    m
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn columns(m: &Model) -> Layout {
    layout::layout_in(m, FULL_VIEW, Density::Normal, Orientation::Columns).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn rect(l: &Layout, id: &str) -> Rect {
    l.nodes.iter().find(|n| n.id == id).map(|n| n.rect).unwrap()
}

/// The closed segment `p..q` (orthogonal) crosses the inside of the rectangle.
fn crosses(p: (i32, i32), q: (i32, i32), r: Rect) -> bool {
    let (x0, x1) = (p.0.min(q.0), p.0.max(q.0));
    let (y0, y1) = (p.1.min(q.1), p.1.max(q.1));
    x1 > r.x && x0 < r.x + r.w && y1 > r.y && y0 < r.y + r.h
}

fn apart(a: Rect, b: Rect) -> bool {
    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y
}

/// Boxes apart and inside the canvas; every flow line ends on its target and crosses no other box.
fn check(l: &Layout) {
    for (i, a) in l.nodes.iter().enumerate() {
        assert!(
            a.rect.x >= 0 && a.rect.x + a.rect.w <= l.width,
            "{} off the canvas",
            a.id
        );
        for b in &l.nodes[i + 1..] {
            assert!(apart(a.rect, b.rect), "{} overlaps {}", a.id, b.id);
        }
    }
    for e in &l.edges {
        let to = rect(l, &e.to);
        let end = e.points.last().copied().unwrap_or_default();
        assert_eq!(
            end.0,
            to.x - 2,
            "{}->{} does not end at its target",
            e.from,
            e.to
        );
        assert!(
            end.1 > to.y && end.1 < to.y + to.h,
            "{}->{} lands off its target",
            e.from,
            e.to
        );
        for w in e.points.windows(2) {
            for n in l.nodes.iter().filter(|n| n.id != e.from && n.id != e.to) {
                assert!(
                    !crosses(w[0], w[1], n.rect),
                    "{}->{}: {:?}-{:?} crosses {}",
                    e.from,
                    e.to,
                    w[0],
                    w[1],
                    n.id
                );
            }
        }
    }
}

#[test]
fn a_zero_offset_draws_the_same_picture() {
    let plain = columns(&model(SMALL));
    let zero = columns(&moved(&[("d1", 0, 0), ("a", 0, 0)]));
    assert_eq!(svg::render(&plain), svg::render(&zero));
    assert_eq!(plain.warnings, Vec::<String>::new());
}

#[test]
fn a_moved_box_keeps_its_offset_and_the_lines_follow() {
    let home = columns(&model(SMALL));
    let l = columns(&moved(&[("c1", 48, 96), ("o2", 24, 48)]));
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    for (id, dx, dy) in [("c1", 48, 96), ("o2", 24, 48)] {
        let (h, r) = (rect(&home, id), rect(&l, id));
        assert_eq!((r.x - h.x, r.y - h.y), (dx, dy), "{id}");
    }
    check(&l);
}

#[test]
fn a_moved_source_keeps_its_trunk_attached() {
    let l = columns(&moved(&[("b", 0, 72)]));
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let src = rect(&l, "b");
    let t = l.trunks.iter().find(|t| t.id == "b").map(|t| t.stub);
    assert_eq!(
        t.map(|s| (s.0, s.1)),
        Some((src.x + src.w, src.y + src.h / 2))
    );
    check(&l);
}

#[test]
fn an_overlap_takes_the_nearest_free_place_with_a_warning() {
    let home = columns(&model(SMALL));
    let (d1, d2) = (rect(&home, "d1"), rect(&home, "d2"));
    // Straight onto the box below it.
    let dy = (d2.y - d1.y) / 24 * 24;
    let l = columns(&moved(&[("d1", 0, dy)]));
    assert_eq!(l.warnings.len(), 1, "{:?}", l.warnings);
    assert!(
        l.warnings[0].contains("would overlap box `d2`"),
        "{:?}",
        l.warnings
    );
    check(&l);
}

#[test]
fn the_canvas_grows_to_hold_a_box_moved_out() {
    let home = columns(&model(SMALL));
    let l = columns(&moved(&[("c1", 480, 480)]));
    assert!(l.width > home.width && l.height > home.height);
    check(&l);
}

#[test]
fn the_portrait_layout_ignores_offsets() {
    let m = moved(&[("c1", 48, 96)]);
    let a = layout::layout_in(&m, FULL_VIEW, Density::Normal, Orientation::Bands);
    let b = layout::layout_in(
        &model(SMALL),
        FULL_VIEW,
        Density::Normal,
        Orientation::Bands,
    );
    assert_eq!(
        a.as_ref().map(svg::render).ok(),
        b.as_ref().map(svg::render).ok()
    );
}

#[test]
fn offsets_off_the_grid_or_too_far_are_refused() {
    for (dx, dy) in [(30, 0), (0, 504), (-504, 24)] {
        let problems = validate::validate(&moved(&[("d1", dx, dy)]));
        assert_eq!(problems.len(), 1, "{dx},{dy}: {problems:?}");
    }
    assert_eq!(
        validate::validate(&moved(&[("d1", -480, 24), ("a", 0, 48)])).len(),
        0
    );
    let unknown = SMALL.replace("label: \"C1\"}", "label: \"C1\", pos: {dx: 24, dz: 1}}");
    assert!(
        Model::parse(&unknown).is_err(),
        "unknown keys in pos are refused"
    );
}

#[test]
fn a_page_edit_sets_and_clears_the_offset() {
    let mut m = model(SMALL);
    let set = Edits::parse(
        r#"{"nodes":{"c1":{"pos":{"dx":24,"dy":48}}},"divisions":{"a":{"pos":{"dy":24}}}}"#,
    );
    set.and_then(|e| e.apply(&mut m)).unwrap();
    let c1 = m.nodes.iter().find(|n| n.id == "c1").and_then(|n| n.pos);
    assert_eq!(c1, Some(Pos { dx: 24, dy: 48 }));
    let a = m.divisions.iter().find(|d| d.id == "a").and_then(|d| d.pos);
    assert_eq!(a, Some(Pos { dx: 0, dy: 24 }));
    let clear = Edits::parse(r#"{"nodes":{"c1":{"pos":{"dx":0,"dy":0}}}}"#);
    clear.and_then(|e| e.apply(&mut m)).unwrap();
    assert_eq!(
        m.nodes.iter().find(|n| n.id == "c1").and_then(|n| n.pos),
        None
    );
}
