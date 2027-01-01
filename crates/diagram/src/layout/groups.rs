//! The by-group arrangement (`orientation: by-group`): every top-level container is drawn as one
//! frame, whatever the roles of its boxes, and the frames stand left to right in the order the lines between them say.
//!
//! - **Frames.** A box belongs to the frame of its outermost container; a box outside every container is a frame of
//!   its own, drawn without a border. Each frame gets a column by the longest path over the lines between frames (a
//!   line that would close a cycle, found by a depth-first walk in file order, is a return line); frames of one column
//!   are stacked, each placed near the frames it is fed by.
//! - **Steps.** Inside a frame the boxes stand in steps left to right by the longest path over the lines inside it, a
//!   box with no line inside its frame in the first step (or the last, when it only sends lines out).
//! - **Lines.** Every line is routed on an 8 px grid by a cheapest-path search that never enters a box, pays for each
//!   bend, for running along another line and for crossing a foreign frame, so lines keep to the gutters. A forward
//!   line leaves the right side of its box and enters the left side of the target. A return line leaves the bottom of
//!   its box, runs down to its own lane in one band under all the frames, along it and up into the bottom of the
//!   target; the lanes nest (the shortest return nearest the frames), so return lines do not cross each other there.
//! - **Labels.** Level, on a pill with [`FrameTheme::label_pad`] around the text, on the longest run of the line that
//!   has room, off every box, frame header and other label, and crossed by the fewest other lines.
//!
//! Nested containers are not framed inside the top-level frame (their boxes still list them, so `--fold` and the
//! panel work). Manual offsets (`pos:`) are not applied. Integers only, no hash order: the same model gives the same
//! picture, also in the wasm build.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use super::bands::{Input, place_box};
use super::{
    Branch, ColumnItem, LabelTurn, MARGIN, Placed, PlacedEdge, PlacedGroup, PlacedNode, Rect,
    Source, Spacing, Trunk, UNKNOWN_ID, first_label, line_color, n, source_items,
};
use crate::metrics;
use crate::model::Edge;

/// The air of the by-group arrangement: one place to tune the room around frames, boxes and line labels. Every length
/// but `label_pad` is a multiple of the 8 px routing grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameTheme {
    /// Room between a frame's border and the boxes inside it (left, right and bottom).
    pub group_pad: i32,
    /// Room from a frame's top border to its first box; the header band takes the top 26 px.
    pub group_head: i32,
    /// Width of a box.
    pub node_w: i32,
    /// Room between two boxes of one step.
    pub node_gap: i32,
    /// The gutter between two steps of one frame, where its inner lines and their labels run.
    pub step_gutter: i32,
    /// The gutter between two columns of frames.
    pub column_gutter: i32,
    /// Room between two frames stacked in one column.
    pub stack_gap: i32,
    /// Padding inside a line's label pill, on every side of the text.
    pub label_pad: i32,
    /// Distance between two return lanes under the frames.
    pub lane_step: i32,
}

impl FrameTheme {
    /// The tuned default.
    pub const DEFAULT: Self = Self {
        group_pad: 24,
        group_head: 48,
        node_w: 176,
        node_gap: 32,
        step_gutter: 112,
        column_gutter: 144,
        stack_gap: 64,
        label_pad: 6,
        lane_step: 32,
    };

    /// Height of a label pill: 11 px text (about 10 px of ink) and the padding above and below it.
    #[must_use]
    pub const fn pill_h(self) -> i32 {
        10 + 2 * self.label_pad
    }
}

/// The routing grid.
const STEP: i32 = 8;
/// Top of the frames (below the title and the view name).
const TOP_Y: i32 = 104;
/// Distance between two lines on one side of a box.
const PORT_STEP: i32 = 16;
/// Height of a frame's header band (as `svg.rs` draws it: 24 px from 2 px below the top).
const HEAD_BAND: i32 = 28;
/// The narrowest canvas, so the title and the legend fit.
const MIN_W: i32 = 640;
/// Search costs: one grid step, a bend, a step along another line, a step across one, a step through a foreign frame.
const MOVE: u32 = 10;
const BEND: u32 = 40;
const OVERLAP: u32 = 120;
const CROSS: u32 = 12;
const FOREIGN: u32 = 20;
/// Extra cost of a step right next to a box, on a frame's border and through a frame's header band.
const NEAR: u32 = 6;
const BORDER: u32 = 30;
const HEADER: u32 = 200;

/// What a line carries.
#[derive(Clone, Copy)]
enum What {
    /// A branch of the source with this index in `sources`.
    Trunk(usize),
    /// The flow line with this index in the live edges.
    Edge(usize),
}

/// One line between two boxes.
struct Link {
    origin: usize,
    target: usize,
    what: What,
    /// It closes a cycle: drawn through the return lanes.
    back: bool,
}

/// One frame: a top-level container (or a box outside every container) and its boxes.
struct Block {
    group: Option<String>,
    members: Vec<usize>,
}

/// Round up to the grid.
const fn up8(v: i32) -> i32 {
    (v + STEP - 1).div_euclid(STEP) * STEP
}

/// Round down to the grid.
const fn down8(v: i32) -> i32 {
    v.div_euclid(STEP) * STEP
}

