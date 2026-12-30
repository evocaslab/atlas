//! The layered arrangement, left to right, for graphs whose boxes chain through many steps (Atlas exports).
//!
//! Every box sits in the layer of its longest path from a box nothing points to; a line that would close a cycle is
//! found by a depth-first walk in file order and drawn as a back line (its arrow points left). A line that skips
//! layers gets a track through each layer it passes (a dummy point between the boxes), so it never crosses a box.
//!
//! Inside a layer the boxes follow the barycentre sweeps of the Columns ordering ([`super::order`]): each box moves
//! towards the mean height of its neighbours in the layer before (forward sweep) or after (backward sweep), every
//! candidate is routed and its crossings counted ([`super::cross`]), and the file order wins unless a candidate has
//! fewer. Members of one container stay together in every layer: a container is a strip across the layers it holds
//! boxes in, sorted as one block by the mean of its members, and drawn as one frame around them.
//!
//! With `wrap:` the layers are cut into rows of that many. Every line is already one step per layer, so only the step
//! over a row break is routed differently: down a lane right of the rows, back along the free channel under the row,
//! down a lane left of them and into the next row. A box nothing points to moves next to the first box it feeds, and
//! a container that spans rows is drawn as one frame per row.
//!
//! Lines run orthogonally through the gutter between two layers: out of the right side of a box, along a vertical
//! lane in the right part of the gutter, into the left side of the next box. The lanes of a gutter are ordered so
//! the lines cross least. Each label is level on a pill in the middle of the longest straight run of its line
//! that has room for it, off every box and every other label (`centre_labels`); a line with no such run keeps the
//! label on the run out of its first box. Integers only,
//! no hash order: the same model gives the same picture, also in the wasm build.

use std::collections::{BTreeMap, BTreeSet};

use super::bands::{Input, place_box};
use super::{
    Branch, ColumnItem, GROUP_HEAD, GroupTheme, LabelTurn, MARGIN, Placed, PlacedEdge, PlacedGroup,
    PlacedNode, Rect, Spacing, TOP, Trunk, UNKNOWN_ID, box_gap, cross, first_label, group_pad,
    levels_below, line_color, n, nudge, source_items,
};
use crate::metrics;
use crate::model::{Edge, LayoutMode, Model};

/// Width of a layer (every box in it is this wide).
const LAYER_W: i32 = 190;
/// The narrowest gutter between two layers.
const MIN_GUTTER: i32 = 80;
/// Distance between two lanes of a gutter.
const LANE: i32 = 10;
/// Distance between two lines leaving one box on the right (a label is 16 px tall).
const OUT_STEP: i32 = 18;
/// Distance between two lines entering one box on the left.
const IN_STEP: i32 = 10;
/// Room between a track of a long line and the box or track next to it.
const TRACK_GAP: i32 = 10;
/// Distance between two lines in the channel under a row (a label is 16 px tall).
const CHANNEL_STEP: i32 = 18;
/// Free room above and below the lines of a channel.
const CHANNEL_PAD: i32 = 8;
/// Barycentre sweeps tried (each one forward over the layers, then back).
const SWEEPS: usize = 4;
/// Passes of neighbouring lane swaps in one gutter.
const LANE_PASSES: usize = 8;
/// Room between a box and the label on the line leaving it (the line's start dot sits there).
const LABEL_IN: i32 = 8;
/// Distance between two side lanes above the picture (a label is 16 px tall).
const SIDE_STEP: i32 = 24;
/// Free room between the lowest side lane and the first frame.
const SIDE_ROOM: i32 = 16;
/// The narrowest canvas, so the title and the legend fit.
const MIN_W: i32 = 640;
/// The narrowest wrapped canvas: a row of one box must fit a phone.
const MIN_WRAPPED_W: i32 = 400;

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
    /// It closes a cycle: drawn from right to left.
    back: bool,
    /// `layout: by-group`: a back line over more than one layer runs in a lane above the picture, not on tracks
    /// through the layers; its chain is just its two ends.
    side: bool,
    /// The vertices it passes, from its lower layer to its higher one (tracks in between).
    chain: Vec<usize>,
}

impl Link {
    /// `(lower, higher)`: the ends in layer order.
    const fn ends(&self) -> (usize, usize) {
        if self.back {
            (self.target, self.origin)
        } else {
            (self.origin, self.target)
        }
    }
}

/// The boxes (`items`, vertices `0..items.len()`), the tracks after them, and the lines.
struct Graph {
    items: Vec<ColumnItem>,
    /// The containers of every vertex, outermost first (a track gets the ones both its ends share).
    groups: Vec<Vec<String>>,
    layer: Vec<usize>,
    layers: usize,
    /// Layers per row; `usize::MAX` for one row.
    per: usize,
    links: Vec<Link>,
    /// Neighbours in the layer before and the layer after.
    prev: Vec<Vec<usize>>,
    next: Vec<Vec<usize>>,
}

impl Graph {
    fn is_box(&self, v: usize) -> bool {
        v < self.items.len()
    }

    fn count(&self) -> usize {
        self.layer.len()
    }

    fn row(&self, layer: usize) -> usize {
        layer / self.per
    }

    /// The row ends after this layer (when another layer follows).
    fn is_break(&self, layer: usize) -> bool {
        layer % self.per == self.per - 1
    }

    fn rows(&self) -> usize {
        self.row(self.layers.saturating_sub(1)) + 1
    }

    /// How many lines go over the break below each row but the last.
    fn crossing(&self) -> Vec<usize> {
        let mut count = vec![0; self.rows() - 1];
        for l in &self.links {
            for &v in &l.chain[..l.chain.len() - 1] {
                if self.is_break(self.layer[v])
                    && let Some(c) = count.get_mut(self.row(self.layer[v]))
                {
                    *c += 1;
                }
            }
        }
        count
    }
}

/// Move every box nothing points to into the layer right before the first box it feeds, so a side input does not
/// stay in the first row, far from its step.
fn pull_side_inputs(links: &[Link], layer: &mut [usize]) {
    let mut fed = vec![false; layer.len()];
    let mut first: Vec<Option<usize>> = vec![None; layer.len()];
    for l in links {
        let (lo, hi) = l.ends();
        fed[hi] = true;
        first[lo] = Some(first[lo].map_or(layer[hi], |f| f.min(layer[hi])));
    }
    for (v, at) in layer.iter_mut().enumerate() {
        if let Some(next) = first[v]
            && !fed[v]
        {
            *at = next.saturating_sub(1);
        }
    }
}

