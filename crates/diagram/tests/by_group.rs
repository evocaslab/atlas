//! `layout: by-group`: every group is one box, the boxes follow the edges left to right, labels lie flat on pills and
//! the lines that go back run in lanes above the picture.

use std::path::{Path, PathBuf};

use evocaslab_atlas_diagram::layout::{self, LabelTurn, Layout, Orientation, Rect};
use evocaslab_atlas_diagram::metrics;
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};
use evocaslab_atlas_diagram::{svg, validate};

const WORK: &str = "tests/fixtures/work-scheme.diagram.yaml";
const TOP_GROUPS: [&str; 5] = ["owner", "planning", "build", "review", "landing"];

fn path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn work() -> (Model, Layout) {
    let m = Model::load(&path(WORK)).unwrap();
    let l = layout::layout_with(&m, FULL_VIEW, layout::Density::Normal).unwrap();
    (m, l)
}

fn meet(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[test]
fn by_group_starts_in_layers_and_an_explicit_orientation_wins() {
    let (mut m, _) = work();
    assert_eq!(m.start_orientation(), Orientation::Layers);
    m.orientation = Some(Orientation::Columns);
    assert_eq!(m.start_orientation(), Orientation::Columns);
    m.layout = None;
    m.orientation = None;
    assert_eq!(m.start_orientation(), Orientation::Columns);
}

#[test]
fn each_group_is_one_frame_and_the_frames_never_overlap() {
    let (_, l) = work();
    for id in TOP_GROUPS {
        assert_eq!(
            l.groups.iter().filter(|g| g.id == id).count(),
            1,
            "group {id} is drawn as one box"
        );
    }
    let frames: Vec<_> = l.groups.iter().collect();
    for (i, a) in frames.iter().enumerate() {
        for b in &frames[i + 1..] {
            assert!(!meet(a.rect, b.rect), "{} meets {}", a.id, b.id);
        }
    }
}

#[test]
fn the_frames_follow_the_edges_left_to_right() {
    let (_, l) = work();
    let x = |id: &str| {
        l.groups
            .iter()
            .find(|g| g.id == id)
            .map(|g| g.rect.x)
            .expect("a frame")
    };
    assert!(x("owner") < x("planning"));
    assert!(x("planning") < x("build"));
    assert!(x("build") < x("review"));
    assert!(x("review") < x("landing"));
}

#[test]
fn labels_lie_flat_on_a_pill_with_six_pixels_of_padding() {
    let (_, l) = work();
    let boxes: Vec<Rect> = l.nodes.iter().map(|n| n.rect).collect();
    let mut seen = 0;
    for e in l.edges.iter().filter(|e| !e.label.is_empty()) {
        seen += 1;
        assert_eq!(e.label_turn, LabelTurn::Flat, "{} -> {}", e.from, e.to);
        let w = metrics::width(&e.label, 11, false) + 12;
        let pill = Rect {
            x: e.label_at.0 - w / 2,
            y: e.label_at.1 - 8,
            w,
            h: 16,
        };
        assert!(
            boxes.iter().all(|b| !meet(*b, pill)),
            "the label {} sits on a box",
            e.label
        );
    }
    assert!(seen > 10, "the model has labelled edges");
}

#[test]
fn back_lines_run_in_lanes_above_the_boxes() {
    let (_, l) = work();
    let top = l.nodes.iter().map(|n| n.rect.y).min().expect("boxes");
    let back: Vec<_> = l.edges.iter().filter(|e| e.back).collect();
    assert!(!back.is_empty(), "the model has back lines");
    let high = back
        .iter()
        .filter(|e| e.points.iter().map(|p| p.1).min().is_some_and(|y| y < top))
        .count();
    assert!(high >= 3, "long back lines take a lane above the boxes");
}

#[test]
fn kind_and_role_errors_name_the_fix() {
    let (mut m, _) = work();
    let node = m.nodes.iter_mut().find(|n| n.id == "plan").expect("a node");
    node.kind = evocaslab_atlas_diagram::model::Kind::Program;
    node.role = evocaslab_atlas_diagram::model::Role::Consumer;
    let problems = validate::validate(&m);
    assert!(
        problems
            .iter()
            .any(|p| p.hint.contains("write `kind: operation` on this node")),
        "{problems:?}"
    );
}

#[test]
fn golden_work_scheme_svg() {
    let (_, l) = work();
    let svg = svg::render(&l);
    let golden = path("tests/fixtures/golden-work-scheme-by-group.svg");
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
fn a_theme_value_changes_the_by_group_layout() {
    let (m, built_in) = work();
    let themed = |theme: layout::GroupTheme| {
        layout::layout_themed(
            &m,
            FULL_VIEW,
            layout::Density::Normal,
            m.start_orientation(),
            theme,
        )
        .unwrap()
    };
    let defaults = layout::GroupTheme::default();
    assert_eq!((defaults.pad, defaults.gap), (22, 6));
    let same = themed(defaults);
    assert_eq!(same.height, built_in.height);
    assert_eq!(same.width, built_in.width);
    let frame = |l: &Layout| l.groups[0].rect;
    let wider = themed(layout::GroupTheme {
        pad: 40,
        ..defaults
    });
    assert!(frame(&wider).w > frame(&built_in).w);
    let looser = themed(layout::GroupTheme {
        gap: 30,
        ..defaults
    });
    assert!(looser.height > built_in.height);
}
