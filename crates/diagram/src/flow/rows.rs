//! A long chart cut into rows (`wrap`): where to cut it, and how the laid out pieces are put together.
//!
//! A cut is made only where exactly one arrow crosses, from the last step of a row to the first step of the next, so
//! the arrow that joins two rows leaves the end of one and enters the start of the next through empty space. Each row
//! is laid out like a chart of its own. Rows stack below each other when the layers run sideways, and stand side by
//! side when they run downwards. Charts with partitions are not cut.

use std::collections::BTreeSet;

use super::order::{back_edges, layers};
use super::route::{label_lines, line_of};
use super::{Direction, Drawing, FlowChart, Placed, Shape, Tree, bounds, graph::level_graph};

/// From the end of a row to the joining arrow's turn.
const TURN: i32 = 20;
/// Between two rows: room for the joining arrow and its label.
const ROW_GAP: i32 = 56;
/// The widest label on a joining arrow.
const JOIN_LABEL: i32 = 150;

/// The arrow that joins a row to the next one.
#[derive(Debug, Clone, Copy)]
pub(super) struct Join {
    /// The chart edge.
    edge: usize,
    /// The chart node it leaves.
    from: usize,
    /// The chart node it enters.
    to: usize,
}

/// The rows of a chart: the top-level nodes of each, and the arrow from each row to the next.
#[derive(Debug)]
pub(super) struct Plan {
    pub(super) rows: Vec<BTreeSet<usize>>,
    joins: Vec<Join>,
}

/// A chart that should be cut into rows and cannot be: it has partitions, or no single arrow to cut at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct NoCut;

/// Where to cut `chart` into rows of about `chart.wrap` layers; `Ok(None)` when it is not asked for or one row holds
/// it all.
pub(super) fn plan(chart: &FlowChart, t: &Tree) -> Result<Option<Plan>, NoCut> {
    let Some(per_row) = chart
        .wrap
        .and_then(|n| usize::try_from(n).ok())
        .filter(|&n| n > 0)
    else {
        return Ok(None);
    };
    if !chart.lanes.is_empty() {
        return Err(NoCut);
    }
    let g = level_graph(chart, t, None);
    let pairs: Vec<(usize, usize)> = g.edges.iter().map(|&(a, b, _)| (a, b)).collect();
    let starts: Vec<usize> = (0..g.members.len())
        .filter(|&v| g.shapes[v] == Shape::Initial)
        .collect();
    let back = back_edges(g.members.len(), &pairs, &starts);
    let mut layer = layers(&pairs, &back, &g.anchor, false);
    // A side input (nothing points to it) goes to the row of the step it feeds, not to the first one.
    for v in 0..g.members.len() {
        if g.shapes[v] == Shape::Initial || pairs.iter().any(|&(_, b)| b == v) {
            continue;
        }
        if let Some(first) = pairs.iter().filter(|p| p.0 == v).map(|p| layer[p.1]).min() {
            layer[v] = first.saturating_sub(1);
        }
    }
    for v in 0..g.members.len() {
        if let Some(u) = g.anchor[v] {
            layer[v] = layer[u];
        }
    }
    let end = layer.iter().max().map_or(0, |last| last + 1);
    if end <= per_row {
        return Ok(None);
    }

    // The join that a cut before layer `c` would draw, for a row that starts at layer `start`.
    let join_at =
        |start: usize, c: usize| -> Option<Join> {
            let mut crossing = pairs
                .iter()
                .enumerate()
                .filter(|&(_, &(a, b))| layer[a].min(layer[b]) < c && c <= layer[a].max(layer[b]));
            let (k, &(a, b)) = crossing.next()?;
            if crossing.next().is_some() || back[k] || layer[a] + 1 != c || layer[b] != c {
                return None;
            }
            // Another arrow into the target would push it past the start of its row.
            if pairs
                .iter()
                .enumerate()
                .any(|(j, p)| j != k && p.1 == b && !back[j])
                || layer[a] < start
            {
                return None;
            }
            let edge = g.edges[k].2;
            let e = &chart.edges[edge];
            let (from, to) = (g.members[a], g.members[b]);
            // Both ends are top-level boxes, not states inside a composite one.
            (t.index.get(&e.from) == Some(&from) && t.index.get(&e.to) == Some(&to))
                .then_some(Join { edge, from, to })
        };

    let mut cuts = vec![0];
    let mut joins = Vec::new();
    let mut start = 0;
    while end - start > per_row {
        let fits = (start + 1..=start + per_row).rev();
        let longer = start + per_row + 1..end;
        let Some((c, join)) = fits
            .chain(longer)
            .find_map(|c| join_at(start, c).map(|j| (c, j)))
        else {
            break;
        };
        cuts.push(c);
        joins.push(join);
        start = c;
    }
    if joins.is_empty() {
        return Err(NoCut);
    }
    cuts.push(end);
    let rows = cuts
        .windows(2)
        .map(|w| {
            (0..g.members.len())
                .filter(|&v| (w[0]..w[1]).contains(&layer[v]))
                .map(|v| g.members[v])
                .collect()
        })
        .collect();
    Ok(Some(Plan { rows, joins }))
}

