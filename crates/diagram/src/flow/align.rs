//! The horizontal passes of the layout: they move slots sideways so arrows run straight.
//!
//! `pav` keeps a row in order with its least gaps while each slot gets as near its wanted x as it can; the straighten
//! passes line up long arrows and linked boxes on one x where the rows have room. The rows and slots come from the
//! layering and ordering; this module only changes x.

use super::{Graph, Item, Shape, min_dist};

/// Move the pass-through points of each long arrow to one x, when every row has room for it there.
pub(super) fn straighten_chains(
    items: &mut [Item],
    order: &[Vec<usize>],
    chains: &[Option<Vec<usize>>],
) {
    for chain in chains.iter().flatten() {
        if chain.len() < 4 {
            continue;
        }
        let all = &chain[1..chain.len() - 1];
        // The longest run of points that can share an x goes first, then the rest: as few sideways steps as fit.
        let mut start = 0;
        while start < all.len() {
            let mut moved = false;
            for end in (start + 2..=all.len()).rev() {
                if straighten_run(
                    items,
                    order,
                    &all[start..end],
                    [chain[0], chain[chain.len() - 1]],
                ) {
                    start = end;
                    moved = true;
                    break;
                }
            }
            if !moved {
                start += 1;
            }
        }
    }
}

/// Give a run of pass-through points one x taken from the run or the arrow's ends; false when no x fits every row.
fn straighten_run(
    items: &mut [Item],
    order: &[Vec<usize>],
    inner: &[usize],
    ends: [usize; 2],
) -> bool {
    {
        let fits = |items: &[Item], x: i32| {
            inner.iter().all(|&i| {
                let row = &order[items[i].layer];
                let Some(at) = row.iter().position(|&o| o == i) else {
                    return false;
                };
                let left_ok =
                    at == 0 || items[row[at - 1]].x + min_dist(&items[row[at - 1]], &items[i]) <= x;
                let right_ok = row
                    .get(at + 1)
                    .is_none_or(|&r| x + min_dist(&items[i], &items[r]) <= items[r].x);
                left_ok && right_ok
            })
        };
        let cost =
            |items: &[Item], x: i32| inner.iter().map(|&i| (items[i].x - x).abs()).sum::<i32>();
        let best = inner
            .iter()
            .chain(&ends)
            .map(|&i| items[i].x)
            .filter(|&x| fits(items, x))
            .min_by_key(|&x| cost(items, x));
        if let Some(x) = best {
            for &i in inner {
                items[i].x = x;
            }
        }
        best.is_some()
    }
}

pub(super) fn pav(desired: &[i32], gaps: &[i32]) -> Vec<i32> {
    // Isotonic regression of desired_i - offset_i, where offset is the cumulative minimal distance.
    let mut offset = vec![0; desired.len()];
    for i in 1..desired.len() {
        offset[i] = offset[i - 1] + gaps[i - 1];
    }
    let mut blocks: Vec<(i64, i64, usize)> = Vec::new(); // (sum, count, start)
    for (i, d) in desired.iter().enumerate() {
        blocks.push((i64::from(d - offset[i]), 1, i));
        while blocks.len() > 1 {
            let (s2, c2, _) = blocks[blocks.len() - 1];
            let (s1, c1, _) = blocks[blocks.len() - 2];
            if s1 / c1 > s2 / c2 {
                blocks.pop();
                if let Some(last) = blocks.last_mut() {
                    last.0 += s2;
                    last.1 += c2;
                }
            } else {
                break;
            }
        }
    }
    let mut out = vec![0; desired.len()];
    for (b, &(s, c, start)) in blocks.iter().enumerate() {
        let end = blocks.get(b + 1).map_or(desired.len(), |n| n.2);
        let level = i32::try_from(s.div_euclid(c)).unwrap_or(0);
        for i in start..end {
            out[i] = level + offset[i];
        }
    }
    out
}

