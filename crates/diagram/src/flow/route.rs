//! Arrow routing in layout space: the tracks in the gaps between rows, the forward arrows, the ports of composite
//! boxes, the loop-back lanes at the sides, the note links, and the labels along them.
//!
//! The rows and slots come from the ordering and the horizontal passes; the routes made here are turned into drawn
//! space afterwards.

use std::collections::BTreeMap;

use super::drawn::to_drawn;
use super::seat::{CHEVRON, STUB};
use super::{
    FlowChart, FlowEdge, Graph, Item, LABEL_WRAP, LANE, LAYER_GAP, LINE, Label, LabelHolder, Line,
    PortGroup, PortOffsets, Scene, Shape, TRACK, count, label_place, plain, pull_guards,
    spread_labels, widest, wrap,
};

/// How far outside a diamond's side corner a branch runs down.
const OUT: i32 = 14;

/// How a diamond's branch leaves it, when not from below.
#[derive(Clone, Copy)]
enum Exit {
    /// By the side corner at this x, straight across to above its target.
    Across(i32),
    /// By the side corner at the first x, out to the second, then down beside the diamond.
    Around(i32, i32),
}

/// One level with its slots placed across the layers: what the routing steps read.
pub(super) struct Grid<'a> {
    pub(super) chart: &'a FlowChart,
    pub(super) g: &'a Graph,
    pub(super) sideways: bool,
    pub(super) items: &'a [Item],
    pub(super) order: &'a [Vec<usize>],
    /// The layer of each member.
    pub(super) layer: &'a [usize],
    pub(super) children: &'a [Vec<usize>],
    /// The ends of each edge of `g`, and whether it is a loop-back edge.
    pub(super) pairs: &'a [(usize, usize)],
    pub(super) back: &'a [bool],
    pub(super) chains: &'a [Option<Vec<usize>>],
    pub(super) chain_edge: &'a [usize],
    pub(super) port_off: &'a PortOffsets,
}

