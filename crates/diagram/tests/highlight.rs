//! The border scale and the highlight of the interactive pages.

use evocaslab_atlas_diagram::svg::{BORDER, BORDER_SELECTED, BORDER_STRONG};

const SHEETS: [(&str, &str); 2] = [
    (
        "interactive.css",
        include_str!("../src/flow/interactive.css"),
    ),
    ("flow_page.html", include_str!("../src/flow_page.html")),
];

#[test]
fn the_border_scale_pins_the_default_strong_and_selected_widths() {
    assert_eq!((BORDER, BORDER_STRONG, BORDER_SELECTED), ("1", "1.5", "2"));
}

#[test]
fn a_selected_box_uses_the_selected_width_of_the_scale() {
    let mut seen = 0;
    for (name, sheet) in SHEETS {
        for rule in sheet.lines() {
            let selected = [".atlas-sel>", ".atlas-on.atlas-node>", ".m-node.sel>"]
                .iter()
                .any(|s| rule.contains(s));
            let Some((_, width)) = rule.split_once("stroke-width:") else {
                continue;
            };
            if selected {
                let width: String = width
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                assert_eq!(width, BORDER_SELECTED, "{name}: {rule}");
                seen += 1;
            }
        }
    }
    assert_eq!(seen, 4, "a highlight rule moved; update this test");
}

#[test]
fn the_faded_rest_stays_readable() {
    let [(_, interactive), (_, page)] = SHEETS;
    assert!(interactive.contains(".atlas-dim .atlas-label{opacity:.55}"));
    assert!(page.contains("--dim:.55}"));
}
