//! Flowchart views: shapes by tag, no chrome, the view direction, `--lang` texts, `style: c4` as the opt-out; UML
//! activity nodes, lanes, the call rake, `style: state` with guards, actions and composites, the legend.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use std::fs;
use std::path::Path;

use evocaslab_atlas::load;
use evocaslab_atlas::render::{Format, Options, render_view_with};

const FILES: &[(&str, &str)] = &[
    ("atlas.yaml", "format: atlas/0\nworkspace: f\n"),
    ("elements/f.yaml", "id: f\nkind: component\nname: Flow\n"),
    (
        "elements/f.ask.yaml",
        "id: f.ask\nkind: component\nname: Is it ready?\nparent: f\ntags: [decision]\nlabels: {uk: \"Готово?\"}\n",
    ),
    (
        "elements/f.go.yaml",
        "id: f.go\nkind: component\nname: Go on\nparent: f\ntags: [step]\n",
    ),
    (
        "elements/f.end.yaml",
        "id: f.end\nkind: component\nname: Done\nparent: f\ntags: [terminal]\n",
    ),
    (
        "relations/f.ask--yes--f.go.yaml",
        "id: f.ask--yes--f.go\nfrom: f.ask\nto: f.go\nlabel: \"yes\"\nlabels: {uk: \"так\"}\n",
    ),
    (
        "relations/f.ask--no--f.end.yaml",
        "id: f.ask--no--f.end\nfrom: f.ask\nto: f.end\nlabel: \"no\"\n",
    ),
    (
        "relations/f.go--loops--f.ask.yaml",
        "id: f.go--loops--f.ask\nfrom: f.go\nto: f.ask\nlabel: \"again, p <= 1\"\n",
    ),
    (
        "views/flow.yaml",
        "id: flow\ntitle: The flow\ninclude: [\"parent = f\"]\ndirection: LR\n",
    ),
    (
        "views/c4.yaml",
        "id: c4\ntitle: As boxes\ninclude: [\"parent = f\"]\nstyle: c4\n",
    ),
    // UML activity: initial, a step in a lane frame, a call, a fork, a note, a final node.
    (
        "elements/a.yaml",
        "id: a\nkind: component\nname: Activity\n",
    ),
    (
        "elements/a.ops.yaml",
        "id: a.ops\nkind: component\nname: Operator\nparent: a\ntags: [lane]\n",
    ),
    (
        "elements/a.start.yaml",
        "id: a.start\nkind: component\nname: Start\nparent: a\ntags: [initial]\n",
    ),
    (
        "elements/a.load.yaml",
        "id: a.load\nkind: component\nname: Load data\nparent: a.ops\n",
    ),
    (
        "elements/a.run.yaml",
        "id: a.run\nkind: component\nname: Run the flow\nparent: a\nlane: Machine\ncalls: flow\n",
    ),
    (
        "elements/a.split.yaml",
        "id: a.split\nkind: component\nname: Split\nparent: a\ntags: [fork]\nlane: Machine\n",
    ),
    (
        "elements/a.memo.yaml",
        "id: a.memo\nkind: component\nname: Runs once a day\nparent: a\ntags: [note]\n",
    ),
    (
        "elements/a.stop.yaml",
        "id: a.stop\nkind: component\nname: Stop\nparent: a\ntags: [final]\n",
    ),
    (
        "relations/a.start--then--a.load.yaml",
        "id: a.start--then--a.load\nfrom: a.start\nto: a.load\n",
    ),
    (
        "relations/a.load--then--a.run.yaml",
        "id: a.load--then--a.run\nfrom: a.load\nto: a.run\nguard: data ok\n",
    ),
    (
        "relations/a.run--then--a.split.yaml",
        "id: a.run--then--a.split\nfrom: a.run\nto: a.split\n",
    ),
    (
        "relations/a.split--then--a.stop.yaml",
        "id: a.split--then--a.stop\nfrom: a.split\nto: a.stop\n",
    ),
    (
        "relations/a.memo--about--a.run.yaml",
        "id: a.memo--about--a.run\nfrom: a.memo\nto: a.run\n",
    ),
    (
        "views/activity.yaml",
        "id: activity\ntitle: Activity\ninclude: [\"parent = a\", \"parent = a.ops\"]\nstyle: flow\nlegend: true\n",
    ),
    // A state machine with a composite state.
    ("elements/m.yaml", "id: m\nkind: component\nname: Machine\n"),
    (
        "elements/m.init.yaml",
        "id: m.init\nkind: component\nname: init\nparent: m\ntags: [initial]\n",
    ),
    (
        "elements/m.on.yaml",
        "id: m.on\nkind: component\nname: On\nparent: m\n",
    ),
    (
        "elements/m.on.idle.yaml",
        "id: m.on.idle\nkind: component\nname: Idle\nparent: m.on\n",
    ),
    (
        "elements/m.on.busy.yaml",
        "id: m.on.busy\nkind: component\nname: Busy\nparent: m.on\n",
    ),
    (
        "elements/m.off.yaml",
        "id: m.off\nkind: component\nname: Off\nparent: m\n",
    ),
    (
        "relations/m.init--to--m.on.idle.yaml",
        "id: m.init--to--m.on.idle\nfrom: m.init\nto: m.on.idle\n",
    ),
    (
        "relations/m.on.idle--job--m.on.busy.yaml",
        "id: m.on.idle--job--m.on.busy\nfrom: m.on.idle\nto: m.on.busy\nlabel: job\nguard: queue > 0\naction: take one\nguard-labels: {uk: \"черга > 0\"}\n",
    ),
    (
        "relations/m.on--stop--m.off.yaml",
        "id: m.on--stop--m.off\nfrom: m.on\nto: m.off\nlabel: stop\n",
    ),
    (
        "views/states.yaml",
        "id: states\ntitle: States\ninclude: [\"parent = m\", \"parent = m.on\"]\nstyle: state\n",
    ),
];