/// A point as (along the flow, across it).
const fn turned(direction: Direction, (x, y): (i32, i32)) -> (i32, i32) {
    match direction {
        Direction::Lr => (x, y),
        Direction::Rl => (-x, y),
        Direction::Tb => (y, x),
        Direction::Bt => (-y, x),
    }
}

/// [`turned`] back to drawn coordinates.
const fn upright(direction: Direction, (along, across): (i32, i32)) -> (i32, i32) {
    match direction {
        Direction::Lr => (along, across),
        Direction::Rl => (-along, across),
        Direction::Tb => (across, along),
        Direction::Bt => (across, -along),
    }
}

/// The least and most of a drawing along the flow and across it: (along, across, along, across).
fn extent(direction: Direction, d: &Drawing) -> (i32, i32, i32, i32) {
    let (x0, y0, x1, y1) = bounds(d);
    let (p, q) = (turned(direction, (x0, y0)), turned(direction, (x1, y1)));
    (p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1))
}

fn shift(d: &mut Drawing, dx: i32, dy: i32) {
    for b in &mut d.boxes {
        b.x += dx;
        b.y += dy;
    }
    for (_, pts) in &mut d.routes {
        for p in pts {
            p.0 += dx;
            p.1 += dy;
        }
    }
    for l in &mut d.labels {
        l.0 += dx;
        l.1 += dy;
    }
}

/// Half the length of a box along the flow.
const fn half(direction: Direction, b: &Placed) -> i32 {
    match direction {
        Direction::Lr | Direction::Rl => b.w / 2,
        Direction::Tb | Direction::Bt => b.h / 2,
    }
}

/// Put the laid out rows one after another across the flow, and draw the arrows that join them.
pub(super) fn compose(chart: &FlowChart, plan: &Plan, rows: Vec<Drawing>) -> Drawing {
    let direction = chart.direction;
    let mut all = Drawing::default();
    // Per row: its end along the flow and the middle of the gap above it.
    let mut ends = Vec::new();
    let mut gaps = Vec::new();
    let mut across = 0;
    for mut row in rows {
        let (along0, across0, along1, across1) = extent(direction, &row);
        let (dx, dy) = upright(direction, (-along0, across - across0));
        shift(&mut row, dx, dy);
        ends.push(along1 - along0);
        gaps.push(across - ROW_GAP / 2);
        across += across1 - across0 + ROW_GAP;

        let base = all.routes.len();
        all.boxes.append(&mut row.boxes);
        all.routes.append(&mut row.routes);
        all.route_edge.append(&mut row.route_edge);
        all.labels.append(&mut row.labels);
        all.label_edge.append(&mut row.label_edge);
        all.headless.extend(row.headless.iter().map(|i| i + base));
        all.nested.append(&mut row.nested);
    }
    for (i, join) in plan.joins.iter().enumerate() {
        let find = |node: usize| all.boxes.iter().find(|b| b.node == node);
        let (Some(from), Some(to)) = (find(join.from), find(join.to)) else {
            continue;
        };
        let a = turned(direction, (from.x, from.y));
        let b = turned(direction, (to.x, to.y));
        let (out, back, gap) = (ends[i] + TURN, -TURN, gaps[i + 1]);
        let points = [
            (a.0 + half(direction, from), a.1),
            (out, a.1),
            (out, gap),
            (back, gap),
            (back, b.1),
            (b.0 - half(direction, to), b.1),
        ];
        let e = &chart.edges[join.edge];
        all.routes.push((
            line_of(e),
            points.into_iter().map(|p| upright(direction, p)).collect(),
        ));
        all.route_edge.push(Some(join.edge));
        // An unlabelled arrow wraps to one empty line, which would be drawn as an empty framed box.
        if !e.label.is_empty() {
            let lines = label_lines(e, JOIN_LABEL);
            let (x, y) = upright(direction, (i32::midpoint(out, back), gap));
            let vertical = matches!(direction, Direction::Tb | Direction::Bt);
            all.labels.push((x, y, vertical, lines));
            all.label_edge.push(join.edge);
        }
    }
    all
}
