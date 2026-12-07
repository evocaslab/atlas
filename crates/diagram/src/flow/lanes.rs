//! Lanes (partitions, swimlanes) in layout space: which lane each box belongs to, and the band each lane takes.
//!
//! Only the top level of a chart has lanes. The bands in drawn space, which also reach the loop lanes at the sides,
//! are made after the routing.

use super::size::ICON;
use super::{FlowChart, Graph, Item, LANE_GAP, LINE, count, plain, widest, wrap};

/// Lanes (top level only, `laned`): the index of each member's partition; members without one go to an extra lane at
/// the end, an attached note to its box's lane.
pub(super) fn lane_index(chart: &FlowChart, g: &Graph, laned: bool) -> Vec<usize> {
    let lane_count = chart.lanes.len();
    let mut lane_of: Vec<usize> = g
        .members
        .iter()
        .map(|&m| {
            chart.nodes[m]
                .lane
                .as_ref()
                .and_then(|l| chart.lanes.iter().position(|x| &x.id == l))
                .unwrap_or(lane_count)
        })
        .collect();
    for (v, a) in g.anchor.iter().enumerate() {
        if let Some(u) = *a {
            lane_of[v] = lane_of[u];
        }
    }
    if !laned {
        lane_of.fill(0);
    }
    lane_of
}

/// Each lane's (lane, x0, x1) in layout space.
type BandX = Vec<(usize, i32, i32)>;

/// Lanes: each partition becomes one band; the bands are shifted apart so none overlaps the next. Returns the title
/// lines of every lane (the extra lane last) and the bands drawn (none unless `laned`).
pub(super) fn lane_bands(
    chart: &FlowChart,
    items: &mut [Item],
    laned: bool,
    sideways: bool,
) -> (Vec<Vec<String>>, BandX) {
    let lane_titles: Vec<Vec<String>> = (0..=chart.lanes.len())
        .map(|l| {
            chart.lanes.get(l).map_or_else(Vec::new, |x| {
                wrap(&plain(&x.title), if sideways { 150 } else { 220 })
            })
        })
        .collect();
    let mut band_x: BandX = Vec::new();
    if laned {
        let mut cursor = 0;
        for (l, title) in lane_titles.iter().enumerate() {
            let mine: Vec<usize> = (0..items.len()).filter(|&i| items[i].lane == l).collect();
            if mine.is_empty() {
                continue;
            }
            let lo = mine
                .iter()
                .map(|&i| items[i].x - items[i].w / 2)
                .min()
                .unwrap_or(0);
            let hi = mine
                .iter()
                .map(|&i| items[i].x + items[i].w / 2)
                .max()
                .unwrap_or(0);
            let icon = chart.lanes.get(l).is_some_and(|x| x.icon.is_some());
            let need = if sideways {
                (count(title.len()) * LINE).max(if icon { ICON } else { 0 }) + 12
            } else {
                widest(title) + 24 + if icon { ICON } else { 0 }
            };
            let width = (hi - lo + 2 * 12).max(need);
            let shift = cursor + (width - (hi - lo)) / 2 - lo;
            for &i in &mine {
                items[i].x += shift;
            }
            band_x.push((l, cursor, cursor + width));
            cursor += width + LANE_GAP / 2;
        }
    }
    (lane_titles, band_x)
}
