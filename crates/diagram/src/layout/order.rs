//! Order the boxes inside each column and the source lanes so the lines cross less.
//!
//! Barycentre sweeps: each box (or a whole container, which stays contiguous) moves towards the mean height of the
//! boxes it is linked to; the order that was there before breaks ties, so a model without crossings keeps its file
//! order. Every candidate order is laid out and its crossings counted ([`super::cross`]); the file order wins unless
//! a candidate has fewer. The source lanes in the first gutter are then swapped pairwise while that cuts crossings.
//! Integers only, no randomness: the same model gives the same picture (also in the wasm build).

use std::collections::BTreeMap;

use super::{
    ColumnItem, Columns, Lanes, PlacedGroup, PlacedNode, Source, Spacing, Targets, Via, cross,
    place_column, place_edges, place_trunks,
};
use crate::model::{Edge, Group, Node, Role, UNKNOWN_ID};

/// Barycentre sweeps tried (each one forward over the columns, then back).
const SWEEPS: usize = 4;
/// Passes of pairwise lane swaps.
const LANE_PASSES: usize = 6;
/// Passes of moving containers between the two collector columns.
const BLOCK_PASSES: usize = 3;
/// Above this many boxes in all columns the block moves are skipped: each one is a full search, and the cost grows
/// with the square of the box count (300 boxes took 25 s).
const BLOCK_MOVE_LIMIT: usize = 120;

/// What the ordering needs to lay a candidate out.
pub(super) struct Ctx<'a, 'f> {
    /// Column `(x, width)`, left to right.
    pub cols: &'f [(i32, i32)],
    /// The model's containers.
    pub groups: &'f [Group],
    /// Box spacing.
    pub spacing: Spacing,
    /// The sources, in file order (their marks follow it).
    pub sources: &'f [Source<'a>],
    /// The boxes each source feeds.
    pub targets: &'f Targets<'a, 'f>,
    /// The model's flow lines.
    pub edges: &'f [Edge],
}

/// The chosen order: the boxes of each column and the lane of each source (by its index in `sources`).
pub(super) struct Order {
    pub columns: Vec<Vec<ColumnItem>>,
    pub lanes: Lanes,
}

/// Which boxes each box is linked to: its sources, its targets, both ends of its flow lines.
pub(super) fn neighbours(visible: &[&Node], edges: &[Edge]) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut link = |a: &str, b: &str| {
        map.entry(a.to_owned()).or_default().push(b.to_owned());
        map.entry(b.to_owned()).or_default().push(a.to_owned());
    };
    for node in visible.iter().filter(|n| n.role == Role::Collector) {
        for s in &node.sources {
            link(s, &node.id);
        }
        if node.unknown {
            link(UNKNOWN_ID, &node.id);
        }
    }
    for e in edges {
        link(&e.from, &e.to);
    }
    map
}

/// Stack every column; returns the boxes, the frames and the y below the lowest box.
fn stack(
    ctx: &Ctx<'_, '_>,
    columns: &[Vec<ColumnItem>],
) -> (Vec<PlacedNode>, Vec<PlacedGroup>, i32) {
    let mut placed = Vec::new();
    let mut frames = Vec::new();
    let bottom = columns
        .iter()
        .zip(ctx.cols)
        .map(|(items, &(x, w))| {
            place_column(
                &mut placed,
                &mut frames,
                ctx.groups,
                items.clone(),
                x,
                w,
                ctx.spacing,
            )
        })
        .max()
        .unwrap_or(super::TOP);
    (placed, frames, bottom)
}

/// Lines laid out for a stacked candidate, without the manual offsets.
struct Routed {
    placed: Vec<PlacedNode>,
    frames: Vec<PlacedGroup>,
    home: Vec<(String, usize)>,
    edges: Vec<super::PlacedEdge>,
}

