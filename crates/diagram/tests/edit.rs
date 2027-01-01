//! Hiding by group, node, source or tag, and the edits file.

use evocaslab_atlas_diagram::edits::{Edits, base64_decode};
use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::{RenderError, select, validate};

const M: &str = r##"
title: "T"
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: b, kind: source, label: "B", color: "#56B4E9"}
  - {id: d, kind: document, role: collector, label: "D", sources: [a, b]}
  - {id: e, kind: document, role: collector, label: "E", sources: [b]}
  - {id: o, kind: program, role: output, label: "O", tags: [bot]}
  - {id: p, kind: program, role: output, label: "P"}
edges:
  - {from: d, to: o, label: "x"}
  - {from: e, to: p, label: "y"}
"##;

#[expect(clippy::unwrap_used, reason = "test helper")]
fn model() -> Model {
    Model::parse(M).unwrap()
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn hidden(what: &str) -> Model {
    select::hide(&model(), &[what.to_owned()]).unwrap()
}

#[test]
fn hide_by_tag_and_node_removes_the_box_and_its_lines() {
    for what in ["bot", "o"] {
        let m = hidden(what);
        assert!(m.nodes.iter().all(|n| n.id != "o"), "{what}");
        assert!(m.edges.iter().all(|e| e.to != "o"), "{what}");
        assert_eq!(validate::validate(&m), vec![], "{what}");
    }
}

#[test]
fn hide_by_source_trims_the_sources_of_boxes() {
    let m = hidden("a");
    assert!(m.divisions.iter().all(|d| d.id != "a"));
    assert!(m.nodes.iter().all(|n| !n.sources.contains(&"a".to_owned())));
}

#[test]
fn hiding_an_unknown_token_is_refused() {
    let r = select::hide(&model(), &["nope".to_owned()]);
    assert!(matches!(r, Err(RenderError::UnknownHide(_))));
}

#[test]
fn edits_change_text_lines_and_attachments() {
    let json = r#"{"nodes":{"d":{"label":"New label","detail":"description","add_attachments":[
        {"name":"a.txt","media":"text/plain","data":"aGk="},
        {"name":"site","url":"https://example.com"}]}},
      "edges":{"d>o":{"label":"z","covered":false}}}"#;
    let mut m = model();
    Edits::parse(json).unwrap().apply(&mut m).unwrap();
    let d = m.nodes.iter().find(|n| n.id == "d").unwrap();
    assert_eq!(d.label, "New label");
    assert_eq!(d.detail, "description");
    assert_eq!(d.attachments.len(), 2);
    let e = m.edges.iter().find(|e| e.from == "d").unwrap();
    assert_eq!(e.label, "z");
    assert!(!e.covered);
}

