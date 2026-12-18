//! A timeline of one example run: a row per step with how long it took, its time limit and whether it kept it.
//!
//! Actor lanes show cumulative time. Without actors, rows use a logarithmic scale
//! and hatch over-limit bars. Both layouts describe limit breaches in words.

use crate::flow::Theme;
use crate::metrics;
use crate::svg::esc;

/// One row of the picture, in the order the example went through it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Step {
    /// Actor label. Supplying one switches the chart to actor lanes.
    pub actor: Option<String>,
    /// The step's name.
    pub name: String,
    /// How long it took, in seconds; `None` is "not measured".
    pub took: Option<u32>,
    /// Its time limit, in seconds; `None` is "no limit".
    pub limit: Option<u32>,
    /// One line about where the numbers come from; empty for none.
    pub note: String,
}

/// What [`render`] draws.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Timeline {
    /// The heading; empty for none.
    pub title: String,
    /// The rows.
    pub steps: Vec<Step>,
    /// Which palette.
    pub theme: Theme,
}

const MARGIN: i32 = 24;
/// Width of the scale.
const SCALE: i32 = 640;
const ROW: i32 = 84;
const BAR: i32 = 16;
/// The marks of the axis, those that fit the longest time.
const TICKS: [u32; 8] = [1, 10, 60, 600, 3600, 7200, 21_600, 86_400];

/// `90` is `1 min 30 s`: the two largest units that are not zero.
#[must_use]
pub fn spoken(seconds: u32) -> String {
    let parts = [
        (seconds / 3600, "h"),
        (seconds % 3600 / 60, "min"),
        (seconds % 60, "s"),
    ];
    let said: Vec<String> = parts
        .iter()
        .filter(|(n, _)| *n > 0)
        .take(2)
        .map(|(n, unit)| format!("{n} {unit}"))
        .collect();
    if said.is_empty() {
        "0 s".to_owned()
    } else {
        said.join(" ")
    }
}

/// Where a time sits on the scale, from 0 to [`SCALE`].
#[expect(
    clippy::cast_possible_truncation,
    reason = "the ratio is between 0 and 1, so the product fits an i32"
)]
fn at(seconds: u32, longest: u32) -> i32 {
    let log = |s: u32| f64::from(s.max(1)).ln_1p();
    (log(seconds.min(longest)) / log(longest) * f64::from(SCALE)).round() as i32
}

/// What the row says under its bar.
fn verdict(step: &Step) -> String {
    let took = step.took.map_or_else(
        || "not measured".to_owned(),
        |t| format!("took {}", spoken(t)),
    );
    let Some(limit) = step.limit else {
        return format!("{took} · no limit");
    };
    let judged = step.took.map_or_else(String::new, |t| {
        if t > limit {
            format!(" · OVER by {}", spoken(t - limit))
        } else {
            " · within".to_owned()
        }
    });
    format!("{took} · limit {}{judged}", spoken(limit))
}

fn style(theme: Theme) -> String {
    const LIGHT: &str = ".t-bg{fill:#FFFFFF}.t-ink{fill:#1F2328}.t-muted{fill:#57606A}.t-grid{stroke:#D0D7DE}\
        .t-bar{fill:#0B5CAD}.t-over{fill:#9A3B00}.t-hatch{stroke:#FFFFFF}.t-limit{stroke:#1F2328}";
    const DARK: &str = ".t-bg{fill:#0F141A}.t-ink{fill:#E6EDF3}.t-muted{fill:#9AA4AF}.t-grid{stroke:#30363D}\
        .t-bar{fill:#7DB8FF}.t-over{fill:#FFA86B}.t-hatch{stroke:#0F141A}.t-limit{stroke:#E6EDF3}";
    match theme {
        Theme::Light => format!("<style>{LIGHT}</style>"),
        Theme::Dark => format!("<style>{DARK}</style>"),
        Theme::Auto => {
            format!("<style>{LIGHT}@media (prefers-color-scheme:dark){{{DARK}}}</style>")
        }
    }
}

/// Append one formatted part.
fn add(out: &mut String, part: std::fmt::Arguments<'_>) {
    out.push_str(&part.to_string());
}

fn text(out: &mut String, (x, y): (i32, i32), class: &str, extra: &str, words: &str) {
    add(
        out,
        format_args!(
            r#"<text class="{class}" x="{x}" y="{y}"{extra}>{}</text>"#,
            esc(words)
        ),
    );
}

