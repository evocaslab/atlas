//! Arrow labels: where a label's text goes and the rectangle it covers, and spreading labels that lie on each other.
//!
//! The drawing, the audit and the routing all place a label the same way through `label_place`.

use super::{LINE, Label, Line, count, widest};

/// A straight piece of a route: its two ends.
type Piece = ((i32, i32), (i32, i32));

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

/// The stretches of the piece `p`-`q` that no line but `route` runs along, as ranges of the coordinate that varies.
/// Each end is drawn in a little, so a label does not sit where another line joins.
fn own_spans(
    (p, q): Piece,
    route: &[(i32, i32)],
    routes: &[(Line, Vec<(i32, i32)>)],
) -> Vec<(i32, i32)> {
    const AIR: i32 = 4;
    let vertical = p.0 == q.0;
    // (the coordinate that stays, the one that varies)
    let split = |a: (i32, i32)| if vertical { (a.0, a.1) } else { (a.1, a.0) };
    let (at, from, to) = (split(p).0, split(p).1, split(q).1);
    let mut spans = vec![(from.min(to), from.max(to))];
    for (_, pts) in routes.iter().filter(|(_, pts)| pts != route) {
        for w in pts.windows(2) {
            let (a, b) = (split(w[0]), split(w[1]));
            if a.0 != at || b.0 != at || a.1 == b.1 {
                continue;
            }
            let (lo, hi) = (a.1.min(b.1), a.1.max(b.1));
            spans = spans
                .into_iter()
                .flat_map(|(s, e)| [(s, e.min(lo)), (s.max(hi), e)])
                .filter(|(s, e)| s < e)
                .collect();
        }
    }
    spans
        .into_iter()
        .map(|(s, e)| (s + AIR, e - AIR))
        .filter(|(s, e)| s <= e)
        .collect()
}

/// Every stretch where `route` runs alone: those of the `preferred` pieces first, in their order, then those of its
/// short pieces, because a stretch a label can only hang beside is still better than a shared one.
fn own_pieces(
    preferred: &[Piece],
    route: &[(i32, i32)],
    routes: &[(Line, Vec<(i32, i32)>)],
) -> Vec<Piece> {
    let short = route
        .windows(2)
        .map(|w| (w[0], w[1]))
        .filter(|piece| !preferred.contains(piece));
    preferred
        .iter()
        .copied()
        .chain(short)
        .flat_map(|(a, b)| {
            own_spans((a, b), route, routes)
                .into_iter()
                .map(move |(s, e)| {
                    if a.0 == b.0 {
                        ((a.0, s), (a.0, e))
                    } else {
                        ((s, a.1), (e, a.1))
                    }
                })
        })
        .collect()
}

/// A piece of line, the index of its label, its route and its edge.
pub(super) type LabelHolder = (Piece, usize, Vec<(i32, i32)>, usize);

/// Labels that lie on another label (several edges into one target, parallel buses) slide along the piece they sit on
/// to the nearest place where no label and, if possible, no line is under the text; a label that has no such place
/// stays. A label on a stretch that other lines use too moves to where its own line runs alone; only a route with no
/// such stretch keeps it on a shared one. Labels are in layout space, top to bottom; whether two lie on each other is
/// judged as drawn (`to_drawn`, and `sideways` when the chart is turned), because the text stays level when the
/// geometry turns.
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
    // In layout space: turning the picture keeps what runs along what.
    let laid = routes;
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
    // Twice: a label can only take its place once the one that blocked it has moved to its own line.
    for &((p, q), li, ref route, _) in holders.iter().chain(holders) {
        let Some(label) = labels.get(li) else {
            continue;
        };
        let now = rect(label);
        let here = if label.2 { label.1 } else { label.0 };
        let piece = if label.2 {
            ((label.0, p.1.min(q.1)), (label.0, p.1.max(q.1)))
        } else {
            ((p.0.min(q.0), label.1), (p.0.max(q.0), label.1))
        };
        let alone = own_spans(piece, route, laid)
            .iter()
            .any(|&(s, e)| s <= here && here <= e);
        if alone && !clash(labels, li, now) && !on_a_line(now, routes) {
            continue;
        }
        // The piece it sits on first; then the other pieces of its own route, longest first, so a label that has no
        // room on a crowded fan (several branches of one box) moves to a free stretch of its own line.
        let mut pieces: Vec<Piece> = vec![(p, q)];
        let mut others: Vec<Piece> = route
            .windows(2)
            .map(|w| (w[0], w[1]))
            .filter(|&(a, b)| (a, b) != (p, q) && (a.0 - b.0).abs() + (a.1 - b.1).abs() >= 24)
            .collect();
        others.sort_by_key(|&(a, b)| std::cmp::Reverse((a.0 - b.0).abs() + (a.1 - b.1).abs()));
        pieces.extend(others);
        // The clash-free spot with the fewest lines under the text, when no spot is clear of lines.
        let mut fallback: Option<(usize, i32, i32, bool)> = None;
        let mut chosen: Option<(i32, i32, bool)> = None;
        let own = own_pieces(&pieces, route, laid);
        let pieces = if own.is_empty() { pieces } else { own };
        'pieces: for (p, q) in pieces {
            let (lo_x, hi_x) = (p.0.min(q.0), p.0.max(q.0));
            let (lo_y, hi_y) = (p.1.min(q.1), p.1.max(q.1));
            let vertical = p.0 == q.0;
            for f in [50, 35, 65, 20, 80, 10, 90, 5, 95, 0, 100] {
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
