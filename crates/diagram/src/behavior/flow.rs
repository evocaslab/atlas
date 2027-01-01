//! Flowchart and state diagram: layered layout (longest-path ranks, barycentre ordering, straightened columns) and SVG.
//!
//! Work happens in an abstract frame: `r` runs along the ranks (down for `TB`, right for `LR`), `c` across them.
//! The picture is turned into x/y only when it is written.

use crate::svg::BORDER_STRONG;
use std::collections::BTreeMap;

use super::{
    Behavior, BehaviorKind, Direction, HEADING_H, INK, LINE, MARGIN, Shape, lines, n, text_block,
    text_box, text_w, wrap,
};
use crate::svg::esc;

/// Which side of a node an arrow touches.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// A real node or a dummy that carries a long arrow through a rank.
struct Vtx {
    real: Option<usize>,
    /// Extent across the ranks, and along them.
    c_ext: i32,
    r_ext: i32,
    /// Free room kept on the right for a self-loop.
    pad: i32,
    layer: usize,
    /// A diamond: arrows may leave or enter by its side corners, on a stem outward.
    corners: bool,
}

/// One arrow routed from its source to its target.
struct Route {
    edge: usize,
    /// Vertices from source to target, dummies between.
    path: Vec<usize>,
}

/// A piece of an arrow: straight, or a step across between two ranks (`gap` is the lower layer of the pair).
struct Leg {
    a: (i32, i32),
    b: (i32, i32),
    gap: Option<usize>,
}

const DUMMY_C: i32 = 8;
const GAP_REAL: i32 = 30;
const GAP_DUMMY: i32 = 22;
const SIDE_CLEAR: i32 = 14;
/// Between two diamonds: room for the two stems that face each other, and some between them.
const GAP_CORNERS: i32 = 2 * (SIDE_CLEAR + 4) + 4;
const DOT: i32 = 22;

struct Sized {
    w: i32,
    h: i32,
    lines: Vec<String>,
}

fn size_node(shape: Shape, label: &str) -> Sized {
    let max = if shape == Shape::Decision { 22 } else { 30 };
    let ls = lines(label, max);
    let (tw, th) = text_box(&ls);
    let (w, h) = match shape {
        Shape::Start | Shape::End => (DOT, DOT),
        Shape::Decision => ((tw * 17 / 10 + 30).max(96), (th * 26 / 10 + 14).max(56)),
        Shape::Terminal => ((tw + 44).max(84), (th + 18).max(36)),
        Shape::Process | Shape::State => ((tw + 28).max(64), (th + 18).max(36)),
    };
    Sized { w, h, lines: ls }
}

/// The room along the ranks one self-loop of several takes: its label's extent there, and at least the loop itself.
fn loop_slot(label: (i32, i32), lr: bool) -> i32 {
    (if lr { label.0 } else { label.1 }).max(14) + 6
}

/// Grow a node with several self-loops so they stack along its side.
fn fit_loops(sized: &mut [Sized], loops: &[(usize, usize)], elabel_box: &[(i32, i32)], lr: bool) {
    for (a, node) in sized.iter_mut().enumerate() {
        let mine = loops.iter().filter(|l| l.0 == a);
        if mine.clone().count() < 2 {
            continue;
        }
        let room = mine.map(|&(_, k)| loop_slot(elabel_box[k], lr)).sum();
        if lr {
            node.w = node.w.max(room);
        } else {
            node.h = node.h.max(room);
        }
    }
}

/// One self-loop in the abstract frame: its edge, its four points and its place along the ranks.
struct SelfLoop {
    edge: usize,
    points: [(i32, i32); 4],
    at: i32,
}

/// Where every self-loop runs: one node's loops stack along its side, each with its own path and label spot.
fn self_loops(
    lay: &Lay<'_>,
    shapes: &[Shape],
    elabel_box: &[(i32, i32)],
    loops: &[(usize, usize)],
) -> Vec<SelfLoop> {
    let mut used: BTreeMap<usize, i32> = BTreeMap::new();
    let mut out = Vec::new();
    for &(a, k) in loops {
        let (c, r) = lay.center(a);
        let (half, deep) = (lay.vtx[a].c_ext / 2, (lay.vtx[a].r_ext / 2).max(1));
        let mine = loops.iter().filter(|l| l.0 == a);
        let at = if mine.clone().count() < 2 {
            r
        } else {
            let total: i32 = mine.map(|&(_, e)| loop_slot(elabel_box[e], lay.lr)).sum();
            let slot = loop_slot(elabel_box[k], lay.lr);
            let before = used.entry(a).or_insert(0);
            let at = r - total / 2 + *before + slot / 2;
            *before += slot;
            at
        };
        // A diamond's side slopes in toward its point: the loop starts and ends on it.
        let side = |along: i32| {
            if shapes[a] == Shape::Decision {
                c + half * (deep - (along - r).abs()).max(0) / deep
            } else {
                c + half
            }
        };
        let reach = c + half + 22;
        out.push(SelfLoop {
            edge: k,
            points: [
                (side(at - 7), at - 7),
                (reach, at - 7),
                (reach, at + 7),
                (side(at + 7), at + 7),
            ],
            at,
        });
    }
    out
}

