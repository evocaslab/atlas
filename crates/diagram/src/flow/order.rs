//! Layering and ordering: which arrows close a cycle, the layer of each box, the slots of each row, an order that
//! limits crossings, and a first x for every slot.
//!
//! The rows built here are the input of the horizontal passes (`super::align`) and of the arrow routing.

use super::{Boxed, Graph, Item, PortGroup, SIBLING_GAP, Shape, count, min_dist, pav};

/// Which edges close a cycle: found by a depth-first walk from the `starts` (the chart's start dots), then
/// from the boxes nothing leads to, so a loop back to the start is the backward arrow.
pub(super) fn back_edges(n: usize, edges: &[(usize, usize)], starts: &[usize]) -> Vec<bool> {
    fn walk(
        v: usize,
        out: &[Vec<usize>],
        edges: &[(usize, usize)],
        state: &mut [u8],
        back: &mut [bool],
    ) {
        state[v] = 1;
        for &e in &out[v] {
            let to = edges[e].1;
            match state[to] {
                0 => walk(to, out, edges, state, back),
                1 => back[e] = true,
                _ => {}
            }
        }
        state[v] = 2;
    }
    let mut out = vec![Vec::new(); n];
    let mut indeg = vec![0; n];
    for (e, &(a, b)) in edges.iter().enumerate() {
        out[a].push(e);
        indeg[b] += 1;
    }
    let mut state = vec![0_u8; n];
    let mut back = vec![false; edges.len()];
    let roots: Vec<usize> = (0..n).filter(|&v| indeg[v] == 0).collect();
    for v in starts.iter().copied().chain(roots).chain(0..n) {
        if state[v] == 0 {
            walk(v, &out, edges, &mut state, &mut back);
        }
    }
    back
}

fn crossings(upper: &[usize], lower: &[usize], links: &[(usize, usize)]) -> usize {
    let pos = |layer: &[usize], item: usize| layer.iter().position(|&i| i == item).unwrap_or(0);
    let pairs: Vec<(usize, usize)> = links
        .iter()
        .filter(|(a, b)| upper.contains(a) && lower.contains(b))
        .map(|&(a, b)| (pos(upper, a), pos(lower, b)))
        .collect();
    let mut total = 0;
    for (i, p) in pairs.iter().enumerate() {
        for q in &pairs[i + 1..] {
            if (p.0 < q.0 && p.1 > q.1) || (p.0 > q.0 && p.1 < q.1) {
                total += 1;
            }
        }
    }
    total
}

fn all_crossings(layers: &[Vec<usize>], links: &[(usize, usize)]) -> usize {
    layers
        .windows(2)
        .map(|w| crossings(&w[0], &w[1], links))
        .sum()
}

/// Layers by the longest path over the forward edges; an attached note shares its box's layer. Ports in
/// (`ports_in`) take a new first row.
pub(super) fn layers(
    pairs: &[(usize, usize)],
    back: &[bool],
    anchor: &[Option<usize>],
    ports_in: bool,
) -> Vec<usize> {
    let n = anchor.len();
    let mut layer = vec![0_usize; n];
    let mut indeg = vec![0_usize; n];
    for (k, &(_, b)) in pairs.iter().enumerate() {
        if !back[k] {
            indeg[b] += 1;
        }
    }
    let mut ready: Vec<usize> = (0..n).filter(|&v| indeg[v] == 0).collect();
    while let Some(v) = ready.pop() {
        for (k, &(a, b)) in pairs.iter().enumerate() {
            if a == v && !back[k] {
                layer[b] = layer[b].max(layer[v] + 1);
                indeg[b] -= 1;
                if indeg[b] == 0 {
                    ready.push(b);
                }
            }
        }
    }
    for v in 0..n {
        if let Some(u) = anchor[v] {
            layer[v] = layer[u];
        }
    }
    if ports_in {
        for l in &mut layer {
            *l += 1;
        }
    }
    layer
}

/// The slots of one level and the arrows through them.
pub(super) struct Slots {
    /// Real boxes (one per member, in member order), then dummies where arrows cross layers.
    pub(super) items: Vec<Item>,
    /// The slots each forward edge, then each port group, passes; `None` for a loop-back edge.
    pub(super) chains: Vec<Option<Vec<usize>>>,
    /// Consecutive slots of every chain.
    pub(super) links: Vec<(usize, usize)>,
    /// The chart edge of each chain.
    pub(super) chain_edge: Vec<usize>,
}

