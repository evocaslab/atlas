//! The timeline view, on a made-up parcel depot.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use std::fs;
use std::path::Path;

use evocaslab_atlas::load::{self, Workspace};
use evocaslab_atlas::render::{self, Format};
use evocaslab_atlas::validate::validate;

fn put(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn depot(view: &str) -> Workspace {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(root, "atlas.yaml", "format: atlas/0\nworkspace: d\n");
    for (id, name) in [("d.pack", "Pack"), ("d.count", "Night count")] {
        put(
            root,
            &format!("elements/{id}.yaml"),
            &format!("id: {id}\nkind: component\nname: {name}\n"),
        );
    }
    put(root, "views/day.yaml", view);
    load::load(root).unwrap().0
}

const DAY: &str = "id: day\ntitle: One parcel\nstyle: timeline\nsteps:\n  - {element: d.pack, took: 1m30s, limit: 1m, note: median of a week}\n  - {element: d.count, limit: 2h}\n";

fn messages(ws: &Workspace) -> Vec<String> {
    validate(ws).iter().map(|f| f.message.clone()).collect()
}

#[test]
fn dev_flow_timeline_is_current() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/architecture/dev-flow");
    let (ws, findings) = load::load(&root).unwrap();
    assert_eq!(findings.len(), 0);
    assert_eq!(messages(&ws), Vec::<String>::new());
    let svg = render::render_view(&ws, "timeline", Format::Svg).unwrap().0;
    assert_eq!(svg, fs::read_to_string(root.join("timeline.svg")).unwrap());
}

#[test]
fn actors_share_lanes_and_unknown_times_stop_the_clock() {
    let ws = depot(
        "id: day
title: One parcel
style: timeline
steps:
  - {element: d.pack, actor: A & B, took: 90s}
  - {element: d.count, actor: Clerk}
  - {element: d.pack, actor: A & B, took: 30s}
",
    );
    assert_eq!(messages(&ws), Vec::<String>::new());
    let svg = render::render_view(&ws, "day", Format::Svg).unwrap().0;
    assert_eq!(svg.matches(">A &amp; B<").count(), 1);
    assert!(svg.contains(">Clerk<"));
    // The first and third bars return to the same lane at increasing times.
    for (x, y) in [(128, 100), (368, 148), (528, 100)] {
        assert!(svg.contains(&format!(r#"class="t-bar" x="{x}" y="{y}""#)));
    }
    assert!(svg.contains(">1 min 30 s<"));
    assert!(svg.contains(">?</"));
    assert!(svg.contains("not measured"));
    assert_eq!(svgward::inspect(&svg).unwrap(), Vec::<String>::new());
}

#[test]
fn a_timeline_view_renders_each_step_with_its_time_and_limit() {
    let ws = depot(DAY);
    assert_eq!(messages(&ws), Vec::<String>::new());
    let svg = render::render_view(&ws, "day", Format::Svg).unwrap().0;
    for said in [
        "One parcel",
        "1. Pack",
        "took 1 min 30 s · limit 1 min · OVER by 30 s",
        "median of a week",
        "2. Night count",
        "not measured · limit 2 h",
    ] {
        assert!(svg.contains(said), "{said}");
    }
    assert_eq!(svgward::inspect(&svg).unwrap(), Vec::<String>::new());
    let page = render::render_view(&ws, "day", Format::Html).unwrap().0;
    assert!(page.starts_with("<!DOCTYPE html>") && page.contains("<svg "));
}

#[test]
fn a_renamed_step_element_changes_the_timeline_view() {
    let old = depot(DAY);
    let mut new = depot(DAY);
    for element in &mut new.elements {
        if element.value.id == "d.pack" {
            element.value.name = "Wrap".to_owned();
        }
    }
    assert_eq!(
        evocaslab_atlas::diff::diff(&old, &new).changed_views,
        ["day"]
    );
}

#[test]
fn a_step_of_an_unknown_element_and_a_missing_list_are_findings() {
    let wrong = depot(&DAY.replace("d.pack", "d.lost"));
    assert!(messages(&wrong).iter().any(|m| m.contains("`d.lost`")));
    let empty = depot("id: day\ntitle: One parcel\nstyle: timeline\n");
    assert!(
        messages(&empty)
            .iter()
            .any(|m| m.contains("there are none"))
    );
}