/// Edges to reverse so the rest has no cycle: the ones that close a path in a depth-first walk.
fn back_edges(count: usize, plain: &[(usize, usize, usize)]) -> Vec<bool> {
    let mut out_of: Vec<Vec<(usize, usize)>> = vec![Vec::new(); count];
    let mut indeg = vec![0_usize; count];
    for (k, &(a, b, _)) in plain.iter().enumerate() {
        out_of[a].push((b, k));
        indeg[b] += 1;
    }
    let mut state = vec![0_u8; count];
    let mut back = vec![false; plain.len()];
    let order: Vec<usize> = (0..count)
        .filter(|&v| indeg[v] == 0)
        .chain((0..count).filter(|&v| indeg[v] != 0))
        .collect();
    for root in order {
        if state[root] != 0 {
            continue;
        }
        let mut stack = vec![(root, 0_usize)];
        state[root] = 1;
        while let Some(&(v, i)) = stack.last() {
            if let Some(&(w, k)) = out_of[v].get(i) {
                if let Some(top) = stack.last_mut() {
                    top.1 += 1;
                }
                match state[w] {
                    0 => {
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => back[k] = true,
                    _ => {}
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    back
}

/// Longest-path rank of every node over the (acyclic) effective arrows.
fn ranks(count: usize, eff: &[(usize, usize)]) -> Vec<usize> {
    let mut indeg = vec![0_usize; count];
    let mut out_of: Vec<Vec<usize>> = vec![Vec::new(); count];
    for &(a, b) in eff {
        out_of[a].push(b);
        indeg[b] += 1;
    }
    let mut rank = vec![0_usize; count];
    let mut queue: Vec<usize> = (0..count).filter(|&v| indeg[v] == 0).collect();
    let mut head = 0;
    while let Some(&v) = queue.get(head) {
        head += 1;
        for &w in &out_of[v] {
            rank[w] = rank[w].max(rank[v] + 1);
            indeg[w] -= 1;
            if indeg[w] == 0 {
                queue.push(w);
            }
        }
    }
    rank
}

fn crossings(layers: &[Vec<usize>], links: &[(usize, usize)], slot: &[usize]) -> usize {
    let mut total = 0;
    for layer in layers.iter().take(layers.len().saturating_sub(1)) {
        let between: Vec<(usize, usize)> = links
            .iter()
            .filter(|&&(u, _)| layer.contains(&u))
            .map(|&(u, v)| (slot[u], slot[v]))
            .collect();
        for (i, a) in between.iter().enumerate() {
            for b in &between[i + 1..] {
                if (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1) {
                    total += 1;
                }
            }
        }
    }
    total
}

fn slots(layers: &[Vec<usize>], count: usize) -> Vec<usize> {
    let mut slot = vec![0; count];
    for l in layers {
        for (i, &v) in l.iter().enumerate() {
            slot[v] = i;
        }
    }
    slot
}

/// Reorder the layers to cut crossings: alternate downward and upward barycentre sweeps, keep the best.
fn order_layers(layers: &mut Vec<Vec<usize>>, links: &[(usize, usize)], count: usize) {
    let mut ups: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut downs: Vec<Vec<usize>> = vec![Vec::new(); count];
    for &(u, v) in links {
        downs[u].push(v);
        ups[v].push(u);
    }
    let mut best = layers.clone();
    let mut best_x = crossings(layers, links, &slots(layers, count));
    for iter in 0..14 {
        let down = iter % 2 == 0;
        let ids: Vec<usize> = if down {
            (1..layers.len()).collect()
        } else {
            (0..layers.len().saturating_sub(1)).rev().collect()
        };
        for k in ids {
            let slot = slots(layers, count);
            let nb = if down { &ups } else { &downs };
            let mut keyed: Vec<(usize, usize, usize)> = layers[k]
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let list = &nb[v];
                    let key = if list.is_empty() {
                        i * 1000
                    } else {
                        list.iter().map(|&w| slot[w]).sum::<usize>() * 1000 / list.len()
                    };
                    (key, i, v)
                })
                .collect();
            keyed.sort_unstable();
            layers[k] = keyed.into_iter().map(|(_, _, v)| v).collect();
        }
        let x = crossings(layers, links, &slots(layers, count));
        if x < best_x {
            best_x = x;
            best.clone_from(layers);
        }
    }
    *layers = best;
}

fn sep(a: &Vtx, b: &Vtx) -> i32 {
    let gap = if a.corners && b.corners {
        GAP_CORNERS
    } else if a.real.is_some() && b.real.is_some() {
        GAP_REAL
    } else {
        GAP_DUMMY
    };
    a.c_ext / 2 + a.pad + b.c_ext / 2 + gap
}

/// Cross coordinates: pack, then pull every node toward the mean of its neighbours, layer by layer, a few passes.
fn place_across(layers: &[Vec<usize>], vtx: &[Vtx], links: &[(usize, usize)]) -> Vec<i32> {
    let mut pos = vec![0_i32; vtx.len()];
    for l in layers {
        let mut x = 0;
        for (i, &v) in l.iter().enumerate() {
            if i > 0 {
                x += sep(&vtx[l[i - 1]], &vtx[v]);
            }
            pos[v] = x;
        }
        let mid = l.last().map_or(0, |&v| pos[v]) / 2;
        for &v in l {
            pos[v] -= mid;
        }
    }
    let mut ups: Vec<Vec<usize>> = vec![Vec::new(); vtx.len()];
    let mut downs: Vec<Vec<usize>> = vec![Vec::new(); vtx.len()];
    for &(u, v) in links {
        downs[u].push(v);
        ups[v].push(u);
    }
    for pass in 0..10 {
        let down = pass % 2 == 0;
        let ids: Vec<usize> = if down {
            (1..layers.len()).collect()
        } else {
            (0..layers.len().saturating_sub(1)).rev().collect()
        };
        for k in ids {
            let l = &layers[k];
            let want: Vec<i32> = l
                .iter()
                .map(|&v| {
                    let nb = if down { &ups[v] } else { &downs[v] };
                    if nb.is_empty() {
                        pos[v]
                    } else {
                        nb.iter().map(|&w| pos[w]).sum::<i32>() / n(nb.len())
                    }
                })
                .collect();
            let mut fwd = want.clone();
            for i in 1..l.len() {
                fwd[i] = fwd[i].max(fwd[i - 1] + sep(&vtx[l[i - 1]], &vtx[l[i]]));
            }
            let mut bwd = want;
            for i in (0..l.len().saturating_sub(1)).rev() {
                bwd[i] = bwd[i].min(bwd[i + 1] - sep(&vtx[l[i]], &vtx[l[i + 1]]));
            }
            for (i, &v) in l.iter().enumerate() {
                pos[v] = (fwd[i] + bwd[i]).div_euclid(2);
            }
        }
    }
    pos
}

struct Lay<'a> {
    lr: bool,
    vtx: &'a [Vtx],
    pos: &'a [i32],
    rc: &'a [i32],
}

impl Lay<'_> {
    fn center(&self, v: usize) -> (i32, i32) {
        (self.pos[v], self.rc[self.vtx[v].layer])
    }

    fn xy(&self, p: (i32, i32)) -> (i32, i32) {
        if self.lr { (p.1, p.0) } else { p }
    }
}

#[derive(Default)]
struct Bounds {
    min: (i32, i32),
    max: (i32, i32),
    any: bool,
}

impl Bounds {
    fn add(&mut self, x: i32, y: i32) {
        if self.any {
            self.min = (self.min.0.min(x), self.min.1.min(y));
            self.max = (self.max.0.max(x), self.max.1.max(y));
        } else {
            self.min = (x, y);
            self.max = (x, y);
            self.any = true;
        }
    }

    fn rect(&mut self, cx: i32, cy: i32, w: i32, h: i32) {
        self.add(cx - w / 2, cy - h / 2);
        self.add(cx + w / 2, cy + h / 2);
    }
}

/// An arrow between two nodes: (from, to, edge index).
type Arrow = (usize, usize, usize);

/// Arrows with node indices, and self-loops as (node, edge) apart.
fn split_edges(b: &Behavior, index: &BTreeMap<&str, usize>) -> (Vec<Arrow>, Vec<(usize, usize)>) {
    let mut plain = Vec::new();
    let mut loops = Vec::new();
    for (k, e) in b.edges.iter().enumerate() {
        let (Some(&a), Some(&t)) = (index.get(e.from.as_str()), index.get(e.to.as_str())) else {
            continue;
        };
        if a == t {
            loops.push((a, k));
        } else {
            plain.push((a, t, k));
        }
    }
    (plain, loops)
}

/// Width and height of every edge label with its padding, zero for an arrow without a label.
fn label_boxes(elabels: &[Vec<String>]) -> Vec<(i32, i32)> {
    elabels
        .iter()
        .map(|l| {
            let (w, h) = text_box(l);
            if l.iter().all(String::is_empty) {
                (0, 0)
            } else {
                (w + 10, h + 4)
            }
        })
        .collect()
}

/// How many arrows leave each node, self-loops included.
fn out_degrees(b: &Behavior, index: &BTreeMap<&str, usize>) -> Vec<usize> {
    let mut outdeg = vec![0_usize; b.nodes.len()];
    for e in &b.edges {
        if let Some(&a) = index.get(e.from.as_str()) {
            outdeg[a] += 1;
        }
    }
    outdeg
}

/// Centre, top and bottom of every rank along the ranks, with room between them for the labels.
fn rank_coords(
    layers: &[Vec<usize>],
    vtx: &[Vtx],
    elabel_box: &[(i32, i32)],
    lr: bool,
) -> (Vec<i32>, Vec<i32>, Vec<i32>) {
    let max_lh = elabel_box
        .iter()
        .map(|b| if lr { b.0 } else { b.1 })
        .max()
        .unwrap_or(0);
    let gap = if lr {
        (max_lh + 40).max(84)
    } else {
        (max_lh + 34).max(64)
    };
    let mut rc = vec![0_i32; layers.len()];
    let mut top = vec![0_i32; layers.len()];
    let mut bottom = vec![0_i32; layers.len()];
    let mut at = 0;
    for (k, l) in layers.iter().enumerate() {
        let ext = l
            .iter()
            .map(|&v| vtx[v].r_ext)
            .max()
            .unwrap_or(0)
            .max(DUMMY_C);
        top[k] = at;
        bottom[k] = at + ext;
        rc[k] = at + ext / 2;
        at += ext + gap;
    }
    (rc, top, bottom)
}

pub(super) fn render(b: &Behavior) -> String {
    let lr = b.direction == Direction::LR;
    let count = b.nodes.len();
    let index: BTreeMap<&str, usize> = b
        .nodes
        .iter()
        .enumerate()
        .map(|(i, nd)| (nd.id.as_str(), i))
        .collect();
    let shapes: Vec<Shape> = b.nodes.iter().map(|nd| b.shape_of(nd)).collect();
    let mut sized: Vec<Sized> = b
        .nodes
        .iter()
        .zip(&shapes)
        .map(|(nd, &s)| size_node(s, &nd.label))
        .collect();
    let elabels: Vec<Vec<String>> = b.edges.iter().map(|e| lines(&e.label, 26)).collect();
    let elabel_box = label_boxes(&elabels);

    // arrows: self-loops apart
    let (plain, loops) = split_edges(b, &index);
    fit_loops(&mut sized, &loops, &elabel_box, lr);
    let back = back_edges(count, &plain);
    let eff: Vec<(usize, usize)> = plain
        .iter()
        .zip(&back)
        .map(|(&(a, t, _), &r)| if r { (t, a) } else { (a, t) })
        .collect();
    let rank = ranks(count, &eff);

    // vertices: real nodes, then dummies for arrows longer than one rank
    let mut vtx: Vec<Vtx> = (0..count)
        .map(|i| {
            let (c_ext, r_ext) = if lr {
                (sized[i].h, sized[i].w)
            } else {
                (sized[i].w, sized[i].h)
            };
            Vtx {
                real: Some(i),
                c_ext,
                r_ext,
                pad: 0,
                layer: rank[i],
                corners: shapes[i] == Shape::Decision,
            }
        })
        .collect();
    for &(a, k) in &loops {
        let lw = if lr { elabel_box[k].1 } else { elabel_box[k].0 };
        vtx[a].pad = vtx[a].pad.max(30 + lw);
    }
    let mut routes: Vec<Route> = Vec::new();
    let mut links: Vec<(usize, usize)> = Vec::new();
    for (j, &(a, t, k)) in plain.iter().enumerate() {
        let (up, down) = eff[j];
        let mut chain = vec![up];
        for layer in rank[up] + 1..rank[down] {
            vtx.push(Vtx {
                real: None,
                c_ext: DUMMY_C,
                r_ext: 0,
                pad: 0,
                layer,
                corners: false,
            });
            chain.push(vtx.len() - 1);
        }
        chain.push(down);
        for w in chain.windows(2) {
            links.push((w[0], w[1]));
        }
        if back[j] {
            chain.reverse();
        }
        debug_assert!(chain.first() == Some(&a) && chain.last() == Some(&t));
        routes.push(Route {
            edge: k,
            path: chain,
        });
    }
    let depth = vtx.iter().map(|v| v.layer).max().map_or(0, |m| m + 1);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); depth];
    for (i, v) in vtx.iter().enumerate() {
        layers[v.layer].push(i);
    }
    order_layers(&mut layers, &links, vtx.len());
    let pos = place_across(&layers, &vtx, &links);

    let (rc, top, bottom) = rank_coords(&layers, &vtx, &elabel_box, lr);
    let lay = Lay {
        lr,
        vtx: &vtx,
        pos: &pos,
        rc: &rc,
    };
    let ports = assign_ports(&routes, &shapes, &lay, &out_degrees(b, &index));
    let lines_c = build_lines(&routes, &ports, &lay, &top, &bottom);
    let items = Items {
        sized: &sized,
        shapes: &shapes,
        elabels: &elabels,
        elabel_box: &elabel_box,
    };
    draw(b, &items, &lay, &routes, &lines_c, &loops)
}