/// Lines that close a cycle: a depth-first walk from every vertex in file order, along the lines in file order; a line
/// to a vertex still on the walk's stack is a return line.
fn back_lines(count: usize, pairs: &[(usize, usize)]) -> Vec<bool> {
    let mut back = vec![false; pairs.len()];
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (l, &(a, _)) in pairs.iter().enumerate() {
        out[a].push(l);
    }
    // 0: not seen, 1: on the stack, 2: done.
    let mut state = vec![0_u8; count];
    for root in 0..count {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some(&(v, k)) = stack.last() {
            let Some(&l) = out[v].get(k) else {
                state[v] = 2;
                stack.pop();
                continue;
            };
            if let Some(top) = stack.last_mut() {
                top.1 += 1;
            }
            let w = pairs[l].1;
            match state[w] {
                0 => {
                    state[w] = 1;
                    stack.push((w, 0));
                }
                1 => back[l] = true,
                _ => {}
            }
        }
    }
    back
}

/// The longest-path rank of every vertex over the lines that are not return lines.
fn ranks(count: usize, pairs: &[(usize, usize)], back: &[bool]) -> Vec<usize> {
    let mut indeg = vec![0_usize; count];
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (&(a, b), &is_back) in pairs.iter().zip(back) {
        if !is_back && a != b {
            out[a].push(b);
            indeg[b] += 1;
        }
    }
    let mut ready: BTreeSet<usize> = (0..count).filter(|&v| indeg[v] == 0).collect();
    let mut rank = vec![0_usize; count];
    while let Some(v) = ready.pop_first() {
        for &w in &out[v] {
            rank[w] = rank[w].max(rank[v] + 1);
            indeg[w] -= 1;
            if indeg[w] == 0 {
                ready.insert(w);
            }
        }
    }
    rank
}

/// One line per trunk branch and per flow line between two shown boxes.
fn links_of(input: &Input<'_, '_>, items: &[ColumnItem], live: &[&Edge]) -> Vec<Link> {
    let index: BTreeMap<&str, usize> = items
        .iter()
        .enumerate()
        .map(|(i, it)| (it.id.as_str(), i))
        .collect();
    let mut links: Vec<Link> = Vec::new();
    let mut add = |a: &str, b: &str, what: What| {
        if let (Some(&origin), Some(&target)) = (index.get(a), index.get(b))
            && origin != target
        {
            links.push(Link {
                origin,
                target,
                what,
                back: false,
            });
        }
    };
    for (s, src) in input.sources.iter().enumerate() {
        let targets = if src.id == UNKNOWN_ID {
            input.unknown_targets.to_vec()
        } else {
            (input.targets_of)(src.id)
        };
        for t in targets {
            add(src.id, &t.id, What::Trunk(s));
        }
    }
    for (i, e) in live.iter().enumerate() {
        add(&e.from, &e.to, What::Edge(i));
    }
    links
}

/// The frames in order of their first box, and the frame of every box.
fn blocks_of(items: &[ColumnItem]) -> (Vec<Block>, Vec<usize>) {
    let mut blocks: Vec<Block> = Vec::new();
    let mut home = Vec::with_capacity(items.len());
    for (v, it) in items.iter().enumerate() {
        let top = it.groups.first();
        let at = top.and_then(|g| blocks.iter().position(|b| b.group.as_ref() == Some(g)));
        if let Some(b) = at {
            blocks[b].members.push(v);
            home.push(b);
        } else {
            blocks.push(Block {
                group: top.cloned(),
                members: vec![v],
            });
            home.push(blocks.len() - 1);
        }
    }
    (blocks, home)
}

/// The step of every box inside its frame; marks the return lines inside a frame.
fn steps(blocks: &[Block], links: &mut [Link], home: &[usize], count: usize) -> Vec<usize> {
    let mut step = vec![0_usize; count];
    for (b, block) in blocks.iter().enumerate() {
        let local: BTreeMap<usize, usize> = block
            .members
            .iter()
            .enumerate()
            .map(|(i, &v)| (v, i))
            .collect();
        let inner: Vec<usize> = (0..links.len())
            .filter(|&i| home[links[i].origin] == b && home[links[i].target] == b)
            .collect();
        let pairs: Vec<(usize, usize)> = inner
            .iter()
            .map(|&i| (local[&links[i].origin], local[&links[i].target]))
            .collect();
        let back = back_lines(block.members.len(), &pairs);
        for (&i, &is_back) in inner.iter().zip(&back) {
            links[i].back = is_back;
        }
        let rank = ranks(block.members.len(), &pairs, &back);
        let deepest = rank.iter().copied().max().unwrap_or(0);
        for (li, &v) in block.members.iter().enumerate() {
            let inside = pairs.iter().any(|&(a, c)| a == li || c == li);
            let sends = links.iter().any(|l| l.origin == v);
            let gets = links.iter().any(|l| l.target == v);
            step[v] = if inside {
                rank[li]
            } else if sends && !gets {
                deepest
            } else {
                0
            };
        }
    }
    step
}

/// The boxes of one frame, step by step, and the frame's inner size.
struct Inner {
    cols: Vec<Vec<usize>>,
    w: i32,
    h: i32,
}

