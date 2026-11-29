//! The legend caption of a box kind: a neutral "Source" in a lineage model, a generic "Group" otherwise, and a
//! model's own caption per kind (`kinds: {<kind>: {legend: {uk, en}}}`) in the model's language ("Division or
//! source" only when a model asks for it).
#![expect(clippy::unwrap_used, reason = "test helpers")]

use evocaslab_atlas_diagram::model::{Kind, Model};
use evocaslab_atlas_diagram::render_svg;

/// A lineage model: one source feeding a document and a datum.
const LINEAGE: &str = r##"
title: "T"
nodes:
  - {id: s, kind: source, label: "S", color: "#E69F00"}
  - {id: d, kind: document, role: collector, label: "D", sources: [s]}
  - {id: t, kind: datum, role: collector, label: "Tbl", sources: [s]}
"##;

/// A structure model (no sources): two tables and a program.
const STRUCTURE: &str = r#"
title: "T"
default_when: false
nodes:
  - {id: t, kind: datum, role: collector, label: "Tbl"}
  - {id: p, kind: program, role: output, label: "P"}
edges:
  - {from: t, to: p, label: "x"}
"#;

fn with(text: &str, extra: &str) -> Model {
    Model::parse(&format!("{text}{extra}")).unwrap()
}

#[test]
fn lineage_model_says_source_without_division() {
    let uk = with(LINEAGE, "lang: uk\n");
    assert!(uk.uses_lineage());
    assert_eq!(uk.kind_legend(Kind::Source), "Джерело");
    let svg = render_svg(&uk, "full").unwrap();
    assert!(svg.contains(">Джерело<"), "uk legend");
    assert!(
        !svg.contains("Підрозділ"),
        "no division unless the model asks"
    );
    let en = with(LINEAGE, "");
    assert_eq!(
        en.kind_legend(Kind::Source),
        "Source",
        "no `lang` is English"
    );
    let svg = render_svg(&en, "full").unwrap();
    assert!(svg.contains(">Source<") && !svg.contains("Division"));
}

#[test]
fn division_caption_only_when_the_model_asks() {
    let asks =
        "kinds:\n  source: {legend: {uk: \"Підрозділ або джерело\", en: \"Division or source\"}}\n";
    let uk = with(LINEAGE, &format!("lang: uk\n{asks}"));
    assert!(
        render_svg(&uk, "full")
            .unwrap()
            .contains(">Підрозділ або джерело<")
    );
    let en = with(LINEAGE, &format!("lang: en\n{asks}"));
    assert!(
        render_svg(&en, "full")
            .unwrap()
            .contains(">Division or source<")
    );
}

#[test]
fn structure_model_gets_a_generic_caption() {
    let uk = with(STRUCTURE, "lang: uk\n");
    assert!(!uk.uses_lineage());
    assert_eq!(uk.kind_legend(Kind::Source), "Група");
    assert_eq!(
        with(STRUCTURE, "lang: en\n").kind_legend(Kind::Source),
        "Group"
    );
    let svg = render_svg(&uk, "full").unwrap();
    assert!(!svg.contains("Підрозділ або джерело"));
    assert!(
        svg.contains("Дані, не файл"),
        "built-in datum caption stays"
    );
}

#[test]
fn model_names_its_own_caption_per_kind_and_language() {
    let kinds = "kinds:\n  datum: {shape: database, legend: {uk: \"Таблиця\", en: \"Table\"}}\n  \
                 source: {legend: {uk: \"Група таблиць\", en: \"Table group\"}}\n";
    let uk = with(LINEAGE, &format!("lang: uk\n{kinds}"));
    assert_eq!(uk.kind_legend(Kind::Source), "Група таблиць");
    assert_eq!(uk.kind_legend(Kind::Datum), "Таблиця");
    let svg = render_svg(&uk, "full").unwrap();
    assert!(
        svg.contains(">Група таблиць<"),
        "custom source caption in the key"
    );
    assert!(svg.contains(">Таблиця<"), "custom datum caption in the key");
    assert!(!svg.contains("Підрозділ або джерело"));
    assert!(
        svg.contains("<desc>Таблиця"),
        "the box description names the kind by the same caption"
    );
    let en = with(LINEAGE, &format!("lang: en\n{kinds}"));
    let svg = render_svg(&en, "full").unwrap();
    assert!(svg.contains(">Table group<") && svg.contains(">Table<"));
}

#[test]
fn one_language_given_serves_both() {
    let m = with(
        STRUCTURE,
        "lang: en\nkinds:\n  datum: {legend: {uk: \"Таблиця\"}}\n",
    );
    assert_eq!(m.kind_legend(Kind::Datum), "Таблиця");
    let blank = with(
        STRUCTURE,
        "lang: uk\nkinds:\n  datum: {legend: {uk: \" \"}}\n",
    );
    assert_eq!(
        blank.kind_legend(Kind::Datum),
        "Дані, не файл",
        "a blank caption is ignored"
    );
}

#[test]
fn caption_survives_a_yaml_round_trip() {
    let m = with(STRUCTURE, "kinds:\n  datum: {legend: {en: \"Table\"}}\n");
    let text = serde_json::to_string(&m).unwrap();
    assert!(text.contains("legend"), "{text}");
    assert_eq!(
        Model::parse(&text).unwrap().kind_legend(Kind::Datum),
        "Table"
    );
}