/// Mark the lines that close a cycle: a depth-first walk from every vertex in file order, along the lines in file
/// order; a line to a vertex still on the walk's stack is a back line.
fn mark_back(count: usize, links: &mut [Link]) {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (l, link) in links.iter().enumerate() {
        out[link.origin].push(l);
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
            let w = links[l].target;
            match state[w] {
                0 => {
                    state[w] = 1;
                    stack.push((w, 0));
                }
                1 => links[l].back = true,
                _ => {}
            }
        }
    }
}

/// The longest-path layer of every vertex, counted from the vertices no line enters (the back lines reversed).
fn ranks(count: usize, links: &[Link]) -> Vec<usize> {
    let mut indeg = vec![0_usize; count];
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); count];
    for l in links {
        let (lo, hi) = l.ends();
        out[lo].push(hi);
        indeg[hi] += 1;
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

/// A link between cells (or between boxes), used to reuse [`mark_back`] and [`ranks`] on a smaller graph.
const fn plain_link(origin: usize, target: usize) -> Link {
    Link {
        origin,
        target,
        what: What::Edge(0),
        back: false,
        side: false,
        chain: Vec::new(),
    }
}

/// `layout: by-group`: the layers of every box when each top-level group is one block of consecutive layers.
///
/// A box outside any group is a block of its own. The blocks are ordered by the longest path over the lines between
/// them (a line that closes a cycle of blocks is a back line, found by the same walk as for boxes); a block is as
/// many layers deep as the longest chain of lines inside it, and starts after the deepest block that feeds it. So the
/// frame of a group is one strip, and no group is split by the role of its boxes. Afterwards every line is marked
/// back or forward from the layers, so a line between blocks never runs inside one layer.
fn group_layers(items: &[ColumnItem], links: &mut [Link]) -> Vec<usize> {
    let mut cell_of: Vec<usize> = Vec::with_capacity(items.len());
    let mut names: Vec<Option<&str>> = Vec::new();
    for item in items {
        let top = item.groups.first().map(String::as_str);
        // A loose box (no group) never matches an earlier cell: it is a cell of its own.
        let known = top.and_then(|t| names.iter().position(|n| *n == Some(t)));
        cell_of.push(known.unwrap_or_else(|| {
            names.push(top);
            names.len() - 1
        }));
    }
    let cells = names.len();
    // Depth of each cell: the longest chain of lines among its own boxes (back lines inside it reversed).
    let mut local = vec![0_usize; items.len()];
    let mut depth = vec![1_usize; cells];
    for (c, deepest) in depth.iter_mut().enumerate() {
        let members: Vec<usize> = (0..items.len()).filter(|&v| cell_of[v] == c).collect();
        let at = |v: usize| members.iter().position(|&m| m == v);
        let mut inner: Vec<Link> = links
            .iter()
            .filter_map(|l| Some(plain_link(at(l.origin)?, at(l.target)?)))
            .collect();
        mark_back(members.len(), &mut inner);
        for (i, r) in ranks(members.len(), &inner).into_iter().enumerate() {
            local[members[i]] = r;
            *deepest = (*deepest).max(r + 1);
        }
    }
    // The order of the cells: lines between different cells, cycles broken as for boxes.
    let mut between: Vec<Link> = links
        .iter()
        .filter(|l| cell_of[l.origin] != cell_of[l.target])
        .map(|l| plain_link(cell_of[l.origin], cell_of[l.target]))
        .collect();
    mark_back(cells, &mut between);
    let mut indeg = vec![0_usize; cells];
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); cells];
    for l in &between {
        let (lo, hi) = if l.back {
            (l.target, l.origin)
        } else {
            (l.origin, l.target)
        };
        out[lo].push(hi);
        indeg[hi] += 1;
    }
    let mut ready: BTreeSet<usize> = (0..cells).filter(|&c| indeg[c] == 0).collect();
    let mut base = vec![0_usize; cells];
    while let Some(c) = ready.pop_first() {
        for &w in &out[c] {
            base[w] = base[w].max(base[c] + depth[c]);
            indeg[w] -= 1;
            if indeg[w] == 0 {
                ready.insert(w);
            }
        }
    }
    let layer: Vec<usize> = (0..items.len())
        .map(|v| base[cell_of[v]] + local[v])
        .collect();
    for l in links.iter_mut() {
        l.back = layer[l.origin] > layer[l.target];
    }
    layer
}

/// The vertices and lines: one line per trunk branch and per flow line between two shown boxes.
fn graph(input: &Input<'_, '_>, items: Vec<ColumnItem>, live: &[&Edge]) -> Graph {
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
                side: false,
                chain: Vec::new(),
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
    let boxes = items.len();
    mark_back(boxes, &mut links);
    let layer_of = |links: &mut Vec<Link>| {
        if input.model.layout == Some(LayoutMode::ByGroup) {
            group_layers(&items, links)
        } else {
            ranks(boxes, links)
        }
    };
    let mut layer = layer_of(&mut links);
    let per = input
        .model
        .wrap
        .and_then(|w| usize::try_from(w).ok())
        .filter(|&w| w > 0)
        .unwrap_or(usize::MAX);
    if per < usize::MAX {
        pull_side_inputs(&links, &mut layer);
    }
    let mut groups: Vec<Vec<String>> = items.iter().map(|i| i.groups.clone()).collect();
    let by_group = input.model.layout == Some(LayoutMode::ByGroup);
    for l in &mut links {
        let (lo, hi) = l.ends();
        l.side = by_group && per == usize::MAX && l.back && layer[hi] > layer[lo] + 1;
        if l.side {
            l.chain = vec![lo, hi];
            continue;
        }
        let shared: Vec<String> = groups[lo]
            .iter()
            .zip(&groups[hi])
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.clone())
            .collect();
        let mut chain = vec![lo];
        for r in layer[lo] + 1..layer[hi] {
            groups.push(shared.clone());
            layer.push(r);
            chain.push(layer.len() - 1);
        }
        chain.push(hi);
        l.chain = chain;
    }
    let count = layer.len();
    let (mut prev, mut next) = (vec![Vec::new(); count], vec![Vec::new(); count]);
    // A side lane leaves the order of the layers alone: it reaches over them.
    for l in links.iter().filter(|l| !l.side) {
        for w in l.chain.windows(2) {
            next[w[0]].push(w[1]);
            prev[w[1]].push(w[0]);
        }
    }
    Graph {
        layers: layer.iter().max().map_or(0, |m| m + 1),
        items,
        groups,
        layer,
        per,
        links,
        prev,
        next,
    }
}

