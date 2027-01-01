//! Behaviour diagrams (flowchart, state, sequence): parsing, validation, determinism and golden SVGs.
//! The four flow and state fixtures are made-up library diagrams (data flow, event loop, shelving, damage states).

use std::path::{Path, PathBuf};

use evocaslab_atlas_diagram::behavior::{self, Behavior};

const FIXTURES: [&str; 6] = [
    "data-flow",
    "event-loop",
    "shelving",
    "damage-states",
    "sign-in",
    "i18n",
];

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/behavior")
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn load(name: &str) -> Behavior {
    Behavior::load(&dir().join(format!("{name}.diagram.yaml"))).unwrap()
}

fn problems(text: &str) -> Vec<String> {
    match Behavior::parse(text) {
        Ok(b) => behavior::validate(&b),
        Err(e) => vec![e.to_string()],
    }
}

#[test]
fn fixtures_are_valid() {
    for name in FIXTURES {
        assert_eq!(
            behavior::validate(&load(name)),
            Vec::<String>::new(),
            "{name}"
        );
    }
}

#[test]
fn rendering_is_deterministic() {
    for name in FIXTURES {
        let b = load(name);
        assert_eq!(
            behavior::render_svg(&b).ok(),
            behavior::render_svg(&b).ok(),
            "{name}"
        );
    }
}

#[test]
fn svg_has_title_description_and_every_label() {
    for name in FIXTURES {
        let b = load(name);
        let svg = behavior::render_svg(&b).unwrap_or_default();
        assert!(svg.contains("role=\"img\""), "{name}");
        assert!(svg.contains("<title"), "{name}");
        assert!(svg.contains("<desc"), "{name}");
        for node in &b.nodes {
            for part in node.label.split('\n') {
                let first = part.split_whitespace().next().unwrap_or("");
                assert!(
                    svg.contains(&first.replace('&', "&amp;").replace('<', "&lt;")),
                    "{name}: {part}"
                );
            }
        }
    }
}

#[test]
fn golden_svgs() {
    for name in FIXTURES {
        let svg = behavior::render_svg(&load(name)).unwrap_or_default();
        let path = dir().join(format!("golden-{name}.svg"));
        if std::env::var_os("UPDATE_GOLDEN").is_some() {
            std::fs::write(&path, &svg).unwrap_or_default();
        }
        let want = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            svg == want,
            "{name}: layout changed; rerun with UPDATE_GOLDEN=1 and look at the SVG"
        );
    }
}

#[test]
fn information_model_is_not_a_behaviour() {
    let info = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/model.diagram.yaml"),
    )
    .unwrap_or_default();
    assert_ne!(info, "");
    assert!(!behavior::is_behavior(&info));
    for name in FIXTURES {
        let text =
            std::fs::read_to_string(dir().join(format!("{name}.diagram.yaml"))).unwrap_or_default();
        assert!(behavior::is_behavior(&text), "{name}");
    }
}

const FLOW: &str = r#"
kind: flowchart
title: "T"
nodes:
  - {id: a, label: "A"}
  - {id: d, label: "D", shape: decision}
  - {id: b, label: "B"}
  - {id: c, label: "C"}
edges:
  - {from: a, to: d}
  - {from: d, to: b, label: "yes"}
  - {from: d, to: c, label: "no"}
"#;

#[test]
fn small_flowchart_is_valid() {
    assert_eq!(problems(FLOW), Vec::<String>::new());
}

/// Two self-loops on `a`, in this order, and `b` beside it: the picture's width.
#[expect(clippy::panic, reason = "test helper")]
fn two_loops_width(first: &str, second: &str) -> String {
    let text = format!(
        r#"
kind: flowchart
title: "T"
nodes:
  - {{id: root, label: "R"}}
  - {{id: a, label: "A"}}
  - {{id: b, label: "B"}}
edges:
  - {{from: root, to: a}}
  - {{from: root, to: b}}
  - {{from: a, to: a, label: "{first}"}}
  - {{from: a, to: a, label: "{second}"}}
"#
    );
    assert_eq!(problems(&text), Vec::<String>::new());
    let svg = Behavior::parse(&text)
        .ok()
        .and_then(|b| behavior::render_svg(&b).ok())
        .unwrap_or_default();
    let width = svg
        .split_once(r#" width=""#)
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(w, _)| w.to_owned());
    width.unwrap_or_else(|| panic!("no width: {svg}"))
}

