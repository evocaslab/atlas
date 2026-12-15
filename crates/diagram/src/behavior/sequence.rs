//! Sequence diagram: participants across the top, a lifeline each, messages and notes in time order.

use crate::svg::BORDER_STRONG;
use std::collections::BTreeMap;

use super::{
    Behavior, HEADING_H, LINE, LINE_H, MARGIN, MessageStyle, lines, n, text_block, text_box,
    text_w, wrap,
};
use crate::svg::esc;

const SELF_W: i32 = 32;
const SELF_H: i32 = 18;
const ROW_GAP: i32 = 24;

enum Row {
    Message {
        from: usize,
        to: usize,
        label: Vec<String>,
        style: MessageStyle,
    },
    Note {
        left: usize,
        right: usize,
        text: Vec<String>,
    },
}

/// What the rows drew: their SVG, where they end and how far right they reach.
struct Body {
    svg: String,
    end: i32,
    max_x: i32,
}

fn rows_of(b: &Behavior) -> Vec<Row> {
    let index: BTreeMap<&str, usize> = b
        .participants
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();
    let mut rows: Vec<Row> = Vec::new();
    for s in &b.steps {
        if let (Some(from), Some(to)) = (&s.from, &s.to) {
            if let (Some(&f), Some(&t)) = (index.get(from.as_str()), index.get(to.as_str())) {
                rows.push(Row::Message {
                    from: f,
                    to: t,
                    label: lines(&s.label, 36),
                    style: s.style,
                });
            }
        } else if let Some(note) = &s.note {
            let ids: Vec<usize> = s
                .over
                .iter()
                .filter_map(|id| index.get(id.as_str()).copied())
                .collect();
            if let (Some(&lo), Some(&hi)) = (ids.iter().min(), ids.iter().max()) {
                rows.push(Row::Note {
                    left: lo,
                    right: hi,
                    text: lines(note, 32),
                });
            }
        }
    }
    rows
}

/// Lifeline positions: neighbours kept apart, widened until every label and note fits.
fn columns(rows: &[Row], head_w: &[i32]) -> Vec<i32> {
    let last = head_w.len().saturating_sub(1);
    let mut dist: Vec<i32> = (0..last)
        .map(|i| i32::midpoint(head_w[i], head_w[i + 1]) + 24)
        .collect();
    let mut needs: Vec<(usize, usize, i32)> = Vec::new();
    for r in rows {
        match r {
            Row::Message {
                from, to, label, ..
            } => {
                let lw = text_box(label).0;
                if from == to {
                    if *from < last {
                        needs.push((*from, from + 1, lw + SELF_W + 48));
                    }
                } else {
                    needs.push(((*from).min(*to), (*from).max(*to), lw + 44));
                }
            }
            Row::Note { left, right, text } if left != right => {
                needs.push((*left, *right, text_box(text).0 + 36));
            }
            Row::Note { .. } => {}
        }
    }
    needs.sort_by_key(|&(lo, hi, _)| (hi - lo, lo));
    for (lo, hi, want) in needs {
        let have: i32 = dist[lo..hi].iter().sum();
        if have < want {
            let span = n(hi - lo);
            let extra = want - have;
            for (k, d) in dist[lo..hi].iter_mut().enumerate() {
                *d += extra / span + i32::from(n(k) < extra % span);
            }
        }
    }
    let mut xs: Vec<i32> = Vec::new();
    let mut x = head_w.first().copied().unwrap_or(0) / 2;
    for i in 0..head_w.len() {
        if i > 0 {
            x += dist[i - 1];
        }
        xs.push(x);
    }
    xs
}