fn svg(options: &Options, view: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in FILES {
        let full = Path::new(dir.path()).join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
    let (ws, _) = load::load(dir.path()).unwrap();
    render_view_with(&ws, view, Format::Svg, options).unwrap().0
}

fn number_after(text: &str, key: &str) -> i32 {
    let at = text.find(key).unwrap() + key.len();
    text.get(at..)
        .unwrap_or_default()
        .split('"')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn a_view_with_flow_tags_is_drawn_as_a_flowchart() {
    let out = svg(&Options::default(), "flow");
    assert!(out.contains("<polygon"), "a decision is a diamond");
    for word in ["Program", "View:", "Legend", "<image", "<use"] {
        assert!(!out.contains(word), "{word} must not appear");
    }
    assert!(out.contains("again, p &lt;= 1"), "the glyph is plain ASCII");
    assert!(
        !out.contains("font-weight=\"bold\""),
        "no heading unless asked"
    );
    assert!(
        out.contains("<title>The flow</title>") && out.contains("aria-label=\"The flow\""),
        "the view title is the text alternative"
    );
}

#[test]
fn style_c4_keeps_the_box_drawing() {
    let c4 = svg(&Options::default(), "c4");
    assert_eq!(c4, svg(&Options::default(), "c4"), "deterministic");
    assert_ne!(c4, svg(&Options::default(), "flow"));
}

#[test]
fn lang_picks_the_translated_texts_and_falls_back() {
    let uk = Options {
        lang: Some("uk".into()),
        ..Options::default()
    };
    let out = svg(&uk, "flow");
    assert!(out.contains("Готово?") && out.contains("так"));
    assert!(out.contains("Go on"), "no uk text: the default one");
    let out = svg(&Options::default(), "flow");
    assert!(out.contains("Is it ready?") && !out.contains("Готово?"));
}

#[test]
fn the_view_direction_and_title_option_are_honoured() {
    let lr = svg(&Options::default(), "flow");
    let titled = svg(
        &Options {
            title: true,
            ..Options::default()
        },
        "flow",
    );
    assert!(titled.contains("font-weight=\"bold\"") && !lr.contains("font-weight=\"bold\""));
    assert!(
        number_after(&lr, "width=\"") > number_after(&lr, "height=\""),
        "LR is wider than tall"
    );
}

#[test]
fn activity_nodes_lanes_calls_and_legend() {
    let out = svg(&Options::default(), "activity");
    assert!(out.contains("[data ok]"), "the guard in brackets");
    assert!(
        out.contains(">Operator<") && out.contains(">Machine<"),
        "both lanes have a heading"
    );
    assert!(
        out.contains("<title>Run the flow (see: The flow)</title>"),
        "the call names the view it stands for"
    );
    assert!(
        out.contains("class=\"f-legend\""),
        "legend: true draws a legend"
    );
    assert!(
        out.contains("prefers-color-scheme: dark"),
        "auto theme follows the reader"
    );
    assert!(
        out.contains("stroke-dasharray"),
        "the note joins with a dotted line"
    );
    let dark = svg(
        &Options {
            theme: evocaslab_atlas_diagram::flow::Theme::Dark,
            ..Options::default()
        },
        "activity",
    );
    assert!(
        !dark.contains("prefers-color-scheme"),
        "a fixed theme has no media query"
    );
    assert_ne!(dark, out);
}

#[test]
fn state_view_draws_guards_actions_and_composites() {
    let out = svg(&Options::default(), "states");
    assert!(
        out.contains("job [queue &gt; 0] / take one"),
        "event [guard] / action: {out}"
    );
    assert!(
        out.contains("class=\"f-composite\""),
        "On is a composite state"
    );
    assert!(out.contains(">Idle<") && out.contains(">Busy<") && out.contains(">On<"));
    assert!(out.contains("<circle"), "the initial node is a dot");
    let uk = svg(
        &Options {
            lang: Some("uk".into()),
            ..Options::default()
        },
        "states",
    );
    assert!(uk.contains("[черга &gt; 0]"), "the guard in Ukrainian");
}

#[test]
fn interactive_marks_nodes_and_arrows_with_stable_ids_and_keeps_the_picture_without_it() {
    let plain = svg(&Options::default(), "flow");
    assert!(!plain.contains("<script") && !plain.contains("data-atlas-id"));
    let live = svg(
        &Options {
            interactive: true,
            lang: Some("uk".into()),
            ..Options::default()
        },
        "flow",
    );
    for want in [
        r#"data-atlas-id="f.ask""#,
        r#"data-atlas-id="f.ask--yes--f.go""#,
        r#"data-from="f.ask" data-to="f.go""#,
        "atlas-decision",
        "<script>",
        "Готово?",
    ] {
        assert!(live.contains(want), "missing {want}");
    }
    for bad in ["src=\"http", "href=\"http", "@import", "url(http"] {
        assert!(!live.contains(bad), "no network reference: {bad}");
    }
}

/// Every SVG view kind (flowchart, activity, state machine, boxes) carries the one highlight script under
/// `--interactive`, with the markup it reads, and none of it without; the picture stays complete and offline.
#[test]
fn every_view_kind_gets_the_path_highlight_script_only_when_asked() {
    let live = Options {
        interactive: true,
        ..Options::default()
    };
    for (view, node_class, edge_class) in [
        ("flow", "atlas-node", "atlas-edge"),
        ("activity", "atlas-node", "atlas-edge"),
        ("states", "atlas-node", "atlas-edge"),
        ("c4", r#"class="node""#, r#"class="edge""#),
    ] {
        let plain = svg(&Options::default(), view);
        assert!(
            !plain.contains("<script") && !plain.contains("atlas-pinned"),
            "{view}: the plain picture has no script"
        );
        let out = svg(&live, view);
        for want in [
            node_class,
            edge_class,
            "<script><![CDATA[",
            "atlas-pinned",
            "Escape",
            "ArrowRight",
            "aria-pressed",
            "prefers-reduced-motion:no-preference",
        ] {
            assert!(out.contains(want), "{view}: missing {want}");
        }
        assert_eq!(out.matches("<script>").count(), 1, "{view}: one script");
        assert_eq!(out.matches("</svg>").count(), 1, "{view}");
        assert!(
            out.trim_end().ends_with("</svg>"),
            "{view}: script inside the svg"
        );
        for bad in [
            "src=\"http",
            "href=\"http",
            "@import",
            "url(http",
            "xlink:href=\"http",
        ] {
            assert!(!out.contains(bad), "{view}: no network reference: {bad}");
        }
        // Without the script the picture is the same drawing: stripping the added parts gives the plain SVG
        // (flows add data attributes and class hooks, so only the C4 drawing is compared byte for byte).
        if view == "c4" {
            assert_eq!(
                evocaslab_atlas_diagram::interactive::embed(&plain),
                out,
                "{view}"
            );
        }
    }
}

/// `languages:` declared: a view that shows a text without a text in each other language gets one warning per file.
#[test]
fn strict_warns_for_each_declared_language_a_visible_text_lacks() {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in FILES {
        let full = Path::new(dir.path()).join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
    fs::write(
        dir.path().join("atlas.yaml"),
        "format: atlas/0\nworkspace: f\nlanguages: [en, uk]\n",
    )
    .unwrap();
    let (ws, _) = load::load(dir.path()).unwrap();
    let found = evocaslab_atlas::validate::validate(&ws);
    let gaps: Vec<&str> = found
        .iter()
        .filter(|f| f.message.contains("no `uk` text"))
        .map(|f| f.file.as_str())
        .collect();
    assert!(gaps.contains(&"elements/f.go.yaml"), "{gaps:?}");
    assert!(
        gaps.contains(&"relations/f.ask--no--f.end.yaml"),
        "{gaps:?}"
    );
    assert!(!gaps.contains(&"elements/f.ask.yaml"), "it has a uk name");
    // Without `languages:` nothing is demanded.
    fs::write(
        dir.path().join("atlas.yaml"),
        "format: atlas/0\nworkspace: f\n",
    )
    .unwrap();
    let (ws, _) = load::load(dir.path()).unwrap();
    assert!(
        evocaslab_atlas::validate::validate(&ws)
            .iter()
            .all(|f| !f.message.contains("no `uk` text"))
    );
}