/// The sort key of a vertex: its barycentre, then where it stood before (ties keep the old order).
type Key = (i64, i64);

/// A container's frame before the layers get their x: the layers it spans and its top and bottom.
struct Span {
    group: String,
    lo: usize,
    hi: usize,
    top: i32,
    bottom: i32,
    depth: usize,
}

/// The heights of the vertices: where each one is placed, the frames, and the y below everything.
struct Heights {
    y: Vec<i32>,
    spans: Vec<Span>,
    bottom: i32,
    /// The top of the free channel under each row but the last.
    channels: Vec<i32>,
}

/// Stacks the vertices of every layer top-down by their keys, a container as one block, with a skyline per layer
/// so a strip that spans a few layers does not push down the others.
struct Stacker<'g> {
    g: &'g Graph,
    h: &'g [i32],
    keys: &'g [Key],
    gap: i32,
    group_pad: i32,
    floor: Vec<i32>,
    y: Vec<Option<i32>>,
    spans: Vec<Span>,
}

/// One block of a container level: a vertex outside any deeper container, or a container with all its members.
enum Block {
    One(usize),
    Group(String, Vec<usize>),
}

impl Stacker<'_> {
    fn centre(&self, v: usize) -> Option<i32> {
        self.y[v].map(|y| y + self.h[v] / 2)
    }

    /// Place one vertex as high as its layer allows, level with its neighbours before when there is room.
    fn put(&mut self, v: usize) {
        let l = self.g.layer[v];
        let near: Vec<i64> = self.g.prev[v]
            .iter()
            .filter_map(|&u| self.centre(u))
            .map(i64::from)
            .collect();
        let want = mean(&near).map_or(i32::MIN, |c| {
            i32::try_from(c).unwrap_or(i32::MAX) - self.h[v] / 2
        });
        let y = self.floor[l].max(want);
        self.y[v] = Some(y);
        let after = if self.g.is_box(v) {
            self.gap
        } else {
            TRACK_GAP
        };
        self.floor[l] = y + self.h[v] + after;
    }

    fn mean_key(&self, members: &[usize]) -> Key {
        let firsts: Vec<i64> = members.iter().map(|&v| self.keys[v].0).collect();
        let seconds: Vec<i64> = members.iter().map(|&v| self.keys[v].1).collect();
        (mean(&firsts).unwrap_or(0), mean(&seconds).unwrap_or(0))
    }

    /// The blocks of `members` at container level `depth`, sorted by key (the first member breaks ties).
    fn blocks(&self, members: &[usize], depth: usize) -> Vec<Block> {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        let mut keyed: Vec<(Key, usize, Block)> = Vec::new();
        for &v in members {
            match self.g.groups[v].get(depth) {
                None => keyed.push((self.keys[v], v, Block::One(v))),
                Some(id) => match groups.iter_mut().find(|(g, _)| g == id) {
                    Some((_, m)) => m.push(v),
                    None => groups.push((id.clone(), vec![v])),
                },
            }
        }
        for (id, m) in groups {
            let first = m.iter().copied().min().unwrap_or(0);
            keyed.push((self.mean_key(&m), first, Block::Group(id, m)));
        }
        keyed.sort_by_key(|k| (k.0, k.1));
        keyed.into_iter().map(|k| k.2).collect()
    }

    /// Place the vertices of one container level: runs of loose vertices layer by layer (left to right, so a
    /// vertex can line up with the one before it), each container as a strip.
    fn level(&mut self, members: &[usize], depth: usize) {
        let mut run: Vec<usize> = Vec::new();
        for b in self.blocks(members, depth) {
            match b {
                Block::One(v) => run.push(v),
                Block::Group(id, m) => {
                    self.run(&mut run);
                    self.group(id, &m, depth);
                }
            }
        }
        self.run(&mut run);
    }

    fn run(&mut self, run: &mut Vec<usize>) {
        let mut vs = std::mem::take(run);
        vs.sort_by_key(|&v| self.g.layer[v]);
        for v in vs {
            self.put(v);
        }
    }

    /// A container: a header, its members one level down, a frame across the layers they sit in.
    fn group(&mut self, id: String, members: &[usize], depth: usize) {
        let layers = members.iter().map(|&v| self.g.layer[v]);
        let (lo, hi) = (layers.clone().min().unwrap_or(0), layers.max().unwrap_or(0));
        let top = self.floor[lo..=hi].iter().copied().max().unwrap_or(TOP);
        for f in &mut self.floor[lo..=hi] {
            *f = top + GROUP_HEAD;
        }
        self.level(members, depth + 1);
        let inner = self.floor[lo..=hi].iter().copied().max().unwrap_or(top);
        let bottom = inner - self.gap + self.group_pad;
        for f in &mut self.floor[lo..=hi] {
            *f = bottom + self.gap;
        }
        self.spans.push(Span {
            group: id,
            lo,
            hi,
            top,
            bottom,
            depth,
        });
    }
}

fn mean(values: &[i64]) -> Option<i64> {
    let count = i64::try_from(values.len()).ok().filter(|&c| c > 0)?;
    Some(values.iter().sum::<i64>() / count)
}

/// Everything the arrangement keeps fixed while it tries orders.
struct Ctx<'a, 'm> {
    input: &'a Input<'a, 'm>,
    g: Graph,
    /// Box templates (rect at the origin, height final), by vertex.
    boxes: Vec<PlacedNode>,
    /// Vertex heights (0 for a track).
    h: Vec<i32>,
    live: Vec<&'m Edge>,
    /// The label of each line (empty when said before for the same target).
    labels: Vec<String>,
    gap: i32,
    /// Room kept on each side of a gutter for the container frames.
    pad: i32,
    /// How far a container frame reaches around its boxes (the theme's group padding).
    group_pad: i32,
}

impl Ctx<'_, '_> {
    /// Height kept above the boxes for the side lanes of the back lines.
    fn side_room(&self) -> i32 {
        let lanes = n(self.g.links.iter().filter(|l| l.side).count());
        if lanes == 0 {
            0
        } else {
            SIDE_STEP * lanes + SIDE_ROOM
        }
    }

