//! Relation kinds: the colour and the line pattern of each kind of arrow a chart names.
//!
//! Colour says how it went, where a kind says so: green for good, red for bad, orange for a warning. Every other kind
//! takes a colour that means nothing. Colour is never the only signal: every kind also has its own line pattern and a
//! legend line with its name. Every colour keeps a contrast of at least 4.5:1 against the page of its theme.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::{FlowChart, Theme};
use crate::model::LineStyle;

/// (light, dark). Every neutral kind takes [`GREY`]; the last three are good, bad and warning. The others are kept for
/// a chart that asks for them by name later.
const COLOURS: [(&str, &str); 7] = [
    ("#0B5CAD", "#7DB8FF"),
    ("#5B3FB0", "#BBA6FF"),
    ("#8A2A6B", "#F29BD4"),
    ("#4A5568", "#AAB6C5"),
    ("#00694E", "#4FD1A5"),
    ("#B3261E", "#FF8A80"),
    ("#9A4D00", "#FFB454"),
];
/// The colour of every neutral kind: grey, so green, red and orange stand out; the line pattern tells kinds apart.
const GREY: usize = 3;
const GOOD: usize = 4;
const BAD: usize = 5;
const WARNING: usize = 6;

/// The line patterns; the kinds of a chart take these in the order of their names, whatever their colour.
const DASHES: [&str; 6] = ["", "9 4", "2 3", "9 3 2 3", "14 4", "5 5"];

/// The words that say how it went without being told.
const GOOD_WORDS: [&str; 8] = [
    "good", "pass", "passed", "ok", "success", "approved", "accepted", "green",
];
const BAD_WORDS: [&str; 10] = [
    "bad", "fail", "failed", "failure", "refused", "rejected", "denied", "error", "blocked", "red",
];
const WARNING_WORDS: [&str; 6] = ["warning", "warn", "retry", "rework", "timeout", "risk"];

/// How one kind is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Style {
    colour: usize,
    dash: usize,
}

/// The colour a kind means by the chart's `tones`, else by its own word; `None` for a neutral kind.
fn tone(chart: &FlowChart, kind: &str) -> Option<usize> {
    tone_in(&chart.tones, kind)
}

/// The light colour a box view draws a relation of `kind` in (`#RRGGBB`): green, red or orange when `tones` or the
/// kind's own word says how it went, else `None` (the line keeps its usual colour; box views draw no legend of kinds).
#[must_use]
pub fn tone_colour(tones: &BTreeMap<String, String>, kind: &str) -> Option<&'static str> {
    tone_in(tones, kind).map(|i| COLOURS[i % COLOURS.len()].0)
}

/// The line pattern that goes with [`tone_colour`], so colour is not the only sign: solid for good (`None`), dashed
/// for bad, dotted for a warning.
#[must_use]
pub fn tone_pattern(tones: &BTreeMap<String, String>, kind: &str) -> Option<LineStyle> {
    match tone_in(tones, kind)? {
        BAD => Some(LineStyle::Dashed),
        WARNING => Some(LineStyle::Dotted),
        _ => None,
    }
}

fn tone_in(tones: &BTreeMap<String, String>, kind: &str) -> Option<usize> {
    if let Some(said) = tones.get(kind) {
        return match said.as_str() {
            "good" => Some(GOOD),
            "bad" => Some(BAD),
            "warning" => Some(WARNING),
            _ => None,
        };
    }
    let word = kind.to_ascii_lowercase();
    [
        (GOOD, &GOOD_WORDS[..]),
        (BAD, &BAD_WORDS[..]),
        (WARNING, &WARNING_WORDS[..]),
    ]
    .into_iter()
    .find_map(|(colour, words)| words.contains(&word.as_str()).then_some(colour))
}

/// The kinds the chart's arrows name, sorted, each once.
pub(super) fn names(chart: &FlowChart) -> Vec<&str> {
    let mut out: Vec<&str> = chart
        .edges
        .iter()
        .map(|e| e.kind.as_str())
        .filter(|k| !k.is_empty())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The style of `kind`, `None` for an arrow without one.
pub(super) fn index(chart: &FlowChart, kind: &str) -> Option<Style> {
    let names = names(chart);
    let at = names.iter().position(|k| *k == kind)?;
    Some(Style {
        colour: tone(chart, kind).unwrap_or(GREY),
        dash: at % DASHES.len(),
    })
}

fn colour(s: Style, theme: Theme) -> &'static str {
    let (light, dark) = COLOURS[s.colour % COLOURS.len()];
    if theme == Theme::Dark { dark } else { light }
}

