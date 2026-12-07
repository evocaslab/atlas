//! Relation kinds: the colour and the line pattern of each kind of arrow a chart names.
//!
//! Colour is never the only signal: every kind also has its own line pattern and a legend line with its name. Every
//! colour keeps a contrast of at least 4.5:1 against the page of its theme.

use std::fmt::Write as _;

use super::{FlowChart, Theme};

/// (light, dark, dash pattern); the kinds of a chart take these in the order of their names, then start again.
const STYLES: [(&str, &str, &str); 6] = [
    ("#0B5CAD", "#7DB8FF", ""),
    ("#9A3B00", "#FFA86B", "9 4"),
    ("#00694E", "#4FD1A5", "2 3"),
    ("#8A2A6B", "#F29BD4", "9 3 2 3"),
    ("#5B3FB0", "#BBA6FF", "14 4"),
    ("#6B5300", "#E2C04A", "5 5"),
];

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

/// The style number of `kind`, `None` for an arrow without one.
pub(super) fn index(chart: &FlowChart, kind: &str) -> Option<usize> {
    names(chart)
        .iter()
        .position(|k| *k == kind)
        .map(|i| i % STYLES.len())
}

fn colour(i: usize, theme: Theme) -> &'static str {
    let (light, dark, _) = STYLES[i % STYLES.len()];
    if theme == Theme::Dark { dark } else { light }
}

/// Stroke attributes of a line or a label plate of style `i`.
pub(super) fn stroke(i: usize, theme: Theme) -> String {
    format!(r#" class="k-line-{i}" stroke="{}""#, colour(i, theme))
}

/// Fill attributes of an arrow head of style `i`.
pub(super) fn fill(i: usize, theme: Theme) -> String {
    format!(r#" class="k-fill-{i}" fill="{}""#, colour(i, theme))
}

/// The ` stroke-dasharray` of style `i`; empty for a solid line.
pub(super) fn dash(i: usize) -> String {
    let (_, _, pattern) = STYLES[i % STYLES.len()];
    if pattern.is_empty() {
        String::new()
    } else {
        format!(r#" stroke-dasharray="{pattern}""#)
    }
}

/// The dark-mode rules of the styles the chart uses; empty for a chart without kinds.
pub(super) fn dark_style(chart: &FlowChart) -> String {
    let used = names(chart).len().min(STYLES.len());
    if used == 0 {
        return String::new();
    }
    let mut css = String::from("<style>@media (prefers-color-scheme: dark){");
    for (i, (_, dark, _)) in STYLES.iter().enumerate().take(used) {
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

    #[test]
    fn every_kind_colour_has_aa_text_contrast_on_its_page_and_its_own_line_pattern() {
        for (light, dark, _) in STYLES {
            assert!(1.05 / (luminance(light) + 0.05) >= 4.5, "{light}");
            let page = luminance("#0F141A");
            assert!((luminance(dark) + 0.05) / (page + 0.05) >= 4.5, "{dark}");
        }
        let mut patterns: Vec<&str> = STYLES.iter().map(|s| s.2).collect();
        patterns.sort_unstable();
        patterns.dedup();
        assert_eq!(patterns.len(), STYLES.len());
    }
}