fn inner(block: &Block, step: &[usize], links: &[Link], heights: &[i32], t: FrameTheme) -> Inner {
    let count = block.members.iter().map(|&v| step[v]).max().unwrap_or(0) + 1;
    let mut cols: Vec<Vec<usize>> = vec![Vec::new(); count];
    for &v in &block.members {
        cols[step[v]].push(v);
    }
    // Each later step follows the mean place of its boxes' predecessors in the steps before.
    let mut place: BTreeMap<usize, i64> = BTreeMap::new();
    for (j, col) in cols.iter_mut().enumerate() {
        if j > 0 {
            let keys: Vec<(i64, usize)> = col
                .iter()
                .enumerate()
                .map(|(k, &v)| {
                    let at: Vec<i64> = links
                        .iter()
                        .filter(|l| l.target == v && !l.back)
                        .filter_map(|l| place.get(&l.origin).copied())
                        .collect();
                    let len = i64::try_from(at.len()).unwrap_or(1).max(1);
                    let key = if at.is_empty() {
                        i64::MAX
                    } else {
                        at.iter().sum::<i64>() * 16 / len
                    };
                    (key, k)
                })
                .collect();
            let mut order: Vec<usize> = (0..col.len()).collect();
            order.sort_by_key(|&k| keys[k]);
            *col = order.into_iter().map(|k| col[k]).collect();
        }
        for (k, &v) in col.iter().enumerate() {
            place.insert(v, i64::try_from(k).unwrap_or(0));
        }
    }
    let col_h = |c: &Vec<usize>| {
        c.iter().map(|&v| heights[v]).sum::<i32>() + t.node_gap * (n(c.len()) - 1).max(0)
    };
    let h = cols.iter().map(col_h).max().unwrap_or(0);
    let w = n(count) * t.node_w + (n(count) - 1) * t.step_gutter;
    Inner { cols, w, h }
}

/// Where everything stands before the lines are routed.
struct Sheet {
    rects: Vec<Rect>,
    /// The frame of each block (a block outside every container has its bare inner rectangle).
    frames: Vec<Rect>,
    width: i32,
    /// The bottom of the lowest frame.
    bottom: i32,
}

/// The lines between frames and which of them are return lines.
struct FrameLines<'a> {
    pairs: &'a [(usize, usize)],
    back: &'a [bool],
}

const ZERO: Rect = Rect {
    x: 0,
    y: 0,
    w: 0,
    h: 0,
};

/// Columns of frames by the longest path between them; frames of one column stacked near the frames feeding them.
fn sheet(
    blocks: &[Block],
    inners: &[Inner],
    between: &FrameLines<'_>,
    heights: &[i32],
    theme: FrameTheme,
) -> Sheet {
    let FrameLines { pairs, back } = *between;
    let rank = ranks(blocks.len(), pairs, back);
    let columns = rank.iter().copied().max().map_or(0, |m| m + 1);
    let size = |block: usize| -> (i32, i32) {
        let inside = &inners[block];
        if blocks[block].group.is_some() {
            (
                inside.w + 2 * theme.group_pad,
                inside.h + theme.group_head + theme.group_pad,
            )
        } else {
            (inside.w, inside.h)
        }
    };
    let mut frames = vec![ZERO; blocks.len()];
    let mut left = MARGIN;
    for column in 0..columns {
        let mut here: Vec<usize> = (0..blocks.len()).filter(|&b| rank[b] == column).collect();
        let key = |block: usize| -> (i64, usize) {
            let feeds: Vec<i64> = pairs
                .iter()
                .zip(back)
                .filter(|&(&(from, to), &is_back)| to == block && !is_back && rank[from] < column)
                .map(|((from, _), _)| i64::from(frames[*from].y + frames[*from].h / 2))
                .collect();
            let len = i64::try_from(feeds.len()).unwrap_or(1).max(1);
            let at = if feeds.is_empty() {
                i64::MAX
            } else {
                feeds.iter().sum::<i64>() / len
            };
            (at, block)
        };
        here.sort_by_key(|&b| key(b));
        let col_w = here.iter().map(|&b| size(b).0).max().unwrap_or(0);
        let mut top = TOP_Y;
        for block in here {
            let (w, h) = size(block);
            frames[block] = Rect {
                x: left,
                y: top,
                w,
                h,
            };
            top += h + theme.stack_gap;
        }
        left += col_w + theme.column_gutter;
    }
    let mut rects = vec![ZERO; heights.len()];
    for ((block, frame), inside) in blocks.iter().zip(&frames).zip(inners) {
        let (ix, iy) = if block.group.is_some() {
            (frame.x + theme.group_pad, frame.y + theme.group_head)
        } else {
            (frame.x, frame.y)
        };
        for (step, col) in inside.cols.iter().enumerate() {
            let col_h = col.iter().map(|&v| heights[v]).sum::<i32>()
                + theme.node_gap * (n(col.len()) - 1).max(0);
            let mut top = iy + down8((inside.h - col_h) / 2);
            let cx = ix + n(step) * (theme.node_w + theme.step_gutter);
            for &v in col {
                rects[v] = Rect {
                    x: cx,
                    y: top,
                    w: theme.node_w,
                    h: heights[v],
                };
                top += heights[v] + theme.node_gap;
            }
        }
    }
    let right = frames.iter().map(|f| f.x + f.w).max().unwrap_or(MARGIN);
    let bottom = frames.iter().map(|f| f.y + f.h).max().unwrap_or(TOP_Y);
    Sheet {
        rects,
        frames,
        width: up8(right + 2 * MARGIN).max(MIN_W),
        bottom,
    }
}

/// The cheapest-path routing grid.
struct Grid {
    x0: i32,
    y0: i32,
    cols: usize,
    rows: usize,
    blocked: Vec<bool>,
    /// A fixed extra cost per cell (next to a box, on a frame's border, in a header band).
    extra: Vec<u32>,
    /// The frame a cell lies in (`usize::MAX`: none).
    zone: Vec<usize>,
    /// How many routed lines run through a cell level (0) and upright (1).
    used: [Vec<u16>; 2],
}

