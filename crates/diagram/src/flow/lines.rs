//! Line geometry of a drawn flowchart: where lines cross (and get a bridge), and an audit of the drawing.
//!
//! The audit counts what a reader sees as wrong: a line through a box that is not its end, a crossing without a
//! bridge, a label lying on a line, a box or another label. It runs on the same geometry `draw` uses.

use super::seat::plate;
use super::{Drawing, Line, along};

pub(super) type P = (i32, i32);
pub(super) type Routes = [(Line, Vec<P>)];

/// Radius of one bridge arc.
pub(super) const HOP: i32 = 5;
/// Room a bridge needs between its centre and the end of a piece (the arrow head takes 8 more at the target).
const EDGE_ROOM: i32 = HOP + 3;
const HEAD: i32 = 8;

/// A route without repeated points.
pub(super) fn clean(pts: &[P]) -> Vec<P> {
    let mut out = pts.to_vec();
    out.dedup();
    out
}

/// One place where a horizontal piece crosses a vertical piece of another (or the same) route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Cross {
    /// Route and piece index (in the cleaned points) of the horizontal piece.
    pub(super) route: usize,
    pub(super) seg: usize,
    pub(super) x: i32,
    pub(super) y: i32,
    /// Whether a bridge fits here.
    pub(super) fits: bool,
}

/// Every proper crossing: both pieces pass through the point, neither ends on it.
pub(super) fn crossings(routes: &Routes) -> Vec<Cross> {
    let cleaned: Vec<Vec<P>> = routes.iter().map(|(_, p)| clean(p)).collect();
    let mut found: Vec<Cross> = Vec::new();
    for (ri, hp) in cleaned.iter().enumerate() {
        for (si, hs) in hp.windows(2).enumerate() {
            if hs[0].1 != hs[1].1 {
                continue;
            }
            let y = hs[0].1;
            let (lo, hi) = (hs[0].0.min(hs[1].0), hs[0].0.max(hs[1].0));
            let last = si + 2 == hp.len();
            let head_room = if last && routes[ri].0 != Line::Note {
                HEAD
            } else {
                0
            };
            let toward_end = hs[1].0 > hs[0].0;
            for vp in &cleaned {
                for vs in vp.windows(2) {
                    if vs[0].0 != vs[1].0 {
                        continue;
                    }
                    let x = vs[0].0;
                    let (vlo, vhi) = (vs[0].1.min(vs[1].1), vs[0].1.max(vs[1].1));
                    if !(lo < x && x < hi && vlo < y && y < vhi) {
                        continue;
                    }
                    let (near_start, near_end) = if toward_end {
                        (x - lo, hi - x)
                    } else {
                        (hi - x, x - lo)
                    };
                    let fits = near_start >= EDGE_ROOM && near_end >= EDGE_ROOM + head_room;
                    found.push(Cross {
                        route: ri,
                        seg: si,
                        x,
                        y,
                        fits,
                    });
                }
            }
        }
    }
    // Two bridges on one piece need room between them; the later one is left unbridged.
    found.sort_by_key(|c| (c.route, c.seg, c.x));
    // Arrows that run on one another (a shared track into one box) are one line to cross, so one bridge.
    found.dedup_by_key(|c| (c.route, c.seg, c.x));
    for i in 1..found.len() {
        let (a, b) = (found[i - 1], found[i]);
        if a.route == b.route && a.seg == b.seg && a.fits && b.fits && (b.x - a.x) < 2 * HOP + 2 {
            found[i].fits = false;
        }
    }
    found
}