/// Only a box holds attachments: on a source or a container they are refused, not dropped without a word.
#[test]
fn attachments_on_a_source_or_container_are_refused() {
    let grouped = format!("{M}groups:\n  - {{id: g, label: \"G\"}}\n");
    for (bucket, id) in [("divisions", "a"), ("groups", "g")] {
        for edit in [
            r#""add_attachments":[{"name":"site","url":"https://example.com"}]"#,
            r#""drop_attachments":["site"]"#,
        ] {
            let json = format!(r#"{{"{bucket}":{{"{id}":{{{edit}}}}}}}"#);
            let mut m = Model::parse(&grouped).unwrap();
            let r = Edits::parse(&json).unwrap().apply(&mut m);
            assert!(matches!(r, Err(RenderError::Edits(_))), "{json}: {r:?}");
        }
    }
}

#[test]
fn edits_set_and_clear_line_style_and_width() {
    let mut m = model();
    Edits::parse(r#"{"edges":{"d>o":{"style":"dashed","width":4}}}"#)
        .unwrap()
        .apply(&mut m)
        .unwrap();
    let e = m.edges.iter().find(|e| e.from == "d").unwrap();
    assert_eq!(
        e.style,
        Some(evocaslab_atlas_diagram::model::LineStyle::Dashed)
    );
    assert_eq!(e.width, Some(4));
    Edits::parse(r#"{"edges":{"d>o":{"style":"","width":0}}}"#)
        .unwrap()
        .apply(&mut m)
        .unwrap();
    let e = m.edges.iter().find(|e| e.from == "d").unwrap();
    assert_eq!((e.style, e.width), (None, None));
    assert!(
        Edits::parse(r#"{"edges":{"d>o":{"style":"wavy"}}}"#)
            .unwrap()
            .apply(&mut m)
            .is_err()
    );
}

#[test]
fn attachments_hold_long_text_an_image_or_both() {
    let json = r#"{"nodes":{"d":{"add_attachments":[
        {"name":"note","text":"line one\nline two"},
        {"name":"p.png","media":"image/png","data":"aGk=","text":"a caption"}]}}}"#;
    let mut m = model();
    Edits::parse(json).unwrap().apply(&mut m).unwrap();
    let d = m.nodes.iter().find(|n| n.id == "d").unwrap();
    assert_eq!(d.attachments[0].text, "line one\nline two");
    assert!(d.attachments[0].file.is_none());
    assert_eq!(d.attachments[1].text, "a caption");
    assert!(d.attachments[1].data.is_some());
    assert!(
        evocaslab_atlas_diagram::validate::validate(&m).is_empty(),
        "a text-only attachment is valid"
    );
}

#[test]
fn edits_naming_an_unknown_id_are_refused() {
    let mut m = model();
    let ed = Edits::parse(r#"{"nodes":{"ghost":{"label":"x"}}}"#).unwrap();
    assert!(matches!(ed.apply(&mut m), Err(RenderError::Edits(_))));
    assert!(matches!(
        Edits::parse(r#"{"bogus":1}"#),
        Err(RenderError::Edits(_))
    ));
}

#[test]
fn base64_decodes_with_and_without_padding() {
    assert_eq!(base64_decode("aGk="), Some(b"hi".to_vec()));
    assert_eq!(base64_decode("aGk"), Some(b"hi".to_vec()));
    assert_eq!(base64_decode("!!"), None);
}

/// A box moved in the page is saved as `pos: {dx, dy}` on its YAML line; moving it back removes the key.
#[test]
fn a_moved_box_is_saved_into_the_yaml_and_moving_it_back_removes_it() {
    use evocaslab_atlas_diagram::merge;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.yaml");
    std::fs::write(&path, M).unwrap();
    let moved = Edits::parse(
        r#"{"nodes":{"o":{"pos":{"dx":48,"dy":-24}}},"divisions":{"b":{"pos":{"dx":0,"dy":24}}}}"#,
    )
    .unwrap();
    merge::apply_edits(&path, &moved).unwrap();
    let yaml = std::fs::read_to_string(&path).unwrap();
    assert!(
        yaml.contains("tags: [bot], pos: {dx: 48, dy: -24}}"),
        "{yaml}"
    );
    assert!(
        yaml.contains("color: \"#56B4E9\", pos: {dx: 0, dy: 24}}"),
        "{yaml}"
    );
    let back = Edits::parse(
        r#"{"nodes":{"o":{"pos":{"dx":0,"dy":0}}},"divisions":{"b":{"pos":{"dx":0,"dy":0}}}}"#,
    )
    .unwrap();
    merge::apply_edits(&path, &back).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), M);
}

/// A `file:` attachment over the 4 MB limit is refused at load, not embedded in the page.
#[test]
fn an_attached_file_over_the_limit_is_refused_at_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.yaml");
    let yaml = "title: \"T\"\nnodes:\n  - {id: p, kind: program, role: output, label: \"P\", attachments: [{name: \"big\", file: \"big.bin\"}]}\n";
    std::fs::write(&path, yaml).unwrap();
    let limit = evocaslab_atlas_diagram::model::MAX_ATTACHMENT;
    std::fs::write(dir.path().join("big.bin"), vec![0_u8; limit]).unwrap();
    Model::load(&path).unwrap();
    std::fs::write(dir.path().join("big.bin"), vec![0_u8; limit + 1]).unwrap();
    let err = Model::load(&path).unwrap_err().to_string();
    assert!(
        err.contains("larger than 4 MB") && err.contains("`url`"),
        "{err}"
    );
}