impl Grid<'_> {
    /// A box's port toward `toward`: its centre, or for a bar the nearest point along it.
    fn port(&self, i: usize, toward: i32) -> i32 {
        let it = &self.items[i];
        if it.real.is_some_and(|v| self.g.shapes[v] == Shape::Bar) {
            toward.clamp(it.x - it.w / 2 + 6, it.x + it.w / 2 - 6)
        } else {
            it.x
        }
    }

    /// The ports of an arrow from slot `a` to slot `b`.
    fn ports(&self, a: usize, b: usize) -> (i32, i32) {
        let ax = self.port(a, self.items[b].x);
        (ax, self.port(b, ax))
    }

    /// Where the arrow from box `a` to slot `to` leaves it, off its centre: a box with several arrows gives each
    /// its own point on the side of its target, so no two of them share a stretch. Diamonds leave by their corners
    /// and bars along their length.
    fn exit_offset(&self, a: usize, to: usize) -> i32 {
        let item = &self.items[a];
        let boxed = matches!(
            self.shape_of(item),
            Shape::Step | Shape::State | Shape::Terminal
        );
        if item.real.is_none() || !boxed {
            return 0;
        }
        let side = |c: usize| (self.items[c].x - item.x).signum();
        let mine = side(to);
        let mut beside: Vec<(i32, usize)> = self.children[a]
            .iter()
            .filter(|&&c| side(c) == mine)
            .map(|&c| ((self.items[c].x - item.x).abs(), c))
            .collect();
        beside.sort_unstable();
        beside.dedup();
        let alone = self.children[a].iter().all(|&c| c == to);
        if mine == 0 || alone {
            return 0;
        }
        let rank = beside.iter().position(|&(_, c)| c == to).unwrap_or(0);
        let step = ((item.w / 2 - 6) / count(beside.len())).clamp(0, 14);
        mine * step * count(rank + 1)
    }

    /// Where a loop that leaves box `a` from below starts, off its centre: on the side of its lane, beyond the
    /// points the arrows going on use, so the two are apart from their start.
    fn loop_offset(&self, a: usize, side: i32) -> i32 {
        let item = &self.items[a];
        let boxed = matches!(
            self.shape_of(item),
            Shape::Step | Shape::State | Shape::Terminal
        );
        let onward: Vec<i32> = self.children[a]
            .iter()
            .map(|&c| self.exit_offset(a, c) * side)
            .collect();
        let Some(&far) = onward.iter().max() else {
            return 0;
        };
        if item.real.is_none() || !boxed {
            return 0;
        }
        side * (far.max(0) + 12).min(item.w / 2 - 6).max(0)
    }

    /// The offset of a composite's port for an edge, if the edge runs on inside it.
    fn port_at(&self, i: usize, ce: usize, enters: bool) -> Option<i32> {
        self.port_off
            .get(&(self.items[i].real?, ce, enters))
            .copied()
    }

    /// The ports of piece `s` of chain `k`: a chain that leaves or enters a composite does so at that edge's port.
    fn chain_ports(&self, k: usize, s: usize, chain: &[usize]) -> (i32, i32) {
        let (a, b) = (chain[s], chain[s + 1]);
        let (mut ax, mut bx) = self.ports(a, b);
        let ce = self.chain_edge[k];
        if s == 0 {
            match (self.port_at(a, ce, false), self.side_exit(a, b)) {
                (Some(o), _) => ax = self.items[a].x + o,
                (None, Some(Exit::Around(_, lane))) => ax = lane,
                (None, _) => ax += self.exit_offset(a, b),
            }
        }
        if let Some(o) = self.port_at(b, ce, true).filter(|_| s + 2 == chain.len()) {
            bx = self.items[b].x + o;
        }
        (ax, bx)
    }

    /// The shape of a slot; a dummy counts as a step.
    fn shape_of(&self, item: &Item) -> Shape {
        item.real.map_or(Shape::Step, |v| self.g.shapes[v])
    }

    /// Whether a box of the layer of `from` stands between the two x.
    fn in_the_way(&self, from: usize, a: i32, b: i32) -> bool {
        let layer = self.items[from].layer;
        self.items.iter().enumerate().any(|(i, o)| {
            o.real.is_some()
                && o.layer == layer
                && i != from
                && o.x + o.w / 2 > a.min(b)
                && o.x - o.w / 2 < a.max(b)
        })
    }

    /// The x where an arrow from box `from` straight to slot `to` lands: a composite takes it at its port.
    fn landing(&self, from: usize, to: usize) -> i32 {
        let port = self
            .chains
            .iter()
            .enumerate()
            .find(|(_, c)| c.as_ref().is_some_and(|c| c[..] == [from, to]))
            .and_then(|(k, _)| self.port_at(to, self.chain_edge[k], true));
        match port {
            Some(o) => self.items[to].x + o,
            None => self.port(to, self.items[from].x),
        }
    }

    /// The side corner a diamond's branch to a slot well off to one side leaves by, to run straight across to above its
    /// target, unless a box of the same layer is in the way. Of two branches toward one side only the farther one does.
    pub(super) fn across(&self, from: usize, to: usize) -> Option<i32> {
        let items = self.items;
        let item = &items[from];
        // Where the arrow lands: a wide bar may take it right under the diamond, far from the bar's centre.
        let target_x = self.landing(from, to);
        let half = item.w / 2;
        if !self.shape_of(item).diamond() || (target_x - item.x).abs() <= half + 4 {
            return None;
        }
        let dir = (target_x - item.x).signum();
        let farther = self.children[from]
            .iter()
            .any(|&c| c != to && dir * items[c].x > dir * items[to].x);
        let cx = item.x + half * dir;
        (!farther && !self.in_the_way(from, cx, target_x)).then_some(cx)
    }

    /// How a diamond's branch (from `from` to the next slot `to`) leaves it; `None` is from below. No two branches leave
    /// one point while a corner is free: of those that would all leave from below, the one most nearly under the diamond
    /// does, and the others take the free side corners and run down just outside it.
    fn side_exit(&self, from: usize, to: usize) -> Option<Exit> {
        if let Some(cx) = self.across(from, to) {
            return Some(Exit::Across(cx));
        }
        let item = &self.items[from];
        if !self.shape_of(item).diamond() {
            return None;
        }
        let mut taken: Vec<i32> = Vec::new();
        let mut below: Vec<usize> = Vec::new();
        for &c in &self.children[from] {
            match self.across(from, c) {
                Some(cx) => taken.push((cx - item.x).signum()),
                None if !below.contains(&c) => below.push(c),
                None => {}
            }
        }
        below.sort_by_key(|&c| ((self.items[c].x - item.x).abs(), self.items[c].x));
        for &c in below.iter().skip(1) {
            let want = if self.items[c].x < item.x { -1 } else { 1 };
            let free = [want, -want].into_iter().find(|&s| {
                let cx = item.x + item.w / 2 * s;
                !taken.contains(&s) && !self.in_the_way(from, cx, cx + s * OUT)
            });
            let Some(s) = free else { continue };
            if c == to {
                let cx = item.x + item.w / 2 * s;
                return Some(Exit::Around(cx, cx + s * OUT));
            }
            taken.push(s);
        }
        None
    }

    /// Whether an arrow going on from diamond `a` leaves by its side corner on side `s`.
    fn corner_taken(&self, a: usize, s: i32) -> bool {
        self.children[a].iter().any(|&c| {
            self.side_exit(a, c).is_some_and(|exit| {
                let (Exit::Across(cx) | Exit::Around(cx, _)) = exit;
                (cx - self.items[a].x).signum() == s
            })
        })
    }

    /// Whether edge `k` is one branch of a fan: it leaves a diamond, or a box with three arrows or more.
    fn fan(&self, k: usize) -> bool {
        let from = self.g.edges[k].0;
        self.shape_of(&self.items[from]).diamond()
            || self.g.edges.iter().filter(|x| x.0 == from).count() >= 3
    }

    /// The side a loop-back lane from box `a` runs on: right (1) or left (-1) where the box is the outermost of its
    /// layer, 0 for a box in the middle. A note is a neighbour: a lane on its side would be drawn through it.
    fn side_of(&self, a: usize) -> i32 {
        if self.outermost_on(a, 1) {
            1
        } else if self.outermost_on(a, -1) {
            -1
        } else {
            0
        }
    }

    /// A box or note of the target's row on side `s`: a loop entering the target from there would have to go over it.
    fn blocked(&self, target: usize, s: i32) -> bool {
        let items = self.items;
        self.order[self.layer[target]]
            .iter()
            .any(|&v| v != target && s * items[v].x > s * items[target].x)
    }

    /// Whether box `a` is the outermost of its row on side `s`, notes counted.
    fn outermost_on(&self, a: usize, s: i32) -> bool {
        let row = &self.order[self.layer[a]];
        let end = if s > 0 { row.last() } else { row.first() };
        end == Some(&a)
    }

    /// The outer side of member `v`'s box on side `s`.
    fn edge_of(&self, v: usize, s: i32) -> i32 {
        self.items[v].x + s * self.items[v].w / 2
    }
}