#[test]
fn a_narrow_self_loop_does_not_shrink_the_room_of_a_wider_one() {
    let wide = "a very long event name here";
    assert_eq!(two_loops_width(wide, "x"), two_loops_width("x", wide));
}

#[test]
fn unlabelled_decision_exit_is_refused() {
    let found = problems(&FLOW.replace(", label: \"no\"", ""));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains('d'), "{found:?}");
}

#[test]
fn unknown_node_in_an_edge_is_refused() {
    let found = problems(&FLOW.replace("to: c,", "to: zzz,"));
    assert!(found.iter().any(|p| p.contains("zzz")), "{found:?}");
}

#[test]
fn duplicate_and_bad_ids_are_refused() {
    let dup = problems(&FLOW.replace("id: c,", "id: b,"));
    assert!(
        dup.iter()
            .any(|p| p.contains("twice") || p.contains("duplicate") || p.contains("unique")),
        "{dup:?}"
    );
    let bad = problems(&FLOW.replace("id: c,", "id: \"c d\","));
    assert_ne!(bad, Vec::<String>::new());
}

#[test]
fn unknown_field_and_wrong_kind_are_refused() {
    assert_ne!(
        problems(&FLOW.replace("title: \"T\"", "title: \"T\"\ncolour: red")),
        Vec::<String>::new()
    );
    assert_ne!(
        problems(&FLOW.replace("kind: flowchart", "kind: pie")),
        Vec::<String>::new()
    );
}

#[test]
fn sequence_with_unknown_participant_is_refused() {
    let text = r#"
kind: sequence
title: "S"
participants:
  - {id: a, label: "A"}
  - {id: b, label: "B"}
steps:
  - {from: a, to: q, label: "x"}
"#;
    let found = problems(text);
    assert!(found.iter().any(|p| p.contains('q')), "{found:?}");
}

#[test]
fn flowchart_fields_on_a_sequence_are_refused() {
    let text = r#"
kind: sequence
title: "S"
participants:
  - {id: a, label: "A"}
steps:
  - {from: a, to: a, label: "x"}
nodes:
  - {id: n, label: "N"}
"#;
    assert_ne!(problems(text), Vec::<String>::new());
}

#[test]
fn start_with_an_incoming_edge_is_refused() {
    let text = r#"
kind: state
title: "S"
nodes:
  - {id: s, shape: start}
  - {id: a, label: "A"}
edges:
  - {from: s, to: a}
  - {from: a, to: s}
"#;
    assert_ne!(problems(text), Vec::<String>::new());
}

#[test]
fn self_loops_and_cycles_render() {
    let text = r#"
kind: state
title: "Loop"
nodes:
  - {id: a, label: "A"}
  - {id: b, label: "B"}
edges:
  - {from: a, to: b, label: "go"}
  - {from: b, to: a, label: "back"}
  - {from: a, to: a, label: "stay"}
"#;
    let b = Behavior::parse(text).unwrap_or_else(|e| panic!("{e}"));
    let svg = behavior::render_svg(&b).unwrap_or_default();
    assert!(svg.contains("stay") && svg.contains("back"));
}

#[expect(clippy::panic, reason = "test helper")]
fn i18n_svg(lang: Option<&str>) -> String {
    let text = std::fs::read_to_string(dir().join("i18n.diagram.yaml")).unwrap_or_default();
    let b = Behavior::parse_lang(&text, lang).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(behavior::validate(&b), Vec::<String>::new());
    behavior::render_svg(&b).unwrap_or_default()
}