fn route(ctx: &Ctx<'_, '_>, columns: &[Vec<ColumnItem>]) -> Routed {
    let (placed, frames, bottom) = stack(ctx, columns);
    let home: Vec<(String, usize)> = columns
        .iter()
        .enumerate()
        .flat_map(|(c, items)| items.iter().map(move |i| (i.id.clone(), c)))
        .collect();
    let col_of = |id: &str| home.iter().find(|h| h.0 == id).map_or(0, |h| h.1);
    let cs = Columns {
        cols: ctx.cols,
        of: &col_of,
    };
    let edges = place_edges(&placed, &frames, ctx.edges, &cs, bottom, &|_| String::new());
    Routed {
        placed,
        frames,
        home,
        edges,
    }
}

/// Crossings of a routed candidate with the given lanes.
fn score(ctx: &Ctx<'_, '_>, r: &Routed, lanes: &Lanes) -> usize {
    let col_of = |id: &str| r.home.iter().find(|h| h.0 == id).map_or(0, |h| h.1);
    let cs = Columns {
        cols: ctx.cols,
        of: &col_of,
    };
    let trunks = place_trunks(&r.placed, &r.frames, ctx.sources, ctx.targets, &cs, lanes);
    cross::count(&trunks, &r.edges)
}

/// Lanes in the order the sources stand in the first column, then pairwise swaps while they cut crossings.
fn best_lanes(ctx: &Ctx<'_, '_>, r: &Routed) -> (Lanes, usize) {
    let y_of = |id: &str| r.placed.iter().find(|p| p.id == id).map_or(0, |p| p.rect.y);
    let mut by_y: Vec<usize> = (0..ctx.sources.len()).collect();
    by_y.sort_by_key(|&k| y_of(ctx.sources[k].id));
    // `slot[k]` is the lane of source `k`.
    let mut slot = vec![0; by_y.len()];
    for (lane, &k) in by_y.iter().enumerate() {
        slot[k] = lane;
    }
    let mut lanes = Lanes {
        slot,
        via: Via::Nested,
    };
    let mut best = score(ctx, r, &lanes);
    for via in [Via::StairDown, Via::StairUp] {
        let other = Lanes {
            via,
            ..lanes.clone()
        };
        let s = score(ctx, r, &other);
        if s < best {
            (lanes, best) = (other, s);
        }
    }
    // Swap neighbouring lanes while that cuts crossings.
    for _ in 0..LANE_PASSES {
        let mut better = false;
        for lane in 1..lanes.slot.len() {
            let (Some(a), Some(b)) = (
                lanes.slot.iter().position(|&s| s == lane - 1),
                lanes.slot.iter().position(|&s| s == lane),
            ) else {
                continue;
            };
            lanes.slot.swap(a, b);
            let s = score(ctx, r, &lanes);
            if s < best {
                best = s;
                better = true;
            } else {
                lanes.slot.swap(a, b);
            }
        }
        if !better || best == 0 {
            break;
        }
    }
    (lanes, best)
}

/// Mean height of the boxes linked to the members of a block, or of the members themselves when nothing links them.
fn block_key(
    members: &[ColumnItem],
    y_of: &dyn Fn(&str) -> Option<i32>,
    links: &BTreeMap<String, Vec<String>>,
) -> i64 {
    let (mut sum, mut count) = (0_i64, 0_i64);
    for m in members {
        for other in links.get(&m.id).into_iter().flatten() {
            if let Some(y) = y_of(other) {
                sum += i64::from(y);
                count += 1;
            }
        }
    }
    if count == 0 {
        for m in members {
            sum += i64::from(y_of(&m.id).unwrap_or(0));
            count += 1;
        }
    }
    if count == 0 { 0 } else { sum / count }
}

