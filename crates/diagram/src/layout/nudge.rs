//! Manual offsets in the columns layout: a node's `pos: {dx, dy}` moves its box after the automatic placement.
//!
//! The offset is snapped to the page's dot grid and kept within reach (see [`crate::model::Pos`]). A box never lands
//! on another box or inside a container it does not belong to: it then takes the nearest free grid slot around the
//! asked place (or stays where the layout put it) and a warning says so. The containers of a moved box grow to hold
//! it. Lines are routed afterwards on the moved boxes; the routing finds each box's column by where the layout first
//! put it, so a moved box keeps its lanes.

use super::{GROUP_HEAD, GROUP_PAD, MARGIN, PlacedGroup, PlacedNode, Rect, TOP};
use crate::model::{Model, POS_GRID, POS_MAX, Pos};

/// Air kept between a moved box and any other box or foreign container.
const CLEAR: i32 = 8;
/// How many grid steps either way the search for a free slot looks.
const SEARCH: i32 = 20;

/// What the offsets did: whether any box moved, and one line per box that could not go where it was asked.
#[derive(Debug, Default)]
pub(super) struct Outcome {
    /// At least one box is away from its automatic place.
    pub moved: bool,
    /// Human-readable notes, in box order.
    pub warnings: Vec<String>,
}

fn pos_of(model: &Model, id: &str) -> Option<Pos> {
    model
        .nodes
        .iter()
        .find(|n| n.id == id)
        .and_then(|n| n.pos)
        .or_else(|| {
            model
                .divisions
                .iter()
                .find(|d| d.id == id)
                .and_then(|d| d.pos)
        })
        .map(|p| Pos {
            dx: snap(p.dx),
            dy: snap(p.dy),
        })
        .filter(|p| p.dx != 0 || p.dy != 0)
}

/// Toward zero onto the grid, within reach.
const fn snap(v: i32) -> i32 {
    let s = v / POS_GRID * POS_GRID;
    if s > POS_MAX {
        POS_MAX
    } else if s < -POS_MAX {
        -POS_MAX
    } else {
        s
    }
}

/// Whether two rectangles come closer than [`CLEAR`].
const fn near(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w + CLEAR
        && b.x < a.x + a.w + CLEAR
        && a.y < b.y + b.h + CLEAR
        && b.y < a.y + a.h + CLEAR
}

/// `r` moved by the offset, kept right of the margin and below the column headings.
fn shifted(r: Rect, dx: i32, dy: i32) -> Rect {
    Rect {
        x: (r.x + dx).max(MARGIN),
        y: (r.y + dy).max(TOP),
        ..r
    }
}

/// The first box or foreign container that `r` would touch, by name.
fn blocker(nodes: &[PlacedNode], frames: &[PlacedGroup], me: usize, r: Rect) -> Option<String> {
    let own = &nodes[me].groups;
    nodes
        .iter()
        .enumerate()
        .find(|(j, o)| *j != me && near(r, o.rect))
        .map(|(_, o)| format!("box `{}`", o.id))
        .or_else(|| {
            frames
                .iter()
                .find(|f| !own.contains(&f.id) && near(r, f.rect))
                .map(|f| format!("container `{}`", f.id))
        })
}

/// Grid offsets around `(0, 0)` within [`SEARCH`] steps, nearest first (ties: up before down, left before right).
fn ring() -> Vec<(i32, i32)> {
    let mut out: Vec<(i32, i32)> = (-SEARCH..=SEARCH)
        .flat_map(|j| (-SEARCH..=SEARCH).map(move |i| (i, j)))
        .collect();
    out.sort_by_key(|&(i, j)| (i * i + j * j, j, i));
    out
}

/// Grow `r` to hold `inner` with `pad` at the sides and bottom and `head` above; whether it changed.
fn cover(r: &mut Rect, inner: Rect, pad: i32, head: i32) -> bool {
    let left = r.x.min(inner.x - pad);
    let top = r.y.min(inner.y - head);
    let right = (r.x + r.w).max(inner.x + inner.w + pad);
    let bottom = (r.y + r.h).max(inner.y + inner.h + pad);
    let grown = Rect {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    };
    let changed = grown != *r;
    *r = grown;
    changed
}