/// A model with an old edits file renders the same after `merge_legacy` as before it.
#[test]
fn merging_a_legacy_edits_file_keeps_the_render_identical() {
    use evocaslab_atlas_diagram::{edits, layout, merge, svg};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.yaml");
    std::fs::write(&path, format!("# keep\n{M}")).unwrap();
    let json = r##"{"title":"T2","nodes":{"d":{"label":"D2","icon":"📄","when":"щодня","detail":"d, e","export":false,"add_attachments":[{"name":"l","url":"https://x.test","detail":""},{"name":"f.txt","data":"aGk="}]},"o":{"example":"ex"}},"divisions":{"a":{"color":"#112233","icon":"A"}},"groups":{},"edges":{"d>o":{"label":"new","covered":false}}}"##;
    std::fs::write(dir.path().join("m.edits.json"), json).unwrap();
    let render = |p: &std::path::Path| {
        let m = edits::load_model(p, None, false).unwrap();
        let placed = layout::layout(&m, "full").unwrap();
        svg::render(&placed)
    };
    let before = render(&path);
    assert!(merge::merge_legacy(&path).unwrap());
    assert!(!dir.path().join("m.edits.json").exists());
    assert!(dir.path().join("m.edits.json.bak").is_file());
    let yaml = std::fs::read_to_string(&path).unwrap();
    assert!(yaml.starts_with("# keep\n"), "{yaml}");
    assert_eq!(render(&path), before);
    let m = edits::load_model(&path, None, false).unwrap();
    assert_eq!(m.attachments.len(), 0);
    let d = m.nodes.iter().find(|n| n.id == "d").unwrap();
    assert_eq!(d.attachments.len(), 2);
    assert!(dir.path().join("m-files/f.txt").is_file());
    merge::clear_backup(&path);
    assert!(!dir.path().join("m.edits.json.bak").exists());
    assert!(!merge::merge_legacy(&path).unwrap());
}

#[test]
fn edits_set_and_clear_the_arrow() {
    use evocaslab_atlas_diagram::model::ArrowStyle;
    let mut m = model();
    let arrow = |m: &Model| m.edges.iter().find(|e| e.from == "d").unwrap().arrow;
    Edits::parse(r#"{"edges":{"d>o":{"arrow":"diamond"}}}"#)
        .unwrap()
        .apply(&mut m)
        .unwrap();
    assert_eq!(arrow(&m), Some(ArrowStyle::Diamond));
    Edits::parse(r#"{"edges":{"d>o":{"arrow":""}}}"#)
        .unwrap()
        .apply(&mut m)
        .unwrap();
    assert_eq!(arrow(&m), None);
    assert!(
        Edits::parse(r#"{"edges":{"d>o":{"arrow":"sharp"}}}"#)
            .unwrap()
            .apply(&mut m)
            .is_err()
    );
}

/// A file sent by the page has the same 4 MB limit as one read from disk.
#[test]
fn an_uploaded_file_over_the_limit_is_refused() {
    let add = |tail: &str| {
        let data = format!("{}{tail}", "AAAA".repeat(1_398_101));
        let json = format!(
            r#"{{"nodes":{{"d":{{"add_attachments":[{{"name":"big.bin","data":"{data}"}}]}}}}}}"#
        );
        Edits::parse(&json).unwrap().apply(&mut model())
    };
    // 1 398 101 groups are one byte short of 4 MiB.
    add("AA==").unwrap();
    let err = add("AAA=").unwrap_err().to_string();
    assert!(err.contains("larger than 4 MB"), "{err}");
}
