//! The rows of a tier box: under the short title, one row each for the time limit, the measured time and the effect,
//! with a drawn mark when the measured time is over the limit.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::{LINE, Role, TEXT, Theme, count, escape, line_paint, paint, plain, wrap};
use crate::metrics;
use crate::timeline::spoken;

/// What a step costs and does; a box that has it draws these as rows under its title.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tier {
    /// The time limit in seconds; `None` is "no limit".
    pub limit: Option<u32>,
    /// The measured time in seconds; `None` is "not measured".
    pub took: Option<u32>,
    /// What a run of the step does, in a few words; `None` draws no row.
    pub effect: Option<String>,
}

/// Width the words of one row wrap at.
const WRAP: i32 = 230;
/// The room of the mark before an over-limit row.
const MARK: i32 = 16;
/// The space around the line between the title and the rows.
const GAP: i32 = 8;
/// The colour of the mark and its row, light and dark: the timeline's "over" colour.
const OVER: (&str, &str) = ("#9A3B00", "#FFA86B");

/// One drawn line; `over` belongs to a measured time over its limit, `mark` is its first line.
struct Row {
    text: String,
    over: bool,
    mark: bool,
}

/// The rows as text, one each: limit, measured time (saying by how much it is over), effect. `uk` picks Ukrainian.
#[must_use]
pub fn tier_lines(tier: &Tier, uk: bool) -> Vec<String> {
    let limit = tier
        .limit
        .map_or_else(|| if uk { "немає" } else { "none" }.to_owned(), spoken);
    let mut took = tier.took.map_or_else(
        || {
            if uk {
                "не виміряно"
            } else {
                "not measured"
            }
            .to_owned()
        },
        spoken,
    );
    if let Some(by) = over_by(tier) {
        let word = if uk {
            "перевищення на"
        } else {
            "over by"
        };
        took = format!("{took}, {word} {}", spoken(by));
    }
    let (l, m, e) = if uk {
        ("ліміт", "виміряно", "ефект")
    } else {
        ("limit", "measured", "effect")
    };
    let mut lines = vec![format!("{l}: {limit}"), format!("{m}: {took}")];
    if let Some(effect) = &tier.effect {
        lines.push(format!("{e}: {}", plain(effect)));
    }
    lines
}

/// Seconds over the limit, if the measured time is over it.
fn over_by(tier: &Tier) -> Option<u32> {
    let (took, limit) = tier.took.zip(tier.limit)?;
    took.checked_sub(limit).filter(|&by| by > 0)
}

fn rows(tier: &Tier, uk: bool) -> Vec<Row> {
    let over = over_by(tier).is_some();
    let mut out = Vec::new();
    for (i, line) in tier_lines(tier, uk).iter().enumerate() {
        let over = over && i == 1;
        for (j, text) in wrap(line, WRAP).into_iter().enumerate() {
            out.push(Row {
                text,
                over,
                mark: over && j == 0,
            });
        }
    }
    out
}

/// The room the rows need under a title: (width, height).
pub(super) fn room(tier: &Tier, uk: bool) -> (i32, i32) {
    let rows = rows(tier, uk);
    let width = rows
        .iter()
        .map(|r| metrics::width(&r.text, TEXT, r.over) + if r.over { MARK } else { 0 })
        .max()
        .unwrap_or(0);
    (width, count(rows.len()) * LINE + GAP)
}

/// The separator and the rows in the lower part of the box (left, bottom, width).
pub(super) fn draw(
    out: &mut String,
    tier: &Tier,
    uk: bool,
    (left, bottom, width): (i32, i32, i32),
    theme: Theme,
) {
    let height = room(tier, uk).1;
    let top = bottom - height - 4;
    put!(
        out,
        r#"<path d="M{left},{top}H{}"{} stroke-width="1"/>"#,
        left + width,
        line_paint(Role::Arrow, theme).replace("class=\"", "class=\"tier-rule ")
    );
    let fill = if theme == Theme::Dark { OVER.1 } else { OVER.0 };
    if theme == Theme::Auto && over_by(tier).is_some() {
        put!(
            out,
            "<style>@media (prefers-color-scheme: dark){{.tier-over{{fill:{}}}}}</style>",
            OVER.1
        );
    }
    let mut y = top + GAP / 2 + LINE - 3;
    for row in rows(tier, uk) {
        let mut x = left + 12;
        if row.mark {
            put!(
                out,
                r#"<path class="tier-over tier-mark" fill="{fill}" fill-rule="evenodd" d="M{},{}l6,11h-12zM{},{}h2v4h-2zM{},{}h2v2h-2z"/>"#,
                x + 6,
                y - 10,
                x + 5,
                y - 7,
                x + 5,
                y - 2
            );
        }
        if row.over {
            x += MARK;
            put!(
                out,
                r#"<text class="tier-row tier-over" x="{x}" y="{y}" font-size="{TEXT}" font-weight="bold" fill="{fill}">{}</text>"#,
                escape(&row.text)
            );
        } else {
            let ink = paint(Role::Ink, theme).replace("class=\"", "class=\"tier-row ");
            put!(
                out,
                r#"<text x="{x}" y="{y}" font-size="{TEXT}"{ink}>{}</text>"#,
                escape(&row.text)
            );
        }
        y += LINE;
    }
}