/// One horizontal piece of an arrow in the gap below layer `gap`, from `x1` to `x2`.
struct Piece {
    gap: usize,
    x1: i32,
    x2: i32,
    /// Where its arrow starts in this gap.
    from: i32,
    chain: usize,
    step: usize,
    src: usize,
    dst: usize,
}

/// Whether `p` may join its bus on a track: it lies on no arrow from another point there. Two arrows that meet at the
/// port of one target may touch.
fn clear_of_others(held: &[&Piece], p: &Piece) -> bool {
    held.iter()
        .filter(|q| (q.src, q.from) != (p.src, p.from))
        .all(|q| {
            q.x2 < p.x1 - 6 || p.x2 < q.x1 - 6 || (q.dst == p.dst && (q.x2 == p.x1 || p.x2 == q.x1))
        })
}

/// The track of each horizontal piece, by (chain, step).
type TrackOf = BTreeMap<(usize, usize), usize>;

/// Channels: the horizontal pieces between two layers, spread over tracks so none lie on each other. Returns the
/// track of each piece and the number of tracks in each gap.
pub(super) fn channels(grid: &Grid<'_>) -> (TrackOf, Vec<usize>) {
    let items = grid.items;
    let mut pieces: Vec<Piece> = Vec::new();
    for (k, chain) in grid.chains.iter().enumerate() {
        let Some(chain) = chain else { continue };
        for (s, w) in chain.windows(2).enumerate() {
            let a = &items[w[0]];
            if s == 0 && matches!(grid.side_exit(w[0], w[1]), Some(Exit::Across(_))) {
                continue;
            }
            let (ax, bx) = grid.chain_ports(k, s, chain);
            if ax != bx {
                pieces.push(Piece {
                    gap: a.layer,
                    x1: ax.min(bx),
                    x2: ax.max(bx),
                    from: ax,
                    chain: k,
                    step: s,
                    src: w[0],
                    dst: w[1],
                });
            }
        }
    }
    let mut track_of: TrackOf = BTreeMap::new();
    let mut tracks_in_gap = vec![0_usize; grid.order.len()];
    for (g, tracks) in tracks_in_gap.iter_mut().enumerate() {
        let mut mine: Vec<&Piece> = pieces.iter().filter(|p| p.gap == g).collect();
        // Of the arrows one box sends to the right from its own points, the farthest turns first (the upper track),
        // so they do not cross each other; those to the left come out in that order by themselves.
        mine.sort_by_key(|p| {
            let centre = items[p.src].x;
            if p.from > centre {
                (centre, -p.x2)
            } else {
                (p.x1, p.x2)
            }
        });
        // Arrows leaving one point share a track (a bus); others only when they do not touch. Two arrows that meet
        // exactly at the port of one target (one comes from each side) join there on one track, not 10 px apart.
        let mut ends: Vec<(i32, usize, usize, i32)> = Vec::new();
        let mut on_track: Vec<Vec<&Piece>> = Vec::new();
        for p in mine {
            let t = ends
                .iter()
                .zip(&on_track)
                .position(|(&(e, src, dst, from), held)| {
                    ((src, from) == (p.src, p.from) && clear_of_others(held, p))
                        || e < p.x1 - 6
                        || (dst == p.dst && e == p.x1)
                })
                .unwrap_or_else(|| {
                    ends.push((i32::MIN, p.src, p.dst, p.from));
                    on_track.push(Vec::new());
                    ends.len() - 1
                });
            ends[t] = (ends[t].0.max(p.x2), p.src, p.dst, p.from);
            on_track[t].push(p);
            track_of.insert((p.chain, p.step), t);
        }
        *tracks = ends.len();
    }
    (track_of, tracks_in_gap)
}