    /// The lane of each side line: the one over the most layers is the highest, so nested lines never cross.
    fn side_lanes(&self) -> BTreeMap<usize, i32> {
        let mut side: Vec<(usize, usize)> = self
            .g
            .links
            .iter()
            .enumerate()
            .filter(|(_, l)| l.side)
            .map(|(i, l)| (self.g.layer[l.chain[1]] - self.g.layer[l.chain[0]], i))
            .collect();
        side.sort_by_key(|&(span, i)| (std::cmp::Reverse(span), i));
        side.into_iter()
            .enumerate()
            .map(|(k, (_, i))| (i, TOP + SIDE_ROOM / 2 + SIDE_STEP * n(k)))
            .collect()
    }

    fn stack(&self, keys: &[Key]) -> Heights {
        let mut s = Stacker {
            g: &self.g,
            h: &self.h,
            keys,
            gap: self.gap,
            group_pad: self.group_pad,
            floor: vec![TOP + self.side_room(); self.g.layers],
            y: vec![None; self.g.count()],
            spans: Vec::new(),
        };
        let all: Vec<usize> = (0..self.g.count()).collect();
        s.level(&all, 0);
        let bottom = s.floor.iter().copied().max().unwrap_or(TOP);
        let at = Heights {
            y: s.y.into_iter().map(|y| y.unwrap_or(TOP)).collect(),
            spans: s.spans,
            bottom,
            channels: Vec::new(),
        };
        if self.g.rows() > 1 {
            self.in_rows(at)
        } else {
            at
        }
    }

    /// Move the rows under each other, with a channel between two for the lines that go over the break. A container
    /// that spans rows is cut into one span per row it has a box in.
    fn in_rows(&self, mut at: Heights) -> Heights {
        let g = &self.g;
        let crossing = g.crossing();
        let mut spans: Vec<Span> = Vec::new();
        let mut channels = Vec::new();
        let mut cursor = TOP;
        for row in 0..g.rows() {
            let (from, to) = (row * g.per, row * g.per + (g.per - 1));
            let members: Vec<usize> = (0..g.count())
                .filter(|&v| g.row(g.layer[v]) == row)
                .collect();
            let mut pieces: Vec<Span> = at
                .spans
                .iter()
                .filter(|s| {
                    members.iter().any(|&v| {
                        g.is_box(v)
                            && (s.lo..=s.hi).contains(&g.layer[v])
                            && g.groups[v].contains(&s.group)
                    })
                })
                .map(|s| Span {
                    group: s.group.clone(),
                    lo: s.lo.max(from),
                    hi: s.hi.min(to),
                    top: s.top,
                    bottom: s.bottom,
                    depth: s.depth,
                })
                .collect();
            let top = members
                .iter()
                .map(|&v| at.y[v])
                .chain(pieces.iter().map(|s| s.top))
                .min()
                .unwrap_or(TOP);
            let low = members
                .iter()
                .map(|&v| at.y[v] + self.h[v])
                .chain(pieces.iter().map(|s| s.bottom))
                .max()
                .unwrap_or(top);
            let shift = cursor - top;
            for &v in &members {
                at.y[v] += shift;
            }
            for s in &mut pieces {
                s.top += shift;
                s.bottom += shift;
            }
            spans.append(&mut pieces);
            cursor = low + shift;
            if let Some(&lines) = crossing.get(row) {
                channels.push(cursor);
                cursor += CHANNEL_PAD * 2 + CHANNEL_STEP * n(lines);
            }
        }
        Heights {
            y: at.y,
            spans,
            bottom: cursor + self.gap,
            channels,
        }
    }

    /// The first keys: file order, a track next to its line's first box.
    fn file_keys(&self) -> Vec<Key> {
        let mut keys: Vec<Key> = (0..self.g.items.len())
            .map(|v| (i64::try_from(v).unwrap_or(i64::MAX), 0))
            .collect();
        keys.resize(self.g.count(), (0, 1));
        for l in &self.g.links {
            for &t in &l.chain[1..l.chain.len() - 1] {
                keys[t] = (keys[l.chain[0]].0, 1);
            }
        }
        keys
    }

    /// The keys after moving layer `layer` towards its neighbours before (`forward`) or after.
    fn swept(&self, at: &Heights, layer: usize, forward: bool) -> Vec<Key> {
        let centre = |v: usize| i64::from(at.y[v] + self.h[v] / 2);
        (0..self.g.count())
            .map(|v| {
                let own = centre(v);
                let near = if forward {
                    &self.g.prev[v]
                } else {
                    &self.g.next[v]
                };
                let towards: Vec<i64> = near.iter().map(|&u| centre(u)).collect();
                match mean(&towards) {
                    Some(m) if self.g.layer[v] == layer => (m, own),
                    _ => (own, own),
                }
            })
            .collect()
    }

    /// The barycentre sweeps: the keys with the fewest crossings seen.
    fn search(&self) -> Vec<Key> {
        let mut keys = self.file_keys();
        let mut best_keys = keys.clone();
        let mut best = self.score(&keys);
        let layers = self.g.layers;
        for _ in 0..SWEEPS {
            if best == 0 {
                break;
            }
            let order = (1..layers)
                .map(|l| (l, true))
                .chain((0..layers.saturating_sub(1)).rev().map(|l| (l, false)));
            for (layer, forward) in order {
                let at = self.stack(&keys);
                keys = self.swept(&at, layer, forward);
                let s = self.score(&keys);
                if s < best {
                    best = s;
                    best_keys.clone_from(&keys);
                }
            }
        }
        best_keys
    }

    fn score(&self, keys: &[Key]) -> usize {
        let at = self.stack(keys);
        let sheet = self.sheet(&at);
        let rects = sheet.rects(self, &at);
        let routed = self.route(&sheet, &rects, &[]);
        cross::count(&routed.trunks, &routed.edges)
    }
}

/// The x of every layer and the bounds of every gutter.
struct Sheet {
    x: Vec<i32>,
    /// Where the label zone of each gutter starts.
    label_x: Vec<i32>,
    /// Where the lane zone of each gutter starts and ends.
    lanes: Vec<(i32, i32)>,
    width: i32,
    /// The top of the channel under each row but the last.
    channels: Vec<i32>,
}

impl Sheet {
    /// Every vertex's rectangle (a track is a flat one across its layer).
    fn rects(&self, ctx: &Ctx<'_, '_>, at: &Heights) -> Vec<Rect> {
        (0..ctx.g.count())
            .map(|v| Rect {
                x: self.x[ctx.g.layer[v]],
                y: at.y[v],
                w: LAYER_W,
                h: ctx.h[v],
            })
            .collect()
    }
}