/// Per-node sizes, shapes and edge labels, shared by the drawing step.
struct Items<'a> {
    sized: &'a [Sized],
    shapes: &'a [Shape],
    elabels: &'a [Vec<String>],
    elabel_box: &'a [(i32, i32)],
}

/// Side and offset of both ends of every arrow.
struct Ports {
    start: Vec<Side>,
    end: Vec<Side>,
    /// Shift along the box side, by (arrow, is the start end).
    offset: BTreeMap<(usize, bool), i32>,
}

/// Arrows that share a side of a box, with the cross position of the other end, the arrow and the end.
type Group = Vec<(i32, usize, bool)>;

/// Which side each arrow end uses, then how far arrows that share a side of a box are spread.
fn assign_ports(routes: &[Route], shapes: &[Shape], lay: &Lay<'_>, outdeg: &[usize]) -> Ports {
    let (vtx, pos, count) = (lay.vtx, lay.pos, shapes.len());
    let mut start_side: Vec<Side> = routes
        .iter()
        .map(|r| {
            if vtx[r.path[1]].layer > vtx[r.path[0]].layer {
                Side::Bottom
            } else {
                Side::Top
            }
        })
        .collect();
    let end_side: Vec<Side> = routes
        .iter()
        .map(|r| {
            let (t, prev) = (r.path[r.path.len() - 1], r.path[r.path.len() - 2]);
            if vtx[prev].layer < vtx[t].layer {
                Side::Top
            } else {
                Side::Bottom
            }
        })
        .collect();
    // a diamond gives every arrow its own corner: the exits of a decision, then the arrivals
    let mut used: Vec<(usize, Side)> = Vec::new();
    for v in 0..count {
        if shapes[v] != Shape::Decision || outdeg[v] < 2 {
            continue;
        }
        let near = vtx[v].c_ext / 4 + 12;
        let mut down: Vec<(i32, usize)> = Vec::new();
        let mut up: Vec<(i32, usize)> = Vec::new();
        for (i, r) in routes.iter().enumerate() {
            if r.path[0] == v {
                let dc = lay.center(r.path[1]).0 - pos[v];
                if start_side[i] == Side::Bottom {
                    down.push((dc, i));
                } else {
                    up.push((dc, i));
                }
            }
        }
        down.sort_unstable();
        let m = down.len();
        let owner = down
            .iter()
            .enumerate()
            .min_by_key(|(_, (dc, _))| dc.abs())
            .map(|(k, _)| k);
        for (k, &(dc, i)) in down.iter().enumerate() {
            let is_owner = if m >= 3 {
                k == m / 2
            } else if m == 2 {
                Some(k) == owner && (dc.abs() <= near || down[0].0.signum() == down[1].0.signum())
            } else {
                true
            };
            start_side[i] = if is_owner {
                Side::Bottom
            } else if m >= 3 {
                if k < m / 2 { Side::Left } else { Side::Right }
            } else if dc < 0 {
                Side::Left
            } else {
                Side::Right
            };
            used.push((v, start_side[i]));
        }
        for &(dc, i) in &up {
            let pref = if dc.abs() <= near {
                Side::Top
            } else if dc < 0 {
                Side::Left
            } else {
                Side::Right
            };
            let side = [pref, Side::Left, Side::Right, Side::Top]
                .into_iter()
                .find(|c| !used.contains(&(v, *c)))
                .unwrap_or(pref);
            used.push((v, side));
            start_side[i] = side;
        }
    }
    arrive(routes, shapes, lay, start_side, end_side, used)
}

