//! A long chain wrapped into rows: a made-up parcel route of twelve steps with one side input, drawn at the default,
//! wrapped and top to bottom, and for a wide and a tall target without editing the model.
//!
//! `UPDATE_GOLDEN=1 cargo test -p evocaslab-atlas --test wrap` rewrites the snapshots.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use rstest::rstest;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use evocaslab_atlas::export;
use evocaslab_atlas::load::{self, Workspace};
use evocaslab_atlas::model::Wrap;
use evocaslab_atlas::render::{Format, Options, render_view_with};
use evocaslab_atlas_diagram::flow::audit;
use evocaslab_atlas_diagram::layout::{self, Density, Layout, Orientation, Rect};
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};

const STEPS: usize = 12;

fn put(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

fn route(view_extra: &str, step_tag: &str) -> Workspace {
    route_with(view_extra, step_tag, false)
}

/// With `depot`, steps 3 to 6 sit in a container.
fn route_with(view_extra: &str, step_tag: &str, depot: bool) -> Workspace {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(root, "atlas.yaml", "format: atlas/0\nworkspace: r\n");
    put(
        root,
        "elements/r.yaml",
        "id: r\nkind: component\nname: Route\n",
    );
    if depot {
        put(
            root,
            "elements/r.depot.yaml",
            "id: r.depot\nkind: component\nname: Depot\nparent: r\n",
        );
    }
    for i in 1..=STEPS {
        let parent = if depot && (3..=6).contains(&i) {
            "r.depot"
        } else {
            "r"
        };
        put(
            root,
            &format!("elements/r.s{i:02}.yaml"),
            &format!(
                "id: r.s{i:02}\nkind: component\nname: Parcel step {i}\nparent: {parent}\n{step_tag}"
            ),
        );
    }
    // A side input: nothing points to it and it feeds step 8.
    put(
        root,
        "elements/r.scale.yaml",
        "id: r.scale\nkind: component\nname: Scale readings\nparent: r\n",
    );
    let mut links: Vec<(String, String)> = (1..STEPS)
        .map(|i| (format!("r.s{i:02}"), format!("r.s{:02}", i + 1)))
        .collect();
    links.push(("r.scale".to_owned(), "r.s08".to_owned()));
    for (from, to) in links {
        let id = format!("{from}--then--{to}");
        put(
            root,
            &format!("relations/{id}.yaml"),
            &format!("id: {id}\nfrom: {from}\nto: {to}\nlabel: hands over\n"),
        );
    }
    let inside = if depot { ", \"parent = r.depot\"" } else { "" };
    let mut view = format!("id: route\ntitle: Parcel route\ninclude: [\"parent = r\"{inside}]\n");
    writeln!(view, "{view_extra}").unwrap();
    put(root, "views/route.yaml", &view);
    load::load(root).unwrap().0
}

fn svg(ws: &Workspace, options: &Options) -> String {
    render_view_with(ws, "route", Format::Svg, options)
        .unwrap()
        .0
}

fn placed(ws: &Workspace, wrap: Option<u32>) -> Layout {
    let (text, _) = export::diagram_model_in(ws, "route", None).unwrap();
    let mut model = Model::parse(&text).unwrap();
    model.wrap = wrap;
    layout::layout_in(&model, FULL_VIEW, Density::Normal, Orientation::Layers).unwrap()
}

fn rect(l: &Layout, id: &str) -> Rect {
    l.nodes.iter().find(|n| n.id == id).unwrap().rect
}

fn meet(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// The label pill as the SVG draws it, with the narrowest width a label can have.
fn pills(l: &Layout) -> Vec<Rect> {
    l.edges
        .iter()
        .filter(|e| !e.label.is_empty())
        .map(|e| {
            let w = evocaslab_atlas_diagram::metrics::width(&e.label, 11, false) + 12;
            Rect {
                x: e.label_at.0 - w / 2,
                y: e.label_at.1 - 12,
                w,
                h: 16,
            }
        })
        .collect()
}

fn assert_no_overlap(l: &Layout) {
    for (i, a) in l.nodes.iter().enumerate() {
        for b in &l.nodes[i + 1..] {
            assert!(!meet(a.rect, b.rect), "boxes {} and {}", a.id, b.id);
        }
    }
    let pills = pills(l);
    for (i, a) in pills.iter().enumerate() {
        for b in &pills[i + 1..] {
            assert!(!meet(*a, *b), "labels at {a:?} and {b:?}");
        }
        for n in &l.nodes {
            assert!(!meet(*a, n.rect), "label at {a:?} on box {}", n.id);
        }
    }
    for n in &l.nodes {
        let r = n.rect;
        assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= l.width && r.y + r.h <= l.height);
    }
    for e in &l.edges {
        for &(x, y) in &e.points {
            assert!(
                x >= 0 && x <= l.width && y >= 0 && y <= l.height,
                "line {} to {} leaves the canvas at {x},{y}",
                e.from,
                e.to
            );
        }
    }
}

fn golden(name: &str, got: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        fs::write(&path, got).unwrap();
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), got, "{name}");
}