/// Items: real boxes, then dummies for arrows that cross layers; ports out take a new last row.
pub(super) fn slots(
    g: &Graph,
    sizes: &[Boxed],
    layer: &[usize],
    lane_of: &[usize],
    back: &[bool],
    port_groups: &[PortGroup],
    sideways: bool,
) -> Slots {
    let out_row = layer.iter().max().map_or(0, |m| m + 1);
    let mut items: Vec<Item> = (0..g.members.len())
        .map(|v| {
            let (bw, bh) = (sizes[v].w, sizes[v].h);
            let (w, h) = if sideways { (bh, bw) } else { (bw, bh) };
            Item {
                real: Some(v),
                layer: layer[v],
                w,
                h,
                x: 0,
                lane: lane_of[v],
            }
        })
        .collect();
    let mut chains: Vec<Option<Vec<usize>>> = vec![None; g.edges.len()];
    let mut links: Vec<(usize, usize)> = Vec::new();
    for (k, &(a, b, _)) in g.edges.iter().enumerate() {
        if back[k] {
            continue;
        }
        let mut chain = vec![a];
        for l in layer[a] + 1..layer[b] {
            items.push(Item {
                real: None,
                layer: l,
                w: 0,
                h: 0,
                x: 0,
                lane: lane_of[a],
            });
            chain.push(items.len() - 1);
        }
        chain.push(b);
        for w in chain.windows(2) {
            links.push((w[0], w[1]));
        }
        chains[k] = Some(chain);
    }
    // The chart edge of each chain: the edges', then one per port (its point on the first or last row, then dummies).
    let mut chain_edge: Vec<usize> = g.edges.iter().map(|e| e.2).collect();
    for (v, enters, ces) in port_groups {
        let (v, enters, ce) = (*v, *enters, ces[0]);
        let (from, to) = if enters {
            (0, layer[v])
        } else {
            (layer[v], out_row)
        };
        let mut chain = Vec::new();
        for l in from..=to {
            if l == layer[v] {
                chain.push(v);
                continue;
            }
            items.push(Item {
                real: None,
                layer: l,
                w: 0,
                h: 0,
                x: 0,
                lane: lane_of[v],
            });
            chain.push(items.len() - 1);
        }
        for w in chain.windows(2) {
            links.push((w[0], w[1]));
        }
        chains.push(Some(chain));
        chain_edge.push(ce);
    }
    Slots {
        items,
        chains,
        links,
        chain_edge,
    }
}

/// The order of the slots in each layer (inside each lane). Attached notes go just before (left of, or above when
/// sideways) their box.
pub(super) fn order_layers(
    items: &[Item],
    links: &[(usize, usize)],
    layer: &[usize],
    g: &Graph,
    pairs: &[(usize, usize)],
    back: &[bool],
) -> Vec<Vec<usize>> {
    let depth = items.iter().map(|i| i.layer).max().map_or(0, |m| m + 1);
    let mut order: Vec<Vec<usize>> = vec![Vec::new(); depth];
    for (i, it) in items.iter().enumerate() {
        if it.real.is_some_and(|v| g.anchor[v].is_some()) {
            continue; // attached notes are placed beside their box below
        }
        order[it.layer].push(i);
    }
    for l in &mut order {
        l.sort_by_key(|&i| items[i].lane);
    }
    // Boxes that start a loop-back arrow lean to the right, where the lane runs.
    // When the target has a neighbour on its right and none on its left, the lane runs on the left (see
    // `loop_plan`): the box leans left, so it is the outermost there and the loop leaves it sideways, not from below.
    let mut leans = vec![false; items.len()];
    let mut loop_targets: Vec<(usize, usize)> = Vec::new();
    for (k, &(a, b)) in pairs.iter().enumerate() {
        if back[k] {
            leans[a] = true;
            loop_targets.push((a, b));
        }
    }
    let lean_left = |order: &[Vec<usize>], it: usize| -> bool {
        loop_targets.iter().any(|&(a, b)| {
            let row: Vec<usize> = order[layer[b]]
                .iter()
                .copied()
                .filter(|&i| items[i].real.is_none_or(|v| !g.is_note[v]))
                .collect();
            let slot = row.iter().position(|&i| i == b);
            a == it && slot == Some(0) && row.len() > 1
        })
    };
    let lean = |order: &[Vec<usize>], it: usize| -> Option<f64> {
        leans[it].then(|| if lean_left(order, it) { -0.45 } else { 0.45 })
    };
    let mut order = barycenter_sweeps(order, items, links, &lean);
    for (v, a) in g.anchor.iter().enumerate() {
        if let Some(u) = *a {
            let row = &mut order[layer[u]];
            let at = row.iter().position(|&i| i == u).unwrap_or(0);
            row.insert(at, v);
        }
    }
    order
}

/// The pull of a slot to one side during the sweeps, given the current order, if it has one.
type Lean<'a> = dyn Fn(&[Vec<usize>], usize) -> Option<f64> + 'a;

