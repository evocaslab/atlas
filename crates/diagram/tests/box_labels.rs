//! Box labels stay between the icon on the left and the shape glyph on the right: they wrap, shrink to a floor, then
//! break a word with a hyphen, and never run under an icon.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use evocaslab_atlas_diagram::layout::{self, Density, Layout, Orientation};
use evocaslab_atlas_diagram::metrics;
use evocaslab_atlas_diagram::model::Model;

/// A box with an icon at the left and a shape glyph at the right (`component`), with a long single word as its label.
const MODEL: &str = r##"
title: "T"
nodes:
  - {id: s, kind: source, label: "S", color: "#E69F00"}
  - {id: d, kind: document, role: collector, label: "D", sources: [s]}
  - {id: o, kind: program, role: output, label: "Військовослужбовець", icon: "👤"}
  - {id: p, kind: program, role: output, label: "Військовослужбовець-контролер підрозділу", icon: "👤"}
  - {id: q, kind: program, role: output, label: "Короткий підпис"}
edges:
  - {from: d, to: o, label: "x"}
  - {from: d, to: p, label: "y"}
  - {from: d, to: q, label: "z"}
kinds:
  program: {shape: component}
"##;

const NO_SPACE: &str = "Надзвичайноздовгеслововбезпробілівіпробілів";

fn laid_out(text: &str) -> Layout {
    let m = Model::parse(text).unwrap();
    layout::layout_in(&m, "full", Density::Normal, Orientation::Layers).unwrap()
}

/// The `<text>` elements of one box: x, font size and content (the «kind» text with a halo is left out).
fn box_texts(svg: &str, id: &str) -> Vec<(i32, i32, String)> {
    let (_, from) = svg
        .split_once(&format!(r#"<g class="node" data-id="{id}""#))
        .unwrap();
    let body = from.split(r#"<g class="node""#).next().unwrap_or(from);
    let attr = |tag: &str, name: &str| {
        let key = format!(r#"{name}=""#);
        let (_, after) = tag.split_once(&key)?;
        Some(after.split('"').next()?.to_owned())
    };
    body.split("<text ")
        .skip(1)
        .filter_map(|t| {
            let (tag, rest) = t.split_once('>')?;
            if tag.contains("stroke=") {
                return None;
            }
            let content = rest.split("</text>").next()?.to_owned();
            Some((
                attr(tag, "x")?.parse().ok()?,
                attr(tag, "font-size")?.parse().ok()?,
                content,
            ))
        })
        .collect()
}

fn rect_of(l: &Layout, id: &str) -> layout::Rect {
    l.nodes.iter().find(|n| n.id == id).unwrap().rect
}

#[test]
fn a_long_label_stays_between_the_icon_and_the_shape_glyph() {
    let l = laid_out(MODEL);
    let svg = evocaslab_atlas_diagram::svg::render(&l);
    for id in ["o", "p"] {
        let rect = rect_of(&l, id);
        // The person icon is 16 px wide at 8 px from the left edge; the component glyph starts 25 px from the right.
        let (left, right) = (rect.x + 8 + 16 + 4, rect.x + rect.w - 25);
        let texts = box_texts(&svg, id);
        assert!(!texts.is_empty(), "{id} has no text");
        for (x, size, content) in texts {
            let w = metrics::width(&content, size, false);
            assert!(x >= left, "{id}: {content:?} starts at {x}, left of {left}");
            assert!(
                x + w <= right,
                "{id}: {content:?} at {size}px ends at {} past {right}",
                x + w
            );
            assert!(size >= 10, "{id}: {content:?} is drawn at {size}px");
        }
    }
}

#[test]
fn a_long_word_shrinks_but_a_fitting_label_keeps_the_usual_size() {
    let svg = evocaslab_atlas_diagram::svg::render(&laid_out(MODEL));
    assert!(
        box_texts(&svg, "o").iter().all(|t| t.1 < 13),
        "{:?}",
        box_texts(&svg, "o")
    );
    let label: Vec<_> = box_texts(&svg, "q")
        .into_iter()
        .filter(|t| t.2.contains("Короткий") || t.2.contains("підпис"))
        .collect();
    assert!(
        !label.is_empty() && label.iter().all(|t| t.1 == 13),
        "{label:?}"
    );
}

#[test]
fn a_word_too_wide_even_when_shrunk_is_broken_with_a_hyphen() {
    let text = MODEL.replace("Військовослужбовець\"", &format!("{NO_SPACE}\""));
    let l = laid_out(&text);
    let svg = evocaslab_atlas_diagram::svg::render(&l);
    let lines = box_texts(&svg, "o");
    assert!(
        lines.len() >= 2 && lines[0].2.ends_with('-'),
        "expected a hyphen break: {lines:?}"
    );
    let rect = rect_of(&l, "o");
    for (x, size, content) in lines {
        assert!(x + metrics::width(&content, size, false) <= rect.x + rect.w - 25);
    }
}

#[test]
fn every_shape_with_a_glyph_reserves_room_on_the_right() {
    for (shape, glyph) in [
        ("component", 25),
        ("artifact", 22),
        ("actor", 18),
        ("note", 12),
    ] {
        let text = MODEL.replace(
            "program: {shape: component}",
            &format!("program: {{shape: {shape}}}"),
        );
        let l = laid_out(&text);
        let svg = evocaslab_atlas_diagram::svg::render(&l);
        let rect = rect_of(&l, "o");
        for (x, size, content) in box_texts(&svg, "o") {
            let end = x + metrics::width(&content, size, false);
            assert!(
                end <= rect.x + rect.w - glyph,
                "{shape}: {content:?} ends at {end}"
            );
        }
    }
}