/// One step: its number and name, the bar and the limit mark, and what they say.
fn row(out: &mut String, (number, y): (i32, i32), longest: u32, step: &Step) {
    let bold = r#" font-weight="700""#;
    let name = format!("{number}. {}", step.name);
    text(out, (MARGIN, y + 18), "t-ink", bold, &name);
    let bar = y + 26;
    let over = step.took.zip(step.limit).is_some_and(|(t, l)| t > l);
    if let Some(took) = step.took {
        let long = at(took, longest).max(2);
        let class = if over { "t-over" } else { "t-bar" };
        add(
            out,
            format_args!(
                r#"<rect class="{class}" x="{MARGIN}" y="{bar}" width="{long}" height="{BAR}"/>"#
            ),
        );
        if over {
            for x in (MARGIN + 4..MARGIN + long - 8).step_by(10) {
                add(
                    out,
                    format_args!(
                        r#"<path class="t-hatch" stroke-width="2" d="M{x} {}l8 -{BAR}"/>"#,
                        bar + BAR
                    ),
                );
            }
        }
    }
    if let Some(limit) = step.limit {
        let x = MARGIN + at(limit, longest);
        add(
            out,
            format_args!(
                r#"<path class="t-limit" stroke-width="3" d="M{x} {}v{}"/>"#,
                bar - 5,
                BAR + 10
            ),
        );
    }
    text(out, (MARGIN, bar + BAR + 18), "t-ink", "", &verdict(step));
    if !step.note.is_empty() {
        let small = r#" font-size="12""#;
        text(out, (MARGIN, bar + BAR + 34), "t-muted", small, &step.note);
    }
}

fn actor(step: &Step) -> &str {
    step.actor
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("Unassigned")
}

fn label_width(label: &str) -> i32 {
    i32::try_from(label.chars().count()).unwrap_or(1000) * 11
}

// Give short steps enough room for their start time, even next to a long step.
fn span(step: &Step, longest: u32) -> i32 {
    let seconds = u64::from(step.took.unwrap_or_default());
    i32::try_from(seconds * 240 / u64::from(longest))
        .unwrap_or(240)
        .max(160)
}