/// Per loop-back edge: the side its lane runs on, and whether it leaves from below (a box in the middle of its row,
/// or a box with a neighbour on the lane's side). When the target is boxed in on that side and free on the other,
/// the lane runs on the free side, so the loop never goes over a neighbour of its target. A loop-back arrow whose box
/// has a neighbour on its right would cross it: it leaves from below, on one more track.
pub(super) fn loop_plan(grid: &Grid<'_>) -> Vec<(i32, bool)> {
    let mut plan: Vec<(i32, bool)> = grid
        .pairs
        .iter()
        .enumerate()
        .map(|(k, &(a, b))| {
            if !grid.back[k] {
                return (1, false);
            }
            let base = grid.side_of(a);
            let side = if base == 0 { 1 } else { base };
            let (side, below) = if grid.blocked(b, side) && !grid.blocked(b, -side) {
                (-side, !grid.outermost_on(a, -side))
            } else {
                (side, base == 0)
            };
            // A diamond's side corner that an arrow going on uses is not the loop's too: the other corner, else below.
            if below || !grid.corner_taken(a, side) {
                (side, below)
            } else if !grid.corner_taken(a, -side) && grid.outermost_on(a, -side) {
                (-side, false)
            } else {
                (side, true)
            }
        })
        .collect();
    // A loop that leaves a composite leaves it where its inner part meets the frame: from below.
    for (k, &(a, _, ce)) in grid.g.edges.iter().enumerate() {
        if grid.back[k] && grid.port_at(a, ce, false).is_some() {
            plan[k].1 = true;
        }
    }
    plan
}

/// The track of a loop that leaves from below, by (layer it leaves, target, side).
type BellyTracks = BTreeMap<(usize, usize, i32), usize>;

/// A gap that loops leave from below gets one more track for each lane they run to, so loops to different targets
/// do not share a line.
pub(super) fn belly_tracks(
    grid: &Grid<'_>,
    plan: &[(i32, bool)],
    tracks_in_gap: &mut [usize],
) -> BellyTracks {
    let mut out = BellyTracks::new();
    for (k, &(a, b)) in grid.pairs.iter().enumerate() {
        if grid.back[k] && plan[k].1 {
            let gap = grid.layer[a];
            out.entry((gap, b, plan[k].0)).or_insert_with(|| {
                tracks_in_gap[gap] += 1;
                tracks_in_gap[gap] - 1
            });
        }
    }
    out
}

/// An edge's label, wrapped to `width`.
pub(super) fn label_lines(e: &FlowEdge, width: i32) -> Vec<String> {
    wrap(&plain(&e.label), width)
}

/// Labels: the room each gap needs for the ones that sit on a short vertical stub (first), and for the ones beside
/// the drop of a fan branch (second).
pub(super) fn label_room(grid: &Grid<'_>) -> (Vec<i32>, Vec<i32>) {
    let depth = grid.order.len();
    let mut stub_room = vec![0; depth];
    let mut drop_room = vec![0; depth];
    for (k, &(_, _, ce)) in grid.g.edges.iter().enumerate() {
        let (Some(chain), e) = (&grid.chains[k], &grid.chart.edges[ce]) else {
            continue;
        };
        if e.label.is_empty() {
            continue;
        }
        let a = &grid.items[chain[0]];
        if !matches!(grid.side_exit(chain[0], chain[1]), Some(Exit::Across(_))) {
            let lines = label_lines(e, LABEL_WRAP);
            let seat = CHEVRON + 2 * STUB;
            let room = if grid.sideways {
                widest(&lines) + 8 + seat
            } else {
                count(lines.len()) * LINE + seat
            };
            stub_room[a.layer] = stub_room[a.layer].max(room);
            // A fan branch whose track is too short for its text puts the label beside the drop that follows: the
            // gap grows until that drop holds the text, which stays level: its height down the page, its width when
            // the chart is turned.
            if grid.fan(k) {
                let lines = label_lines(e, 90);
                let text = if grid.sideways {
                    widest(&lines) + 14
                } else {
                    count(lines.len()) * LINE + 10
                };
                drop_room[a.layer] = drop_room[a.layer].max(text - (LAYER_GAP - 12));
            }
        }
    }
    (stub_room, drop_room)
}

/// The rows of one level along the layers (layout y) and the tracks in the gaps between them.
pub(super) struct Rows {
    pub(super) layer_top: Vec<i32>,
    pub(super) layer_h: Vec<i32>,
    gap_top: Vec<i32>,
    stub_room: Vec<i32>,
    /// The length of the level along the layers.
    pub(super) total: i32,
    track_of: TrackOf,
    tracks_in_gap: Vec<usize>,
}

impl Rows {
    /// y positions of the layers.
    pub(super) fn new(
        items: &[Item],
        track_of: TrackOf,
        tracks_in_gap: Vec<usize>,
        stub_room: Vec<i32>,
        drop_room: &[i32],
    ) -> Self {
        let depth = tracks_in_gap.len();
        let mut layer_top = vec![0; depth];
        let mut layer_h = vec![0; depth];
        for it in items {
            layer_h[it.layer] = layer_h[it.layer].max(it.h);
        }
        let mut gap_top = vec![0; depth];
        let mut y = 0;
        for l in 0..depth {
            layer_top[l] = y;
            y += layer_h[l];
            gap_top[l] = y;
            let tracks = count(tracks_in_gap[l]);
            y += LAYER_GAP + stub_room[l] + tracks * TRACK + drop_room[l].max(0);
        }
        Self {
            layer_top,
            layer_h,
            gap_top,
            stub_room,
            total: y,
            track_of,
            tracks_in_gap,
        }
    }

