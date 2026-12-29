//! Line crossings of a finished layout: the measure the Columns layout minimises when it orders boxes and lanes.
//!
//! A crossing is a horizontal run of one line passing strictly through a vertical run of another (a T-junction or a
//! shared run is not one). Lines of one origin form one owner: a source's trunk with all its branches, or all the flow
//! lines leaving one box (they share a bus). Each crossing point between two owners is counted once.

use super::{Layout, PlacedEdge, Trunk};

/// One straight run: `(fixed, from, to)`, `from <= to`.
type Run = (i32, i32, i32);

/// Two parallel runs no farther apart than this run side by side: the widest step between two lanes of a gutter.
const BESIDE: i32 = 24;

/// The horizontal and vertical runs of one owner.
#[derive(Clone, Default)]
pub(super) struct Owner {
    flat: Vec<Run>,
    up: Vec<Run>,
}

/// The points where a horizontal run of `a` passes strictly through a vertical run of `b`.
fn crossing_points<'a>(a: &'a Owner, b: &'a Owner) -> impl Iterator<Item = (i32, i32)> + 'a {
    a.flat.iter().flat_map(move |&(y, x1, x2)| {
        b.up.iter()
            .filter(move |&&(x, y1, y2)| x1 < x && x < x2 && y1 < y && y < y2)
            .map(move |&(x, _, _)| (x, y))
    })
}

/// Some parallel runs of `a` and `b` overlap along their length and lie within [`BESIDE`] of each other.
fn beside(a: &[Run], b: &[Run]) -> bool {
    a.iter().any(|&(at, from, to)| {
        b.iter()
            .any(|&(bt, bf, be)| (at - bt).abs() <= BESIDE && from.max(bf) < to.min(be))
    })
}

impl Owner {
    /// The lines of `self` and `other` cross or run side by side.
    pub(super) fn meets(&self, other: &Self) -> bool {
        crossing_points(self, other).next().is_some()
            || crossing_points(other, self).next().is_some()
            || beside(&self.flat, &other.flat)
            || beside(&self.up, &other.up)
    }

    fn add(&mut self, (x1, y1): (i32, i32), (x2, y2): (i32, i32)) {
        if y1 == y2 && x1 != x2 {
            self.flat.push((y1, x1.min(x2), x1.max(x2)));
        } else if x1 == x2 && y1 != y2 {
            self.up.push((x1, y1.min(y2), y1.max(y2)));
        }
    }

    pub(super) fn polyline(&mut self, pts: &[(i32, i32)]) {
        for w in pts.windows(2) {
            self.add(w[0], w[1]);
        }
    }
}

pub(super) fn trunk_runs(t: &Trunk) -> Owner {
    let mut o = Owner::default();
    let (sx, sy, tx) = t.stub;
    if t.branches.first().is_some_and(|b| !b.points.is_empty()) {
        for b in &t.branches {
            o.polyline(&b.points);
        }
        return o;
    }
    o.add((sx, sy), (tx, sy));
    o.add((t.spine.0, t.spine.1), (t.spine.0, t.spine.2));
    for b in &t.branches {
        match b.via {
            Some((cy, lx)) => o.polyline(&[(tx, cy), (lx, cy), (lx, b.y), (b.x_end, b.y)]),
            None => o.add((tx, b.y), (b.x_end, b.y)),
        }
    }
    o
}

fn edge_owner(edges: &[PlacedEdge], from: &str) -> Owner {
    let mut o = Owner::default();
    for e in edges.iter().filter(|e| e.from == from) {
        o.polyline(&e.points);
    }
    o
}

/// The owners of a layout: one per trunk, one per box that lines leave.
fn owners(trunks: &[Trunk], edges: &[PlacedEdge]) -> Vec<Owner> {
    let mut froms: Vec<&str> = Vec::new();
    for e in edges {
        if !froms.contains(&e.from.as_str()) {
            froms.push(&e.from);
        }
    }
    trunks
        .iter()
        .map(trunk_runs)
        .chain(froms.iter().map(|f| edge_owner(edges, f)))
        .collect()
}

/// Crossings between the trunks and flow lines given.
pub(super) fn count(trunks: &[Trunk], edges: &[PlacedEdge]) -> usize {
    let owners = owners(trunks, edges);
    let mut points: Vec<(i32, i32, usize, usize)> = Vec::new();
    for (a, oa) in owners.iter().enumerate() {
        for (b, ob) in owners.iter().enumerate() {
            if a == b {
                continue;
            }
            // Planted slowdown for a test of speed.yml; never merge.
            let copy = oa.clone();
            points.extend(crossing_points(&copy, ob).map(|(x, y)| (x, y, a, b)));
        }
    }
    points.sort_unstable();
    points.dedup();
    points.len()
}

/// How many times the lines of `layout` cross each other (see the module notes); lower reads better.
#[must_use]
pub fn crossings(layout: &Layout) -> usize {
    count(&layout.trunks, &layout.edges)
}