fn lanes(chart: &Timeline) -> String {
    let mut actors = Vec::new();
    let mut details = Vec::new();
    let mut width = SCALE.max(label_width(&chart.title));
    for (number, step) in (1..).zip(&chart.steps) {
        if !actors.contains(&actor(step)) {
            actors.push(actor(step));
        }
        let name = format!("{number}. {}", step.name);
        let mut detail = verdict(step);
        if !step.note.is_empty() {
            detail.push_str(" · ");
            detail.push_str(&step.note);
        }
        width = width.max(label_width(&name)).max(label_width(&detail));
        details.push((name, detail));
    }
    let longest = chart
        .steps
        .iter()
        .filter_map(|s| s.took)
        .max()
        .unwrap_or(1)
        .max(1);
    let labels = actors.iter().map(|a| label_width(a)).max().unwrap_or(0);
    let left = MARGIN * 2 + labels.max(80);
    let end = left + chart.steps.iter().map(|s| span(s, longest)).sum::<i32>();
    let width = (width + 2 * MARGIN).max(end + 144);
    let bottom = 92 + i32::try_from(actors.len()).unwrap_or(0) * 48;
    let height = bottom + i32::try_from(details.len()).unwrap_or(0) * 52 + MARGIN;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="system-ui, sans-serif" font-size="14" role="img" aria-label="{}">"#,
        esc(&chart.title)
    );
    out.push_str(&style(chart.theme));
    add(
        &mut out,
        format_args!(r#"<rect class="t-bg" width="{width}" height="{height}"/>"#),
    );
    let bold = r#" font-weight="700""#;
    text(&mut out, (MARGIN, 36), "t-ink", bold, &chart.title);
    text(&mut out, (MARGIN, 76), "t-muted", "", "Elapsed →");
    for (y, name) in (92..).step_by(48).zip(&actors) {
        text(&mut out, (MARGIN, y + 28), "t-ink", bold, name);
        add(
            &mut out,
            format_args!(r#"<path class="t-grid" d="M{left} {y}H{end}"/>"#),
        );
    }
    let mut x = left;
    let mut elapsed = Some(0_u32);
    for (number, step) in (1..).zip(&chart.steps) {
        let time = elapsed.map_or_else(|| "?".to_owned(), spoken);
        text(&mut out, (x, 76), "t-muted", "", &time);
        let lane = actors.iter().position(|&a| a == actor(step)).unwrap_or(0);
        let y = 100 + i32::try_from(lane).unwrap_or(0) * 48;
        let size = span(step, longest);
        let bar = size - 4;
        add(
            &mut out,
            format_args!(
                r#"<path class="t-grid" d="M{x} 84V{bottom}"/><rect class="t-bar" x="{x}" y="{y}" width="{bar}" height="32" rx="5"/>"#
            ),
        );
        let label = step.took.map_or_else(|| "?".to_owned(), spoken);
        let words = format!("{number} · {label}");
        text(&mut out, (x + 8, y + 21), "t-bg", bold, &words);
        elapsed = elapsed.zip(step.took).and_then(|(a, b)| a.checked_add(b));
        x += size;
    }
    let time = elapsed.map_or_else(|| "?".to_owned(), spoken);
    text(&mut out, (end, 76), "t-muted", "", &time);
    for (y, (name, detail)) in (bottom + 24..).step_by(52).zip(details) {
        text(&mut out, (MARGIN, y), "t-ink", bold, &name);
        text(&mut out, (MARGIN, y + 19), "t-muted", "", &detail);
    }
    out.push_str("</svg>\n");
    out
}

/// The picture as an SVG document. The same input gives the same bytes.
#[must_use]
pub fn render(chart: &Timeline) -> String {
    if chart.steps.iter().any(|step| step.actor.is_some()) {
        return lanes(chart);
    }
    let longest = chart
        .steps
        .iter()
        .flat_map(|s| [s.took, s.limit])
        .flatten()
        .max()
        .unwrap_or(60)
        .max(2);
    let key =
        "Bar: time taken (hatched when over). Upright mark: the limit. The scale is logarithmic.";
    // The canvas grows to the widest line of words, so no title, verdict or note is cut off on the right.
    let mut widest = metrics::width(key, 12, false).max(metrics::width(&chart.title, 18, true));
    for (number, step) in (1..).zip(&chart.steps) {
        widest = widest
            .max(metrics::width(
                &format!("{number}. {}", step.name),
                14,
                true,
            ))
            .max(metrics::width(&verdict(step), 14, false))
            .max(metrics::width(&step.note, 12, false));
    }
    let width = (SCALE + 2 * MARGIN).max(widest + 2 * MARGIN);
    let head = if chart.title.is_empty() { 0 } else { 36 };
    let top = MARGIN + head + 24;
    let rows = i32::try_from(chart.steps.len()).unwrap_or(i32::MAX / ROW - 4);
    let bottom = top + rows * ROW;
    let height = bottom + 28 + MARGIN;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="system-ui, sans-serif" font-size="14" role="img" aria-label="{}">"#,
        esc(if chart.title.is_empty() {
            "timeline"
        } else {
            &chart.title
        })
    );
    out.push_str(&style(chart.theme));
    add(
        &mut out,
        format_args!(r#"<rect class="t-bg" width="{width}" height="{height}"/>"#),
    );
    if !chart.title.is_empty() {
        let bold = r#" font-size="18" font-weight="700""#;
        text(&mut out, (MARGIN, MARGIN + 18), "t-ink", bold, &chart.title);
    }
    let ticks: Vec<u32> = TICKS.into_iter().filter(|&t| t <= longest).collect();
    for &tick in &ticks {
        let middle = r#" font-size="12" text-anchor="middle""#;
        let x = MARGIN + at(tick, longest);
        text(&mut out, (x, top - 10), "t-muted", middle, &spoken(tick));
    }
    for (i, step) in (0..rows).zip(&chart.steps) {
        let y = top + i * ROW;
        // Grid lines cross the bar's band only, so none runs through words.
        for &tick in &ticks {
            let x = MARGIN + at(tick, longest);
            add(
                &mut out,
                format_args!(r#"<path class="t-grid" d="M{x} {}v{}"/>"#, y + 23, BAR + 6),
            );
        }
        row(&mut out, (i + 1, y), longest, step);
    }
    let small = r#" font-size="12""#;
    text(&mut out, (MARGIN, bottom + 20), "t-muted", small, key);
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(name: &str, took: Option<u32>, limit: Option<u32>) -> Step {
        Step {
            actor: None,
            name: name.into(),
            took,
            limit,
            note: String::new(),
        }
    }

    #[test]
    fn each_row_says_the_time_taken_the_limit_and_whether_it_was_kept() {
        let svg = render(&Timeline {
            steps: vec![
                step("pack", Some(28), Some(15)),
                step("load", Some(90), Some(180)),
                step("count", None, Some(7200)),
                step("drive", Some(5400), None),
            ],
            ..Timeline::default()
        });
        for said in [
            "took 28 s · limit 15 s · OVER by 13 s",
            "took 1 min 30 s · limit 3 min · within",
            "not measured · limit 2 h",
            "took 1 h 30 min · no limit",
        ] {
            assert!(svg.contains(said), "{said}");
        }
        assert!(svg.contains(r#"class="t-over""#) && svg.contains(r#"class="t-hatch""#));
        assert_eq!(svg.matches(r#"class="t-limit""#).count(), 3);
    }

    #[test]
    fn a_long_title_is_never_cut_off_on_the_right() {
        let name = "A very long step title that says what the step does and why it takes so long to finish";
        let mut long = step(name, Some(30), Some(60));
        long.note =
            "the numbers come from the run of the last release, measured on the slow runner".into();
        let chart = Timeline {
            title: "One change from commit to a landed branch, with every tier and its limit"
                .into(),
            steps: vec![step("pack", Some(28), Some(15)), long.clone()],
            ..Timeline::default()
        };
        let svg = render(&chart);
        let width: i32 = svg
            .split("width=\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .and_then(|s| s.parse().ok())
            .expect("a width");
        // Each line of words at the size and weight the picture draws it in.
        for (words, size, bold) in [
            (format!("2. {name}"), 14, true),
            (verdict(&long), 14, false),
            (long.note.clone(), 12, false),
            (chart.title, 18, true),
        ] {
            assert!(
                MARGIN + metrics::width(&words, size, bold) <= width,
                "{words} is wider than the picture ({width})"
            );
        }
    }

    #[test]
    fn the_scale_keeps_seconds_visible_next_to_hours() {
        assert!(at(15, 7200) > SCALE / 4);
        assert_eq!(at(7200, 7200), SCALE);
        assert!(at(180, 7200) < at(1800, 7200));
    }
}
