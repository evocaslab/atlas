//! Line quality of the agent-workflow flows (`tests/samples/workflow`): no line through a box, every crossing
//! bridged, no label on a line, a box or another label. Characterization first (baseline on 2026-11-10, before
//! bridges and routing: workflow 0 box hits, 3 unbridged crossings, 2 labels on a line; retire 1 box hit), then the
//! targets.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use std::path::Path;

use evocaslab_atlas::export::flow_chart;
use evocaslab_atlas::load;
use evocaslab_atlas_diagram::flow::{Audit, Corners, audit, render};

fn chart(view: &str) -> evocaslab_atlas_diagram::flow::FlowChart {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/workflow");
    let (ws, _) = load::load(&dir).unwrap();
    let mut c = flow_chart(&ws, view, None, false).unwrap();
    // The geometry tests read the corners of the path text; the rounded look has its own test below.
    c.corners = Corners::Sharp;
    c
}

fn report(view: &str) -> Audit {
    audit(&chart(view))
}

/// A lane that holds only the start dot stays a lane (the heading says who starts the flow, and the maintainer is a
/// role of its own) but is only as wide as the dot and its heading: it takes no room from the lanes that do work.
#[test]
fn a_lane_with_only_the_start_dot_is_narrow() {
    let svg = marked("workflow");
    let after_group = svg.split_once(r#"<g class="m-lane""#).unwrap().1;
    let head = after_group.split_once("<rect").unwrap().1;
    let width: i32 = head
        .split(r#"width=""#)
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap()
        .parse()
        .unwrap();
    let total: i32 = svg
        .split(r#"viewBox="0 0 "#)
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .unwrap()
        .parse()
        .unwrap();
    assert!(width <= 110, "the start lane is {width} wide");
    assert!(width * 8 < total, "{width} of {total}");
}

#[test]
fn crossings_do_not_rise() {
    // Baseline 2026-11-12: workflow 5, retire 1; the loop-lean fix took retire to 0.
    assert!(report("workflow").crossings <= 5);
    assert_eq!(report("retire").crossings, 0);
}

/// The loop back to "Gate" runs outside the Reviewer lane on purpose: the boxes between "Fix" and "Gate" and the
/// lines to them (UI yes, Findings no, Findings yes) stand in every inner column, so a lane between the columns
/// would cross three lines and add three bridges. The far lane has none.
#[test]
fn the_gate_loop_stays_outside_the_reviewer_lane_to_cross_nothing() {
    let svg = marked("workflow");
    let lp = arrow(&svg, "w.fix", "w.gate");
    let findings_x = arrow(&svg, "w.find", "w.fix")[0].0;
    let far = lp.iter().map(|p| p.0).max().unwrap();
    assert!(far > findings_x, "loop at {far}, Findings at {findings_x}");
    // Nothing else crosses it.
    let c = chart("workflow");
    let arcs = render(&c).matches(" A5,5 ").count();
    assert_eq!(arcs, audit(&c).crossings);
    assert!(
        lp.windows(2).all(|w| w[0].0 == w[1].0 || w[0].1 == w[1].1),
        "{lp:?}"
    );
}

#[test]
fn two_arrows_that_meet_at_one_target_share_one_horizontal() {
    let svg = marked("workflow");
    let ys = |from: &str| -> Vec<i32> {
        let p = arrow(&svg, from, "w.fix");
        let last = p.len() - 1;
        vec![p[last - 1].1]
    };
    assert_eq!(
        ys("w.green"),
        ys("w.find"),
        "Gate-red and Findings-yes join above Fix on one line, not 10 px apart"
    );
}

#[test]
fn no_label_of_the_sample_flows_sits_on_a_stretch_that_two_lines_use() {
    for view in ["workflow", "retire"] {
        let a = report(view);
        assert_eq!(a.shared_labels, 0, "{view}: {:#?}", a.notes);
    }
}

#[test]
fn every_guard_of_the_sample_flows_sits_by_its_decision() {
    for view in ["workflow", "retire"] {
        let a = report(view);
        assert_eq!(a.far_guards, 0, "{view}: {:#?}", a.notes);
    }
}

#[test]
fn the_workflow_flow_has_no_line_defects() {
    let a = report("workflow");
    assert_eq!(a.box_hits, 0, "{:#?}", a.notes);
    assert_eq!(a.unbridged, 0, "{:#?}", a.notes);
    assert_eq!(a.label_hits, 0, "{:#?}", a.notes);
}

#[test]
fn the_retire_flow_has_no_line_defects() {
    let a = report("retire");
    assert_eq!(a.box_hits, 0, "{:#?}", a.notes);
    assert_eq!(a.unbridged, 0, "{:#?}", a.notes);
    assert_eq!(a.label_hits, 0, "{:#?}", a.notes);
}

#[test]
fn lanes_follow_the_flow_not_the_element_names() {
    let titles: Vec<String> = chart("workflow")
        .lanes
        .into_iter()
        .map(|l| l.title)
        .collect();
    assert_eq!(
        titles,
        ["Maintainer", "Supervisor", "Worker", "Reviewer"],
        "the start, then who acts next, then who is called in later"
    );
}

#[test]
fn a_long_arrow_does_not_step_sideways_row_by_row() {
    let mut c = chart("workflow");
    c.marks = true;
    let svg = render(&c);
    let head = r#"<g class="m-edge" data-from="w.green" data-to="w.fix"><path d=""#;
    let (_, rest) = svg.split_once(head).expect("the gate-red arrow is drawn");
    let (path, _) = rest.split_once('"').unwrap();
    let pts: Vec<(i32, i32)> = path
        .split(['M', 'L'])
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (x, y) = s.split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect();
    let vertical = |w: &[(i32, i32)]| w[0].0 == w[1].0;
    let turns = pts
        .windows(3)
        .filter(|w| vertical(&w[..2]) != vertical(&w[1..]))
        .count();
    assert!(
        turns <= 8,
        "{turns} turns: a staircase has one jog per row\n{path}"
    );
}

#[test]
fn every_crossing_is_drawn_as_a_bridge() {
    for view in ["workflow", "retire"] {
        let c = chart(view);
        let a = audit(&c);
        let svg = render(&c);
        let arcs = svg.matches(" A5,5 ").count();
        assert_eq!(arcs, a.crossings, "{view}: one arc per crossing");
    }
}

/// The points of the drawn arrow from `from` to `to` (bridges skipped: a bridge keeps its piece straight).
fn arrow(svg: &str, from: &str, to: &str) -> Vec<(i32, i32)> {
    let head = format!(r#"<g class="m-edge" data-from="{from}" data-to="{to}"><path d=""#);
    let (_, rest) = svg.split_once(&head).unwrap();
    let (path, _) = rest.split_once('"').unwrap();
    let mut pts: Vec<(i32, i32)> = Vec::new();
    for part in path.split(['M', 'L']).filter(|s| !s.is_empty()) {
        // "x,y A5,5 0 0 1 x2,y2" ends where the bridge lands; the arc itself is not a turn.
        let last = part.rsplit(' ').next().unwrap();
        let (x, y) = last.split_once(',').unwrap();
        let p = (x.parse().unwrap(), y.parse().unwrap());
        if pts.last() != Some(&p) {
            pts.push(p);
        }
    }
    pts
}

fn marked(view: &str) -> String {
    let mut c = chart(view);
    c.marks = true;
    render(&c)
}

#[test]
fn a_chain_of_boxes_is_one_straight_line() {
    let svg = marked("workflow");
    for (from, to) in [
        ("w.pre", "w.slow"),
        ("w.slow", "w.park"),
        ("w.retro", "w.next"),
        ("w.next", "w.retire"),
        ("w.build", "w.gate"),
    ] {
        let pts = arrow(&svg, from, to);
        assert!(
            pts.len() == 2 && pts[0].0 == pts[1].0,
            "{from} -> {to} jogs sideways: {pts:?}"
        );
    }
}

#[test]
fn two_branches_of_one_decision_do_not_share_a_stretch() {
    let svg = marked("workflow");
    let pieces = |pts: Vec<(i32, i32)>| -> Vec<((i32, i32), (i32, i32))> {
        pts.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let overlap = |a: ((i32, i32), (i32, i32)), b: ((i32, i32), (i32, i32))| {
        let flat = |p: ((i32, i32), (i32, i32))| p.0.1 == p.1.1;
        let span = |p: ((i32, i32), (i32, i32)), along: bool| {
            if along {
                (p.0.0.min(p.1.0), p.0.0.max(p.1.0), p.0.1)
            } else {
                (p.0.1.min(p.1.1), p.0.1.max(p.1.1), p.0.0)
            }
        };
        if flat(a) != flat(b) {
            return false;
        }
        let ((a0, a1, ac), (b0, b1, bc)) = (span(a, flat(a)), span(b, flat(b)));
        ac == bc && a0.max(b0) < a1.min(b1)
    };
    for (decision, one, other) in [("w.find", "w.fix", "w.ship"), ("w.green", "w.hb", "w.fix")] {
        let a = pieces(arrow(&svg, decision, one));
        let b = pieces(arrow(&svg, decision, other));
        let shared = a.iter().any(|&p| b.iter().any(|&q| overlap(p, q)));
        assert!(
            !shared,
            "{decision}: the branches to {one} and {other} run on one stretch\n{a:?}\n{b:?}"
        );
    }
}

#[test]
fn atlas_views_draw_rounded_bends_and_sharp_stays_available() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/workflow");
    let (ws, _) = load::load(&dir).unwrap();
    let rounded = flow_chart(&ws, "workflow", None, false).unwrap();
    assert_eq!(
        rounded.corners,
        Corners::Rounded,
        "rounded is the Atlas default"
    );
    assert!(render(&rounded).contains(" Q"), "bends are arcs");
    let sharp = evocaslab_atlas_diagram::flow::FlowChart {
        corners: Corners::Sharp,
        ..rounded
    };
    assert!(!render(&sharp).contains(" Q"), "sharp keeps right angles");
    assert_eq!(
        audit(&sharp),
        audit(&chart("workflow")),
        "the audit reads the same lines either way"
    );
}

/// A tiny invented workspace with a branching flow, so the lines bend.
fn bend_workspace(view_extra: &str) -> TempDir {
    let dir = TempDir::new();
    let step = |id: &str| {
        format!(
            "id: {id}\nkind: component\nname: {}\ntags: [step]\n",
            id.to_uppercase()
        )
    };
    let rel = |a: &str, b: &str| format!("id: {a}--to--{b}\nfrom: {a}\nto: {b}\n");
    let files = [
        ("atlas.yaml", "format: atlas/0\nworkspace: t\n".to_owned()),
        ("elements/a.yaml", step("a")),
        ("elements/b.yaml", step("b")),
        ("elements/c.yaml", step("c")),
        ("elements/d.yaml", step("d")),
        ("relations/a--to--b.yaml", rel("a", "b")),
        ("relations/a--to--c.yaml", rel("a", "c")),
        ("relations/b--to--d.yaml", rel("b", "d")),
        ("relations/a--to--d.yaml", rel("a", "d")),
        (
            "views/v.yaml",
            format!("id: v\ntitle: V\nstyle: flow\ninclude: [\"kind = component\"]\n{view_extra}"),
        ),
    ];
    for (path, text) in files {
        let full = dir.0.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
    dir
}

struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "atlas-line-style-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        drop(std::fs::remove_dir_all(&p));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

fn svg_of(extra: &str) -> (String, Audit) {
    let dir = bend_workspace(extra);
    let (ws, _) = load::load(&dir.0).unwrap();
    let c = flow_chart(&ws, "v", None, false).unwrap();
    (render(&c), audit(&c))
}

#[test]
fn a_view_line_style_and_radius_are_honoured() {
    let (rounded, a_rounded) = svg_of("");
    assert!(rounded.contains(" Q"), "rounded is the default");
    let (sharp, a_sharp) = svg_of("line_style: sharp\n");
    assert!(!sharp.contains(" Q"), "sharp has no arcs");
    assert_eq!(a_rounded, a_sharp, "the audit reads the same lines");
    let (big, _) = svg_of("corner_radius: 14\n");
    assert_ne!(rounded, big, "a larger radius changes the arcs");
}

#[test]
fn validate_rejects_a_radius_out_of_range_and_names_the_view() {
    for bad in ["21", "-1"] {
        let dir = bend_workspace(&format!("corner_radius: {bad}\n"));
        let (ws, _) = load::load(&dir.0).unwrap();
        let findings = evocaslab_atlas::validate::validate(&ws);
        assert!(
            findings
                .iter()
                .any(|f| f.message.contains("view `v`") && f.message.contains("corner_radius")),
            "{findings:#?}"
        );
    }
}