/// Where a search ends.
#[derive(Clone, Copy)]
enum Goal {
    /// This cell, arriving in this direction (a bend there costs as one).
    At(usize, usize),
    /// Any cell of this row.
    Row(usize),
}

/// The four directions: east, west, south, north (`d ^ 1` is the opposite one).
const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const EAST: usize = 0;
const SOUTH: usize = 2;

const fn inflate(r: Rect, by: i32) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        w: r.w + 2 * by,
        h: r.h + 2 * by,
    }
}

const fn holds(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
}

impl Grid {
    fn new(sheet: &Sheet, band_top: i32) -> Self {
        let (x0, y0) = (STEP * 2, TOP_Y - 4 * STEP);
        let cols = usize::try_from((sheet.width - 2 * STEP - x0) / STEP + 1).unwrap_or(0);
        let rows = usize::try_from((band_top - y0) / STEP + 1).unwrap_or(0);
        let cells = cols * rows;
        let mut g = Self {
            x0,
            y0,
            cols,
            rows,
            blocked: vec![false; cells],
            extra: vec![0; cells],
            zone: vec![usize::MAX; cells],
            used: [vec![0; cells], vec![0; cells]],
        };
        for c in 0..cells {
            let (x, y) = g.xy(c);
            for r in &sheet.rects {
                if holds(inflate(*r, 4), x, y) {
                    g.blocked[c] = true;
                } else if holds(inflate(*r, 12), x, y) {
                    g.extra[c] += NEAR;
                }
            }
            for (b, f) in sheet.frames.iter().enumerate() {
                if holds(*f, x, y) {
                    g.zone[c] = b;
                }
                if f.w > 0 && holds(*f, x, y) && (x == f.x || x == f.x + f.w || y == f.y + f.h) {
                    g.extra[c] += BORDER;
                }
                if x >= f.x && x <= f.x + f.w && y >= f.y - STEP && y <= f.y + HEAD_BAND {
                    g.extra[c] += HEADER;
                }
            }
        }
        g
    }

    fn xy(&self, c: usize) -> (i32, i32) {
        (
            self.x0 + n(c % self.cols) * STEP,
            self.y0 + n(c / self.cols) * STEP,
        )
    }

    fn cell(&self, x: i32, y: i32) -> Option<usize> {
        let (dx, dy) = (x - self.x0, y - self.y0);
        if dx < 0 || dy < 0 || dx % STEP != 0 || dy % STEP != 0 {
            return None;
        }
        let (col, row) = (
            usize::try_from(dx / STEP).ok()?,
            usize::try_from(dy / STEP).ok()?,
        );
        (col < self.cols && row < self.rows).then_some(row * self.cols + col)
    }

    fn step(&self, c: usize, d: usize) -> Option<usize> {
        let (x, y) = self.xy(c);
        let (dx, dy) = DIRS[d];
        self.cell(x + dx * STEP, y + dy * STEP)
    }

    fn guess(&self, c: usize, goal: Goal) -> u32 {
        let (col, row) = (c % self.cols, c / self.cols);
        let cells = match goal {
            Goal::At(g, _) => col.abs_diff(g % self.cols) + row.abs_diff(g / self.cols),
            Goal::Row(r) => row.abs_diff(r),
        };
        u32::try_from(cells).unwrap_or(u32::MAX / 4) * MOVE
    }

    const fn reached(&self, c: usize, goal: Goal) -> bool {
        match goal {
            Goal::At(g, _) => c == g,
            Goal::Row(r) => c / self.cols == r,
        }
    }

    /// The cheapest path of cells from `start` (leaving in direction `dir`) to the goal; `own` are the frames of the
    /// line's ends, which it may cross for free.
    fn search(&self, start: usize, dir: usize, goal: Goal, own: [usize; 2]) -> Option<Vec<usize>> {
        let states = self.blocked.len() * 4;
        let mut dist = vec![u32::MAX; states];
        let mut prev = vec![usize::MAX; states];
        let mut heap: BinaryHeap<Reverse<(u32, u64, u32, usize)>> = BinaryHeap::new();
        let first = start * 4 + dir;
        dist[first] = 0;
        let mut seq: u64 = 0;
        heap.push(Reverse((self.guess(start, goal), seq, 0, first)));
        while let Some(Reverse((_, _, g, s))) = heap.pop() {
            if g > dist[s] {
                continue;
            }
            let (c, d) = (s / 4, s % 4);
            if self.reached(c, goal) {
                let mut path = vec![c];
                let mut at = s;
                while prev[at] != usize::MAX {
                    at = prev[at];
                    path.push(at / 4);
                }
                path.reverse();
                return Some(path);
            }
            for nd in 0..4 {
                if nd == (d ^ 1) {
                    continue;
                }
                let Some(nc) = self.step(c, nd) else {
                    continue;
                };
                let is_goal = self.reached(nc, goal);
                if self.blocked[nc] && !is_goal {
                    continue;
                }
                let axis = nd / 2;
                let mut cost = MOVE + self.extra[nc];
                if nd != d {
                    cost += BEND;
                }
                cost += u32::from(self.used[axis][nc]) * OVERLAP;
                if self.used[1 - axis][nc] > 0 {
                    cost += CROSS;
                }
                let z = self.zone[nc];
                if z != usize::MAX && !own.contains(&z) {
                    cost += FOREIGN;
                }
                if let Goal::At(_, want) = goal
                    && is_goal
                    && nd != want
                {
                    cost += BEND;
                }
                let ns = nc * 4 + nd;
                let ng = g.saturating_add(cost);
                if ng < dist[ns] {
                    dist[ns] = ng;
                    prev[ns] = s;
                    seq += 1;
                    heap.push(Reverse((
                        ng.saturating_add(self.guess(nc, goal)),
                        seq,
                        ng,
                        ns,
                    )));
                }
            }
        }
        None
    }