/// Containers grow round their moved members, the innermost first, so a parent also holds its grown child.
fn grow_frames(nodes: &[PlacedNode], frames: &mut [PlacedGroup], moved: &[usize]) {
    let mut order: Vec<usize> = (0..frames.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(frames[i].depth));
    let mut grown: Vec<usize> = Vec::new();
    for i in order {
        let id = frames[i].id.as_str();
        let mut r = frames[i].rect;
        let mut changed = false;
        for &m in moved {
            if nodes[m].groups.iter().any(|g| g == id) {
                changed |= cover(&mut r, nodes[m].rect, GROUP_PAD, GROUP_HEAD);
            }
        }
        for &c in &grown {
            if frames[c].parent.as_deref() == Some(id) {
                changed |= cover(&mut r, frames[c].rect, GROUP_PAD, GROUP_HEAD);
            }
        }
        if changed {
            frames[i].rect = r;
            grown.push(i);
        }
    }
}

/// Apply every `pos:` of the model to the placed boxes (in box order) and grow their containers.
pub(super) fn apply(
    model: &Model,
    nodes: &mut [PlacedNode],
    frames: &mut [PlacedGroup],
) -> Outcome {
    let mut out = Outcome::default();
    let mut moved: Vec<usize> = Vec::new();
    let around = ring();
    for k in 0..nodes.len() {
        let Some(p) = pos_of(model, &nodes[k].id) else {
            continue;
        };
        let home = nodes[k].rect;
        let asked = shifted(home, p.dx, p.dy);
        let Some(why) = blocker(nodes, frames, k, asked) else {
            if (asked.x - home.x, asked.y - home.y) != (p.dx, p.dy) {
                out.warnings.push(format!(
                    "`{}`: pos {{dx: {}, dy: {}}} leaves the canvas; kept inside at {{dx: {}, dy: {}}}",
                    nodes[k].id,
                    p.dx,
                    p.dy,
                    asked.x - home.x,
                    asked.y - home.y
                ));
            }
            nodes[k].rect = asked;
            moved.push(k);
            continue;
        };
        let free = around
            .iter()
            .map(|&(i, j)| (p.dx + i * POS_GRID, p.dy + j * POS_GRID))
            .filter(|&(dx, dy)| dx.abs() <= POS_MAX && dy.abs() <= POS_MAX)
            .map(|(dx, dy)| shifted(home, dx, dy))
            .find(|&r| blocker(nodes, frames, k, r).is_none());
        let id = nodes[k].id.clone();
        match free {
            Some(r) => {
                out.warnings.push(format!(
                    "`{id}`: pos {{dx: {}, dy: {}}} would overlap {why}; placed at {{dx: {}, dy: {}}}",
                    p.dx,
                    p.dy,
                    r.x - home.x,
                    r.y - home.y
                ));
                if r != home {
                    nodes[k].rect = r;
                    moved.push(k);
                }
            }
            None => out.warnings.push(format!(
                "`{id}`: pos {{dx: {}, dy: {}}} would overlap {why} and no free place is near; left at its automatic place",
                p.dx, p.dy
            )),
        }
    }
    grow_frames(nodes, frames, &moved);
    out.moved = !moved.is_empty();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapping_goes_toward_zero_and_stays_in_reach() {
        assert_eq!(snap(30), 24);
        assert_eq!(snap(-30), -24);
        assert_eq!(snap(9999), POS_MAX);
        assert_eq!(snap(-9999), -POS_MAX);
    }

    #[test]
    fn the_search_starts_at_the_asked_place() {
        let r = ring();
        assert_eq!(r.first(), Some(&(0, 0)));
        assert_eq!(r.get(1), Some(&(0, -1)));
    }

    #[test]
    fn cover_grows_only_when_needed() {
        let mut r = Rect {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        };
        let inside = Rect {
            x: 20,
            y: 40,
            w: 40,
            h: 20,
        };
        assert!(!cover(&mut r, inside, 10, 30));
        let outside = Rect { x: 120, ..inside };
        assert!(cover(&mut r, outside, 10, 30));
        assert_eq!(r.w, 170);
    }
}