/// Arrivals at a decision take the corners its exits left free; then the arrows that share a side are spread.
fn arrive(
    routes: &[Route],
    shapes: &[Shape],
    lay: &Lay<'_>,
    start_side: Vec<Side>,
    mut end_side: Vec<Side>,
    mut used: Vec<(usize, Side)>,
) -> Ports {
    let pos = lay.pos;
    for t in 0..shapes.len() {
        if shapes[t] != Shape::Decision {
            continue;
        }
        for natural in [Side::Top, Side::Bottom] {
            let mut arr: Vec<(i32, i32, usize)> = routes
                .iter()
                .enumerate()
                .filter(|(i, r)| r.path[r.path.len() - 1] == t && end_side[*i] == natural)
                .map(|(i, r)| {
                    let dc = lay.center(r.path[r.path.len() - 2]).0 - pos[t];
                    (dc.abs(), dc, i)
                })
                .collect();
            arr.sort_unstable();
            for (rank, &(_, dc, i)) in arr.iter().enumerate() {
                let (pref, alt) = if dc < 0 {
                    (Side::Left, Side::Right)
                } else {
                    (Side::Right, Side::Left)
                };
                let order = if rank == 0 {
                    [natural, pref, alt]
                } else {
                    [pref, alt, natural]
                };
                let side = order
                    .into_iter()
                    .find(|c| !used.contains(&(t, *c)))
                    .unwrap_or(natural);
                used.push((t, side));
                end_side[i] = side;
            }
        }
    }
    let offset = spread(routes, shapes, lay, &start_side, &end_side);
    Ports {
        start: start_side,
        end: end_side,
        offset,
    }
}

