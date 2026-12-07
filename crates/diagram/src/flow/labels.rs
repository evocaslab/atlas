//! Arrow labels: where a label's text goes and the rectangle it covers, and spreading labels that lie on each other.
//!
//! The drawing, the audit and the routing all place a label the same way through `label_place`.

use super::{LINE, Label, Line, count, widest};

/// Where a label's text goes: anchor, x and centre y, and the rectangle it covers.
pub(super) fn label_place(
    x: i32,
    y: i32,
    vertical: bool,
    lines: &[String],
) -> (&'static str, i32, i32, [i32; 4]) {
    let w = widest(lines);
    let h = count(lines.len()) * LINE;
    if vertical {
        ("start", x + 5, y, [x + 5, y - h / 2, x + 5 + w, y + h / 2])
    } else {
        // Two units off the line: close enough to read as its label, and the line itself stays uncovered.
        let y_mid = y - 2 - h / 2;
        (
            "middle",
            x,
            y_mid,
            [x - w / 2, y_mid - h / 2, x + w / 2, y_mid + h / 2],
        )
    }
}

fn rects_overlap(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// How many line pieces a label rectangle lies on (a flat piece counts as a thin rectangle).
fn lines_under(r: [i32; 4], routes: &[(Line, Vec<(i32, i32)>)]) -> usize {
    routes
        .iter()
        .flat_map(|(_, pts)| pts.windows(2))
        .filter(|w| {
            let flat = [
                w[0].0.min(w[1].0),
                w[0].1.min(w[1].1),
                w[0].0.max(w[1].0) + 1,
                w[0].1.max(w[1].1) + 1,
            ];
            rects_overlap(r, flat)
        })
        .count()
}

fn on_a_line(r: [i32; 4], routes: &[(Line, Vec<(i32, i32)>)]) -> bool {
    lines_under(r, routes) > 0
}

/// A piece of line, the index of its label, its route and its edge.
pub(super) type LabelHolder = (((i32, i32), (i32, i32)), usize, Vec<(i32, i32)>, usize);

/// Labels that lie on another label (several edges into one target, parallel buses) slide along the piece they sit on
/// to the nearest place where no label and, if possible, no line is under the text; a label that has no such place
/// stays. Labels are in layout space, top to bottom; whether two lie on each other is judged as drawn (`to_drawn`,
/// and `sideways` when the chart is turned), because the text stays level when the geometry turns.
pub(super) fn spread_labels(
    holders: &[LabelHolder],
    labels: &mut [Label],
    routes: &[(Line, Vec<(i32, i32)>)],
    boxes: &[[i32; 4]],
    to_drawn: &dyn Fn((i32, i32)) -> (i32, i32),
    sideways: bool,
) {
    let boxes: Vec<[i32; 4]> = boxes
        .iter()
        .map(|b| {
            let (p, q) = (to_drawn((b[0], b[1])), to_drawn((b[2], b[3])));
            [p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1)]
        })
        .collect();
    let routes: Vec<(Line, Vec<(i32, i32)>)> = routes
        .iter()
        .map(|(kind, pts)| (*kind, pts.iter().map(|&p| to_drawn(p)).collect()))
        .collect();
    let routes = routes.as_slice();
    // One unit of air, as the audit grows a label before it tests it.
    let rect = |l: &Label| {
        let (x, y) = to_drawn((l.0, l.1));
        let r = label_place(x, y, l.2 != sideways, &l.3).3;
        [r[0] - 1, r[1] - 1, r[2] + 1, r[3] + 1]
    };
    let clash = |labels: &[Label], li: usize, r: [i32; 4]| {
        boxes.iter().any(|&b| rects_overlap(r, b))
            || labels
                .iter()
                .enumerate()
                .any(|(j, other)| j != li && rects_overlap(r, rect(other)))
    };
    for &((p, q), li, ref route, _) in holders {
        let Some(label) = labels.get(li) else {
            continue;
        };
        let now = rect(label);
        if !clash(labels, li, now) && !on_a_line(now, routes) {
            continue;
        }
        // The piece it sits on first; then the other pieces of its own route, longest first, so a label that has no
        // room on a crowded fan (several branches of one box) moves to a free stretch of its own line.
        let mut pieces: Vec<((i32, i32), (i32, i32))> = vec![(p, q)];
        let mut others: Vec<((i32, i32), (i32, i32))> = route
            .windows(2)
            .map(|w| (w[0], w[1]))
            .filter(|&(a, b)| (a, b) != (p, q) && (a.0 - b.0).abs() + (a.1 - b.1).abs() >= 24)
            .collect();
        others.sort_by_key(|&(a, b)| std::cmp::Reverse((a.0 - b.0).abs() + (a.1 - b.1).abs()));
        pieces.extend(others);
        // The clash-free spot with the fewest lines under the text, when no spot is clear of lines.
        let mut fallback: Option<(usize, i32, i32, bool)> = None;
        let mut chosen: Option<(i32, i32, bool)> = None;
        'pieces: for (p, q) in pieces {
            let (lo_x, hi_x) = (p.0.min(q.0), p.0.max(q.0));
            let (lo_y, hi_y) = (p.1.min(q.1), p.1.max(q.1));
            let vertical = p.0 == q.0;
            for f in [50, 35, 65, 20, 80, 10, 90, 5, 95] {
                let at = if vertical {
                    (lo_x, lo_y + (hi_y - lo_y) * f / 100)
                } else {
                    (lo_x + (hi_x - lo_x) * f / 100, lo_y)
                };
                let moved: Label = (at.0, at.1, vertical, label.3.clone());
                let r = rect(&moved);
                if clash(labels, li, r) {
                    continue;
                }
                let under = lines_under(r, routes);
                if under == 0 {
                    chosen = Some((at.0, at.1, vertical));
                    break 'pieces;
                }
                if fallback.is_none_or(|(least, ..)| under < least) {
                    fallback = Some((under, at.0, at.1, vertical));
                }
            }
        }
        if let Some((x, y, vertical)) =
            chosen.or_else(|| fallback.map(|(_, x, y, vertical)| (x, y, vertical)))
        {
            labels[li].0 = x;
            labels[li].1 = y;
            labels[li].2 = vertical;
        }
    }
}