/// The y where each line leaves its first vertex and enters its last one: the ports of a side are spread over the
/// box in the order of the other ends, so the lines do not cross at the box.
fn ports(g: &Graph, rects: &[Rect]) -> Vec<(i32, i32)> {
    let mut out = vec![(0, 0); g.links.len()];
    for v in 0..g.items.len() {
        let r = rects[v];
        let side = |pick: &dyn Fn(&Link) -> Option<usize>| -> Vec<(i32, usize)> {
            let mut ls: Vec<(i32, usize)> = g
                .links
                .iter()
                .enumerate()
                .filter_map(|(i, l)| pick(l).map(|o| (rects[o].y + rects[o].h / 2, i)))
                .collect();
            ls.sort_unstable();
            ls
        };
        let port = |k: usize, m: usize| r.y + r.h * (2 * n(k) + 1) / (2 * n(m).max(1));
        let right = side(&|l| (l.chain[0] == v).then(|| l.chain[1]));
        for (k, &(_, i)) in right.iter().enumerate() {
            out[i].0 = port(k, right.len());
        }
        let left = side(&|l| (l.chain.last() == Some(&v)).then(|| l.chain[l.chain.len() - 2]));
        for (k, &(_, i)) in left.iter().enumerate() {
            out[i].1 = port(k, left.len());
        }
    }
    out
}

/// The y of a line at every vertex of its chain.
fn chain_ys(l: &Link, port: (i32, i32), rects: &[Rect]) -> Vec<i32> {
    let last = l.chain.len() - 1;
    l.chain
        .iter()
        .enumerate()
        .map(|(i, &v)| match i {
            0 => port.0,
            _ if i == last => port.1,
            _ => rects[v].y,
        })
        .collect()
}

/// The order of the lanes of one gutter, left to right, for the bends `(y_in, y_out)`: the sorted start that
/// crosses least, then neighbouring swaps while one helps.
fn lane_order(bends: &[(i32, i32)]) -> Vec<usize> {
    let inside = |y: i32, (a, b): (i32, i32)| a.min(b) < y && y < a.max(b);
    // Crossings when bend `a` takes a lane left of bend `b`: b's run in passes a's lane, a's run out passes b's lane;
    // a's run out lying on b's run in counts double.
    let cost = |a: (i32, i32), b: (i32, i32)| {
        usize::from(inside(b.0, a)) + usize::from(inside(a.1, b)) + 2 * usize::from(a.1 == b.0)
    };
    let total = |ord: &[usize]| -> usize {
        let mut sum = 0;
        for (i, &a) in ord.iter().enumerate() {
            for &b in &ord[i + 1..] {
                sum += cost(bends[a], bends[b]);
            }
        }
        sum
    };
    let starts: [&dyn Fn(usize) -> (i64, usize); 4] = [
        &|i| (i64::from(bends[i].0), i),
        &|i| (-i64::from(bends[i].0), i),
        &|i| (i64::from(bends[i].1), i),
        &|i| (-i64::from(bends[i].1), i),
    ];
    let mut ord: Vec<usize> = (0..bends.len()).collect();
    let mut best = total(&ord);
    for key in starts {
        let mut cand: Vec<usize> = (0..bends.len()).collect();
        cand.sort_by_key(|&i| key(i));
        let c = total(&cand);
        if c < best {
            (ord, best) = (cand, c);
        }
    }
    for _ in 0..LANE_PASSES {
        let mut better = false;
        for i in 1..ord.len() {
            let (a, b) = (bends[ord[i - 1]], bends[ord[i]]);
            if cost(b, a) < cost(a, b) {
                ord.swap(i - 1, i);
                better = true;
            }
        }
        if !better {
            break;
        }
    }
    ord
}

/// Drop repeated points and the middle of three on one line.
fn simplify(pts: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    let mut out: Vec<(i32, i32)> = Vec::new();
    for p in pts {
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out.as_slice()
            && ((a.0 == b.0 && b.0 == p.0) || (a.1 == b.1 && b.1 == p.1))
        {
            out.pop();
        }
        out.push(p);
    }
    out
}

/// A line changing height in a gutter: `(link, step, y_in, y_out)`.
type Bend = (usize, usize, i32, i32);

/// The routed lines.
struct Routed {
    trunks: Vec<Trunk>,
    edges: Vec<PlacedEdge>,
}

impl Ctx<'_, '_> {
    /// The bends of every gutter: `(link, step, y_in, y_out)` for each step of a line whose height changes there.
    fn bends(&self, rects: &[Rect]) -> (Vec<(i32, i32)>, Vec<Vec<Bend>>) {
        let port = ports(&self.g, rects);
        let mut per: Vec<Vec<Bend>> = vec![Vec::new(); self.g.layers.saturating_sub(1)];
        for (i, l) in self.g.links.iter().enumerate().filter(|(_, l)| !l.side) {
            let ys = chain_ys(l, port[i], rects);
            for (k, w) in ys.windows(2).enumerate() {
                if w[0] != w[1]
                    && !self.g.is_break(self.g.layer[l.chain[k]])
                    && let Some(gutter) = per.get_mut(self.g.layer[l.chain[k]])
                {
                    gutter.push((i, k, w[0], w[1]));
                }
            }
        }
        (port, per)
    }