    /// The y of track `t` in the gap below layer `g`.
    fn track_y(&self, g: usize, t: usize) -> i32 {
        self.gap_top[g] + self.stub_room[g] + 12 + count(t) * TRACK
    }

    /// The middle of layer `l`.
    pub(super) fn centre(&self, l: usize) -> i32 {
        self.layer_top[l] + self.layer_h[l] / 2
    }
}

/// Routes and labels of one level in layout space (x across the layer, y along the layers), as the routing steps add
/// them.
#[derive(Default)]
pub(super) struct Routed {
    pub(super) routes: Vec<(Line, Vec<(i32, i32)>)>,
    pub(super) route_edge: Vec<Option<usize>>,
    holders: Vec<LabelHolder>,
    /// Labels; true = on a vertical piece.
    pub(super) labels: Vec<Label>,
    pub(super) label_edge: Vec<usize>,
    pub(super) headless: Vec<usize>,
    pub(super) port_routes: Vec<(usize, bool, usize)>,
}

/// The longest piece of `pts` that holds no label yet, as (index, length).
fn longest_free(pts: &[(i32, i32)], held: &[LabelHolder]) -> Option<(usize, i32)> {
    (0..pts.len().saturating_sub(1))
        .filter(|&i| !held.iter().any(|h| h.0 == (pts[i], pts[i + 1])))
        .map(|i| {
            (
                i,
                (pts[i].0 - pts[i + 1].0).abs() + (pts[i].1 - pts[i + 1].1).abs(),
            )
        })
        .max_by_key(|&(_, l)| l)
}

/// The label of `e` in the middle of piece `at` of `pts`, wrapped to fit the piece.
fn label_at(e: &FlowEdge, pts: &[(i32, i32)], at: usize) -> Label {
    let (p, q) = (pts[at], pts[at + 1]);
    let vertical = p.0 == q.0;
    let width = if vertical {
        LABEL_WRAP
    } else {
        ((p.0 - q.0).abs() - 8).clamp(60, 150)
    };
    (
        (p.0 + q.0) / 2,
        (p.1 + q.1) / 2,
        vertical,
        label_lines(e, width),
    )
}

/// The line an edge is drawn with.
pub(super) const fn line_of(e: &FlowEdge) -> Line {
    if e.dashed { Line::Dashed } else { Line::Arrow }
}

/// The points of chain `k`, in layout space.
fn chain_points(grid: &Grid<'_>, rows: &Rows, k: usize, chain: &[usize]) -> Vec<(i32, i32)> {
    let (items, layer_top, layer_h) = (grid.items, &rows.layer_top, &rows.layer_h);
    let mut pts: Vec<(i32, i32)> = Vec::new();
    for (s, w) in chain.windows(2).enumerate() {
        let (a, b) = (&items[w[0]], &items[w[1]]);
        let (ax, bx) = grid.chain_ports(k, s, chain);
        let top_b = layer_top[b.layer];
        let bottom_a = layer_top[a.layer] + layer_h[a.layer];
        let centre_a = layer_top[a.layer] + layer_h[a.layer] / 2;
        let exit = if s == 0 {
            grid.side_exit(w[0], w[1])
        } else {
            None
        };
        if let Some(Exit::Across(cx)) = exit {
            pts.push((cx, centre_a));
            pts.push((bx, centre_a));
        } else {
            if let Some(Exit::Around(cx, lane)) = exit {
                pts.push((cx, centre_a));
                pts.push((lane, centre_a));
            } else if s == 0 {
                pts.push((ax, bottom_a - (layer_h[a.layer] - a.h) / 2));
            } else {
                pts.push((ax, layer_top[a.layer]));
                pts.push((ax, bottom_a));
            }
            if let Some(&tr) = rows.track_of.get(&(k, s)) {
                let ty = rows.track_y(a.layer, tr);
                pts.push((ax, ty));
                pts.push((bx, ty));
            }
        }
        if w[1] == chain[chain.len() - 1] {
            pts.push((bx, top_b + (layer_h[b.layer] - b.h) / 2));
        }
    }
    pts
}

/// Routes of forward edges.
pub(super) fn route_forward(grid: &Grid<'_>, rows: &Rows, out: &mut Routed) {
    for (k, &(_, _, ce)) in grid.g.edges.iter().enumerate() {
        let Some(chain) = &grid.chains[k] else {
            continue;
        };
        let pts = chain_points(grid, rows, k, chain);
        if grid.port_at(chain[chain.len() - 1], ce, true).is_some() {
            out.headless.push(out.routes.len());
        }
        let e = &grid.chart.edges[ce];
        if !e.label.is_empty() && pts.len() >= 2 {
            forward_label(grid, rows, k, &pts, out);
        }
        out.routes.push((line_of(e), pts));
        out.route_edge.push(Some(ce));
    }
}

