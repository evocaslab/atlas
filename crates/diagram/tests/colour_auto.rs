//! `color: auto`: a source leaves its colour to the renderer, which takes it from a fixed palette so that sources whose
//! lines meet do not look alike. Colours written in the model never move.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::path::PathBuf;

use evocaslab_atlas_diagram::bridge::render_json;
use evocaslab_atlas_diagram::layout::{
    ColourClash, Density, Orientation, colour_clashes, layout_in,
};
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};
use evocaslab_atlas_diagram::{colour, render_svg, svg, validate};

const TEN: &str = include_str!("fixtures/auto-colour.diagram.yaml");
const FIXED: [(&str, &str); 3] = [
    ("loans", "#3763AD"),
    ("fines", "#F75E13"),
    ("kids", "#C10B70"),
];
const ORIENTATIONS: [(&str, Orientation); 3] = [
    ("columns", Orientation::Columns),
    ("bands", Orientation::Bands),
    ("layers", Orientation::Layers),
];

fn model(text: &str) -> Model {
    Model::parse(text).unwrap()
}

fn colour_of<'a>(model: &'a Model, id: &str) -> &'a str {
    &model.divisions.iter().find(|d| d.id == id).unwrap().color
}

fn clashes(model: &Model, orientation: Orientation) -> Vec<ColourClash> {
    let placed = layout_in(model, FULL_VIEW, Density::Normal, orientation).unwrap();
    colour_clashes(model, &placed)
}

#[test]
fn ten_sources_with_three_fixed_have_no_look_alike_neighbours() {
    let ten = model(TEN);
    assert_eq!(validate::validate(&ten), []);
    assert_eq!(ten.divisions.len(), 10);
    assert_eq!(ten.auto_colours.len(), 7);
    for (id, fixed) in FIXED {
        assert_eq!(colour_of(&ten, id), fixed, "{id} is fixed");
    }
    let mut one_colour = ten.clone();
    for d in &mut one_colour.divisions {
        "#3763AD".clone_into(&mut d.color);
    }
    let chosen: Vec<(&str, &str)> = ten
        .divisions
        .iter()
        .map(|d| (d.id.as_str(), d.color.as_str()))
        .collect();
    let found: Vec<String> = ORIENTATIONS
        .iter()
        .flat_map(|&(name, orientation)| {
            clashes(&ten, orientation)
                .into_iter()
                .map(move |c| format!("{name}: {c}"))
        })
        .collect();
    let meeting: Vec<String> = ORIENTATIONS
        .iter()
        .map(|&(name, orientation)| {
            let pairs: Vec<String> = clashes(&one_colour, orientation)
                .into_iter()
                .map(|c| format!("{}-{}", c.first, c.second))
                .collect();
            format!("{name}: {}", pairs.join(" "))
        })
        .collect();
    assert_eq!(found, [""; 0], "{chosen:?}\n{meeting:#?}");
}

/// The zero above means something: lines do meet in this picture.
#[test]
fn the_ten_source_model_has_lines_that_meet() {
    let mut one_colour = model(TEN);
    for d in &mut one_colour.divisions {
        "#3763AD".clone_into(&mut d.color);
    }
    for (name, orientation) in ORIENTATIONS {
        assert_ne!(clashes(&one_colour, orientation), [], "{name}");
    }
}

/// Every pair of sources meets here, and the fixed colour is the palette's first.
#[test]
fn auto_colours_stay_clear_of_a_fixed_one_when_all_lines_meet() {
    let all = model(
        r##"title: "Library"
nodes:
  - {id: a, kind: source, label: "A", color: "#3763AD"}
  - {id: b, kind: source, label: "B", color: auto}
  - {id: c, kind: source, label: "C", color: auto}
  - {id: d, kind: source, label: "D", color: auto}
  - {id: x, kind: datum, label: "X", sources: [a, b, c, d]}
  - {id: y, kind: datum, label: "Y", sources: [a, b, c, d]}
"##,
    );
    for (i, first) in all.divisions.iter().enumerate() {
        for second in all.divisions.iter().skip(i + 1) {
            let (distance, vision) = colour::closest(&first.color, &second.color).unwrap();
            assert!(
                distance >= colour::ALIKE,
                "{} and {}: {distance:.3} with {}",
                first.color,
                second.color,
                vision.name()
            );
        }
    }
}

#[test]
fn the_same_text_gives_the_same_bytes() {
    let draw = || render_svg(&model(TEN), FULL_VIEW).unwrap();
    assert_eq!(draw(), draw());
}

/// The page hands its model to the wasm build as JSON: it carries the chosen colours, so the browser draws the same
/// picture as the command line.
#[test]
fn the_bridge_draws_the_chosen_colours_byte_for_byte() {
    let ten = model(TEN);
    let json = serde_json::to_string(&ten).unwrap();
    assert!(!json.contains("\"auto\""));
    for (name, orientation) in ORIENTATIONS {
        let request = format!("{{\"model\":{json},\"orientation\":\"{name}\"}}");
        let answer: serde_json::Value = serde_json::from_str(&render_json(&request)).unwrap();
        let placed = layout_in(&ten, FULL_VIEW, Density::Normal, orientation).unwrap();
        assert_eq!(
            answer["svg"].as_str(),
            Some(svg::render(&placed).as_str()),
            "{name}"
        );
    }
}

/// A broken model still parses, so `validate` can name what is wrong with it.
#[test]
fn a_model_with_problems_still_gets_colours() {
    let broken = model(
        r#"title: "Library"
nodes:
  - {id: a, kind: source, label: "A", color: auto}
  - {id: x, kind: program, label: "X", sources: [nobody]}
"#,
    );
    assert!(colour_of(&broken, "a").starts_with('#'));
    assert_ne!(validate::validate(&broken), []);
}

#[test]
fn a_source_without_a_colour_is_still_refused() {
    let error = Model::parse(
        r#"title: "Library"
nodes:
  - {id: a, kind: source, label: "A"}
"#,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("color: auto"), "{error}");
}

#[test]
fn write_colours_prints_what_was_chosen() {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "tests/fixtures/auto-colour.diagram.yaml",
    ]
    .iter()
    .collect();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .args(["validate", "--write-colours"])
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let ten = model(TEN);
    for id in &ten.auto_colours {
        let line = format!("{id}: \"{}\"", colour_of(&ten, id));
        assert!(text.lines().any(|l| l == line), "{line} in {text}");
    }
    assert!(!text.contains("loans:"), "{text}");
}