/// The path of one cleaned route with a bridge where its horizontal pieces cross a vertical one. `radius` rounds each
/// bend (0: sharp corners).
pub(super) fn path_with_bridges(
    pts: &[P],
    hops: &[Cross],
    route: usize,
    dx: i32,
    radius: i32,
) -> String {
    let n = pts.len();
    let hop_xs = |si: usize| -> Vec<i32> {
        hops.iter()
            .filter(|c| c.route == route && c.seg == si && c.fits)
            .map(|c| c.x + dx)
            .collect()
    };
    // The rounding of each bend: no more than half of either neighbouring piece, and none where a bridge sits close
    // to the bend.
    let round: Vec<i32> = (0..n)
        .map(|k| {
            if radius <= 0 || k == 0 || k + 1 >= n {
                return 0;
            }
            let (a, b, c) = (pts[k - 1], pts[k], pts[k + 1]);
            let len = |p: P, q: P| (p.0 - q.0).abs() + (p.1 - q.1).abs();
            let mut r = radius.min(len(a, b) / 2).min(len(b, c) / 2);
            for (si, flat) in [(k - 1, a.1 == b.1), (k, b.1 == c.1)] {
                if flat && hop_xs(si).iter().any(|&x| (x - b.0).abs() <= r + HOP + 1) {
                    r = 0;
                }
            }
            r
        })
        .collect();
    let toward = |from: P, to: P, d: i32| -> P {
        (
            from.0 + (to.0 - from.0).signum() * d,
            from.1 + (to.1 - from.1).signum() * d,
        )
    };
    let mut parts = vec![format!("M{},{}", pts[0].0, pts[0].1)];
    for (si, w) in pts.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        if a.1 == b.1 {
            let mut here = hop_xs(si);
            let right = b.0 > a.0;
            here.sort_unstable();
            if !right {
                here.reverse();
            }
            for x in here {
                let (before, after) = if right {
                    (x - HOP, x + HOP)
                } else {
                    (x + HOP, x - HOP)
                };
                parts.push(format!(
                    "L{before},{} A{HOP},{HOP} 0 0 {} {after},{}",
                    a.1,
                    i32::from(right),
                    a.1
                ));
            }
        }
        let end = toward(b, a, round[si + 1]);
        parts.push(format!("L{},{}", end.0, end.1));
        if round[si + 1] > 0 {
            let next = toward(b, pts[si + 2], round[si + 1]);
            parts.push(format!(" Q{},{} {},{}", b.0, b.1, next.0, next.1));
        }
    }
    parts.concat()
}

/// What a reader would call wrong in a drawing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Audit {
    /// Boxes with a line running through them (a line may end at its own boxes).
    pub box_hits: usize,
    /// Crossings of two lines.
    pub crossings: usize,
    /// Crossings drawn without a bridge.
    pub unbridged: usize,
    /// Labels lying on a line, a box or another label.
    pub label_hits: usize,
    /// Labels placed on a stretch that two or more lines run along, so a reader cannot tell whose label it is.
    pub shared_labels: usize,
    /// Labels of a decision's outcomes that sit far along their line from the diamond.
    pub far_guards: usize,
    /// One line per finding, for a failing test to print.
    pub notes: Vec<String>,
}

type Rect = [i32; 4];

fn rects_meet(a: Rect, b: Rect) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// A rectangle `s` (a label, or a piece of line as a flat one) meets a box: its rectangle, or for a diamond only the
/// diamond inside it.
fn meets_box(s: Rect, b: Rect, diamond: bool) -> bool {
    if !rects_meet(s, b) {
        return false;
    }
    if !diamond {
        return true;
    }
    let (cx, cy) = (f64::from(b[0] + b[2]) / 2.0, f64::from(b[1] + b[3]) / 2.0);
    let (hw, hh) = (f64::from(b[2] - b[0]) / 2.0, f64::from(b[3] - b[1]) / 2.0);
    let px = cx.clamp(f64::from(s[0]), f64::from(s[2]));
    let py = cy.clamp(f64::from(s[1]), f64::from(s[3]));
    (px - cx).abs() / hw + (py - cy).abs() / hh < 1.0
}

/// An axis-parallel piece enters the inside of a box (a diamond: of the diamond).
fn seg_meets(a: P, b: P, r: Rect, diamond: bool) -> bool {
    let (lo_x, hi_x, lo_y, hi_y) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
    let inside = if a.1 == b.1 {
        r[1] < a.1 && a.1 < r[3] && lo_x < r[2] && r[0] < hi_x
    } else {
        r[0] < a.0 && a.0 < r[2] && lo_y < r[3] && r[1] < hi_y
    };
    inside && (!diamond || meets_box([lo_x, lo_y, hi_x, hi_y], r, true))
}

/// The piece `a`-`b` runs the given way through `at`.
pub(super) fn runs_through(a: P, b: P, at: P, vertical: bool) -> bool {
    if vertical {
        a.0 == at.0 && b.0 == at.0 && a.1.min(b.1) <= at.1 && at.1 <= a.1.max(b.1)
    } else {
        a.1 == at.1 && b.1 == at.1 && a.0.min(b.0) <= at.0 && at.0 <= a.0.max(b.0)
    }
}

/// How far along its line a decision's guard may sit from the diamond: about two layer gaps and their tracks.
const GUARD_REACH: i32 = 105;