#[test]
fn content_follows_the_requested_language_with_fallbacks() {
    let default = i18n_svg(None);
    assert!(default.contains("Початок") && default.contains(r#"lang="uk""#));
    let en = i18n_svg(Some("en"));
    assert!(en.contains("Password correct?") && en.contains(r#"lang="en""#));
    // no `en` for "Впустити": the default language; a plain string stays as it is
    assert!(en.contains("Впустити") && en.contains("Deny"));
    // a regional code falls back to its base language, an unknown one to the default
    assert_eq!(i18n_svg(Some("en-GB")).replace("en-GB", "en"), en);
    assert!(i18n_svg(Some("de")).contains("Початок"));
}

#[test]
fn translations_need_a_default_language() {
    let no_lang = FLOW.replace("title: \"T\"", "title: {en: \"T\", uk: \"Т\"}");
    let found = problems(&no_lang);
    assert!(found.iter().any(|p| p.contains("lang")), "{found:?}");
    let missing = no_lang.replace("kind: flowchart", "kind: flowchart\nlang: de");
    let found = problems(&missing);
    assert!(found.iter().any(|p| p.contains("`de`")), "{found:?}");
    let ok = no_lang.replace("kind: flowchart", "kind: flowchart\nlang: uk");
    assert_eq!(problems(&ok), Vec::<String>::new());
}

#[test]
fn committed_schema_is_current() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/behavior.schema.json");
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == evocaslab_atlas_diagram::schema::behavior_json(),
        "schemas/behavior.schema.json is stale: run `cargo run -p evocaslab-atlas-diagram -- schema --behavior -o crates/diagram/schemas/behavior.schema.json`"
    );
}

#[expect(clippy::panic, reason = "test helper")]
fn drawn(text: &str) -> String {
    assert_eq!(problems(text), Vec::<String>::new());
    Behavior::parse(text)
        .ok()
        .and_then(|b| behavior::render_svg(&b).ok())
        .unwrap_or_else(|| panic!("no picture: {text}"))
}

/// The points of every `attr="..."` value that follows `tag`.
fn point_lists(svg: &str, tag: &str, attr: &str) -> Vec<Vec<(i32, i32)>> {
    svg.split(tag)
        .skip(1)
        .filter_map(|s| s.split_once(attr)?.1.split('"').next())
        .map(|list| {
            let numbers: Vec<i32> = list
                .split(|c: char| !(c.is_ascii_digit() || c == '-'))
                .filter_map(|v| v.parse().ok())
                .collect();
            let (pairs, _) = numbers.as_chunks::<2>();
            pairs.iter().copied().map(<(i32, i32)>::from).collect()
        })
        .collect()
}

#[test]
fn two_self_loops_of_one_node_run_apart() {
    let svg = drawn(
        r#"
kind: state
title: "T"
nodes:
  - {id: a, label: "A"}
edges:
  - {from: a, to: a, label: "one"}
  - {from: a, to: a, label: "two"}
"#,
    );
    let paths = point_lists(&svg, "<path d=", "\"");
    let loops: Vec<&Vec<(i32, i32)>> = paths.iter().filter(|p| p.len() == 4).collect();
    assert_eq!(loops.len(), 2, "{svg}");
    let (first, second) = (loops[0], loops[1]);
    assert!(
        first[0].1.max(first[3].1) < second[0].1.min(second[3].1),
        "{first:?} {second:?}"
    );
}

#[test]
fn a_decisions_self_loop_touches_the_diamond() {
    let svg = drawn(
        r#"
kind: flowchart
title: "T"
nodes:
  - {id: ready, label: "Ready yet?", shape: decision}
  - {id: done, label: "Done", shape: terminal}
edges:
  - {from: ready, to: ready, label: "no"}
  - {from: ready, to: done, label: "yes"}
"#,
    );
    let diamond = point_lists(&svg, "<polygon", "points=\"").remove(0);
    let right = diamond[1].0;
    let paths = point_lists(&svg, "<path d=", "\"");
    let own = paths.iter().find(|p| p.len() == 4);
    assert!(
        own.is_some_and(|p| p[0].0 < right && p[3].0 < right),
        "{own:?} {right}"
    );
}

#[test]
fn neighbouring_decisions_leave_room_for_their_side_stems() {
    let svg = drawn(
        r#"
kind: flowchart
title: "T"
nodes:
  - {id: r, label: "R", shape: decision}
  - {id: d1, label: "D1", shape: decision}
  - {id: d2, label: "D2", shape: decision}
  - {id: a, label: "A"}
  - {id: b, label: "B"}
  - {id: c, label: "C"}
edges:
  - {from: r, to: d1, label: "no"}
  - {from: r, to: d2, label: "yes"}
  - {from: d1, to: a, label: "no"}
  - {from: d1, to: b, label: "yes"}
  - {from: d2, to: b, label: "no"}
  - {from: d2, to: c, label: "yes"}
"#,
    );
    let diamonds: Vec<Vec<(i32, i32)>> = point_lists(&svg, "<polygon", "points=\"")
        .into_iter()
        .filter(|p| p.len() == 4)
        .collect();
    let (left, right) = (&diamonds[1], &diamonds[2]);
    let (left, right) = if left[1].0 < right[1].0 {
        (left, right)
    } else {
        (right, left)
    };
    assert!(right[3].0 - left[1].0 >= 36, "{diamonds:?}");
}