/// Sort the blocks of one column level by their key; a container is one block and is sorted inside the same way.
fn reorder(
    items: Vec<ColumnItem>,
    depth: usize,
    y_of: &dyn Fn(&str) -> Option<i32>,
    links: &BTreeMap<String, Vec<String>>,
) -> Vec<ColumnItem> {
    let mut blocks: Vec<(Option<String>, Vec<ColumnItem>)> = Vec::new();
    for item in items {
        let g = item.groups.get(depth).cloned();
        match blocks.last_mut() {
            Some((Some(last), members)) if g.as_ref() == Some(last) => members.push(item),
            _ => blocks.push((g, vec![item])),
        }
    }
    let mut keyed: Vec<(i64, Option<String>, Vec<ColumnItem>)> = blocks
        .into_iter()
        .map(|(g, members)| (block_key(&members, y_of, links), g, members))
        .collect();
    keyed.sort_by_key(|b| b.0);
    keyed
        .into_iter()
        .flat_map(|(_, g, members)| {
            if g.is_some() {
                reorder(members, depth + 1, y_of, links)
            } else {
                members
            }
        })
        .collect()
}

/// The barycentre sweeps from `columns`: the order with the fewest crossings seen, and that count.
fn search(
    ctx: &Ctx<'_, '_>,
    columns: Vec<Vec<ColumnItem>>,
    links: &BTreeMap<String, Vec<String>>,
) -> (Order, usize) {
    let first = route(ctx, &columns);
    let (lanes, mut best) = best_lanes(ctx, &first);
    let mut chosen = Order {
        columns: columns.clone(),
        lanes,
    };
    if best == 0 {
        return (chosen, best);
    }
    let mut cur = columns;
    let count = cur.len();
    for _ in 0..SWEEPS {
        for c in (0..count).chain((0..count).rev()) {
            let (placed, _, _) = stack(ctx, &cur);
            let y_of = |id: &str| {
                placed
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.rect.y + p.rect.h / 2)
            };
            let items = std::mem::take(&mut cur[c]);
            cur[c] = reorder(items, 0, &y_of, links);
        }
        let r = route(ctx, &cur);
        let (lanes, s) = best_lanes(ctx, &r);
        if s < best {
            best = s;
            chosen = Order {
                columns: cur.clone(),
                lanes,
            };
        }
    }
    (chosen, best)
}

/// The top-level blocks of a column: a container with everything in it, or one box outside any container.
fn top_blocks(items: &[ColumnItem]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let g = item.groups.first();
        match out.last_mut() {
            Some(r) if g.is_some() && items[r.start].groups.first() == g => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// Move one top-level block from collector half `from` to the other one (appended at its end); `None` when that
/// would leave the halves too uneven.
fn moved(
    columns: &[Vec<ColumnItem>],
    from: usize,
    block: std::ops::Range<usize>,
) -> Option<Vec<Vec<ColumnItem>>> {
    let to = 3 - from;
    let total = columns[1].len() + columns[2].len();
    let left = columns[from].len() - block.len();
    let right = columns[to].len() + block.len();
    if left == 0 || left.abs_diff(right) > total / 3 + 1 {
        return None;
    }
    let mut out = columns.to_vec();
    let taken: Vec<ColumnItem> = out[from].drain(block).collect();
    out[to].extend(taken);
    Some(out)
}

/// Find the order with the fewest crossings, starting from the file order. With the collectors split in two columns
/// (`split`), whole containers may also move between the two halves when that cuts crossings.
pub(super) fn arrange(
    ctx: &Ctx<'_, '_>,
    columns: Vec<Vec<ColumnItem>>,
    links: &BTreeMap<String, Vec<String>>,
    split: bool,
) -> Order {
    let (mut chosen, mut best) = search(ctx, columns, links);
    let boxes: usize = chosen.columns.iter().map(Vec::len).sum();
    if !split || best == 0 || chosen.columns.len() < 3 || boxes > BLOCK_MOVE_LIMIT {
        return chosen;
    }
    for _ in 0..BLOCK_PASSES {
        let mut better = false;
        for from in [1, 2] {
            let mut b = 0;
            while let Some(block) = top_blocks(&chosen.columns[from]).get(b).cloned() {
                b += 1;
                let Some(candidate) = moved(&chosen.columns, from, block) else {
                    continue;
                };
                let (order, s) = search(ctx, candidate, links);
                if s < best {
                    (chosen, best, better) = (order, s, true);
                }
            }
        }
        if !better || best == 0 {
            break;
        }
    }
    chosen
}
