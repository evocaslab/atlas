//! From layout space to drawn space: the routed level turned by the chart's direction into a `Drawing`, with the
//! lanes' bands.
//!
//! Layout space has x across the layers and y along them; drawn space is the picture's, top-down or left to right.

use std::collections::BTreeMap;

use super::size::ICON;
use super::{
    Band, Boxed, Direction, Drawing, Grid, LANE_GAP, LINE, Placed, Routed, Rows, count, widest,
};

/// A point of layout space (x across the layer, y along the layers) in drawn space, for a level `total` long.
pub(super) const fn to_drawn(direction: Direction, total: i32, (x, y): (i32, i32)) -> (i32, i32) {
    match direction {
        Direction::Tb => (x, y),
        Direction::Bt => (x, total - y),
        Direction::Lr => (y, x),
        Direction::Rl => (total - y, x),
    }
}

/// Into drawn space.
pub(super) fn into_drawn(
    grid: &Grid<'_>,
    rows: &Rows,
    sizes: &[Boxed],
    nested: BTreeMap<usize, Drawing>,
    lane_titles: &[Vec<String>],
    band_x: &[(usize, i32, i32)],
    out: Routed,
) -> Drawing {
    let (direction, total, sideways) = (grid.chart.direction, rows.total, grid.sideways);
    let map = |p: (i32, i32)| to_drawn(direction, total, p);
    let bands = bands(grid, rows, lane_titles, band_x, &out);
    let mut boxes = Vec::new();
    for it in grid.items {
        if let Some(v) = it.real {
            let cy = rows.centre(it.layer);
            let (px, py) = map((it.x, cy));
            let (w, h) = if sideways { (it.h, it.w) } else { (it.w, it.h) };
            boxes.push(Placed {
                node: grid.g.members[v],
                x: px,
                y: py,
                w,
                h,
                lines: sizes[v].lines.clone(),
            });
        }
    }
    let routes = out
        .routes
        .into_iter()
        .map(|(kind, pts)| (kind, pts.into_iter().map(map).collect()))
        .collect();
    let labels = out
        .labels
        .into_iter()
        .map(|(x, y, vertical, lines)| {
            let (px, py) = map((x, y));
            (px, py, vertical != sideways, lines)
        })
        .collect();
    Drawing {
        boxes,
        routes,
        route_edge: out.route_edge,
        labels,
        label_edge: out.label_edge,
        seats: Vec::new(),
        key: Vec::new(),
        bands,
        nested,
        ports: out.port_routes,
        headless: out.headless,
    }
}

/// The lanes' bands in drawn space. The bands reach from the header to below the last box and out to every loop lane
/// at the sides.
fn bands(
    grid: &Grid<'_>,
    rows: &Rows,
    lane_titles: &[Vec<String>],
    band_x: &[(usize, i32, i32)],
    out: &Routed,
) -> Vec<Band> {
    let (chart, sideways) = (grid.chart, grid.sideways);
    let mut bands = Vec::new();
    if band_x.is_empty() {
        return bands;
    }
    let rect = |a: (i32, i32), b: (i32, i32)| {
        let (p, q) = (
            to_drawn(chart.direction, rows.total, a),
            to_drawn(chart.direction, rows.total, b),
        );
        (p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1))
    };
    let icon_of = |l: usize| {
        let lane = chart.lanes.get(l)?;
        lane.icon.clone()
    };
    let head = band_x
        .iter()
        .map(|&(l, ..)| {
            let icon = if icon_of(l).is_some() { ICON } else { 0 };
            if sideways {
                widest(&lane_titles[l]) + 20 + icon
            } else {
                (count(lane_titles[l].len()) * LINE).max(icon) + 12
            }
        })
        .max()
        .unwrap_or(0);
    let mut lo = band_x.first().map_or(0, |b| b.1);
    let mut hi = band_x.last().map_or(0, |b| b.2);
    let mut bottom = 0;
    for (_, pts) in &out.routes {
        for &(x, y) in pts {
            lo = lo.min(x - 12);
            hi = hi.max(x + 12);
            bottom = bottom.max(y + 12);
        }
    }
    for it in grid.items {
        bottom = bottom.max(rows.layer_top[it.layer] + rows.layer_h[it.layer] + 16);
    }
    for (x, y, vertical, lines) in &out.labels {
        // Labels are in layout space: a vertical label is wide across the layer.
        let w = widest(lines) + 10;
        if *vertical != sideways || !sideways {
            lo = lo.min(x - w);
            hi = hi.max(x + w);
        }
        bottom = bottom.max(y + 12);
    }
    let last = band_x.len() - 1;
    for (k, &(l, x0, x1)) in band_x.iter().enumerate() {
        let x0 = if k == 0 { lo } else { x0 - LANE_GAP / 4 };
        let x1 = if k == last { hi } else { x1 + LANE_GAP / 4 };
        bands.push(Band {
            id: chart.lanes.get(l).map(|x| x.id.clone()),
            body: rect((x0, -head - 10), (x1, bottom)),
            head: rect((x0, -head - 10), (x1, -10)),
            title: lane_titles[l].clone(),
            icon: icon_of(l),
        });
    }
    bands
}