/// The label of forward edge `k` on route `pts`. It goes on the first piece. Where a piece is shared (a bus) the label
/// goes to the route that has no roomy piece of its own: a later route with one of at least 70 units moves there, else
/// the earlier holder does.
fn forward_label(grid: &Grid<'_>, rows: &Rows, k: usize, pts: &[(i32, i32)], out: &mut Routed) {
    let (from, _, ce) = grid.g.edges[k];
    let first = &grid.items[from];
    let e = &grid.chart.edges[ce];
    let holders = &mut out.holders;
    // A side exit that is shorter than its label would put the text on the box it leaves: the next piece holds it.
    let short_exit = pts.len() >= 3
        && pts[0].1 == pts[1].1
        && (pts[0].0 - pts[1].0).abs() - 8 < widest(&label_lines(e, 60));
    let mut at = usize::from(short_exit);
    if let Some(h) = holders
        .iter()
        .position(|(piece, ..)| *piece == (pts[0], pts[1]))
    {
        let own = longest_free(pts, holders);
        if own.is_some_and(|(_, l)| l >= 70) {
            at = own.map_or(0, |(i, _)| i);
        } else {
            let (_, li, old, ei) = holders[h].clone();
            if let Some((i, _)) = longest_free(&old, holders) {
                out.labels[li] = label_at(&grid.chart.edges[ei], &old, i);
                holders[h] = ((old[i], old[i + 1]), li, old, ei);
            }
        }
    }
    holders.push(((pts[at], pts[at + 1]), out.labels.len(), pts.to_vec(), ce));
    let mut label = label_at(e, pts, at);
    // A decision's branch that leaves from below and turns on a track: the label goes on the track, just
    // outside the stub, on its own side, so two branches never share a label spot.
    if at == 0
        && grid.fan(k)
        && pts.len() >= 3
        && pts[0].0 == pts[1].0
        && pts[1].1 == pts[2].1
        && pts[2].0 != pts[1].0
    {
        let lines = label_lines(e, 90);
        let dir = (pts[2].0 - pts[1].0).signum();
        let w = widest(&lines);
        if (pts[2].0 - pts[1].0).abs() >= w + 26 {
            label = (pts[1].0 + dir * (w / 2 + 14), pts[1].1, false, lines);
            let last = holders.len() - 1;
            holders[last].0 = (pts[1], pts[2]);
        } else if pts.len() >= 4 && pts[2].0 == pts[3].0 && pts[3].1 - pts[2].1 >= 26 {
            // The track is too short for the text: it goes beside the drop that follows.
            label = label_at(e, pts, 2);
            let last = holders.len() - 1;
            holders[last].0 = (pts[2], pts[3]);
        }
    }
    // A branch that drops straight onto its target keeps the label where a stub's would be, above the tracks
    // other lines run along in that gap.
    if at == 0 && label.2 && !rows.track_of.contains_key(&(k, 0)) {
        label.1 = (pts[0].1 + rows.track_y(first.layer, 0)) / 2;
    }
    out.labels.push(label);
    out.label_edge.push(ce);
}

/// The inner parts of the arrows that cross this frame: no label (the outer part holds it); a part that leaves
/// has no head (the outer part ends at the target).
pub(super) fn route_ports(
    grid: &Grid<'_>,
    rows: &Rows,
    port_groups: &[PortGroup],
    out: &mut Routed,
) {
    for (pi, (_, enters, ces)) in port_groups.iter().enumerate() {
        let (enters, ce) = (*enters, ces[0]);
        let k = grid.g.edges.len() + pi;
        let Some(chain) = &grid.chains[k] else {
            continue;
        };
        let pts = chain_points(grid, rows, k, chain);
        let last = chain[chain.len() - 1];
        if !enters || grid.port_at(last, ce, true).is_some() {
            out.headless.push(out.routes.len());
        }
        for &c in ces {
            out.port_routes.push((c, enters, out.routes.len()));
        }
        out.routes.push((line_of(&grid.chart.edges[ce]), pts));
        out.route_edge.push(Some(ce));
    }
}

/// A loop-back lane: one per target and side, outside everything in the rows it spans.
struct Lane {
    target: usize,
    side: i32,
    top: i32,
    bottom: i32,
    /// (box, chart edge, leaves from below) of each loop that runs in it.
    sources: Vec<(usize, usize, bool)>,
}

/// Loop-back lanes, top to bottom, each with its track on its side.
fn loop_lanes(grid: &Grid<'_>, rows: &Rows, plan: &[(i32, bool)]) -> Vec<(Lane, usize)> {
    let centre = |v: usize| rows.centre(grid.layer[v]);
    let mut lanes: Vec<Lane> = Vec::new();
    for (k, &(a, b, ce)) in grid.g.edges.iter().enumerate() {
        if !grid.back[k] {
            continue;
        }
        let (side, from_below) = plan[k];
        match lanes.iter_mut().find(|l| l.target == b && l.side == side) {
            Some(l) => {
                l.bottom = l.bottom.max(centre(a));
                l.sources.push((a, ce, from_below));
            }
            None => lanes.push(Lane {
                target: b,
                side,
                top: centre(b),
                bottom: centre(a),
                sources: vec![(a, ce, from_below)],
            }),
        }
    }
    lanes.sort_by_key(|l| (l.top, l.bottom));
    let mut lane_ends: [Vec<i32>; 2] = [Vec::new(), Vec::new()];
    let mut tracked = Vec::with_capacity(lanes.len());
    for l in lanes {
        let ends = &mut lane_ends[usize::from(l.side > 0)];
        let tr = ends.iter().position(|&e| e < l.top - 4).unwrap_or_else(|| {
            ends.push(i32::MIN);
            ends.len() - 1
        });
        ends[tr] = l.bottom;
        tracked.push((l, tr));
    }
    tracked
}