fn step(l: &Layout, i: usize) -> Rect {
    rect(l, &format!("r.s{i:02}"))
}

#[test]
fn the_default_stays_one_row() {
    let ws = route("", "");
    let l = placed(&ws, None);
    for i in 2..=STEPS {
        assert!(
            step(&l, i).x > step(&l, i - 1).x,
            "step {i} is further right"
        );
    }
    assert!(l.width > 2500, "{}", l.width);
    assert_no_overlap(&l);
    golden("route-default.svg", &svg(&ws, &Options::default()));
}

#[test]
fn a_wrapped_chain_reads_in_rows() {
    let ws = route("wrap: 4", "");
    let l = placed(&ws, Some(4));
    let mut above = 0;
    for row in 0..3 {
        let steps: Vec<Rect> = (1..=4).map(|k| step(&l, 4 * row + k)).collect();
        assert_eq!(steps[0].x, step(&l, 1).x, "each row starts at the left");
        assert!(steps.windows(2).all(|w| w[1].x > w[0].x), "row {row}");
        let top = steps.iter().map(|r| r.y).min().unwrap();
        assert!(top > above, "row {row} is wholly under the one before");
        above = steps.iter().map(|r| r.y + r.h).max().unwrap();
    }
    assert!(l.width < 1300, "{}", l.width);
    assert_no_overlap(&l);
    golden("route-wrapped.svg", &svg(&ws, &Options::default()));
}

#[test]
fn a_side_input_stays_next_to_its_step() {
    let l = placed(&route("", ""), Some(4));
    let side = rect(&l, "r.scale");
    assert_eq!(
        side.x,
        step(&l, 7).x,
        "in the column right before the step it feeds"
    );
    assert!(
        side.y > step(&l, 4).y + step(&l, 4).h && side.y + side.h < step(&l, 9).y,
        "in the same row"
    );
}

#[test]
fn a_container_over_a_row_break_gets_one_frame_per_row() {
    let ws = route_with("wrap: 4", "", true);
    let l = placed(&ws, Some(4));
    assert_eq!(l.groups.len(), 2, "{:?}", l.groups);
    for (frame, inside) in l.groups.iter().zip([[3, 4], [5, 6]]) {
        let f = frame.rect;
        for i in 1..=STEPS {
            let r = step(&l, i);
            if inside.contains(&i) {
                assert!(
                    r.x >= f.x && r.y >= f.y && r.x + r.w <= f.x + f.w && r.y + r.h <= f.y + f.h,
                    "step {i} inside its frame"
                );
            } else {
                assert!(!meet(r, f), "step {i} outside the frame");
            }
        }
    }
    assert!(!meet(l.groups[0].rect, l.groups[1].rect));
    assert_no_overlap(&l);
    let out = svg(&ws, &Options::default());
    assert!(
        out.matches("Depot · 2").count() >= 2,
        "each frame counts its own"
    );
}

#[test]
fn top_to_bottom_is_a_tall_strip() {
    let ws = route("direction: TB", "tags: [step]\n");
    let out = svg(&ws, &Options::default());
    let (w, h) = size(&out);
    assert!(h > w * 2, "a tall strip: {w}x{h}");
    let found = audit(&export::flow_chart(&ws, "route", None, false).unwrap());
    assert_eq!(
        (found.box_hits, found.label_hits),
        (0, 0),
        "{:?}",
        found.notes
    );
    golden("route-top-to-bottom.svg", &out);
}