/// Count the labels of a decision's outcomes that sit farther than `GUARD_REACH` along their line from the diamond.
fn check_guards(d: &Drawing, boxes: &[(usize, Rect, bool)], cleaned: &[Vec<P>], out: &mut Audit) {
    for (label, edge) in d.labels.iter().zip(&d.label_edge) {
        let Some(ri) = d.route_edge.iter().position(|e| *e == Some(*edge)) else {
            continue;
        };
        let pts = &cleaned[ri];
        let from_diamond = pts.first().is_some_and(|p| {
            boxes.iter().any(|(_, r, diamond)| {
                *diamond && r[0] <= p.0 && p.0 <= r[2] && r[1] <= p.1 && p.1 <= r[3]
            })
        });
        let reach = along(pts, (label.0, label.1), label.2);
        if from_diamond && reach.is_none_or(|d| d > GUARD_REACH) {
            out.far_guards += 1;
            out.notes.push(format!(
                "guard \"{}\" is {reach:?} from its decision",
                label.3.join(" ")
            ));
        }
    }
}

pub(super) fn audit_drawing(d: &Drawing, info: &dyn Fn(usize) -> (String, bool)) -> Audit {
    let mut out = Audit::default();
    // (node, rectangle, is a diamond)
    let boxes: Vec<(usize, Rect, bool)> = d
        .boxes
        .iter()
        .map(|b| {
            (
                b.node,
                [b.x - b.w / 2, b.y - b.h / 2, b.x + b.w / 2, b.y + b.h / 2],
                info(b.node).1,
            )
        })
        .collect();
    let cleaned: Vec<Vec<P>> = d.routes.iter().map(|(_, p)| clean(p)).collect();
    check_guards(d, &boxes, &cleaned, &mut out);
    // Lines through boxes: a box that holds the route's first or last point is one of its ends.
    for (ri, pts) in cleaned.iter().enumerate() {
        let (Some(&first), Some(&last)) = (pts.first(), pts.last()) else {
            continue;
        };
        for (node, r, diamond) in &boxes {
            let holds =
                |p: P| r[0] - 2 <= p.0 && p.0 <= r[2] + 2 && r[1] - 2 <= p.1 && p.1 <= r[3] + 2;
            if holds(first) || holds(last) {
                continue;
            }
            if pts.windows(2).any(|w| seg_meets(w[0], w[1], *r, *diamond)) {
                out.box_hits += 1;
                out.notes
                    .push(format!("route {ri} runs through box {}", info(*node).0));
            }
        }
    }
    let crosses = crossings(&d.routes);
    out.crossings = crosses.len();
    out.unbridged = crosses.iter().filter(|c| !c.fits).count();
    for c in crosses.iter().filter(|c| !c.fits) {
        out.notes.push(format!(
            "unbridged crossing of route {} at {},{}",
            c.route, c.x, c.y
        ));
    }
    let rects: Vec<Rect> = (0..d.labels.len()).map(|i| plate(d, i).3).collect();
    for (i, r) in rects.iter().enumerate() {
        let text = d.labels[i].3.join(" ");
        let (x, y, vertical, _) = d.labels[i];
        let along = cleaned
            .iter()
            .filter(|pts| {
                pts.windows(2)
                    .any(|w| runs_through(w[0], w[1], (x, y), vertical))
            })
            .count();
        if along > 1 {
            out.shared_labels += 1;
            out.notes
                .push(format!("label \"{text}\" is on a stretch of {along} lines"));
        }
        let grown = [r[0] - 1, r[1] - 1, r[2] + 1, r[3] + 1];
        // A label seated on its line covers that line by design.
        let own = d
            .seats
            .get(i)
            .copied()
            .flatten()
            .and_then(|_| d.label_edge.get(i))
            .and_then(|e| d.route_edge.iter().position(|r| *r == Some(*e)));
        let on_line = cleaned
            .iter()
            .enumerate()
            .filter(|(ri, _)| Some(*ri) != own)
            .any(|(_, pts)| pts.windows(2).any(|w| seg_meets(w[0], w[1], grown, false)));
        let on_box = boxes
            .iter()
            .any(|(_, b, diamond)| meets_box(grown, *b, *diamond));
        let on_label = rects
            .iter()
            .enumerate()
            .any(|(j, o)| j != i && rects_meet(grown, *o));
        if on_line || on_box || on_label {
            out.label_hits += 1;
            out.notes.push(format!(
                "label \"{text}\" lies on a {}",
                if on_line {
                    "line"
                } else if on_box {
                    "box"
                } else {
                    "label"
                }
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::path_with_bridges;

    #[test]
    fn the_radius_clamps_to_half_the_adjoining_piece() {
        // A bend between a 100 px and a 6 px piece: the arc cannot be wider than 3 px.
        let pts = [(0, 0), (100, 0), (100, 6)];
        let path = path_with_bridges(&pts, &[], 0, 0, 20);
        assert!(path.contains("L97,0"), "{path}");
        assert!(path.contains("Q100,0 100,3"), "{path}");
        let wide = path_with_bridges(&[(0, 0), (100, 0), (100, 100)], &[], 0, 0, 20);
        assert!(wide.contains("L80,0"), "{wide}");
    }
}