/// Loop-back lanes: one per target and side, outside everything in the rows it spans.
pub(super) fn route_loops(
    grid: &Grid<'_>,
    rows: &Rows,
    plan: &[(i32, bool)],
    belly: &BellyTracks,
    out: &mut Routed,
) {
    for (l, tr) in loop_lanes(grid, rows, plan) {
        let lane_x = lane_x(grid, rows, &l, tr);
        for &(a, ce, below) in &l.sources {
            let ya = rows.centre(grid.layer[a]);
            let mut pts = if below {
                let gap = grid.layer[a];
                let last = rows.tracks_in_gap[gap].saturating_sub(1);
                let track = belly.get(&(gap, l.target, l.side)).copied();
                let gy = rows.track_y(gap, track.unwrap_or(last));
                let off = grid.port_at(a, ce, false);
                let ax = grid.items[a].x + off.unwrap_or_else(|| grid.loop_offset(a, l.side));
                vec![(ax, ya + grid.items[a].h / 2), (ax, gy), (lane_x, gy)]
            } else {
                vec![(grid.edge_of(a, l.side), ya), (lane_x, ya)]
            };
            if loop_entry(grid, rows, &l, lane_x, ce, &mut pts) {
                out.headless.push(out.routes.len());
            }
            let e = &grid.chart.edges[ce];
            if !e.label.is_empty() {
                loop_label(e, ce, &pts, ya, out);
            }
            out.routes.push((line_of(e), pts));
            out.route_edge.push(Some(ce));
        }
    }
}

/// The x of lane `l` on track `tr`. The lane clears every box in the rows it spans. The label lies on the piece that
/// leaves its box: that piece is long enough to hold it, measured from the box it leaves, not from the outermost box.
fn lane_x(grid: &Grid<'_>, rows: &Rows, l: &Lane, tr: usize) -> i32 {
    let s = l.side;
    let centre = |v: usize| rows.centre(grid.layer[v]);
    let outermost = (0..grid.g.members.len())
        .filter(|&v| {
            centre(v) >= l.top - rows.layer_h[grid.layer[v]] / 2
                && centre(v) <= l.bottom + rows.layer_h[grid.layer[v]] / 2
        })
        .map(|v| grid.edge_of(v, s))
        .fold(None, |acc: Option<i32>, e| {
            Some(acc.map_or(e, |a| if s > 0 { a.max(e) } else { a.min(e) }))
        })
        .unwrap_or(0);
    l.sources
        .iter()
        .filter(|&&(_, ce, below)| !below && !grid.chart.edges[ce].label.is_empty())
        .map(|&(a, ce, _)| {
            grid.edge_of(a, s) + s * (widest(&label_lines(&grid.chart.edges[ce], 150)) + 16)
        })
        .chain(std::iter::once(outermost + s * 26))
        .map(|x| x + s * count(tr) * LANE)
        .fold(
            outermost,
            |acc, x| if s > 0 { acc.max(x) } else { acc.min(x) },
        )
}

/// The end of a loop of lane `l` with chart edge `ce`, added to `pts`: it enters its target on the upper outer side,
/// apart from the corner a branch may leave by. Returns whether the route has no head (it runs on inside a composite).
fn loop_entry(
    grid: &Grid<'_>,
    rows: &Rows,
    l: &Lane,
    lane_x: i32,
    ce: usize,
    pts: &mut Vec<(i32, i32)>,
) -> bool {
    let s = l.side;
    let tv = &grid.items[l.target];
    let target_layer = grid.layer[l.target];
    let enter_x = tv.x
        + s * match grid.g.shapes[l.target] {
            Shape::Decision | Shape::Merge => tv.w / 4,
            Shape::Initial => tv.w / 3,
            // The small ring of a nameless end; a named one is a pill, entered like any box.
            Shape::Final if tv.w == tv.h => tv.w / 3,
            _ => tv.w / 2,
        };
    let enter_y = l.top - tv.h / 4;
    if let Some(o) = grid.port_at(l.target, ce, true) {
        // Into a composite: over its row and down onto the frame, where the inner part goes on.
        let over = rows.layer_top[target_layer] - 10;
        let x = tv.x + o;
        pts.push((lane_x, over));
        pts.push((x, over));
        pts.push((
            x,
            rows.layer_top[target_layer] + (rows.layer_h[target_layer] - tv.h) / 2,
        ));
        return true;
    }
    if grid.blocked(l.target, s) {
        // A box stands between the target and the lane: the loop goes over it and drops onto the target.
        let over = rows.layer_top[target_layer] - 10;
        let (drop, drop_x) = match grid.g.shapes[l.target] {
            Shape::Decision | Shape::Merge => (enter_y, enter_x),
            // A box's top, inside its rounded corner: a head on the corner reads as pointing beside the box.
            other => (
                rows.layer_top[target_layer] + (rows.layer_h[target_layer] - tv.h) / 2,
                if other == Shape::Initial || (other == Shape::Final && tv.w == tv.h) {
                    enter_x
                } else {
                    tv.x + s * (tv.w / 2 - 16).max(0)
                },
            ),
        };
        pts.push((lane_x, over));
        pts.push((drop_x, over));
        pts.push((drop_x, drop));
    } else {
        pts.push((lane_x, enter_y));
        pts.push((enter_x, enter_y));
    }
    false
}