/// Barycenter sweeps (inside each lane); the arrangement with the fewest crossings is kept. `lean` gives the pull of
/// a slot to one side, if it has one.
fn barycenter_sweeps(
    mut order: Vec<Vec<usize>>,
    items: &[Item],
    links: &[(usize, usize)],
    lean: &Lean<'_>,
) -> Vec<Vec<usize>> {
    let depth = order.len();
    let position = |order: &[Vec<usize>], item: usize| -> f64 {
        order
            .iter()
            .find_map(|l| l.iter().position(|&i| i == item))
            .map_or(0.0, |p| p as f64)
    };
    let mut best = order.clone();
    let mut best_score = all_crossings(&order, links);
    for round in 0..8 {
        let down = round % 2 == 0;
        let range: Vec<usize> = if down {
            (1..depth).collect()
        } else {
            (0..depth.saturating_sub(1)).rev().collect()
        };
        for l in range {
            let mut keyed: Vec<(f64, usize, usize)> = Vec::new();
            for (slot, &it) in order[l].iter().enumerate() {
                let neighbours: Vec<f64> = links
                    .iter()
                    .filter_map(|&(a, b)| match (down, a == it, b == it) {
                        (true, false, true) => Some(position(&order, a)),
                        (false, true, false) => Some(position(&order, b)),
                        _ => None,
                    })
                    .collect();
                let own = slot as f64;
                let mut key = if neighbours.is_empty() {
                    own
                } else {
                    neighbours.iter().sum::<f64>() / neighbours.len() as f64
                };
                if let Some(pull) = lean(&order, it) {
                    key += pull;
                }
                key = (items[it].lane as f64).mul_add(10_000.0, key);
                keyed.push((key, slot, it));
            }
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            order[l] = keyed.into_iter().map(|k| k.2).collect();
        }
        let score = all_crossings(&order, links);
        if score < best_score {
            best_score = score;
            best.clone_from(&order);
        }
    }
    best
}

/// The slots each slot links to, upward (parents) and downward (children).
type Neighbours = (Vec<Vec<usize>>, Vec<Vec<usize>>);

/// x positions: pull each slot toward its neighbours, keep the minimal distances. An attached note stays just before
/// its box.
pub(super) fn place_x(
    items: &mut [Item],
    order: &[Vec<usize>],
    links: &[(usize, usize)],
    anchor: &[Option<usize>],
) -> Neighbours {
    let depth = order.len();
    for l in order {
        let mut x = 0;
        for &i in l {
            x += items[i].w / 2;
            items[i].x = x;
            x += items[i].w / 2 + SIBLING_GAP;
        }
    }
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); items.len()];
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); items.len()];
    for &(a, b) in links {
        children[a].push(b);
        parents[b].push(a);
    }
    for round in 0..10 {
        let down = round % 2 == 0;
        let range: Vec<usize> = if down {
            (0..depth).collect()
        } else {
            (0..depth).rev().collect()
        };
        for l in range {
            let slots = &order[l];
            let desired: Vec<i32> = slots
                .iter()
                .map(|&it| {
                    if let Some(u) = items[it].real.and_then(|v| anchor[v]) {
                        return items[u].x - (items[u].w + items[it].w) / 2 - SIBLING_GAP;
                    }
                    let near: Vec<i32> = if round >= 6 {
                        parents[it]
                            .iter()
                            .chain(&children[it])
                            .map(|&o| items[o].x)
                            .collect()
                    } else if down {
                        parents[it].iter().map(|&o| items[o].x).collect()
                    } else {
                        children[it].iter().map(|&o| items[o].x).collect()
                    };
                    if near.is_empty() {
                        items[it].x
                    } else {
                        near.iter().sum::<i32>() / count(near.len())
                    }
                })
                .collect();
            let gaps: Vec<i32> = slots
                .windows(2)
                .map(|w| min_dist(&items[w[0]], &items[w[1]]))
                .collect();
            let placed = pav(&desired, &gaps);
            for (&it, x) in slots.iter().zip(placed) {
                items[it].x = x;
            }
        }
    }
    (parents, children)
}

/// A fork or join bar alone in its layer spans the arrows it joins.
pub(super) fn span_bars(
    items: &mut [Item],
    order: &[Vec<usize>],
    layer: &[usize],
    shapes: &[Shape],
    parents: &[Vec<usize>],
    children: &[Vec<usize>],
) {
    for v in 0..shapes.len() {
        if shapes[v] != Shape::Bar || order[layer[v]].len() != 1 {
            continue;
        }
        let xs: Vec<i32> = parents[v]
            .iter()
            .chain(&children[v])
            .map(|&o| items[o].x)
            .collect();
        if let (Some(&lo), Some(&hi)) = (xs.iter().min(), xs.iter().max()) {
            items[v].w = items[v].w.max(hi - lo + 28);
            items[v].x = (lo + hi) / 2;
        }
    }
}
