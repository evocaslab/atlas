//! A step with a time budget draws a short title and separate rows for limit, measured time and effect, with a mark
//! when the measured time is over the limit.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::load;
use evocaslab_atlas::render::{Format, Options, render_view_with};

/// A bakery's two checks: proving takes longer than its limit, baking does not.
fn bakery(style: &str) -> String {
    // Elements tagged `step` make a flow view; without the tag the same view is a box view.
    let tags = if style.is_empty() {
        ""
    } else {
        "tags: [step]\n"
    };
    let step = |id: &str, name: &str, times: &str| {
        (
            format!("elements/b.{id}.yaml"),
            format!("id: b.{id}\nkind: component\nname: \"{name}\"\n{tags}parent: b\n{times}"),
        )
    };
    let files = vec![
        (
            "atlas.yaml".into(),
            "format: atlas/0\nworkspace: b\n".into(),
        ),
        (
            "elements/b.yaml".into(),
            "id: b\nkind: component\nname: Bakery\n".into(),
        ),
        (
            "views/v.yaml".into(),
            format!("id: v\ntitle: Bakery\ninclude: [\"parent = b\"]\n{style}"),
        ),
        step(
            "prove",
            "Prove dough",
            "limit: 15s\ntook: 41s\neffect: holds the oven\n",
        ),
        step("bake", "Bake", "limit: 3m\ntook: 2m\n"),
        step("rest", "Rest", "effect: lets it cool\n"),
        (
            "relations/b.prove--then--b.bake.yaml".into(),
            "id: b.prove--then--b.bake\nfrom: b.prove\nto: b.bake\n".into(),
        ),
    ];
    let ws = load::load_texts(&files).unwrap().0;
    render_view_with(&ws, "v", Format::Svg, &Options::default())
        .unwrap()
        .0
}

/// The words of every `<text>` in the drawing, without the `<tspan>` around a wrapped line.
fn texts(svg: &str) -> Vec<String> {
    svg.split("<text")
        .skip(1)
        .filter_map(|part| part.split_once('>')?.1.split_once("</text>"))
        .map(|(body, _)| {
            body.split('<')
                .map(|piece| piece.split_once('>').map_or(piece, |(_, words)| words))
                .collect()
        })
        .collect()
}

#[test]
fn a_tier_box_draws_title_limit_measured_and_effect_rows_and_marks_an_overrun() {
    for style in ["style: flow\n", ""] {
        let svg = bakery(style);
        let words = texts(&svg);
        for row in [
            "Prove dough",
            "limit: 15 s",
            "effect: holds the oven",
            "limit: 3 min",
            "measured: 2 min",
        ] {
            assert!(words.iter().any(|w| w == row), "{style}: {row}: {words:?}");
        }
        // A box view cuts a long row into two, so read the rows as one text.
        let all = words.join(" ");
        assert_eq!(all.matches("over by 26 s").count(), 1, "{style}: {words:?}");
        // The mark: a drawn triangle in a flow view, a sign before the row in a box view. Only the overrun has one.
        if style.is_empty() {
            assert!(all.contains("▲ measured: 41 s"), "{words:?}");
            assert_eq!(svg.matches('▲').count(), 1);
        } else {
            assert_eq!(svg.matches("tier-mark").count(), 1, "{svg}");
        }
    }
}

#[test]
fn a_tier_box_draws_no_row_for_a_value_it_does_not_have() {
    for style in ["style: flow\n", ""] {
        let all = texts(&bakery(style)).join(" ");
        assert!(all.contains("Rest"), "{style}: {all}");
        assert!(all.contains("lets it cool"), "{style}: {all}");
        assert!(!all.contains("limit: none"), "{style}: {all}");
        assert!(!all.contains("not measured"), "{style}: {all}");
    }
}