/// How far arrows that share a side of a process box are spread along it.
fn spread(
    routes: &[Route],
    shapes: &[Shape],
    lay: &Lay<'_>,
    start_side: &[Side],
    end_side: &[Side],
) -> BTreeMap<(usize, bool), i32> {
    let vtx = lay.vtx;
    let mut groups: BTreeMap<(usize, Side), Group> = BTreeMap::new();
    for (i, r) in routes.iter().enumerate() {
        let (s, second) = (r.path[0], r.path[1]);
        groups
            .entry((s, start_side[i]))
            .or_default()
            .push((lay.center(second).0, i, true));
        let (t, prev) = (r.path[r.path.len() - 1], r.path[r.path.len() - 2]);
        groups
            .entry((t, end_side[i]))
            .or_default()
            .push((lay.center(prev).0, i, false));
    }
    let mut offset: BTreeMap<(usize, bool), i32> = BTreeMap::new();
    for ((v, side), mut list) in groups {
        list.sort_unstable();
        let real = vtx[v].real;
        let spreadable = matches!(side, Side::Top | Side::Bottom)
            && real.is_some_and(|i| {
                matches!(shapes[i], Shape::Process | Shape::State | Shape::Terminal)
            });
        let k = n(list.len());
        let step = (vtx[v].c_ext / (k + 1)).min(16);
        for (i, (_, edge, is_start)) in list.into_iter().enumerate() {
            let off = if spreadable {
                n(i) * step - (k - 1) * step / 2
            } else {
                0
            };
            offset.insert((edge, is_start), off);
        }
    }
    offset
}