/// Line up linked slots on one x where their rows have room, so an arrow runs straight instead of making a small
/// sideways jog. First each run of slots linked one to one (a chain of boxes) moves to one x as a whole; then a single
/// slot moves to the x of one of its neighbours when that lines it up with more of them than before. Every move adds
/// aligned links, so the pass ends. Frozen slots (notes and the boxes they explain) stay put; bars do not count as
/// neighbours. A box never moves into the way of a branch that leaves a diamond (`diamond` marks them) by its side
/// corner. `bands` holds each lane's (lane, x0, x1) when lanes are drawn.
fn align_links(
    items: &mut [Item],
    order: &[Vec<usize>],
    links: &[(usize, usize)],
    fixed: &Fixed<'_>,
    bands: &[(usize, i32, i32)],
) {
    let a = Aligner::new(items.len(), order, links, fixed, bands);
    for run in a.runs() {
        a.align_run(items, &run);
    }
    a.align_singles(items);
}

/// The fixed inputs of `align_links`: the rows, each slot's linked neighbours (bars left out) and place in its row,
/// what may not move, and the lane bands.
struct Aligner<'a> {
    order: &'a [Vec<usize>],
    fixed: &'a Fixed<'a>,
    bands: &'a [(usize, i32, i32)],
    parents: Vec<Vec<usize>>,
    children: Vec<Vec<usize>>,
    /// Each slot's (row, index in the row).
    slot: Vec<(usize, usize)>,
}

impl<'a> Aligner<'a> {
    fn new(
        n: usize,
        order: &'a [Vec<usize>],
        links: &[(usize, usize)],
        fixed: &'a Fixed<'a>,
        bands: &'a [(usize, i32, i32)],
    ) -> Self {
        let mut parents: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
        for &(a, b) in links
            .iter()
            .filter(|&&(a, b)| !fixed.bar[a] && !fixed.bar[b])
        {
            children[a].push(b);
            parents[b].push(a);
        }
        let mut slot = vec![(0, 0); n];
        for (l, row) in order.iter().enumerate() {
            for (at, &i) in row.iter().enumerate() {
                slot[i] = (l, at);
            }
        }
        Self {
            order,
            fixed,
            bands,
            parents,
            children,
            slot,
        }
    }

    /// The slots linked to `i`, parents then children.
    fn near(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        self.parents[i].iter().chain(&self.children[i]).copied()
    }

    /// How many of the slots linked to `i` stand at `x`.
    fn aligned(&self, items: &[Item], i: usize, x: i32) -> usize {
        self.near(i).filter(|&o| items[o].x == x).count()
    }

    /// Whether slot `i` may stand at `x`: room beside its row neighbours, inside its band, out of a side branch's way.
    fn fits(&self, items: &[Item], i: usize, x: i32) -> bool {
        if self.fixed.frozen[i] || self.order.iter().all(|r| !r.contains(&i)) {
            return items[i].x == x;
        }
        let (l, at) = self.slot[i];
        let row = &self.order[l];
        let it = &items[i];
        let left = at == 0 || items[row[at - 1]].x + min_dist(&items[row[at - 1]], it) <= x;
        let right = row
            .get(at + 1)
            .is_none_or(|&r| x + min_dist(it, &items[r]) <= items[r].x);
        let (lo, hi) = self
            .bands
            .iter()
            .find(|b| b.0 == it.lane)
            .map_or((i32::MIN, i32::MAX), |b| {
                (b.1 + 12 + it.w / 2, b.2 - 12 - it.w / 2)
            });
        let in_way = |x: i32| {
            it.real.is_some()
                && row
                    .iter()
                    .filter(|&&d| self.fixed.diamond[d] && d != i)
                    .any(|&d| {
                        let half = items[d].w / 2;
                        self.children[d].iter().filter(|&&c| c != i).any(|&c| {
                            let tx = items[c].x;
                            let cx = items[d].x + half * (tx - items[d].x).signum();
                            (tx - items[d].x).abs() > half + 4
                                && x + it.w / 2 > cx.min(tx)
                                && x - it.w / 2 < cx.max(tx)
                        })
                    })
        };
        left && right && lo <= x && x <= hi && (in_way(it.x) || !in_way(x))
    }