    /// The layers' x: each gutter as wide as its labels and lanes need.
    fn sheet(&self, at: &Heights) -> Sheet {
        let flat: Vec<Rect> = (0..self.g.count())
            .map(|v| Rect {
                x: 0,
                y: at.y[v],
                w: LAYER_W,
                h: self.h[v],
            })
            .collect();
        let (_, bends) = self.bends(&flat);
        let gutters = self.g.layers.saturating_sub(1);
        let mut label_w = vec![0; gutters];
        for (i, l) in self.g.links.iter().enumerate().filter(|(_, l)| !l.side) {
            if !self.labels[i].is_empty()
                && !self.g.is_break(self.g.layer[l.chain[0]])
                && let Some(w) = label_w.get_mut(self.g.layer[l.chain[0]])
            {
                *w = (*w).max(metrics::width(&self.labels[i], 11, false) + 12);
            }
        }
        // Room on both sides for the lanes of the lines that go over a row break.
        let turns = self.g.crossing().into_iter().max().unwrap_or(0);
        let x0 = MARGIN.max(self.pad + 10) + LANE * n(turns);
        let mut sheet = Sheet {
            x: vec![x0],
            label_x: Vec::new(),
            lanes: Vec::new(),
            width: 0,
            channels: at.channels.clone(),
        };
        for g in 0..gutters {
            let left = sheet.x[g] + LAYER_W;
            if self.g.is_break(g) {
                sheet.label_x.push(x0);
                sheet.lanes.push((left, left));
                sheet.x.push(x0);
                continue;
            }
            let labels = if label_w[g] > 0 {
                LABEL_IN + label_w[g] + 8
            } else {
                0
            };
            let zone = 16 + LANE * n(bends[g].len());
            let w = (2 * self.pad + labels + zone).max(MIN_GUTTER);
            sheet.label_x.push(left + self.pad + LABEL_IN);
            let lane_from = left + self.pad + labels;
            sheet.lanes.push((lane_from, left + w - self.pad));
            sheet.x.push(left + w);
        }
        let right = sheet.x.iter().max().copied().unwrap_or(x0) + LAYER_W + x0;
        let title = metrics::width(&self.input.model.title, 22, true) + 60;
        let narrowest = if self.g.rows() > 1 {
            MIN_WRAPPED_W
        } else {
            MIN_W
        };
        sheet.width = right.max(narrowest).max(title);
        sheet
    }

    /// The turn of every step over a row break: `(x of the lane on the right, y in the channel, x of the lane on the
    /// left)` by (link, step). The line that leaves highest takes the outer lane on the right and the lowest track.
    fn turns(
        &self,
        sheet: &Sheet,
        port: &[(i32, i32)],
        rects: &[Rect],
    ) -> BTreeMap<(usize, usize), (i32, i32, i32)> {
        let mut per: Vec<Vec<(i32, i32, usize, usize)>> = vec![Vec::new(); sheet.channels.len()];
        for (i, l) in self.g.links.iter().enumerate() {
            let ys = chain_ys(l, port[i], rects);
            for (k, w) in ys.windows(2).enumerate() {
                let layer = self.g.layer[l.chain[k]];
                if self.g.is_break(layer)
                    && let Some(list) = per.get_mut(self.g.row(layer))
                {
                    list.push((w[0], w[1], i, k));
                }
            }
        }
        let left = sheet.x.first().copied().unwrap_or(MARGIN);
        let mut out = BTreeMap::new();
        for (row, mut list) in per.into_iter().enumerate() {
            list.sort_unstable();
            let end = (row + 1) * self.g.per - 1;
            let right = sheet.x.get(end).copied().unwrap_or(left) + LAYER_W;
            let count = n(list.len());
            for (j, (_, _, i, k)) in list.into_iter().enumerate() {
                let outer = count - 1 - n(j);
                out.insert(
                    (i, k),
                    (
                        right + self.pad + 8 + LANE * outer,
                        sheet.channels[row] + CHANNEL_PAD + CHANNEL_STEP * outer + CHANNEL_STEP / 2,
                        left - self.pad - 8 - LANE * n(j),
                    ),
                );
            }
        }
        out
    }

    /// Route every line over the given rectangles (boxes possibly moved by `pos:`).
    fn route(&self, sheet: &Sheet, rects: &[Rect], frames: &[PlacedGroup]) -> Routed {
        let (port, bends) = self.bends(rects);
        // The lane x of every bend, by (link, step).
        let mut lane_x: BTreeMap<(usize, usize), i32> = BTreeMap::new();
        for (g, list) in bends.iter().enumerate() {
            let ys: Vec<(i32, i32)> = list.iter().map(|b| (b.2, b.3)).collect();
            let (from, to) = sheet.lanes[g];
            let k = n(list.len());
            let step = if k > 1 {
                ((to - from - 16) / (k - 1)).clamp(2, LANE)
            } else {
                LANE
            };
            for (j, &b) in lane_order(&ys).iter().enumerate() {
                lane_x.insert((list[b].0, list[b].1), from + 8 + step * n(j));
            }
        }
        let turns = self.turns(sheet, &port, rects);
        let side = self.side_lanes();
        let mut lines: Vec<Vec<(i32, i32)>> = Vec::new();
        for (i, l) in self.g.links.iter().enumerate() {
            let ys = chain_ys(l, port[i], rects);
            let first = rects[l.chain[0]];
            let mut pts = vec![(first.x + first.w, ys[0])];
            let last = l.chain.len() - 1;
            if let Some(&y) = side.get(&i) {
                // Out of the lower box, up to its lane over the picture, along it and down into the higher box.
                let to = rects[l.chain[1]];
                pts.extend([
                    (first.x + first.w + self.pad / 2, ys[0]),
                    (first.x + first.w + self.pad / 2, y),
                    (to.x - self.pad / 2, y),
                    (to.x - self.pad / 2, ys[1]),
                    (to.x - 2, ys[1]),
                ]);
            } else {
                for k in 0..last {
                    let (ya, yb) = (ys[k], ys[k + 1]);
                    if let Some(&(right, ym, left)) = turns.get(&(i, k)) {
                        pts.extend([(right, ya), (right, ym), (left, ym), (left, yb)]);
                    } else if let Some(&x) = lane_x.get(&(i, k)) {
                        pts.extend([(x, ya), (x, yb)]);
                    }
                    let r = rects[l.chain[k + 1]];
                    if k + 1 == last {
                        pts.push((r.x - 2, yb));
                    } else {
                        pts.extend([(r.x, yb), (r.x + r.w, yb)]);
                    }
                }
            }
            let mut pts = simplify(pts);
            if l.back {
                pts.reverse();
                if let Some(p) = pts.first_mut() {
                    p.0 += 2;
                }
                if let Some(p) = pts.last_mut() {
                    p.0 += 2;
                }
            }
            lines.push(pts);
        }
        Routed {
            trunks: self.trunks(rects, &lines),
            edges: self.edges(sheet, &port, rects, lines, frames),
        }
    }