/// Stroke attributes of a line or a label plate of a style.
pub(super) fn stroke(s: Style, theme: Theme) -> String {
    format!(
        r#" class="k-line-{}" stroke="{}""#,
        s.colour,
        colour(s, theme)
    )
}

/// Fill attributes of an arrow head of a style.
pub(super) fn fill(s: Style, theme: Theme) -> String {
    format!(
        r#" class="k-fill-{}" fill="{}""#,
        s.colour,
        colour(s, theme)
    )
}

/// The ` stroke-dasharray` of a style; empty for a solid line.
pub(super) fn dash(s: Style) -> String {
    let pattern = DASHES[s.dash % DASHES.len()];
    if pattern.is_empty() {
        String::new()
    } else {
        format!(r#" stroke-dasharray="{pattern}""#)
    }
}

/// The dark-mode rules of the colours the chart uses; empty for a chart without kinds.
pub(super) fn dark_style(chart: &FlowChart) -> String {
    let mut used: Vec<usize> = names(chart)
        .iter()
        .filter_map(|k| index(chart, k))
        .map(|s| s.colour)
        .collect();
    used.sort_unstable();
    used.dedup();
    if used.is_empty() {
        return String::new();
    }
    let mut css = String::from("<style>@media (prefers-color-scheme: dark){");
    for i in used {
        let dark = COLOURS[i % COLOURS.len()].1;
        put!(
            css,
            ".k-line-{i}{{stroke:{dark}}}.k-fill-{i}{{fill:{dark}}}"
        );
    }
    css.push_str("}</style>");
    css
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(hex: &str) -> f64 {
        let channel = |at: usize| {
            let pair = hex.get(at..at + 2).unwrap();
            let v = f64::from(u8::from_str_radix(pair, 16).unwrap()) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        [(0.2126, 1), (0.7152, 3), (0.0722, 5)]
            .iter()
            .map(|&(weight, at)| weight * channel(at))
            .sum()
    }

    /// The light colour the chart's arrows of `kind` take.
    fn drawn(kinds: &[&str], tones: &[(&str, &str)], kind: &str) -> String {
        let chart = FlowChart {
            edges: kinds
                .iter()
                .map(|k| crate::flow::FlowEdge {
                    kind: (*k).to_owned(),
                    ..crate::flow::FlowEdge::default()
                })
                .collect(),
            tones: tones
                .iter()
                .map(|(k, t)| ((*k).to_owned(), (*t).to_owned()))
                .collect(),
            ..FlowChart::default()
        };
        stroke(index(&chart, kind).unwrap(), Theme::Light)
    }

    const GREEN: &str = "#00694E";
    const RED: &str = "#B3261E";
    const ORANGE: &str = "#9A4D00";

    #[test]
    fn a_kind_that_says_how_it_went_takes_that_colour() {
        let kinds = ["change", "pass", "refused", "retry"];
        assert!(drawn(&kinds, &[], "pass").contains(GREEN));
        assert!(drawn(&kinds, &[], "refused").contains(RED));
        assert!(drawn(&kinds, &[], "retry").contains(ORANGE));
    }

    #[test]
    fn every_neutral_kind_is_grey() {
        let kinds = ["a", "b", "c", "pass"];
        let grey = COLOURS[GREY].0;
        for kind in ["a", "b", "c"] {
            assert!(drawn(&kinds, &[], kind).contains(grey), "{kind}");
        }
        assert!(!drawn(&kinds, &[], "pass").contains(grey));
    }

    #[test]
    fn a_neutral_kind_never_takes_a_colour_that_means_something() {
        let kinds = ["a", "b", "c", "d", "e", "f", "g", "h"];
        for kind in kinds {
            let paint = drawn(&kinds, &[], kind);
            for meant in [GREEN, RED, ORANGE] {
                assert!(!paint.contains(meant), "{kind} {meant}: {paint}");
            }
        }
    }

    #[test]
    fn the_chart_can_set_the_tone_of_a_kind_over_the_word() {
        let kinds = ["deploy", "refused"];
        assert!(drawn(&kinds, &[("deploy", "good")], "deploy").contains(GREEN));
        assert!(!drawn(&kinds, &[("refused", "neutral")], "refused").contains(RED));
    }

    #[test]
    fn every_kind_colour_has_aa_text_contrast_on_its_page_and_there_are_six_line_patterns() {
        for (light, dark) in COLOURS {
            assert!(1.05 / (luminance(light) + 0.05) >= 4.5, "{light}");
            let page = luminance("#0F141A");
            assert!((luminance(dark) + 0.05) / (page + 0.05) >= 4.5, "{dark}");
        }
        let mut patterns = DASHES.to_vec();
        patterns.sort_unstable();
        patterns.dedup();
        assert_eq!(patterns.len(), DASHES.len());
    }
}