/// The polyline of every arrow in the abstract frame: legs per gap with their own lane for the cross-over.
fn build_lines(
    routes: &[Route],
    ports: &Ports,
    lay: &Lay<'_>,
    top: &[i32],
    bottom: &[i32],
) -> Vec<Vec<(i32, i32)>> {
    let vtx = lay.vtx;
    let (start_side, end_side, offset) = (&ports.start, &ports.end, &ports.offset);
    let port = |v: usize, side: Side, off: i32| -> (i32, i32) {
        let (c, r) = lay.center(v);
        let vx = &vtx[v];
        match side {
            Side::Top => (c + off, r - vx.r_ext / 2),
            Side::Bottom => (c + off, r + vx.r_ext / 2),
            Side::Left => (c - vx.c_ext / 2, r),
            Side::Right => (c + vx.c_ext / 2, r),
        }
    };

    // legs per arrow
    let mut legs: Vec<Vec<Leg>> = Vec::new();
    for (i, r) in routes.iter().enumerate() {
        let mut out: Vec<Leg> = Vec::new();
        let s = r.path[0];
        let mut cur = port(s, start_side[i], offset[&(i, true)]);
        let mut cur_layer = vtx[s].layer;
        if matches!(start_side[i], Side::Left | Side::Right) {
            let sign = if start_side[i] == Side::Left { -1 } else { 1 };
            let next = (cur.0 + sign * (SIDE_CLEAR + 4), cur.1);
            out.push(Leg {
                a: cur,
                b: next,
                gap: None,
            });
            cur = next;
        }
        for (step, &v) in r.path.iter().enumerate().skip(1) {
            let last = step == r.path.len() - 1;
            let target = if last {
                port(v, end_side[i], offset[&(i, false)])
            } else {
                lay.center(v)
            };
            let (goal, tail) = if last && matches!(end_side[i], Side::Left | Side::Right) {
                let sign = if end_side[i] == Side::Left { -1 } else { 1 };
                ((target.0 + sign * (SIDE_CLEAR + 4), target.1), Some(target))
            } else {
                (target, None)
            };
            let lo = cur_layer.min(vtx[v].layer);
            let gap = (cur.0 != goal.0).then_some(lo);
            out.push(Leg {
                a: cur,
                b: goal,
                gap,
            });
            if let Some(end) = tail {
                out.push(Leg {
                    a: goal,
                    b: end,
                    gap: None,
                });
            }
            cur = tail.unwrap_or(goal);
            cur_layer = vtx[v].layer;
        }
        legs.push(out);
    }

    join_legs(&legs, top, bottom)
}

/// Joins the legs of each arrow into a polyline; the cross-over of a gap gets its own lane per leg,
/// so steps in one gap do not run on top of each other.
fn join_legs(legs: &[Vec<Leg>], top: &[i32], bottom: &[i32]) -> Vec<Vec<(i32, i32)>> {
    let mut by_gap: BTreeMap<usize, Vec<(i32, i32, usize, usize)>> = BTreeMap::new();
    for (i, l) in legs.iter().enumerate() {
        for (j, leg) in l.iter().enumerate() {
            if let Some(g) = leg.gap {
                by_gap.entry(g).or_default().push((
                    leg.a.0.min(leg.b.0),
                    leg.a.0.max(leg.b.0),
                    i,
                    j,
                ));
            }
        }
    }
    let mut lane_off: BTreeMap<(usize, usize), i32> = BTreeMap::new();
    for list in by_gap.values_mut() {
        list.sort_unstable();
        let mut ends: Vec<i32> = Vec::new();
        let mut assigned: Vec<(usize, usize, usize)> = Vec::new();
        for &(lo, hi, i, j) in list.iter() {
            let lane = ends.iter().position(|&e| e + 4 < lo).unwrap_or(ends.len());
            if lane == ends.len() {
                ends.push(hi);
            } else {
                ends[lane] = hi;
            }
            assigned.push((i, j, lane));
        }
        let total = n(ends.len());
        for (i, j, lane) in assigned {
            lane_off.insert((i, j), (n(lane) * 2 - (total - 1)) * 3);
        }
    }

    // polylines in the abstract frame
    let mut lines_c: Vec<Vec<(i32, i32)>> = Vec::new();
    for (i, l) in legs.iter().enumerate() {
        let mut pts: Vec<(i32, i32)> = Vec::new();
        for (j, leg) in l.iter().enumerate() {
            if pts.is_empty() {
                pts.push(leg.a);
            }
            if let Some(g) = leg.gap {
                let jog = i32::midpoint(bottom[g], top[g + 1])
                    + lane_off.get(&(i, j)).copied().unwrap_or(0);
                pts.push((leg.a.0, jog));
                pts.push((leg.b.0, jog));
            }
            pts.push(leg.b);
        }
        pts.dedup();
        lines_c.push(pts);
    }

    lines_c
}

