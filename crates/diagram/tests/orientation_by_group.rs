//! The by-group layout (`Orientation::ByGroup`, `orientation: by-group`): one frame per top-level container, frames left to
//! right by their lines, return lines on lanes under the frames, level labels on pills that touch no box.

use std::path::{Path, PathBuf};

use evocaslab_atlas_diagram::layout::{
    self, Density, FrameTheme, LabelTurn, Layout, Orientation, Rect,
};
use evocaslab_atlas_diagram::metrics;
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};
use evocaslab_atlas_diagram::svg;

const SHOP: &str = "tests/fixtures/by-group.diagram.yaml";

fn path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn load() -> Model {
    Model::load(&path(SHOP)).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn by_group(m: &Model) -> Layout {
    layout::layout_in(m, FULL_VIEW, Density::Normal, Orientation::ByGroup).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn rect(l: &Layout, id: &str) -> Rect {
    l.nodes.iter().find(|n| n.id == id).map(|n| n.rect).unwrap()
}

/// Every line's polyline: flow lines and source branches.
fn lines(l: &Layout) -> Vec<(String, Vec<(i32, i32)>)> {
    let mut out: Vec<_> = l
        .edges
        .iter()
        .map(|e| (format!("{}->{}", e.from, e.to), e.points.clone()))
        .collect();
    for t in &l.trunks {
        for b in &t.branches {
            out.push((format!("{}=>{}", t.id, b.id), b.points.clone()));
        }
    }
    out
}

const fn meet(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// The open interior of `r` meets the orthogonal segment `p..q`.
fn crosses(p: (i32, i32), q: (i32, i32), r: Rect) -> bool {
    let (x0, x1) = (p.0.min(q.0), p.0.max(q.0));
    let (y0, y1) = (p.1.min(q.1), p.1.max(q.1));
    x1 > r.x && x0 < r.x + r.w && y1 > r.y && y0 < r.y + r.h
}

fn pill(picture: &Layout, index: usize) -> Rect {
    let edge = &picture.edges[index];
    let theme = FrameTheme::DEFAULT;
    let wide = metrics::width(&edge.label, 11, false) + 2 * theme.label_pad;
    let tall = theme.pill_h();
    Rect {
        x: edge.label_at.0 - wide / 2,
        y: edge.label_at.1 - tall / 2,
        w: wide,
        h: tall,
    }
}

#[test]
fn golden_by_group_svg() {
    let svg = svg::render(&by_group(&load()));
    let golden = path("tests/fixtures/golden-by-group.svg");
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
fn the_model_names_the_layout() {
    let m = load();
    assert_eq!(m.orientation, Some(Orientation::ByGroup));
    assert_eq!(
        svg::render(&layout::layout(&m, FULL_VIEW).expect("lays out")),
        svg::render(&by_group(&m))
    );
}

#[test]
fn each_group_is_one_frame_holding_all_its_boxes() {
    let m = load();
    let l = by_group(&m);
    assert_eq!(l.groups.len(), m.groups.len(), "one frame per container");
    for g in &l.groups {
        for node in m.nodes.iter().filter(|n| n.group.as_deref() == Some(&g.id)) {
            let r = rect(&l, &node.id);
            let f = g.rect;
            assert!(
                r.x >= f.x && r.y >= f.y && r.x + r.w <= f.x + f.w && r.y + r.h <= f.y + f.h,
                "{} outside {}",
                node.id,
                g.id
            );
        }
    }
    for (i, a) in l.groups.iter().enumerate() {
        for b in &l.groups[i + 1..] {
            assert!(!meet(a.rect, b.rect), "{} meets {}", a.id, b.id);
        }
    }
}

#[test]
fn frames_stand_left_to_right_in_the_order_of_their_lines() {
    let l = by_group(&load());
    let x = |id: &str| {
        l.groups
            .iter()
            .find(|g| g.id == id)
            .map(|g| g.rect.x)
            .expect("frame")
    };
    assert!(
        x("buying") < x("store"),
        "the buying office feeds the stockroom"
    );
    assert!(x("store") < x("web"), "the stockroom feeds the web shop");
    assert!(x("web") < x("floor"), "the web shop feeds the shop floor");
}

#[test]
fn labels_lie_level_on_pills_off_every_box_and_each_other() {
    let l = by_group(&load());
    assert!(l.edges.iter().all(|e| e.label_turn == LabelTurn::Pill));
    let labelled: Vec<usize> = (0..l.edges.len())
        .filter(|&i| !l.edges[i].label.is_empty())
        .collect();
    assert_eq!(labelled.len(), 20);
    for &i in &labelled {
        let spot = pill(&l, i);
        for node in &l.nodes {
            assert!(
                !meet(spot, node.rect),
                "label {} meets box {}",
                l.edges[i].label,
                node.id
            );
        }
        for &j in labelled.iter().filter(|&&j| j > i) {
            assert!(
                !meet(spot, pill(&l, j)),
                "labels {} and {} meet",
                l.edges[i].label,
                l.edges[j].label
            );
        }
        let edge = &l.edges[i];
        assert!(
            edge.points
                .windows(2)
                .any(|run| crosses(run[0], run[1], spot) || {
                    let (start, end) = (run[0], run[1]);
                    start.1 == end.1
                        && start.1 == edge.label_at.1
                        && start.0.min(end.0) <= edge.label_at.0
                        && edge.label_at.0 <= start.0.max(end.0)
                }),
            "label {} is off its line",
            edge.label
        );
    }
}

#[test]
fn return_lines_share_one_side_lane_under_the_frames() {
    let l = by_group(&load());
    let floor = l
        .groups
        .iter()
        .map(|g| g.rect.y + g.rect.h)
        .max()
        .expect("frames");
    let back: Vec<_> = l.edges.iter().filter(|e| e.back).collect();
    assert!(back.len() >= 3, "the fixture has return lines");
    let mut lanes = Vec::new();
    for e in &back {
        let lane = e.points.iter().map(|p| p.1).max().expect("points");
        assert!(
            lane > floor,
            "{}->{} runs back above the frames",
            e.from,
            e.to
        );
        lanes.push(lane);
    }
    lanes.sort_unstable();
    lanes.dedup();
    assert_eq!(lanes.len(), back.len(), "one lane per return line");
    // The lanes are a band of their own: every forward line stays above the highest lane.
    let top_lane = lanes[0];
    for e in l.edges.iter().filter(|e| !e.back) {
        let low = e.points.iter().map(|p| p.1).max().expect("points");
        assert!(
            low < top_lane,
            "{}->{} runs in the return lanes",
            e.from,
            e.to
        );
    }
}

#[test]
fn no_line_runs_through_a_box() {
    let l = by_group(&load());
    for (name, pts) in lines(&l) {
        for s in pts.windows(2) {
            for n in &l.nodes {
                assert!(!crosses(s[0], s[1], n.rect), "{name} runs through {}", n.id);
            }
        }
    }
}

#[test]
fn the_same_model_gives_the_same_picture() {
    let m = load();
    assert_eq!(svg::render(&by_group(&m)), svg::render(&by_group(&m)));
}

#[test]
fn a_model_without_sources_can_still_ask_for_by_group() {
    let mut m = load();
    m.divisions.clear();
    for node in &mut m.nodes {
        node.sources.clear();
        node.unknown = false;
    }
    m.orientation = Some(Orientation::Layers);
    assert!(
        m.layers_only(),
        "the model starts in layers and has no lineage"
    );
    assert_eq!(by_group(&m).orientation, Orientation::ByGroup);
}

#[test]
fn a_line_keeps_its_hover_text_and_merged_count() {
    let mut m = load();
    let mut twin = m.edges.first().cloned().expect("the fixture has lines");
    twin.description = "why".to_owned();
    let (from, to) = (twin.from.clone(), twin.to.clone());
    m.edges[0].description = "why".to_owned();
    m.edges.push(twin);
    let l = by_group(&m);
    let line = l
        .edges
        .iter()
        .find(|e| e.from == from && e.to == to)
        .expect("the line");
    assert_eq!((line.description.as_str(), line.merged), ("why", 2));
}