    /// One trunk per source; each branch carries its whole line.
    fn trunks(&self, rects: &[Rect], lines: &[Vec<(i32, i32)>]) -> Vec<Trunk> {
        let mut trunks: Vec<Trunk> = Vec::new();
        for (mark, src) in self.input.sources.iter().enumerate() {
            let Some(v) = self.g.items.iter().position(|i| i.id == src.id) else {
                continue;
            };
            let branches: Vec<Branch> = self
                .g
                .links
                .iter()
                .zip(lines)
                .filter(|(l, _)| matches!(l.what, What::Trunk(s) if s == mark))
                .filter_map(|(l, pts)| {
                    let &(x_end, y) = pts.last()?;
                    Some(Branch {
                        y,
                        x_end,
                        id: self.g.items[l.target].id.clone(),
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

    /// The flow lines, each label level on the run out of its first box.
    fn edges(
        &self,
        sheet: &Sheet,
        port: &[(i32, i32)],
        rects: &[Rect],
        mut lines: Vec<Vec<(i32, i32)>>,
        frames: &[PlacedGroup],
    ) -> Vec<PlacedEdge> {
        for (l, points) in self.g.links.iter().zip(&mut lines) {
            if let What::Edge(e) = l.what
                && let Some(e) = self.live.get(e)
            {
                end_at_frames(points, e, frames);
            }
        }
        let all_lines = lines.clone();
        let mut edges: Vec<PlacedEdge> = Vec::new();
        for ((i, l), points) in self.g.links.iter().enumerate().zip(lines) {
            let What::Edge(e) = l.what else {
                continue;
            };
            let Some(e) = self.live.get(e) else {
                continue;
            };
            let label = self.labels[i].clone();
            let w = metrics::width(&label, 11, false) + 12;
            let gutter = self.g.layer[l.chain[0]];
            let x = sheet.label_x.get(gutter).map_or(0, |x| x + w / 2);
            edges.push(PlacedEdge {
                from: e.from.clone(),
                to: e.to.clone(),
                label,
                description: e.description.clone(),
                covered: e.covered,
                style: e.style,
                width: e.width,
                arrow: e.arrow,
                from_card: String::new(),
                to_card: String::new(),
                color: line_color(self.input.model, e),
                points,
                joints: Vec::new(),
                label_at: (x, port[i].0 + 4),
                back: l.back,
                same: false,
                label_turn: LabelTurn::Flat,
                mark: None,
                merged: 0,
                kind: String::new(),
            });
        }
        let boxes: Vec<Rect> = rects.iter().copied().filter(|r| r.h > 0).collect();
        centre_labels(&mut edges, &boxes, &all_lines);
        edges
    }
}

/// Cut `points` (a line from its start to its end) where it first enters `frame` from outside; a line that starts
/// inside the frame is left alone.
fn enter_frame(points: &mut Vec<(i32, i32)>, frame: Rect) {
    let inside = |p: (i32, i32)| {
        p.0 > frame.x && p.0 < frame.x + frame.w && p.1 > frame.y && p.1 < frame.y + frame.h
    };
    let Some(i) = (1..points.len()).find(|&i| inside(points[i]) && !inside(points[i - 1])) else {
        return;
    };
    let (a, b) = (points[i - 1], points[i]);
    let cut = if a.0 == b.0 {
        (
            a.0,
            if a.1 < b.1 {
                frame.y
            } else {
                frame.y + frame.h
            },
        )
    } else {
        (
            if a.0 < b.0 {
                frame.x
            } else {
                frame.x + frame.w
            },
            a.1,
        )
    };
    points.truncate(i);
    points.push(cut);
}

/// A line whose end names a frame (`to_frame`, `from_frame`) stops at that frame's border; the box only placed it.
fn end_at_frames(points: &mut Vec<(i32, i32)>, edge: &Edge, frames: &[PlacedGroup]) {
    let rect_of = |id: &Option<String>| {
        let id = id.as_deref()?;
        frames.iter().find(|f| f.id == id).map(|f| f.rect)
    };
    if let Some(r) = rect_of(&edge.to_frame) {
        enter_frame(points, r);
    }
    if let Some(r) = rect_of(&edge.from_frame) {
        points.reverse();
        enter_frame(points, r);
        points.reverse();
    }
}

/// The pill of a label centred on the point `(x, y)` of its line (as `svg.rs` draws it: 16 px tall, the line through
/// its middle).
fn pill(x: i32, y: i32, w: i32) -> Rect {
    Rect {
        x: x - w / 2,
        y: y - 8,
        w,
        h: 16,
    }
}

const fn rects_meet(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// Move each label to the middle of the longest straight run of its line that holds it, so it does not sit cramped
/// at the start. Runs are tried longest first and positions from the middle outwards; a place counts when the pill
/// stays off every box and every other label and inside the run (with room for the dot and the arrowhead). The first
/// place no line crosses wins, else the one with the fewest lines under it, else the label stays where it was.
fn centre_labels(edges: &mut [PlacedEdge], boxes: &[Rect], lines: &[Vec<(i32, i32)>]) {
    const END_ROOM: i32 = 16;
    const STEP: i32 = 6;
    for i in 0..edges.len() {
        if edges[i].label.is_empty() {
            continue;
        }
        let w = metrics::width(&edges[i].label, 11, false) + 12;
        let mut runs: Vec<(i32, i32, i32)> = edges[i]
            .points
            .windows(2)
            .filter(|p| p[0].1 == p[1].1)
            .map(|p| (p[0].0.min(p[1].0), p[0].0.max(p[1].0), p[0].1))
            .filter(|&(lo, hi, _)| hi - lo >= w + 2 * END_ROOM)
            .collect();
        runs.sort_by_key(|&(lo, hi, _)| std::cmp::Reverse(hi - lo));
        let others: Vec<Rect> = edges
            .iter()
            .enumerate()
            .filter(|(j, e)| *j != i && !e.label.is_empty())
            .map(|(_, e)| {
                let (lx, ly) = e.label_at;
                pill(lx, ly - 4, metrics::width(&e.label, 11, false) + 12)
            })
            .collect();
        let mut best: Option<(usize, i32, i32)> = None;
        'runs: for (lo, hi, y) in runs {
            let (first, last) = (lo + END_ROOM + w / 2, hi - END_ROOM - w / 2);
            let mid = i32::midpoint(lo, hi);
            let mut offsets = vec![0];
            for k in 1..=(hi - lo) / STEP {
                offsets.extend([k * STEP, -k * STEP]);
            }
            for d in offsets {
                let x = mid + d;
                if x < first || x > last {
                    continue;
                }
                let r = pill(x, y, w);
                if boxes.iter().chain(&others).any(|&o| rects_meet(r, o)) {
                    continue;
                }
                let under = lines
                    .iter()
                    .flat_map(|l| l.windows(2))
                    .filter(|p| {
                        let (x0, x1) = (p[0].0.min(p[1].0), p[0].0.max(p[1].0));
                        let (y0, y1) = (p[0].1.min(p[1].1), p[0].1.max(p[1].1));
                        // Pieces along the run itself do not count; a piece that crosses or touches the pill does.
                        !(y0 == y && y1 == y)
                            && x1 >= r.x
                            && x0 <= r.x + r.w
                            && y1 >= r.y
                            && y0 <= r.y + r.h
                    })
                    .count();
                if under == 0 {
                    best = Some((0, x, y));
                    break 'runs;
                }
                if best.is_none_or(|(least, ..)| under < least) {
                    best = Some((under, x, y));
                }
            }
        }
        if let Some((_, x, y)) = best {
            edges[i].label_at = (x, y + 4);
        }
    }
}

/// The frames of the containers over the placed layers.
fn frames(model: &Model, theme: GroupTheme, sheet: &Sheet, spans: Vec<Span>) -> Vec<PlacedGroup> {
    let groups = &model.groups;
    spans
        .into_iter()
        .filter_map(|s| {
            let g = groups.iter().find(|g| g.id == s.group)?;
            let inset = group_pad(model, theme) * (1 + n(levels_below(groups, &g.id, 0)));
            let x = sheet.x[s.lo] - inset;
            Some(PlacedGroup {
                id: s.group,
                label: g.label.clone(),
                icon: g.icon.clone().or_else(|| Some("📁".to_owned())),
                color: g.color.clone(),
                rect: Rect {
                    x,
                    y: s.top,
                    w: sheet.x[s.hi] + LAYER_W + inset - x,
                    h: s.bottom - s.top,
                },
                parent: g.parent.clone(),
                depth: s.depth,
            })
        })
        .collect()
}

/// Every box at the origin, tall enough for its ports, and the height of every vertex (0 for a track).
fn box_templates(g: &Graph, min_h: i32) -> (Vec<PlacedNode>, Vec<i32>) {
    let mut boxes: Vec<PlacedNode> = g
        .items
        .iter()
        .map(|item| place_box(item, 0, 0, LAYER_W, min_h))
        .collect();
    let mut h = vec![0; g.count()];
    for (v, b) in boxes.iter_mut().enumerate() {
        let outs = g.links.iter().filter(|l| l.chain[0] == v).count();
        let ins = g
            .links
            .iter()
            .filter(|l| l.chain.last() == Some(&v))
            .count();
        b.rect.h = b.rect.h.max(OUT_STEP * n(outs)).max(IN_STEP * n(ins) + 8);
        h[v] = b.rect.h;
    }
    (boxes, h)
}

/// Lay the model out in layers, left to right.
pub(super) fn layout(input: Input<'_, '_>, spacing: Spacing) -> Placed {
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
    let g = graph(&input, items, &live);
    let mut said: Vec<(&str, &str)> = Vec::new();
    let labels: Vec<String> = g
        .links
        .iter()
        .map(|l| match l.what {
            What::Edge(i) => live
                .get(i)
                .map_or_else(String::new, |e| first_label(&mut said, e)),
            What::Trunk(_) => String::new(),
        })
        .collect();
    let (boxes, h) = box_templates(&g, spacing.min_h);
    let pad = model
        .groups
        .iter()
        .map(|g| group_pad(model, spacing.groups) * (1 + n(levels_below(&model.groups, &g.id, 0))))
        .max()
        .unwrap_or(0)
        + 6;
    let ctx = Ctx {
        input: &input,
        g,
        boxes,
        h,
        live,
        labels,
        gap: box_gap(model, spacing.groups, spacing.gap),
        pad,
        group_pad: group_pad(model, spacing.groups),
    };
    let keys = ctx.search();
    let at = ctx.stack(&keys);
    let sheet = ctx.sheet(&at);
    let mut rects = sheet.rects(&ctx, &at);
    let mut nodes: Vec<PlacedNode> = ctx
        .boxes
        .iter()
        .zip(&rects)
        .map(|(b, r)| {
            let mut b = b.clone();
            b.rect = *r;
            b
        })
        .collect();
    let mut groups = frames(model, spacing.groups, &sheet, at.spans);
    let outcome = nudge::apply(model, &mut nodes, &mut groups);
    let (mut width, mut bottom) = (sheet.width, at.bottom);
    if outcome.moved {
        for (r, b) in rects.iter_mut().zip(&nodes) {
            *r = b.rect;
        }
        let all = || {
            nodes
                .iter()
                .map(|p| p.rect)
                .chain(groups.iter().map(|f| f.rect))
        };
        width = width.max(all().map(|r| r.x + r.w).max().unwrap_or(0) + MARGIN);
        bottom = bottom.max(all().map(|r| r.y + r.h).max().unwrap_or(0) + spacing.gap);
    }
    let routed = ctx.route(&sheet, &rects, &groups);
    Placed {
        width,
        bottom,
        nodes,
        groups,
        trunks: routed.trunks,
        edges: routed.edges,
        col_x: Vec::new(),
        col_heads: Vec::new(),
        col_y: Vec::new(),
        warnings: outcome.warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(origin: usize, target: usize) -> Link {
        Link {
            origin,
            target,
            what: What::Edge(0),
            back: false,
            side: false,
            chain: Vec::new(),
        }
    }

    #[test]
    fn a_cycle_loses_the_line_that_closes_it() {
        let mut links = vec![link(0, 1), link(1, 2), link(2, 0)];
        mark_back(3, &mut links);
        let back: Vec<bool> = links.iter().map(|l| l.back).collect();
        assert_eq!(back, vec![false, false, true]);
        assert_eq!(ranks(3, &links), vec![0, 1, 2]);
    }

    #[test]
    fn the_layer_is_the_longest_path() {
        let links = vec![link(0, 1), link(1, 2), link(0, 2), link(3, 2)];
        assert_eq!(ranks(4, &links), vec![0, 1, 2, 0]);
    }

    #[test]
    fn overlapping_bends_take_lanes_that_do_not_cross() {
        // Two lines going down that overlap: the one starting lower takes the left lane.
        let ord = lane_order(&[(10, 100), (50, 150)]);
        assert_eq!(ord, vec![1, 0]);
    }

    #[test]
    fn simplify_drops_points_on_a_straight_run() {
        let pts = simplify(vec![(0, 0), (5, 0), (5, 0), (9, 0), (9, 4)]);
        assert_eq!(pts, vec![(0, 0), (9, 0), (9, 4)]);
    }
}