fn size(svg: &str) -> (i64, i64) {
    let view = svg
        .split("viewBox=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let mut n = view.split(' ').skip(2).map(|v| v.parse().unwrap());
    (n.next().unwrap(), n.next().unwrap())
}

#[test]
fn one_model_renders_for_a_slide_and_for_a_phone() {
    let ws = route("", "");
    let target = |text: &str| Options {
        wrap: Some(text.parse::<Wrap>().unwrap()),
        ..Options::default()
    };
    let (w, h) = size(&svg(&ws, &target("16:9")));
    assert!(w * 10 >= h * 12 && w * 10 <= h * 25, "slide: {w}x{h}");
    let (w, h) = size(&svg(&ws, &target("9:16")));
    assert!(h > w, "phone: {w}x{h}");
}

#[test]
fn the_option_overrides_the_view_and_none_turns_it_off() {
    let ws = route("wrap: 4", "");
    let off = Options {
        wrap: Some("none".parse().unwrap()),
        ..Options::default()
    };
    assert_eq!(svg(&ws, &off), svg(&route("", ""), &Options::default()));
}

#[rstest]
#[case::zero("0")]
#[case::zero_height("16:0")]
#[case::a_word("wide")]
#[case::empty("")]
fn a_bad_wrap_is_refused_with_the_accepted_forms(#[case] bad: &str) {
    let error = bad.parse::<Wrap>().unwrap_err();
    assert!(error.contains("16:9"), "{bad}: {error}");
}

#[test]
fn a_flowchart_view_wraps_without_a_warning_and_one_that_cannot_says_so() {
    let ws = route("wrap: 4", "tags: [step]\n");
    let (_, notes) = render_view_with(&ws, "route", Format::Svg, &Options::default()).unwrap();
    assert!(notes.warnings.is_empty(), "{:?}", notes.warnings);
    // One row holds the whole chain: nothing to cut and nothing to say.
    let ws = route("wrap: 40", "tags: [step]\n");
    let (_, notes) = render_view_with(&ws, "route", Format::Svg, &Options::default()).unwrap();
    assert!(notes.warnings.is_empty(), "{:?}", notes.warnings);
    // A second arrow from the first step to the last crosses every place to cut.
    let mut chart = export::flow_chart(&ws, "route", None, false).unwrap();
    let mut skip = chart.edges[0].clone();
    skip.to = "r.s12".to_owned();
    chart.edges.push(skip);
    chart.wrap = Some(4);
    assert!(evocaslab_atlas_diagram::flow::cannot_wrap(&chart));
}

#[test]
fn a_long_flowchart_is_cut_into_rows_with_nothing_drawn_through() {
    for direction in ["LR", "TB"] {
        let ws = route(
            &format!("wrap: 4\ndirection: {direction}"),
            "tags: [step]\n",
        );
        let mut chart = export::flow_chart(&ws, "route", None, false).unwrap();
        assert_eq!(chart.wrap, Some(4));
        let (w, h) = evocaslab_atlas_diagram::flow::size(&chart);
        chart.wrap = None;
        let (one_w, one_h) = evocaslab_atlas_diagram::flow::size(&chart);
        if direction == "LR" {
            assert!(w < one_w && h > one_h, "{w}x{h} against {one_w}x{one_h}");
        } else {
            assert!(h < one_h && w > one_w, "{w}x{h} against {one_w}x{one_h}");
        }
        chart.wrap = Some(4);
        assert!(!evocaslab_atlas_diagram::flow::cannot_wrap(&chart));
        let found = audit(&chart);
        assert_eq!(found.box_hits, 0, "{direction}: {:?}", found.notes);
        assert_eq!(found.shared_labels, 0, "{direction}: {:?}", found.notes);
        assert_eq!(found.label_hits, 0, "{direction}: {:?}", found.notes);
    }
}

#[test]
fn direction_on_a_box_view_is_reported_as_ignored() {
    let boxes = evocaslab_atlas::validate::validate(&route("direction: TB", ""));
    assert!(
        boxes
            .iter()
            .any(|f| format!("{f:?}").contains("DirectionIgnored")),
        "{boxes:?}"
    );
    let flow = evocaslab_atlas::validate::validate(&route("direction: TB", "tags: [step]\n"));
    assert!(
        !flow
            .iter()
            .any(|f| format!("{f:?}").contains("DirectionIgnored")),
        "{flow:?}"
    );
}