/// Write the arrows, their labels and the boxes as SVG.
fn draw(
    b: &Behavior,
    items: &Items<'_>,
    lay: &Lay<'_>,
    routes: &[Route],
    lines_c: &[Vec<(i32, i32)>],
    loops: &[(usize, usize)],
) -> String {
    let Items {
        sized,
        shapes,
        elabels,
        elabel_box,
    } = items;
    let (vtx, lr, count) = (lay.vtx, lay.lr, sized.len());
    let mut bounds = Bounds::default();
    let mut edges_svg = String::new();
    let mut labels_svg = String::new();
    let mut nodes_svg = String::new();
    let mut obstacles: Vec<Rect> = (0..count)
        .map(|i| {
            let (cx, cy) = lay.xy(lay.center(i));
            (cx, cy, sized[i].w, sized[i].h)
        })
        .collect();
    for (i, pts) in lines_c.iter().enumerate() {
        let phys: Vec<(i32, i32)> = pts.iter().map(|&p| lay.xy(p)).collect();
        let d = path_d(&phys);
        emit!(
            edges_svg,
            r#"<path d="{d}" fill="none" stroke="{LINE}" stroke-width="{BORDER_STRONG}" stroke-linejoin="round" marker-end="url(#head)"/>"#
        );
        for &(x, y) in &phys {
            bounds.add(x, y);
        }
        let k = routes[i].edge;
        place_label(
            &phys,
            &elabels[k],
            elabel_box[k],
            &mut obstacles,
            &mut labels_svg,
            &mut bounds,
        );
    }
    for SelfLoop {
        edge: k,
        points,
        at,
    } in self_loops(lay, shapes, elabel_box, loops)
    {
        let phys: Vec<(i32, i32)> = points.iter().map(|&p| lay.xy(p)).collect();
        let d = path_d(&phys);
        emit!(
            edges_svg,
            r#"<path d="{d}" fill="none" stroke="{LINE}" stroke-width="{BORDER_STRONG}" stroke-linejoin="round" marker-end="url(#head)"/>"#
        );
        for &(x, y) in &phys {
            bounds.add(x, y);
        }
        let (bw, bh) = elabel_box[k];
        if bw > 0 {
            // The label's extent across the ranks: its height left to right, else its width.
            let across = if lr { bh } else { bw };
            let (cx, cy) = lay.xy((points[1].0 + 6 + across / 2, at));
            obstacles.push((cx, cy, bw, bh));
            label_at(
                cx,
                cy,
                &elabels[k],
                elabel_box[k],
                &mut labels_svg,
                &mut bounds,
            );
        }
    }
    for (i, nd) in b.nodes.iter().enumerate() {
        let (cx, cy) = lay.xy(lay.center(i));
        let s = &sized[i];
        bounds.rect(cx, cy, s.w, s.h);
        emit!(nodes_svg, r#"<g id="n-{}">"#, esc(&nd.id));
        nodes_svg.push_str(&shape_svg(shapes[i], cx, cy, s.w, s.h));
        nodes_svg.push_str(&text_block(cx, cy, &s.lines, ""));
        nodes_svg.push_str("</g>\n");
    }

    let (min_x, min_y) = bounds.min;
    let title_w = text_w(b.title.trim()) * 8 / 7;
    let content_w = bounds.max.0 - min_x;
    let width = content_w.max(title_w) + 2 * MARGIN;
    let height = bounds.max.1 - min_y + 2 * MARGIN + HEADING_H;
    let shift_x = MARGIN - min_x + (content_w.max(title_w) - content_w) / 2;
    let shift_y = MARGIN + HEADING_H - min_y;
    let kind = match b.kind {
        BehaviorKind::State => "state",
        _ => "flowchart",
    };
    let body = format!(
        "<g class=\"{kind}\" transform=\"translate({shift_x} {shift_y})\">\n{edges_svg}{nodes_svg}{labels_svg}</g>\n"
    );
    wrap(b, width, height, &body)
}

fn path_d(pts: &[(i32, i32)]) -> String {
    let mut d = String::new();
    for (i, &(x, y)) in pts.iter().enumerate() {
        put!(d, "{}{x},{y}", if i == 0 { "M" } else { " L" });
    }
    d
}

/// A box by centre and size: nodes and placed labels.
type Rect = (i32, i32, i32, i32);

/// A run of a line: both ends and whether it is vertical.
type Seg = ((i32, i32), (i32, i32), bool);

fn overlaps(a: Rect, b: Rect) -> bool {
    (a.0 - b.0).abs() * 2 < a.2 + b.2 + 4 && (a.1 - b.1).abs() * 2 < a.3 + b.3 + 4
}

/// Put a label on a segment long enough to hold it, at the first spot that clears every node and
/// earlier label; else on the longest segment.
fn place_label(
    phys: &[(i32, i32)],
    label: &[String],
    dims: (i32, i32),
    obstacles: &mut Vec<Rect>,
    out: &mut String,
    bounds: &mut Bounds,
) {
    if dims.0 == 0 {
        return;
    }
    // runs: every segment, then every Z (leg, jog, leg) as one straight run from its first to its last point
    let mut segs: Vec<Seg> = phys
        .windows(2)
        .map(|w| (w[0], w[1], w[0].0 == w[1].0))
        .collect();
    for w in phys.windows(4) {
        let vertical_z = w[0].0 == w[1].0 && w[2].0 == w[3].0 && w[1].1 == w[2].1;
        let horizontal_z = w[0].1 == w[1].1 && w[2].1 == w[3].1 && w[1].0 == w[2].0;
        if vertical_z || horizontal_z {
            segs.push((w[0], w[3], vertical_z));
        }
    }
    let fits = |&((x1, y1), (x2, y2), vertical): &((i32, i32), (i32, i32), bool)| {
        if vertical {
            (y2 - y1).abs() >= dims.1 + 6
        } else {
            (x2 - x1).abs() >= dims.0 + 6
        }
    };
    let len = |&((x1, y1), (x2, y2), _): &((i32, i32), (i32, i32), bool)| {
        (x2 - x1).abs() + (y2 - y1).abs()
    };
    let mut order: Vec<usize> = (0..segs.len()).collect();
    order.sort_by_key(|&k| {
        let ok = fits(&segs[k]);
        (!ok, if ok { 0 } else { -len(&segs[k]) }, k)
    });
    let mut first: Option<Rect> = None;
    let mut chosen: Option<Rect> = None;
    'search: for &k in &order {
        let ((x1, y1), (x2, y2), vertical) = segs[k];
        // on the line first, then beside it
        let tries = [
            (50, 0),
            (30, 0),
            (70, 0),
            (50, -1),
            (50, 1),
            (30, -1),
            (30, 1),
            (70, -1),
            (70, 1),
            (15, 0),
            (85, 0),
        ];
        for (pct, side) in tries {
            let (cx, cy) = (x1 + (x2 - x1) * pct / 100, y1 + (y2 - y1) * pct / 100);
            let r = if vertical {
                (cx + side * (dims.0 / 2 + 4), cy, dims.0, dims.1)
            } else {
                (cx, cy + side * (dims.1 / 2 + 4), dims.0, dims.1)
            };
            first.get_or_insert(r);
            if !obstacles.iter().any(|&o| overlaps(r, o)) {
                chosen = Some(r);
                break 'search;
            }
        }
    }
    if let Some(r) = chosen.or(first) {
        obstacles.push(r);
        label_at(r.0, r.1, label, dims, out, bounds);
    }
}