/// Messages and notes from the top down, starting below the participant boxes.
fn draw_rows(rows: &[Row], xs: &[i32], head_h: i32, mut max_x: i32) -> Body {
    let mut y = head_h + ROW_GAP;
    let mut svg = String::new();
    for r in rows {
        match r {
            Row::Message {
                from,
                to,
                label,
                style,
            } => {
                let (lw, lh) = text_box(label);
                let ay = y + lh + 8;
                let (dash, marker) = match style {
                    MessageStyle::Call => ("", "head"),
                    MessageStyle::Reply => (r#" stroke-dasharray="6 4""#, "head-open"),
                    MessageStyle::Async => ("", "head-open"),
                };
                if from == to {
                    let x0 = xs[*from];
                    emit!(
                        svg,
                        r#"<path d="M{x0},{ay} L{},{ay} L{},{} L{x0},{}" fill="none" stroke="{LINE}" stroke-width="{BORDER_STRONG}"{dash} marker-end="url(#{marker})"/>"#,
                        x0 + SELF_W,
                        x0 + SELF_W,
                        ay + SELF_H,
                        ay + SELF_H
                    );
                    let cx = x0 + SELF_W + 8 + lw / 2;
                    svg.push_str(&text_block(cx, ay + SELF_H / 2, label, ""));
                    max_x = max_x.max(cx + lw / 2);
                    y = ay + SELF_H + ROW_GAP;
                } else {
                    let (x1, x2) = (xs[*from], xs[*to]);
                    emit!(
                        svg,
                        r#"<path d="M{x1},{ay} L{x2},{ay}" fill="none" stroke="{LINE}" stroke-width="{BORDER_STRONG}"{dash} marker-end="url(#{marker})"/>"#
                    );
                    svg.push_str(&text_block(
                        i32::midpoint(x1, x2),
                        ay - 5 - lh / 2,
                        label,
                        "",
                    ));
                    y = ay + ROW_GAP;
                }
            }
            Row::Note { left, right, text } => {
                let (tw, th) = text_box(text);
                let (x1, x2) = (xs[*left], xs[*right]);
                let w = (tw + 24).max(x2 - x1 + 40);
                let h = th + 14;
                let cx = i32::midpoint(x1, x2);
                emit!(
                    svg,
                    r##"<rect x="{}" y="{y}" width="{w}" height="{h}" rx="3" fill="#FFF6D0" stroke="#A58A00" stroke-width="1.2"/>"##,
                    cx - w / 2
                );
                svg.push_str(&text_block(cx, y + h / 2, text, ""));
                max_x = max_x.max(cx + w / 2);
                y += h + ROW_GAP;
            }
        }
    }
    Body { svg, end: y, max_x }
}

pub(super) fn render(b: &Behavior) -> String {
    let heads: Vec<Vec<String>> = b.participants.iter().map(|p| lines(&p.label, 22)).collect();
    let head_w: Vec<i32> = heads.iter().map(|l| (text_box(l).0 + 28).max(96)).collect();
    let head_h = heads.iter().map(|l| text_box(l).1).max().unwrap_or(LINE_H) + 16;
    let rows = rows_of(b);
    let xs = columns(&rows, &head_w);
    let reach = xs.last().copied().unwrap_or(0) + head_w.last().copied().unwrap_or(0) / 2;
    let Body {
        svg: body,
        end,
        max_x,
    } = draw_rows(&rows, &xs, head_h, reach);

    // lifelines and boxes
    let mut frame = String::new();
    for (i, p) in b.participants.iter().enumerate() {
        emit!(
            frame,
            r##"<line x1="{x}" y1="{head_h}" x2="{x}" y2="{end}" stroke="#9AA3AD" stroke-width="1" stroke-dasharray="5 4"/>"##,
            x = xs[i]
        );
        for top in [0, end] {
            emit!(
                frame,
                r##"<g id="p-{id}-{top}"><rect x="{}" y="{top}" width="{}" height="{head_h}" rx="4" fill="#EEF3FA" stroke="#3B5B8C" stroke-width="{BORDER_STRONG}"/>"##,
                xs[i] - head_w[i] / 2,
                head_w[i],
                id = esc(&p.id)
            );
            frame.push_str(&text_block(xs[i], top + head_h / 2, &heads[i], ""));
            frame.push_str("</g>\n");
        }
    }
    let title_w = text_w(b.title.trim()) * 8 / 7;
    let content_w = max_x;
    let width = content_w.max(title_w) + 2 * MARGIN;
    let height = end + head_h + 2 * MARGIN + HEADING_H;
    let shift_x = MARGIN + (content_w.max(title_w) - content_w) / 2;
    let shift_y = MARGIN + HEADING_H;
    let out = format!(
        "<g class=\"sequence\" transform=\"translate({shift_x} {shift_y})\">\n{frame}{body}</g>\n"
    );
    wrap(b, width, height, &out)
}