/// The label of a loop on the piece that leaves its box (at height `ya`). It joins the others in `spread_labels`,
/// so two loops leaving one row do not print their labels on top of each other.
fn loop_label(e: &FlowEdge, ce: usize, pts: &[(i32, i32)], ya: i32, out: &mut Routed) {
    let (p, q) = (pts[0], pts[1]);
    let vertical = p.0 == q.0;
    let width = if vertical {
        LABEL_WRAP
    } else {
        ((p.0 - q.0).abs() + 30).clamp(60, 150)
    };
    let lines = label_lines(e, width);
    let mid = if vertical {
        ((p.0 + q.0) / 2, (p.1 + q.1) / 2)
    } else {
        ((p.0 + q.0) / 2, ya)
    };
    out.holders
        .push(((p, q), out.labels.len(), pts.to_vec(), ce));
    out.labels.push((mid.0, mid.1, vertical, lines));
    out.label_edge.push(ce);
}

/// Notes: a dotted line from the note's side to the box it explains.
pub(super) fn route_notes(grid: &Grid<'_>, rows: &Rows, out: &mut Routed) {
    let items = grid.items;
    for (v, a) in grid.g.anchor.iter().enumerate() {
        if let Some(u) = *a {
            let cy = rows.centre(grid.layer[v]);
            out.routes.push((
                Line::Note,
                vec![
                    (items[v].x + items[v].w / 2, cy),
                    (items[u].x - items[u].w / 2, cy),
                ],
            ));
            out.route_edge.push(None);
        }
    }
}

/// Top to bottom, a label on a long horizontal piece slides along it, off any other line that would run through the
/// text; then, in every direction, the labels spread apart from each other, the lines and the boxes.
pub(super) fn slide_labels(grid: &Grid<'_>, rows: &Rows, out: &mut Routed) {
    // The slide judges rectangles in layout space, which is the picture only top to bottom.
    let level = grid.chart.direction == super::Direction::Tb;
    for &(piece, li, ..) in &out.holders {
        let (p, q) = piece;
        if !level || p.1 != q.1 || out.labels[li].2 {
            continue;
        }
        let (lo, hi) = (p.0.min(q.0), p.0.max(q.0));
        let hit = |x: i32| {
            let r = label_place(x, p.1, false, &out.labels[li].3).3;
            out.routes.iter().any(|(_, pts)| {
                pts.windows(2).any(|w| {
                    if w[0].1 == w[1].1 {
                        r[1] - 1 < w[0].1
                            && w[0].1 < r[3] + 1
                            && w[0].0.min(w[1].0) < r[2] + 1
                            && r[0] - 1 < w[0].0.max(w[1].0)
                    } else {
                        r[0] - 1 < w[0].0
                            && w[0].0 < r[2] + 1
                            && w[0].1.min(w[1].1) < r[3] + 1
                            && r[1] - 1 < w[0].1.max(w[1].1)
                    }
                })
            })
        };
        for f in [50, 35, 65, 20, 80] {
            let x = lo + (hi - lo) * f / 100;
            if !hit(x) {
                out.labels[li].0 = x;
                break;
            }
        }
    }
    let boxes: Vec<[i32; 4]> = grid
        .items
        .iter()
        .filter(|it| it.real.is_some())
        .map(|it| {
            let top = rows.layer_top[it.layer] + (rows.layer_h[it.layer] - it.h) / 2;
            [it.x - it.w / 2, top, it.x + it.w / 2, top + it.h]
        })
        .collect();
    let to_drawn = |p| to_drawn(grid.chart.direction, rows.total, p);
    let scene = Scene::new(&out.routes, &boxes, &to_drawn, grid.sideways);
    spread_labels(&out.holders, &mut out.labels, &scene);
    pull_guards(&out.holders, &mut out.labels, &scene, &|edge| {
        let from = &grid.chart.edges[edge].from;
        grid.chart
            .nodes
            .iter()
            .any(|n| n.id == *from && n.shape == super::Shape::Decision)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(x1: i32, x2: i32, from: i32, src: usize, dst: usize) -> Piece {
        Piece {
            gap: 0,
            x1,
            x2,
            from,
            chain: 0,
            step: 0,
            src,
            dst,
        }
    }

    #[test]
    fn a_shared_port_does_not_join_a_track_over_another_arrow() {
        let (mine, other) = (piece(100, 200, 100, 1, 5), piece(0, 60, 0, 2, 6));
        let left = piece(20, 100, 100, 1, 7);
        assert!(!clear_of_others(&[&other, &mine], &left));
        assert!(clear_of_others(&[&mine], &left), "its own bus");
        let far = piece(300, 400, 300, 3, 8);
        assert!(clear_of_others(&[&far, &mine], &left));
    }
}
