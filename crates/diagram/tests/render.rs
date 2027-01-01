//! Validation, determinism and the golden SVG of the pilot model.

use std::path::{Path, PathBuf};

use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::{RenderError, html, layout, render_svg, validate};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// The full fixture model: an invented bookshop stock pipeline.
fn pipeline_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pipeline/model.diagram.yaml")
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn model() -> Model {
    Model::load(&fixture("model.diagram.yaml")).unwrap()
}

const SMALL: &str = r##"
title: "T"
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: d, kind: document, role: collector, label: "D", sources: [a]}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: d, to: o, label: "x"}
"##;

fn refused(text: &str) -> bool {
    !problems(text).is_empty()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn problems(text: &str) -> Vec<String> {
    validate::validate(&Model::parse(text).unwrap())
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn pilot_model_is_valid() {
    assert_eq!(validate::validate(&model()), vec![]);
}

#[test]
fn small_model_is_valid() {
    assert_eq!(problems(SMALL), Vec::<String>::new());
}

#[test]
fn node_without_source_fails_with_a_hint() {
    let text = SMALL.replace(", sources: [a]", "");
    let found = problems(&text);
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("node d: no source"), "{found:?}");
    assert!(found[0].contains("unknown: true"), "{found:?}");
}

#[test]
fn unknown_flag_satisfies_the_rule() {
    let text = SMALL.replace("sources: [a]", "unknown: true");
    assert_eq!(problems(&text), Vec::<String>::new());
    let svg = render_svg(&Model::parse(&text).unwrap(), "full").unwrap();
    assert!(svg.contains("Джерело невідоме"));
    // One box: the "source unknown" node and its dotted line are still drawn.
    assert!(svg.contains(r#"data-id="unknown""#));
    assert!(svg.contains(r#"data-source="unknown""#));
    assert!(svg.contains("#7B3294"));
    assert!(svg.contains("stroke-dasharray"));
}

/// A structure picture (no source names anywhere, as atlas exports a table view) needs no sources and draws no
/// "source unknown" node.
#[test]
fn a_model_without_lineage_has_no_unknown_source() {
    let text = r#"
title: "Tables"
nodes:
  - {id: t1, kind: datum, role: collector, label: "users"}
  - {id: t2, kind: datum, role: collector, label: "orders"}
  - {id: t3, kind: datum, role: output, label: "invoices"}
edges:
  - {from: t1, to: t3, label: "id"}
  - {from: t2, to: t3, label: "id"}
"#;
    assert_eq!(problems(text), Vec::<String>::new());
    let svg = render_svg(&Model::parse(text).unwrap(), "full").unwrap();
    assert!(!svg.contains("Джерело невідоме"), "unknown source drawn");
    assert!(!svg.contains("#7B3294"), "unknown colour used");
}

/// Many boxes with an unknown source: no fan of lines from one big node, only each box's dotted border and one key
/// entry.
#[test]
fn many_unknown_boxes_get_a_border_not_a_fan() {
    let mut text = String::from(
        "title: \"T\"\nlang: uk\nnodes:\n  - {id: a, kind: source, label: \"A\", color: \"#E69F00\"}\n",
    );
    text.extend((0..6).map(|i| {
        format!("  - {{id: d{i}, kind: datum, role: collector, label: \"D{i}\", unknown: true}}\n")
    }));
    text.push_str("  - {id: k, kind: document, role: collector, label: \"K\", sources: [a]}\n");
    assert_eq!(problems(&text), Vec::<String>::new());
    let svg = render_svg(&Model::parse(&text).unwrap(), "full").unwrap();
    assert_eq!(
        svg.matches("Джерело невідоме").count(),
        1,
        "only the key entry"
    );
    assert_eq!(
        svg.matches(r#"class="lgu""#).count(),
        1,
        "one dotted-box key sample"
    );
    assert!(
        !svg.contains(r#"data-source="unknown""#),
        "no line from an unknown node"
    );
    assert!(!svg.contains(r#"data-id="unknown""#), "no unknown node");
    assert_eq!(
        svg.matches(r#"class="trunk""#).count(),
        1,
        "only the line from `a`"
    );
}

#[test]
fn unknown_and_sources_together_fail() {
    let text = SMALL.replace("sources: [a]", "sources: [a], unknown: true");
    assert!(problems(&text).iter().any(|p| p.contains("both")));
}

#[test]
fn bad_references_fail() {
    assert!(
        problems(&SMALL.replace("sources: [a]", "sources: [zzz]"))
            .iter()
            .any(|p| p.contains("`zzz`"))
    );
    assert!(
        problems(&SMALL.replace("to: o", "to: nope"))
            .iter()
            .any(|p| p.contains("not a node"))
    );
    assert!(
        problems(&SMALL.replace("#E69F00", "orange"))
            .iter()
            .any(|p| p.contains("#RRGGBB"))
    );
    assert!(
        problems(&SMALL.replace("edges:\n  - {from: d, to: o, label: \"x\"}", "edges: []"))
            .iter()
            .any(|p| p.contains("nobody feeds"))
    );
}

#[test]
fn strict_yaml_refuses_unknown_fields_and_anchors() {
    Model::parse(&SMALL.replace("title: \"T\"", "title: \"T\"\nextra: 1")).unwrap_err();
    Model::parse(&SMALL.replace("title: \"T\"", "title: &t \"T\"")).unwrap_err();
}

#[test]
fn unknown_view_is_an_error() {
    assert!(matches!(
        layout::layout(&model(), "nope"),
        Err(RenderError::UnknownView(_))
    ));
}

#[test]
fn same_input_gives_byte_identical_svg() {
    let a = render_svg(&model(), "full").unwrap();
    let b = render_svg(&model(), "full").unwrap();
    assert_eq!(a, b);
    let c = render_svg(
        &Model::load(&fixture("model.diagram.yaml")).unwrap(),
        "full",
    )
    .unwrap();
    assert_eq!(a, c);
}

#[test]
fn views_filter_nodes() {
    let full = render_svg(&model(), "full").unwrap();
    let mgmt = render_svg(&model(), "management").unwrap();
    let ops = render_svg(&model(), "operators").unwrap();
    assert!(full.contains("Management summary") && mgmt.contains("Management summary"));
    assert!(!ops.contains("Management summary"));
    assert!(!mgmt.contains("Review lists") && ops.contains("Review lists"));
    assert!(
        !mgmt.contains("Stock Engine</text>"),
        "operators-only node leaked into management"
    );
    assert!(mgmt.len() < full.len());
}

#[test]
fn every_trunk_has_a_label_and_a_branch() {
    let l = layout::layout(&model(), "full").unwrap();
    assert_eq!(l.trunks.len(), 8);
    assert!(
        l.trunks
            .iter()
            .all(|t| !t.branches.is_empty() && !t.label.is_empty())
    );
    // Dotted lines are the unknown source only.
    assert_eq!(l.trunks.iter().filter(|t| t.dotted).count(), 1);
}

#[test]
fn html_is_self_contained_with_a_panel() {
    let m = model();
    let l = layout::layout(&m, "operators").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    assert!(page.contains("<svg") && page.contains("id=\"p\"") && page.contains("const I="));
    assert!(
        page.matches("http://").count() <= 2
            && page.matches("http://www.w3.org/2000/svg").count()
                == page.matches("http://").count(),
        "only the SVG namespace may be an http URL"
    );
    assert!(!page.contains("src=") && !page.contains("<link") && !page.contains("<script src"));
    assert!(
        page.contains("Daily sales"),
        "example text is in the panel data"
    );
}

/// The SVG's own title and description must not share an id with the page's tooltip (`t`) or picture box (`d`):
/// `getElementById("t")` once found the SVG title and the tooltip showed as a plain browser tooltip.
#[test]
fn page_ids_are_unique() {
    let m = model();
    let l = layout::layout(&m, "operators").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    for id in ["t", "d", "p"] {
        assert_eq!(page.matches(&format!("id=\"{id}\"")).count(), 1, "id {id}");
    }
}

/// Two toolbar buttons once shared `id="fa"`, so «➕ Додати» was never shown. Every static id is unique.
#[test]
fn toolbar_ids_are_all_unique() {
    let m = model();
    let l = layout::layout(&m, "operators").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    let toolbar = page.split("<div id=\"d\"").next().unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for part in toolbar.split(" id=\"").skip(1) {
        let id = part.split('"').next().unwrap();
        assert!(seen.insert(id.to_owned()), "duplicate id {id}");
    }
}

/// The interactive extras: path focus, PNG scale, orientation, table view, copy link, live region, print sheet and the
/// share-link script are all in the page.
#[test]
fn page_has_the_view_controls() {
    let m = model();
    let l = layout::layout(&m, "operators").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    let toolbar = page.split("<div id=\"d\"").next().unwrap();
    for id in ["sp", "xk", "ob", "tv", "lk", "live", "mm"] {
        assert!(toolbar.contains(&format!(" id=\"{id}\"")), "missing #{id}");
    }
    // the orientation button waits for the wasm, the table view starts closed
    assert!(toolbar.contains("id=\"ob\" hidden"));
    assert!(page.contains("<div id=\"tbl\" hidden>"));
    assert!(page.contains("aria-live=\"polite\""));
    for scale in ["value=\"1\"", "value=\"2\" selected", "value=\"3\""] {
        assert!(toolbar.contains(scale), "PNG scale option {scale}");
    }
    assert!(page.contains("@media print"));
    assert!(page.contains("orientation:ORI"));
    assert!(page.contains("history.replaceState"));
    assert!(page.contains("function buildTable"));
    assert!(page.contains("function zoomAt"));
}

/// The page asks through its own modal dialogs (`dlg`), never `prompt`, `confirm` or `alert`.
#[test]
fn page_has_no_native_dialogs() {
    let m = model();
    let l = layout::layout(&m, "operators").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    for call in ["prompt(", "confirm(", "alert("] {
        assert!(!page.contains(call), "native {call}");
    }
}

#[test]
fn a_powerpoint_part_gets_its_own_tag() {
    let plain = std::fs::read_to_string(pipeline_path()).unwrap();
    let ppt = plain.replacen("format: word", "format: powerpoint", 1);
    let count = |y: &str| {
        render_svg(&Model::parse(y).unwrap(), "full")
            .unwrap()
            .matches(">PPT<")
            .count()
    };
    assert_eq!(
        count(&ppt),
        count(&plain) + 2,
        "one box more carries the tag, and the key shows the format now in use"
    );
}

#[test]
fn golden_svg() {
    let svg = render_svg(&model(), "full").unwrap();
    let path = fixture("golden-full.svg");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &svg).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        svg, want,
        "layout changed; rerun with UPDATE_GOLDEN=1 and look at the SVG"
    );
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn pipeline() -> Model {
    Model::load(&pipeline_path()).unwrap()
}

#[test]
fn pipeline_model_renders_in_every_view() {
    let m = pipeline();
    for view in ["full", "management", "operators"] {
        let svg = render_svg(&m, view).unwrap();
        assert!(
            svg.starts_with("<svg") && svg.contains("Stock Engine"),
            "{view}"
        );
    }
}

#[test]
fn no_label_is_wider_than_its_box() {
    for m in [model(), pipeline()] {
        let l = layout::layout(&m, "full").unwrap();
        for n in &l.nodes {
            let bold = matches!(n.shape, layout::Shape::Source);
            for line in &n.lines {
                let w = evocaslab_atlas_diagram::metrics::width(line, 13, bold);
                assert!(
                    w <= n.rect.w - 8,
                    "{line:?} is {w} px in a {} px box ({})",
                    n.rect.w,
                    n.id
                );
            }
        }
    }
}

/// Parse `#RRGGBB` into linear-light `[r, g, b]` in 0..=1.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn linear(hex: &str) -> [f64; 3] {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap();
    [16, 8, 0].map(|shift| {
        let c = f64::from((n >> shift) & 0xFF) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn dot(r: [f64; 3], c: [f64; 3]) -> f64 {
    r[2].mul_add(c[2], r[1].mul_add(c[1], r[0] * c[0]))
}

/// Machado et al. 2009 deuteranopia matrix (severity 1.0) on linear RGB.
fn deuteranopia(c: [f64; 3]) -> [f64; 3] {
    let m = [
        [0.367_322, 0.860_646, -0.227_968],
        [0.280_085, 0.672_501, 0.047_413],
        [-0.011_820, 0.042_940, 0.968_881],
    ];
    m.map(|r| dot(r, c).clamp(0.0, 1.0))
}

fn luminance(c: [f64; 3]) -> f64 {
    dot([0.2126, 0.7152, 0.0722], c)
}

#[test]
fn divisions_are_told_apart_without_colour() {
    let l = layout::layout(&pipeline(), "full").unwrap();
    // Cue 1: a distinct marker shape per trunk (the unknown source included).
    let mut marks: Vec<usize> = l.trunks.iter().map(|t| t.mark).collect();
    marks.sort_unstable();
    marks.dedup();
    assert_eq!(marks.len(), l.trunks.len(), "two trunks share a marker");
    let shapes: std::collections::BTreeSet<String> = (0..l.trunks.len())
        .map(|i| evocaslab_atlas_diagram::svg::marker(0, 0, i, "#000000"))
        .collect();
    assert_eq!(shapes.len(), l.trunks.len(), "markers draw the same shape");
    // Cue 2: the unknown source (shared by all unknown nodes) is the only dotted one.
    let has_unknown = pipeline().nodes.iter().any(|n| n.unknown);
    assert_eq!(
        l.trunks.iter().filter(|t| t.dotted).count(),
        usize::from(has_unknown)
    );
    // Cue 3: every trunk starts at a labelled box (the label is the division name).
    assert!(l.trunks.iter().all(|t| !t.label.is_empty()));
}

#[test]
fn colours_stay_apart_for_deuteranopia_or_are_backed_by_a_marker() {
    // Colours that collapse under deuteranopia or in greyscale are allowed only because the marker
    // shape differs; the fixture palette is Okabe-Ito, so most pairs stay apart anyway.
    let l = layout::layout(&pipeline(), "full").unwrap();
    let sim: Vec<([f64; 3], f64)> = l
        .trunks
        .iter()
        .map(|t| {
            let c = deuteranopia(linear(&t.color));
            (c, luminance(linear(&t.color)))
        })
        .collect();
    let mut close_pairs = 0;
    for (i, a) in sim.iter().enumerate() {
        for (j, b) in sim.iter().enumerate().skip(i + 1) {
            let d = (0..3)
                .map(|k| (a.0[k] - b.0[k]).powi(2))
                .sum::<f64>()
                .sqrt();
            let grey = (a.1 - b.1).abs();
            if d < 0.08 && grey < 0.04 {
                close_pairs += 1;
                assert_ne!(l.trunks[i].mark, l.trunks[j].mark, "{i} and {j}");
            }
        }
    }
    assert!(
        close_pairs <= 4,
        "{close_pairs} colour pairs depend on markers alone"
    );
}

#[test]
fn too_many_divisions_are_refused() {
    let mut m = pipeline();
    let d = m.divisions[0].clone();
    for i in 0..8 {
        let mut x = d.clone();
        x.id = format!("x{i}");
        m.divisions.push(x);
    }
    assert!(validate::validate(&m).iter().any(|p| p.at == "divisions"));
}

const GROUPED: &str = r##"
title: "G"
groups:
  - {id: g, label: "Group", icon: "📋", detail: "frame"}
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00", icon: "🛩️"}
  - {id: d1, kind: document, role: collector, label: "D1", sources: [a], group: g, icon: "📝", parts: [{name: "Text", format: word, example: "visible-example"}, {name: "Sheet", format: excel, export: false, example: "secret-example"}]}
  - {id: x, kind: document, role: collector, label: "X", sources: [a]}
  - {id: d2, kind: document, role: collector, label: "D2", sources: [a], group: g, export: true}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: d1, to: o, label: "x"}
"##;

#[test]
fn unknown_group_is_refused_with_a_hint() {
    let bad = GROUPED.replace("group: g, icon", "group: nope, icon");
    let found = problems(&bad);
    assert!(
        found
            .iter()
            .any(|p| p.contains("group `nope`") && p.contains("groups:"))
    );
}

#[test]
fn group_members_sit_together_inside_one_frame() {
    let m = Model::parse(GROUPED).unwrap();
    assert_eq!(validate::validate(&m), vec![]);
    let l = layout::layout(&m, "full").unwrap();
    assert_eq!(l.groups.len(), 1);
    let frame = l.groups[0].rect;
    for id in ["d1", "d2"] {
        let r = l.nodes.iter().find(|n| n.id == id).unwrap().rect;
        assert!(r.x > frame.x && r.y > frame.y && r.x + r.w < frame.x + frame.w);
        assert!(r.y + r.h < frame.y + frame.h, "{id} inside the frame");
    }
    let x = l.nodes.iter().find(|n| n.id == "x").unwrap().rect;
    assert!(
        x.y >= frame.y + frame.h,
        "ungrouped box sits after the frame"
    );
}

#[test]
fn documents_flag_controls_what_is_exported() {
    let m = Model::parse(GROUPED).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let svg = evocaslab_atlas_diagram::svg::render(&l);
    let page = |d| html::page(&m, &l, &svg, d);
    let (all, marked, none) = (
        page(html::Documents::All),
        page(html::Documents::Marked),
        page(html::Documents::None),
    );
    assert!(all.contains("visible-example") && all.contains("secret-example"));
    assert!(marked.contains("visible-example") && !marked.contains("secret-example"));
    assert!(!none.contains("visible-example") && !none.contains("secret-example"));
    // Names and formats stay, so the structure is still shown.
    assert!(none.contains("Sheet") && none.contains("\"tag\":\"X\""));
    assert!(marked.contains("\"withheld\":true"));
}

#[test]
fn a_restricted_export_carries_no_pending_edits() {
    let mut m = Model::parse(GROUPED).unwrap();
    m.edits_json = r#"{"nodes":{"x":{"example":"edit-secret"}}}"#.to_owned();
    let l = layout::layout(&m, "full").unwrap();
    let svg = evocaslab_atlas_diagram::svg::render(&l);
    let page = |d| html::page(&m, &l, &svg, d);
    assert!(page(html::Documents::All).contains("edit-secret"));
    assert!(!page(html::Documents::Marked).contains("edit-secret"));
    assert!(!page(html::Documents::None).contains("edit-secret"));
}

#[test]
fn a_source_with_members_is_refused() {
    let bad = GROUPED.replace("icon: \"🛩️\"}", "icon: \"🛩️\", members: [x]}");
    let err = Model::parse(&bad).unwrap_err().to_string();
    assert!(err.contains("source `a` takes only"), "{err}");
}

/// The binary embeds the layout engine, and with it the model: withheld contents must not travel there either.
#[test]
fn withheld_contents_are_nowhere_in_the_exported_page() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("m.diagram.yaml");
    let model = GROUPED.replace(
        "export: true}",
        r#"export: false, example: "node-secret", attachments: [{name: "n", text: "text-secret"}]}"#,
    );
    std::fs::write(&file, model).unwrap();
    for documents in ["marked", "none"] {
        let out = dir.path().join(format!("{documents}.html"));
        let run = std::process::Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
            .arg("render")
            .arg(&file)
            .args(["--format", "html", "--documents", documents, "-o"])
            .arg(&out)
            .output()
            .unwrap();
        assert!(run.status.success(), "{run:?}");
        let page = std::fs::read_to_string(&out).unwrap();
        assert!(page.contains("const MODEL="), "the engine is embedded");
        // The message names the case by number: CodeQL reads printing the value as logging a secret.
        for (case, withheld) in ["secret-example", "node-secret", "text-secret"]
            .iter()
            .enumerate()
        {
            assert!(
                !page.contains(withheld),
                "{documents}: withheld value {case}"
            );
        }
    }
}

#[test]
fn page_has_hover_highlight_and_clickable_regions() {
    let m = Model::parse(GROUPED).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    assert!(page.contains("role=\"tooltip\"") && page.contains("function focusOn"));
    assert!(page.contains("class=\"group d0\" data-id=\"g\""));
    assert!(
        page.contains("<title>D1</title>"),
        "native tooltip for plain SVG viewers"
    );
}

#[test]
fn base64_matches_known_vectors() {
    for (raw, enc) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(html::base64(raw.as_bytes()), enc, "{raw:?}");
    }
}

#[test]
fn pictures_are_embedded_as_data_uris() {
    let m = Model::load(&pipeline_path()).unwrap_or_else(|e| panic!("{e}"));
    let l = layout::layout(&m, "full").unwrap_or_else(|e| panic!("{e}"));
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    assert!(page.contains("data:image/png;base64,iVBORw0KGgo"));
    let none = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::None,
    );
    assert!(!none.contains("data:image/png"));
}

const NESTED: &str = r##"
title: "N"
groups:
  - {id: outer, label: "Outer"}
  - {id: inner, label: "Inner", parent: outer}
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00", icon: "🛩️"}
  - {id: d1, kind: document, role: collector, label: "D1", sources: [a], group: inner}
  - {id: o, kind: program, role: output, label: "O"}
  - {id: op, kind: operation, role: consumer, label: "Op", group: inner}
edges:
  - {from: d1, to: o, label: "x"}
  - {from: o, to: op, label: "y"}
  - {from: d1, to: op, label: "skip"}
"##;

#[test]
fn nested_groups_and_consumer_column_lay_out() {
    let m = Model::parse(NESTED).unwrap();
    assert_eq!(validate::validate(&m), vec![]);
    let l = layout::layout(&m, "full").unwrap();
    assert_eq!(
        l.groups.len(),
        4,
        "outer and inner, once per column that holds members"
    );
    assert_eq!(l.col_x.len(), 4, "a fourth column exists for consumers");
    let svg = evocaslab_atlas_diagram::svg::render(&l);
    assert!(svg.contains("data-parent=\"outer\"") && svg.contains("data-depth=\"1\""));
}

#[test]
fn stricter_rules_are_reported() {
    let back = NESTED.replace(
        "{from: d1, to: o, label: \"x\"}",
        "{from: o, to: d1, label: \"x\"}",
    );
    assert!(
        problems(&back)
            .iter()
            .any(|p| p.contains('o') && !p.is_empty())
    );
    let looped = NESTED.replace(
        "{id: outer, label: \"Outer\"}",
        "{id: outer, label: \"Outer\", parent: inner}",
    );
    assert!(refused(&looped));
    let kind = NESTED.replace(
        "kind: operation, role: consumer",
        "kind: operation, role: output",
    );
    let said = problems(&kind).join("\n");
    assert!(
        said.contains("write `role: consumer` on this node"),
        "{said}"
    );
}

#[test]
fn a_consumer_of_another_kind_is_told_which_line_to_write() {
    let program = NESTED.replace(
        "kind: operation, role: consumer",
        "kind: program, role: consumer",
    );
    let said = problems(&program).join("\n");
    assert!(
        said.contains("write `kind: operation` on this node"),
        "{said}"
    );
}

#[test]
fn attachment_needs_exactly_one_of_file_or_url() {
    let both = NESTED.replace(
        "edges:",
        "attachments:\n  - {name: X, url: \"https://e.org\", file: \"a.txt\"}\nedges:",
    );
    assert!(refused(&both));
    let ftp = NESTED.replace(
        "edges:",
        "attachments:\n  - {name: X, url: \"ftp://e.org\"}\nedges:",
    );
    assert!(refused(&ftp));
    let ok = NESTED.replace(
        "edges:",
        "attachments:\n  - {name: X, url: \"https://e.org\"}\nedges:",
    );
    assert_eq!(problems(&ok), Vec::<String>::new());
}

#[test]
fn link_attachments_show_even_with_documents_none() {
    let ok = NESTED.replace(
        "edges:",
        "attachments:\n  - {name: Spec, url: \"https://e.org/s\"}\nedges:",
    );
    let m = Model::parse(&ok).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let svg = evocaslab_atlas_diagram::svg::render(&l);
    let page = html::page(&m, &l, &svg, html::Documents::None);
    assert!(page.contains("https://e.org/s"));
}

#[test]
fn page_has_collapse_filter_and_flow_controls() {
    let m = Model::parse(NESTED).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    for id in [
        "id=\"zo\"",
        "id=\"fq\"",
        "id=\"fn\"",
        "prefers-reduced-motion",
    ] {
        assert!(page.contains(id), "{id}");
    }
}

#[test]
fn lines_take_the_source_colour_and_buses_share_a_lane() {
    let text = r##"
title: "T"
lang: uk
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: b, kind: source, label: "B", color: "#0072B2"}
  - {id: d1, kind: document, role: collector, label: "D1", sources: [a], when: "щодня"}
  - {id: d2, kind: document, role: collector, label: "D2", sources: [b], when: "по факту"}
  - {id: d3, kind: document, role: collector, label: "D3", unknown: true}
  - {id: o1, kind: program, role: output, label: "O1"}
  - {id: o2, kind: program, role: output, label: "O2"}
edges:
  - {from: d1, to: o1, label: "x"}
  - {from: d1, to: o2, label: "x"}
  - {from: d2, to: o1, label: "y"}
  - {from: d3, to: o2, label: "z"}
"##;
    let m = Model::parse(text).unwrap_or_else(|e| panic!("{e}"));
    let l = layout::layout(&m, "full").unwrap_or_else(|e| panic!("{e}"));
    let of = |from: &str, to: &str| l.edges.iter().find(|e| e.from == from && e.to == to);
    assert_eq!(of("d1", "o1").map(|e| e.color.as_str()), Some("#E69F00"));
    assert_eq!(of("d2", "o1").map(|e| e.color.as_str()), Some("#0072B2"));
    // Both lines of d1 run in one lane in the first gutter.
    let lane = |to: &str| of("d1", to).and_then(|e| e.points.get(1).map(|p| p.0));
    assert_eq!(lane("o1"), lane("o2"));
    assert!(of("d1", "o1").is_some_and(|e| !e.joints.is_empty()));
    // The same label into one box is said once; the chips and the bus dots are in the markup.
    let svg = evocaslab_atlas_diagram::svg::render(&l);
    // Each chip draws its icon (clock, bolt, question), so it needs no emoji font.
    for (icon, text) in [
        ("clock", ">щодня<"),
        ("bolt", ">по факту<"),
        ("question", ">час не вказано<"),
    ] {
        assert!(
            svg.contains(&format!("ico-{icon}")) && svg.contains(text),
            "{icon} {text}"
        );
    }
}

#[test]
fn a_multiline_description_keeps_its_line_breaks() {
    let yaml = std::fs::read_to_string(pipeline_path()).unwrap().replacen(
        "detail: \"",
        "detail: \"First line.\\n- item a\\n- item b\\n",
        1,
    );
    let m = Model::parse(&yaml).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    assert!(
        page.contains(r"First line.\n- item a"),
        "the breaks reach the panel data"
    );
    assert!(
        page.contains("white-space:pre-line"),
        "the panel and tooltip show them"
    );
}

#[test]
fn lines_are_interactive_with_a_wide_hit_area_and_a_panel() {
    let m = Model::parse(&std::fs::read_to_string(pipeline_path()).unwrap()).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    assert!(
        page.contains("polyline.lh") || page.contains(".lh{"),
        "hit-area style"
    );
    assert!(page.contains("function showEdge"), "the line panel");
    assert!(page.contains("g.trunk"), "trunks react too");
}

#[test]
fn the_page_has_a_phone_layout_with_a_menu_toggle() {
    let m = Model::parse(&std::fs::read_to_string(pipeline_path()).unwrap()).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    assert!(page.contains("name=\"viewport\"") && page.contains("id=\"zm\""));
    assert!(page.contains("@media (max-width:700px)") && page.contains("(hover:none)"));
}

#[test]
fn a_box_with_attachments_shows_a_count_chip() {
    let m = Model::parse(&std::fs::read_to_string(pipeline_path()).unwrap()).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let svg = evocaslab_atlas_diagram::svg::render(&l);
    assert!(
        svg.contains("class=\"clip\""),
        "the engine box carries one file"
    );
    let page = html::page(&m, &l, &svg, html::Documents::All);
    assert!(
        page.contains("id=\"fa\""),
        "the toolbar lists the model's own files"
    );
}

#[test]
fn a_glossary_reaches_the_page_and_a_duplicate_term_is_refused() {
    let plain = std::fs::read_to_string(pipeline_path()).unwrap();
    let with = plain.replacen(
        "\nglossary:",
        "\nglossary:\n  - {term: \"SLA\", full: \"Service level agreement\"}",
        1,
    );
    let m = Model::parse(&with).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    assert!(page.contains("Service level agreement") && page.contains("id=\"fg\""));
    let twice = with.replacen(
        "{term: \"SLA\", full: \"Service level agreement\"}",
        "{term: \"SLA\", full: \"a\"}\n  - {term: \"SLA\", full: \"b\"}",
        1,
    );
    let problems = evocaslab_atlas_diagram::validate::validate(&Model::parse(&twice).unwrap());
    assert_eq!(problems.len(), 1, "{problems:?}");
}

#[test]
fn a_return_line_runs_back_below_the_boxes() {
    let text = std::fs::read_to_string(pipeline_path()).unwrap().replacen(
        "  - {from: d_wh, to: shift,",
        "  - {from: engine, to: d_wh, label: \"back\"}\n  - {from: d_wh, to: shift,",
        1,
    );
    let m = Model::parse(&text).unwrap();
    assert!(
        evocaslab_atlas_diagram::validate::validate(&m).is_empty(),
        "a return line is valid"
    );
    let l = layout::layout(&m, "full").unwrap();
    let e = l
        .edges
        .iter()
        .find(|e| e.from == "engine" && e.to == "d_wh")
        .unwrap();
    assert!(e.back);
    let lowest = l.nodes.iter().map(|n| n.rect.y + n.rect.h).max().unwrap();
    assert!(
        e.points.iter().any(|p| p.1 > lowest),
        "it passes below every box"
    );
}

/// Folding a nested container must not split its parent into two frames, and no frame may be lost.
#[test]
fn folding_nested_containers_keeps_one_frame_per_container() {
    let m = Model::load(&pipeline_path()).unwrap();
    for fold in [
        vec![],
        vec!["corps"],
        vec!["staff"],
        vec!["wa"],
        vec!["corps", "staff"],
        vec!["wa", "corps"],
    ] {
        let ids: Vec<String> = fold.iter().map(|s| (*s).to_owned()).collect();
        let folded = evocaslab_atlas_diagram::fold::fold(&m, &ids).unwrap();
        let l = layout::layout(&folded, "full").unwrap();
        let mut seen: Vec<&str> = l.groups.iter().map(|g| g.id.as_str()).collect();
        seen.sort_unstable();
        let total = seen.len();
        seen.dedup();
        assert_eq!(total, seen.len(), "duplicate frame after folding {fold:?}");
        for keep in ["people", "chats"] {
            assert!(seen.contains(&keep), "{keep} lost after folding {fold:?}");
        }
    }
}

#[test]
fn page_has_drag_and_drop_and_one_control_style() {
    let m = Model::load(&pipeline_path()).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    let page = html::page(
        &m,
        &l,
        &evocaslab_atlas_diagram::svg::render(&l),
        html::Documents::All,
    );
    for needle in [
        "attachFile(",
        "elementsFromPoint",
        ".ghost",
        "button:focus-visible",
        "id=\"th\"",
        "id=\"za\"",
        "id=\"au\"",
        "grabbing",
        "id=\"sq\"",
        "id=\"xp\"",
        "id=\"ud\"",
        "op:\"order\"",
        "function lineEnd",
        "pedit",
        "prefers-color-scheme",
    ] {
        assert!(page.contains(needle), "page lacks {needle}");
    }
}

#[test]
fn a_collector_made_from_other_boxes_needs_no_source() {
    let text = std::fs::read_to_string(pipeline_path()).unwrap().replacen(
        "id: shift, kind: document, role: output",
        "id: shift, kind: document, role: collector",
        1,
    );
    assert!(text.contains("id: shift, kind: document, role: collector"));
    let m = Model::parse(&text).unwrap();
    assert!(
        evocaslab_atlas_diagram::validate::validate(&m).is_empty(),
        "a line into the box stands for its source"
    );
}

#[test]
fn the_results_column_exists_only_when_a_box_is_a_result() {
    let m = Model::parse(NESTED).unwrap();
    let with = layout::layout(&m, "full").unwrap();
    let has_output = m
        .nodes
        .iter()
        .any(|n| n.role == evocaslab_atlas_diagram::model::Role::Output);
    assert_eq!(with.col_heads.contains(&"Результати"), has_output);
    let mut m2 = m;
    for n in &mut m2.nodes {
        if n.role == evocaslab_atlas_diagram::model::Role::Output {
            n.role = evocaslab_atlas_diagram::model::Role::Collector;
        }
    }
    let l = layout::layout(&m2, "full").unwrap();
    assert!(!l.col_heads.contains(&"Результати"));
    assert_eq!(l.col_heads.len(), l.col_x.len());
    assert!(!evocaslab_atlas_diagram::svg::render(&l).contains("Результати"));
}

#[test]
fn a_line_takes_its_style_and_width_from_the_model() {
    let text = SMALL.replace(
        r#"{from: d, to: o, label: "x"}"#,
        r#"{from: d, to: o, label: "x", style: dashed, width: 5}"#,
    );
    let svg = render_svg(&Model::parse(&text).unwrap(), "full").unwrap();
    assert!(svg.contains(r#"stroke-width="5" stroke-linejoin="round" stroke-dasharray="8 5""#));
    let plain = render_svg(&Model::parse(SMALL).unwrap(), "full").unwrap();
    assert!(plain.contains(r#"class="ln""#) && !plain.contains(r#"stroke-dasharray="8 5""#));
    Model::parse(&text.replace("dashed", "wavy")).unwrap_err();
}

const KINDS: &str = "
kinds:
  document: {shape: note, stereotype: true}
  datum: {shape: database}
  program: {shape: component, stereotype: true}
  operation: {shape: actor}
  source: {shape: rounded}
";

#[expect(clippy::unwrap_used, reason = "test helper")]
fn svg_of(text: &str) -> String {
    render_svg(&Model::parse(text).unwrap(), "full").unwrap()
}

#[test]
fn kinds_draw_their_shape_and_stereotype() {
    let svg = svg_of(&format!("{SMALL}{KINDS}"));
    assert!(svg.contains(r#"class="form-note""#), "{svg}");
    assert!(svg.contains(r#"class="form-component""#));
    assert!(svg.contains("«document»"));
    assert!(svg.contains("«program»"));
    assert!(!svg.contains("«datum»"));
    assert!(!svg.contains("«source»"));
    assert!(svg.contains(r#"rx="10""#));
}

#[test]
fn every_shape_has_its_markup() {
    for (shape, class) in [
        ("artifact", "form-artifact"),
        ("database", "form-database"),
        ("actor", "form-actor"),
        ("component", "form-component"),
        ("note", "form-note"),
    ] {
        let svg = svg_of(&format!("{SMALL}kinds:\n  document: {{shape: {shape}}}\n"));
        assert!(svg.contains(&format!(r#"class="{class}""#)), "{shape}");
    }
    let plain = svg_of(&format!("{SMALL}kinds:\n  document: {{shape: rect}}\n"));
    assert!(!plain.contains("class=\"form-"));
}

#[test]
fn kinds_do_not_change_the_layout() {
    let size = |s: &str| {
        s.split_once("viewBox=\"")
            .map(|x| x.1.split('"').next().unwrap_or("").to_owned())
    };
    assert_eq!(
        size(&svg_of(SMALL)),
        size(&svg_of(&format!("{SMALL}{KINDS}")))
    );
}

#[test]
fn unknown_kind_or_shape_is_refused() {
    Model::parse(&format!("{SMALL}kinds:\n  widget: {{shape: rect}}\n")).unwrap_err();
    Model::parse(&format!("{SMALL}kinds:\n  document: {{shape: blob}}\n")).unwrap_err();
    Model::parse(&format!("{SMALL}kinds:\n  document: {{colour: red}}\n")).unwrap_err();
}

#[test]
fn legend_draws_the_shape_each_kind_uses() {
    let plain = svg_of(SMALL);
    let kinds = svg_of(&format!("{SMALL}{KINDS}"));
    let count = |s: &str, c: &str| s.matches(c).count();
    assert_eq!(
        count(&kinds, "form-database"),
        0,
        "no datum box, no datum row"
    );
    assert!(
        count(&kinds, r#"class="form-note""#) >= 2,
        "legend sample plus the node"
    );
    assert_eq!(count(&plain, "form-database"), 0);
}

fn arrow_svg(arrow: &str) -> String {
    let text = SMALL.replace(
        r#"label: "x"}"#,
        &format!(r#"label: "x", arrow: {arrow}}}"#),
    );
    svg_of(&text)
}

#[test]
fn arrow_styles_draw_their_head() {
    let filled = svg_of(SMALL);
    assert_eq!(arrow_svg("filled"), filled, "filled is the default");
    let open = arrow_svg("open");
    assert!(open.contains("head-open") && !open.contains("head-diamond"));
    let diamond = arrow_svg("diamond");
    assert!(diamond.contains("head-diamond") && !diamond.contains("head-open"));
    let none = arrow_svg("none");
    assert!(!none.contains("head-open") && !none.contains("head-diamond"));
    assert!(none.len() < filled.len(), "no head is drawn");
}

#[test]
fn kind_line_defaults_apply_unless_the_edge_sets_its_own() {
    use evocaslab_atlas_diagram::model::LineStyle;
    let kinds = "\nkinds:\n  document: {line_style: dashed, line_width: 4}\n";
    let m = Model::parse(&format!("{SMALL}{kinds}")).unwrap();
    assert_eq!(m.edge_line(&m.edges[0]), (Some(LineStyle::Dashed), Some(4)));
    let own = SMALL.replace(r#"label: "x"}"#, r#"label: "x", style: dotted, width: 2}"#);
    let m = Model::parse(&format!("{own}{kinds}")).unwrap();
    assert_eq!(m.edge_line(&m.edges[0]), (Some(LineStyle::Dotted), Some(2)));
    let svg = svg_of(&format!("{SMALL}{kinds}"));
    assert!(svg.contains("stroke-dasharray"), "{svg}");
}

#[test]
fn a_bad_arrow_or_line_width_is_refused() {
    let bad = SMALL.replace(r#"label: "x"}"#, r#"label: "x", arrow: sharp}"#);
    Model::parse(&bad).unwrap_err();
    assert!(refused(&format!(
        "{SMALL}\nkinds:\n  document: {{line_width: 9}}\n"
    )));
    assert!(!refused(&format!(
        "{SMALL}\nkinds:\n  document: {{line_width: 3}}\n"
    )));
}

#[test]
fn the_legend_follows_the_model_language() {
    let uk = svg_of(&format!("lang: uk\n{SMALL}"));
    assert!(uk.contains("Програма") && uk.contains("Потік даних від джерела"));
    let en = svg_of(SMALL);
    for word in ["Sources", "Program", "Data flow from a source", "Results"] {
        assert!(en.contains(word), "missing {word}");
    }
    for word in ["Програма", "Потік даних", "Колір і значок", "Джерела"]
    {
        assert!(!en.contains(word), "{word} left in an English legend");
    }
}

const NO_SOURCES: &str = r#"
title: "T"
nodes:
  - {id: p, kind: program, role: collector, label: "P"}
  - {id: o, kind: operation, role: consumer, label: "O"}
edges:
  - {from: p, to: o, label: "x"}
"#;

#[test]
fn the_key_draws_only_the_rows_the_model_uses() {
    let bare = svg_of(&format!("lang: uk\n{NO_SOURCES}"));
    for gone in [
        "Потік даних від джерела",
        "Джерело невідоме",
        "Колір і значок лінії",
        "Підрозділ або джерело",
        "Коли приходить",
        "Формат частини",
        "Не покрито",
    ] {
        assert!(!bare.contains(gone), "{gone} drawn without a use");
    }
    for kept in ["Програма", "Операція", "Стрілка показує напрямок потоку."]
    {
        assert!(bare.contains(kept), "{kept} missing");
    }
    let full = svg_of(&format!("lang: uk\n{SMALL}"));
    for kept in [
        ">Джерело<",
        "Потік даних від джерела",
        "Колір і значок лінії",
    ] {
        assert!(full.contains(kept), "{kept} missing with sources");
    }
    // A collector without `when:` still wears the "no time given" chip, so the date row explains it.
    assert!(full.contains("Коли приходить") && !full.contains("Формат частини"));
    let uncovered = svg_of(&format!(
        "lang: uk\n{}",
        NO_SOURCES.replace("label: \"x\"", "label: \"x\", covered: false")
    ));
    assert!(uncovered.contains("Не покрито"));
}

#[test]
fn default_when_false_hides_the_time_not_stated_badge() {
    let text = r##"
title: "T"
lang: uk
default_when: false
nodes:
  - {id: s, kind: source, label: "S", color: "#E69F00"}
  - {id: db, kind: datum, role: collector, label: "Database", sources: [s]}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: db, to: o, label: "x"}
"##;
    let m = Model::parse(text).unwrap_or_else(|e| panic!("{e}"));
    let l = layout::layout(&m, "full").unwrap_or_else(|e| panic!("{e}"));
    let svg = evocaslab_atlas_diagram::svg::render(&l);
    assert!(!svg.contains("час не вказано") && !svg.contains("time not stated"));
    let with =
        Model::parse(&text.replace("default_when: false\n", "")).unwrap_or_else(|e| panic!("{e}"));
    let l = layout::layout(&with, "full").unwrap_or_else(|e| panic!("{e}"));
    assert!(evocaslab_atlas_diagram::svg::render(&l).contains("час не вказано"));
}