    /// Runs of slots linked one to one, top to bottom; frozen slots end a run.
    fn runs(&self) -> Vec<Vec<usize>> {
        let (parents, children, frozen) = (&self.parents, &self.children, self.fixed.frozen);
        let mut runs: Vec<Vec<usize>> = Vec::new();
        for row in self.order {
            for &i in row {
                let continues = parents[i].len() == 1 && children[parents[i][0]].len() == 1;
                if continues || frozen[i] {
                    continue;
                }
                let mut run = vec![i];
                let mut at = i;
                while children[at].len() == 1 {
                    let c = children[at][0];
                    if parents[c].len() != 1 || frozen[c] {
                        break;
                    }
                    run.push(c);
                    at = c;
                }
                if run.len() > 1 {
                    runs.push(run);
                }
            }
        }
        runs
    }

    /// How many links of `run` line up with every slot at `x` (each at its own x when `None`).
    fn run_score(&self, items: &[Item], run: &[usize], x: Option<i32>) -> usize {
        run.iter()
            .map(|&i| self.aligned(items, i, x.unwrap_or(items[i].x)))
            .sum()
    }

    /// Move a whole run to the one x of a member or neighbour that lines up the most links, if that adds any.
    fn align_run(&self, items: &mut [Item], run: &[usize]) {
        let now = self.run_score(items, run, None);
        let best = run
            .iter()
            .flat_map(|&i| std::iter::once(i).chain(self.near(i)))
            .map(|o| items[o].x)
            .filter(|&x| run.iter().all(|&i| self.fits(items, i, x)))
            .map(|x| {
                let shift: i32 = run.iter().map(|&i| (items[i].x - x).abs()).sum();
                (self.run_score(items, run, Some(x)), -shift, -x)
            })
            .max();
        if let Some((_, _, neg_x)) = best.filter(|b| b.0 > now) {
            for &i in run {
                items[i].x = -neg_x;
            }
        }
    }

    /// Move single slots to a neighbour's x while that lines up more links, until nothing moves.
    fn align_singles(&self, items: &mut [Item]) {
        for _ in 0..items.len() {
            let mut moved = false;
            for row in self.order {
                for &i in row {
                    let now = self.aligned(items, i, items[i].x);
                    // Most links lined up, then the shortest move, then the leftmost x.
                    let best = self
                        .near(i)
                        .map(|o| items[o].x)
                        .filter(|&x| self.fits(items, i, x))
                        .map(|x| (self.aligned(items, i, x), -(x - items[i].x).abs(), -x))
                        .max();
                    if let Some((_, _, neg_x)) = best.filter(|b| b.0 > now) {
                        items[i].x = -neg_x;
                        moved = true;
                    }
                }
            }
            if !moved {
                break;
            }
        }
    }
}

/// What `align_links` may not move: notes and the boxes they explain (`frozen`), bars, and which slots are diamonds.
struct Fixed<'a> {
    frozen: &'a [bool],
    bar: &'a [bool],
    diamond: &'a [bool],
}

/// Arrows that would make a small sideways jog between two boxes run straight where the rows allow it.
pub(super) fn straighten_jogs(
    items: &mut [Item],
    order: &[Vec<usize>],
    links: &[(usize, usize)],
    g: &Graph,
    band_x: &[(usize, i32, i32)],
) {
    let of_shape = |f: &dyn Fn(Shape) -> bool| -> Vec<bool> {
        items
            .iter()
            .map(|it| it.real.is_some_and(|v| f(g.shapes[v])))
            .collect()
    };
    let bar = of_shape(&|s| s == Shape::Bar);
    let diamond = of_shape(&Shape::diamond);
    let mut frozen = of_shape(&|s| s == Shape::Note);
    for u in g.anchor.iter().flatten() {
        frozen[*u] = true;
    }
    let fixed = Fixed {
        frozen: &frozen,
        bar: &bar,
        diamond: &diamond,
    };
    align_links(items, order, links, &fixed, band_x);
}