    /// Record a routed polyline, so later lines pay for running along it.
    fn mark(&mut self, pts: &[(i32, i32)]) {
        for w in pts.windows(2) {
            let ((ax, ay), (bx, by)) = (w[0], w[1]);
            let axis = usize::from(ax == bx);
            let (sx, sy) = ((bx - ax).signum() * STEP, (by - ay).signum() * STEP);
            let (mut x, mut y) = (ax, ay);
            loop {
                if let Some(c) = self.cell(x, y) {
                    self.used[axis][c] = self.used[axis][c].saturating_add(1);
                }
                if (x, y) == (bx, by) || (sx, sy) == (0, 0) {
                    break;
                }
                x += sx;
                y += sy;
            }
        }
    }

    fn points(&self, cells: &[usize]) -> Vec<(i32, i32)> {
        cells.iter().map(|&c| self.xy(c)).collect()
    }
}

/// Drop repeated points and points in the middle of a straight run.
fn simplify(pts: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last() == Some(&p) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            if (a.0 == b.0 && b.0 == p.0) || (a.1 == b.1 && b.1 == p.1) {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// The y of port `i` of `k` on a side of `r`, 16 px apart around the middle.
fn side_slot(r: Rect, i: usize, k: usize) -> i32 {
    r.y + down8(r.h / 2) + (2 * n(i) - (n(k) - 1)) * PORT_STEP / 2
}

/// The x of port `i` of `k` on the bottom of `r`.
fn bottom_slot(r: Rect, i: usize, k: usize) -> i32 {
    r.x + down8(r.w / 2) + (2 * n(i) - (n(k) - 1)) * PORT_STEP / 2
}

/// The ports of every line: `(from, to)`, the y on the side for a forward line, the x on the bottom for a return line.
fn ports(links: &[Link], rects: &[Rect]) -> Vec<(i32, i32)> {
    let mut at = vec![(0, 0); links.len()];
    let cy = |v: usize| rects[v].y + rects[v].h / 2;
    let cx = |v: usize| rects[v].x + rects[v].w / 2;
    for (v, &r) in rects.iter().enumerate() {
        let mut outs: Vec<usize> = (0..links.len())
            .filter(|&l| !links[l].back && links[l].origin == v)
            .collect();
        outs.sort_by_key(|&l| (cy(links[l].target), l));
        for (i, &l) in outs.iter().enumerate() {
            at[l].0 = side_slot(r, i, outs.len());
        }
        let mut ins: Vec<usize> = (0..links.len())
            .filter(|&l| !links[l].back && links[l].target == v)
            .collect();
        ins.sort_by_key(|&l| (cy(links[l].origin), l));
        for (i, &l) in ins.iter().enumerate() {
            at[l].1 = side_slot(r, i, ins.len());
        }
        // Return lines on the bottom: by the x of the other end, so the ones going further left leave further left.
        let mut under: Vec<(usize, bool)> = (0..links.len())
            .filter(|&l| links[l].back && (links[l].origin == v || links[l].target == v))
            .map(|l| (l, links[l].origin == v))
            .collect();
        under.sort_by_key(|&(l, from)| {
            let other = if from {
                links[l].target
            } else {
                links[l].origin
            };
            (cx(other), l)
        });
        for (i, &(l, from)) in under.iter().enumerate() {
            let x = bottom_slot(r, i, under.len());
            if from {
                at[l].0 = x;
            } else {
                at[l].1 = x;
            }
        }
    }
    at
}

/// One return line before its lane is chosen: link index, the leg down from its origin, the leg down from its target.
type Leg = (usize, Vec<(i32, i32)>, Vec<(i32, i32)>);

/// The routed lines in link order, and the y below the last return lane.
fn route(
    links: &[Link],
    rects: &[Rect],
    home: &[usize],
    grid: &mut Grid,
    band_top: i32,
    theme: FrameTheme,
) -> (Vec<Vec<(i32, i32)>>, i32) {
    let port = ports(links, rects);
    let mut paths: Vec<Vec<(i32, i32)>> = vec![Vec::new(); links.len()];
    let mut forward: Vec<usize> = (0..links.len()).filter(|&l| !links[l].back).collect();
    forward.sort_by_key(|&l| {
        let (a, b) = (rects[links[l].origin], rects[links[l].target]);
        ((b.x - a.x - a.w).abs() + (port[l].1 - port[l].0).abs(), l)
    });
    let band_row = usize::try_from((band_top - grid.y0) / STEP).unwrap_or(0);
    for l in forward {
        let link = &links[l];
        let (a, b) = (rects[link.origin], rects[link.target]);
        let (sx, sy) = (a.x + a.w + STEP, port[l].0);
        let (ex, ey) = (b.x - STEP, port[l].1);
        let own = [home[link.origin], home[link.target]];
        let path = grid
            .cell(sx, sy)
            .zip(grid.cell(ex, ey))
            .and_then(|(s, e)| grid.search(s, EAST, Goal::At(e, EAST), own));
        let mut pts = vec![(a.x + a.w, sy)];
        if let Some(cells) = path {
            pts.extend(grid.points(&cells));
        } else {
            let mid = down8(i32::midpoint(sx, ex));
            pts.extend([(sx, sy), (mid, sy), (mid, ey), (ex, ey)]);
        }
        pts.push((b.x, ey));
        let pts = simplify(pts);
        grid.mark(&pts);
        paths[l] = pts;
    }
    // Return lines: down to the band, then nested lanes by the length of the run along them.
    let mut legs: Vec<Leg> = Vec::new();
    for l in (0..links.len()).filter(|&l| links[l].back) {
        let link = &links[l];
        let own = [home[link.origin], home[link.target]];
        let leg = |r: Rect, x: i32, grid: &mut Grid| {
            let y = r.y + r.h + STEP;
            let path = grid
                .cell(x, y)
                .and_then(|s| grid.search(s, SOUTH, Goal::Row(band_row), own));
            let mut pts = vec![(x, r.y + r.h)];
            match path {
                Some(cells) => pts.extend(grid.points(&cells)),
                None => pts.push((x, band_top)),
            }
            let pts = simplify(pts);
            grid.mark(&pts);
            pts
        };
        let down = leg(rects[link.origin], port[l].0, grid);
        let up = leg(rects[link.target], port[l].1, grid);
        legs.push((l, down, up));
    }
    let span = |leg: &Leg| {
        let x1 = leg.1.last().map_or(0, |p| p.0);
        let x2 = leg.2.last().map_or(0, |p| p.0);
        (x1 - x2).abs()
    };
    legs.sort_by_key(|leg| (span(leg), leg.0));
    let mut lowest = band_top;
    for (k, (l, down, up)) in legs.into_iter().enumerate() {
        let lane = band_top + theme.lane_step * (n(k) + 1);
        lowest = lane;
        let x1 = down.last().map_or(0, |p| p.0);
        let x2 = up.last().map_or(0, |p| p.0);
        let mut pts = down;
        pts.extend([(x1, lane), (x2, lane)]);
        pts.extend(up.into_iter().rev());
        paths[l] = simplify(pts);
    }
    (paths, lowest)
}

const fn rects_meet(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// The pill of a label of width `w` centred on `(x, y)`.
const fn pill(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect {
        x: x - w / 2,
        y: y - h / 2,
        w,
        h,
    }
}

/// Room a label keeps from each end of its run.
const END_ROOM: i32 = 16;

/// How many segments of the other lines meet `spot`.
fn lines_under(lines: &[Vec<(i32, i32)>], own: usize, spot: Rect) -> usize {
    lines
        .iter()
        .enumerate()
        .filter(|&(j, _)| j != own)
        .flat_map(|(_, l)| l.windows(2))
        .filter(|p| {
            let (x0, x1) = (p[0].0.min(p[1].0), p[0].0.max(p[1].0));
            let (y0, y1) = (p[0].1.min(p[1].1), p[0].1.max(p[1].1));
            x1 >= spot.x && x0 <= spot.x + spot.w && y1 >= spot.y && y0 <= spot.y + spot.h
        })
        .count()
}

/// The runs of a line, level runs first, longest first: (level, length, low end, high end, fixed coordinate).
fn runs_of(line: &[(i32, i32)]) -> Vec<(bool, i32, i32, i32, i32)> {
    let mut runs: Vec<(bool, i32, i32, i32, i32)> = line
        .windows(2)
        .map(|p| {
            let level = p[0].1 == p[1].1;
            let (lo, hi, at) = if level {
                (p[0].0.min(p[1].0), p[0].0.max(p[1].0), p[0].1)
            } else {
                (p[0].1.min(p[1].1), p[0].1.max(p[1].1), p[0].0)
            };
            (level, hi - lo, lo, hi, at)
        })
        .collect();
    runs.sort_by_key(|&(level, len, lo, _, at)| (!level, Reverse(len), lo, at));
    runs
}

/// The centre of each label's pill: on the longest run of its line with room (level runs first), off every box, frame
/// header, frame border and placed label, crossed by the fewest other lines.
fn place_labels(
    labels: &[String],
    lines: &[Vec<(i32, i32)>],
    boxes: &[Rect],
    frames: &[Rect],
    theme: FrameTheme,
) -> Vec<(i32, i32)> {
    let heads: Vec<Rect> = frames
        .iter()
        .map(|f| Rect {
            x: f.x,
            y: f.y,
            w: f.w,
            h: HEAD_BAND,
        })
        .collect();
    let astride = |r: Rect, f: Rect| {
        let inside = r.x > f.x && r.y > f.y && r.x + r.w < f.x + f.w && r.y + r.h < f.y + f.h;
        rects_meet(r, f) && !inside
    };
    let tall = theme.pill_h();
    let mut placed: Vec<Rect> = Vec::new();
    let mut out = vec![(0, 0); labels.len()];
    for (i, label) in labels.iter().enumerate() {
        if label.is_empty() {
            continue;
        }
        let wide = metrics::width(label, 11, false) + 2 * theme.label_pad;
        let runs = runs_of(&lines[i]);
        let fallback = runs.first().map_or((0, 0), |&(level, _, lo, hi, at)| {
            let mid = i32::midpoint(lo, hi);
            if level { (mid, at) } else { (at, mid) }
        });
        let mut best: Option<(usize, (i32, i32))> = None;
        'runs: for &(level, _, lo, hi, at) in &runs {
            let half = if level { wide / 2 } else { tall / 2 };
            let (first, last) = (lo + END_ROOM + half, hi - END_ROOM - half);
            if first > last {
                continue;
            }
            let mid = i32::midpoint(lo, hi);
            let mut offsets = vec![0];
            for k in 1..=(hi - lo) / 4 {
                offsets.extend([k * 4, -k * 4]);
            }
            for off in offsets {
                let along = mid + off;
                if along < first || along > last {
                    continue;
                }
                let centre = if level { (along, at) } else { (at, along) };
                let spot = pill(centre.0, centre.1, wide, tall);
                let clear = inflate(spot, 2);
                if boxes.iter().any(|&b| rects_meet(clear, inflate(b, 4)))
                    || heads.iter().any(|&b| rects_meet(clear, b))
                    || frames.iter().any(|&f| astride(clear, f))
                    || placed.iter().any(|&p| rects_meet(clear, inflate(p, 2)))
                {
                    continue;
                }
                let under = lines_under(lines, i, spot);
                if under == 0 {
                    best = Some((0, centre));
                    break 'runs;
                }
                if best.is_none_or(|(least, _)| under < least) {
                    best = Some((under, centre));
                }
            }
        }
        let at = best.map_or(fallback, |b| b.1);
        placed.push(pill(at.0, at.1, wide, tall));
        out[i] = at;
    }
    out
}

/// The frames to draw: one per block that is a container, at depth 0 with a folder icon by default.
fn placed_groups(
    model: &crate::model::Model,
    blocks: &[Block],
    frames: &[Rect],
) -> Vec<PlacedGroup> {
    blocks
        .iter()
        .zip(frames)
        .filter_map(|(b, f)| {
            let g = model
                .groups
                .iter()
                .find(|g| Some(&g.id) == b.group.as_ref())?;
            Some(PlacedGroup {
                id: g.id.clone(),
                label: g.label.clone(),
                icon: g.icon.clone().or_else(|| Some("📁".to_owned())),
                color: g.color.clone(),
                rect: *f,
                parent: None,
                depth: 0,
            })
        })
        .collect()
}

/// What the routed lines carry, for the edges and trunks of the picture.
struct Routed<'a> {
    links: &'a [Link],
    paths: &'a [Vec<(i32, i32)>],
    labels: &'a [String],
    label_at: &'a [(i32, i32)],
}

/// The flow lines of the picture.
fn placed_edges(
    model: &crate::model::Model,
    live: &[&Edge],
    routed: &Routed<'_>,
) -> Vec<PlacedEdge> {
    let mut edges: Vec<PlacedEdge> = Vec::new();
    for (i, l) in routed.links.iter().enumerate() {
        let What::Edge(e) = l.what else {
            continue;
        };
        let Some(e) = live.get(e) else {
            continue;
        };
        edges.push(PlacedEdge {
            from: e.from.clone(),
            to: e.to.clone(),
            label: routed.labels[i].clone(),
            description: e.description.clone(),
            covered: e.covered,
            style: e.style,
            width: e.width,
            arrow: e.arrow,
            from_card: String::new(),
            to_card: String::new(),
            color: line_color(model, e),
            points: routed.paths[i].clone(),
            joints: Vec::new(),
            label_at: routed.label_at[i],
            back: l.back,
            same: false,
            label_turn: LabelTurn::Pill,
            mark: None,
            // `finish` fills the count of merged lines and the kind from the model's edge.
            merged: 0,
            kind: String::new(),
        });
    }
    edges
}

/// One trunk per source: its branches are the routed lines to its targets.
fn placed_trunks(
    sources: &[Source<'_>],
    items: &[ColumnItem],
    rects: &[Rect],
    routed: &Routed<'_>,
) -> Vec<Trunk> {
    let mut trunks: Vec<Trunk> = Vec::new();
    for (mark, src) in sources.iter().enumerate() {
        let Some(v) = items.iter().position(|i| i.id == src.id) else {
            continue;
        };
        let branches: Vec<Branch> = routed
            .links
            .iter()
            .zip(routed.paths)
            .filter(|(l, _)| matches!(l.what, What::Trunk(s) if s == mark))
            .filter_map(|(l, pts)| {
                let &(x_end, y) = pts.last()?;
                Some(Branch {
                    y,
                    x_end,
                    id: items[l.target].id.clone(),
                    via: None,
                    points: pts.clone(),
                })
            })
            .collect();
        let r = rects[v];
        let (sx, sy) = (r.x + r.w, r.y + r.h / 2);
        trunks.push(Trunk {
            id: src.id.to_owned(),
            label: src.label.to_owned(),
            color: src.color.to_owned(),
            dotted: src.dotted,
            mark,
            stub: (sx, sy, sx),
            spine: (sx, sy, sy),
            branches,
        });
    }
    trunks
}

/// Mark the return lines between frames; the lines between frames, for the frame columns.
fn frame_lines(
    links: &mut [Link],
    home: &[usize],
    frames: usize,
) -> (Vec<(usize, usize)>, Vec<bool>) {
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let mut pair_of: Vec<Option<usize>> = vec![None; links.len()];
    for (i, l) in links.iter().enumerate() {
        let (a, b) = (home[l.origin], home[l.target]);
        if a != b {
            pair_of[i] = Some(pairs.len());
            pairs.push((a, b));
        }
    }
    let back = back_lines(frames, &pairs);
    for (l, p) in links.iter_mut().zip(&pair_of) {
        if let Some(p) = *p {
            l.back = back[p];
        }
    }
    (pairs, back)
}

/// Lay the model out by group, left to right.
pub(super) fn layout(input: Input<'_, '_>, spacing: Spacing) -> Placed {
    let theme = FrameTheme::DEFAULT;
    let model = input.model;
    let mut input = input;
    let [collectors, outputs, consumers] = std::mem::take(&mut input.roles);
    let mut items = source_items(input.sources, model);
    items.extend(collectors);
    items.extend(outputs);
    items.extend(consumers);
    let shown: BTreeSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
    let live: Vec<&Edge> = model
        .edges
        .iter()
        .filter(|e| shown.contains(e.from.as_str()) && shown.contains(e.to.as_str()))
        .collect();
    let mut links = links_of(&input, &items, &live);
    let (blocks, home) = blocks_of(&items);
    // Steps inside frames first: they read only the lines inside one frame, before the return marks between frames.
    let step = steps(&blocks, &mut links, &home, items.len());
    let (pairs, back) = frame_lines(&mut links, &home, blocks.len());
    let mut nodes: Vec<PlacedNode> = items
        .iter()
        .map(|it| place_box(it, 0, 0, theme.node_w, spacing.min_h))
        .collect();
    for (v, node) in nodes.iter_mut().enumerate() {
        let outs = links.iter().filter(|l| !l.back && l.origin == v).count();
        let ins = links.iter().filter(|l| !l.back && l.target == v).count();
        node.rect.h = up8(node.rect.h.max(PORT_STEP * n(outs.max(ins)) + PORT_STEP));
    }
    let heights: Vec<i32> = nodes.iter().map(|b| b.rect.h).collect();
    let inners: Vec<Inner> = blocks
        .iter()
        .map(|b| inner(b, &step, &links, &heights, theme))
        .collect();
    let between = FrameLines {
        pairs: &pairs,
        back: &back,
    };
    let sheet = sheet(&blocks, &inners, &between, &heights, theme);
    for (node, r) in nodes.iter_mut().zip(&sheet.rects) {
        node.rect = *r;
    }
    // A corridor under the frames for the forward lines that pass a foreign frame, above the return lanes.
    let passing = links
        .iter()
        .filter(|l| !l.back && home[l.origin] != home[l.target])
        .count();
    let band_top = up8(sheet.bottom + 2 * STEP + STEP * n(passing));
    let mut grid = Grid::new(&sheet, band_top);
    let (paths, lowest) = route(&links, &sheet.rects, &home, &mut grid, band_top, theme);
    let mut said: Vec<(&str, &str)> = Vec::new();
    let labels: Vec<String> = links
        .iter()
        .map(|l| match l.what {
            What::Edge(i) => live
                .get(i)
                .map_or_else(String::new, |e| first_label(&mut said, e)),
            What::Trunk(_) => String::new(),
        })
        .collect();
    let groups = placed_groups(model, &blocks, &sheet.frames);
    let frames: Vec<Rect> = groups.iter().map(|g| g.rect).collect();
    let label_at = place_labels(&labels, &paths, &sheet.rects, &frames, theme);
    let routed = Routed {
        links: &links,
        paths: &paths,
        labels: &labels,
        label_at: &label_at,
    };
    Placed {
        width: sheet.width,
        bottom: lowest + theme.lane_step + spacing.gap,
        edges: placed_edges(model, &live, &routed),
        trunks: placed_trunks(input.sources, &items, &sheet.rects, &routed),
        nodes,
        groups,
        col_x: Vec::new(),
        col_heads: Vec::new(),
        col_y: Vec::new(),
        warnings: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cycle_loses_the_line_that_closes_it() {
        let pairs = [(0, 1), (1, 2), (2, 0)];
        let back = back_lines(3, &pairs);
        assert_eq!(back, vec![false, false, true]);
        assert_eq!(ranks(3, &pairs, &back), vec![0, 1, 2]);
    }

    #[test]
    fn simplify_drops_points_on_a_straight_run() {
        let pts = simplify(vec![(0, 0), (8, 0), (8, 0), (16, 0), (16, 8)]);
        assert_eq!(pts, vec![(0, 0), (16, 0), (16, 8)]);
    }

    #[test]
    fn ports_spread_around_the_middle_on_the_grid() {
        let r = Rect {
            x: 0,
            y: 0,
            w: 176,
            h: 64,
        };
        assert_eq!(side_slot(r, 0, 1), 32);
        assert_eq!((side_slot(r, 0, 2), side_slot(r, 1, 2)), (24, 40));
        assert_eq!(bottom_slot(r, 0, 1), 88);
    }

    #[test]
    fn the_theme_keeps_lengths_on_the_grid() {
        let t = FrameTheme::DEFAULT;
        for v in [
            t.group_pad,
            t.group_head,
            t.node_w,
            t.node_gap,
            t.step_gutter,
            t.column_gutter,
            t.stack_gap,
            t.lane_step,
        ] {
            assert_eq!(v % STEP, 0, "{v} is off the grid");
        }
        assert_eq!(t.pill_h(), 22);
    }
}