fn label_at(
    cx: i32,
    cy: i32,
    label: &[String],
    dims: (i32, i32),
    out: &mut String,
    bounds: &mut Bounds,
) {
    bounds.rect(cx, cy, dims.0, dims.1);
    emit!(
        out,
        r##"<rect x="{}" y="{}" width="{}" height="{}" rx="3" fill="#FFFFFF" fill-opacity="0.92"/>"##,
        cx - dims.0 / 2,
        cy - dims.1 / 2,
        dims.0,
        dims.1
    );
    out.push_str(&text_block(cx, cy, label, r#" font-style="italic""#));
}

fn shape_svg(shape: Shape, cx: i32, cy: i32, w: i32, h: i32) -> String {
    let (x, y) = (cx - w / 2, cy - h / 2);
    match shape {
        Shape::Process => format!(
            r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="4" fill="#EEF3FA" stroke="#3B5B8C" stroke-width="{BORDER_STRONG}"/>"##
        ),
        Shape::State => format!(
            r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="12" fill="#EEF3FA" stroke="#3B5B8C" stroke-width="{BORDER_STRONG}"/>"##
        ),
        Shape::Terminal => format!(
            r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{}" fill="#E6F4EA" stroke="#2E7D32" stroke-width="{BORDER_STRONG}"/>"##,
            h / 2
        ),
        Shape::Decision => format!(
            r##"<polygon points="{cx},{} {},{cy} {cx},{} {},{cy}" fill="#FFF4D6" stroke="#A06A00" stroke-width="{BORDER_STRONG}"/>"##,
            cy - h / 2,
            cx + w / 2,
            cy + h / 2,
            cx - w / 2
        ),
        Shape::Start => format!(r#"<circle cx="{cx}" cy="{cy}" r="9" fill="{INK}"/>"#),
        Shape::End => format!(
            r##"<circle cx="{cx}" cy="{cy}" r="10" fill="#FFFFFF" stroke="{INK}" stroke-width="{BORDER_STRONG}"/><circle cx="{cx}" cy="{cy}" r="5.5" fill="{INK}"/>"##
        ),
    }
}
