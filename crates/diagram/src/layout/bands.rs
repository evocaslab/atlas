//! The portrait arrangement: the roles as horizontal bands (sources on top, then collectors, results, consumers),
//! boxes left to right in rows of a fixed grid, lines routed through the horizontal gaps between rows and the vertical
//! channels between the grid's slots.
//!
//! Routing is decided on the grid first (which gap and channel each line uses, one lane per origin in each, so the
//! lines of one origin share a bus), then the gaps get the height their lanes need, then the points are written. A
//! line leaves its box from the bottom side and enters the target from the top: into the next row straight through
//! the gap between them, anywhere else through a channel.

use super::{
    Branch, ColumnItem, GROUP_HEAD, GROUP_PAD, Group, LabelTurn, MARGIN, Model, Node, Placed,
    PlacedEdge, PlacedGroup, PlacedNode, Rect, Shape, Source, Spacing, TOP, Trunk, UNKNOWN_ID,
    box_height, levels_below, line_color, n, source_items, text_room, wrap,
};
use crate::metrics;
use crate::model::Edge;

/// The canvas width of the portrait layout.
const BAND_W: i32 = 760;
/// Boxes per row.
const SLOTS: usize = 3;
/// The narrowest channel between two slots.
const MIN_CHANNEL: i32 = 40;
/// The narrowest box.
const MIN_BOX: i32 = 110;
/// Distance between two lanes of a gap or a channel.
const LANE: i32 = 8;
/// Extra room above a wrapped row that lines enter, so the final piece is longer than its arrow head.
const WRAP_ROOM: i32 = 8;
/// Room for a band's heading.
const HEAD_H: i32 = 24;
/// A line leaves its box this far left of the box's middle; lines land right of the middle.
const EXIT_DX: i32 = 24;

/// What the portrait (and the layered) arrangement needs from [`super::layout_in`].
pub(super) struct Input<'a, 'm> {
    pub model: &'m Model,
    pub sources: &'a [Source<'m>],
    pub unknown_targets: &'a [&'m Node],
    pub targets_of: &'a dyn Fn(&str) -> Vec<&'m Node>,
    /// Collectors, results, consumers.
    pub roles: [Vec<ColumnItem>; 3],
}

/// One row of boxes: they share a band and the same containers.
struct Row {
    band: usize,
    items: Vec<ColumnItem>,
}

/// How a line gets from its origin's row to its target's row.
#[derive(Clone, Copy)]
enum Route {
    /// The target's row is right below: through the gap between them.
    Direct,
    /// Down (or up) the channel left of this slot.
    Channel(usize),
}

/// One line to draw: a trunk branch (`edge: None`) or a flow line (the index into the live edges).
struct Wire {
    origin: String,
    target: String,
    edge: Option<usize>,
    exit_gap: usize,
    entry_gap: usize,
    route: Route,
    /// Where it lands among the lines into its target.
    landing: usize,
    /// It goes to the same or an earlier row.
    back: bool,
}

/// Lanes: one per origin, in the order of first use.
fn lane(list: &mut Vec<String>, origin: &str) -> usize {
    list.iter().position(|o| o == origin).unwrap_or_else(|| {
        list.push(origin.to_owned());
        list.len() - 1
    })
}

/// Cut a band into rows: at most [`SLOTS`] boxes, a new row when the containers change.
fn rows_of(bands: Vec<Vec<ColumnItem>>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for (band, items) in bands.into_iter().enumerate() {
        let mut cur: Vec<ColumnItem> = Vec::new();
        for item in items {
            if cur.len() == SLOTS || cur.last().is_some_and(|p| p.groups != item.groups) {
                rows.push(Row {
                    band,
                    items: std::mem::take(&mut cur),
                });
            }
            cur.push(item);
        }
        if !cur.is_empty() {
            rows.push(Row { band, items: cur });
        }
    }
    rows
}

/// The channel left of slot `k` (1..SLOTS) with the shortest way from slot `a` to slot `b`, preferring one the
/// origin already uses and one with few other origins.
fn pick_channel(chans: &[Vec<String>], origin: &str, a: usize, b: usize) -> usize {
    (1..SLOTS)
        .min_by_key(|&k| {
            let at = |s: usize| n(2 * k).abs_diff(n(2 * s + 1));
            let own = chans[k].iter().any(|o| o == origin);
            let load = if own { 0 } else { 3 * chans[k].len() + 1 };
            (at(a) + at(b), load)
        })
        .unwrap_or(1)
}

/// Where a box sits: `(row, slot)`.
fn cell(rows: &[Row], id: &str) -> Option<(usize, usize)> {
    rows.iter()
        .enumerate()
        .find_map(|(r, row)| row.items.iter().position(|i| i.id == id).map(|s| (r, s)))
}

/// The rows and every line's way through them, decided on the grid before any y is known.
struct Plan<'m> {
    rows: Vec<Row>,
    wires: Vec<Wire>,
    /// Lanes (origins) of each gap; gap `g` is above row `g`.
    gaps: Vec<Vec<String>>,
    /// Lanes of each channel; channel `k` is left of slot `k`.
    chans: Vec<Vec<String>>,
    /// The flow lines between shown boxes.
    live: Vec<&'m Edge>,
}

/// Which gap, channel and lane every line takes.
fn plan<'m>(input: &Input<'_, 'm>, rows: Vec<Row>) -> Plan<'m> {
    let mut pairs: Vec<(String, String, Option<usize>)> = Vec::new();
    for src in input.sources {
        let targets: Vec<&Node> = if src.id == UNKNOWN_ID {
            input.unknown_targets.to_vec()
        } else {
            (input.targets_of)(src.id)
        };
        pairs.extend(
            targets
                .into_iter()
                .map(|t| (src.id.to_owned(), t.id.clone(), None)),
        );
    }
    let live: Vec<&Edge> = input
        .model
        .edges
        .iter()
        .filter(|e| cell(&rows, &e.from).is_some() && cell(&rows, &e.to).is_some())
        .collect();
    pairs.extend(
        live.iter()
            .enumerate()
            .map(|(i, e)| (e.from.clone(), e.to.clone(), Some(i))),
    );
    let mut wires: Vec<Wire> = Vec::new();
    let mut gaps: Vec<Vec<String>> = vec![Vec::new(); rows.len() + 1];
    let mut chans: Vec<Vec<String>> = vec![Vec::new(); SLOTS];
    let mut landings: Vec<String> = Vec::new();
    for (origin, target, edge) in pairs {
        let (Some((row_a, slot_a)), Some((row_b, slot_b))) =
            (cell(&rows, &origin), cell(&rows, &target))
        else {
            continue;
        };
        let landing = landings.iter().filter(|t| **t == target).count();
        landings.push(target.clone());
        let (exit_gap, entry_gap) = (row_a + 1, row_b);
        lane(&mut gaps[exit_gap], &origin);
        let route = if exit_gap == entry_gap {
            Route::Direct
        } else {
            let k = pick_channel(&chans, &origin, slot_a, slot_b);
            lane(&mut chans[k], &origin);
            lane(&mut gaps[entry_gap], &origin);
            Route::Channel(k)
        };
        wires.push(Wire {
            origin,
            target,
            edge,
            exit_gap,
            entry_gap,
            route,
            landing,
            back: row_b <= row_a,
        });
    }
    Plan {
        rows,
        wires,
        gaps,
        chans,
        live,
    }
}

/// The grid across the canvas: the channels get as wide as their lanes need, the boxes take the rest.
struct Grid {
    x0: i32,
    width: i32,
    box_w: i32,
    channel: i32,
    chan_step: i32,
}

impl Grid {
    fn new(groups: &[Group], chans: &[Vec<String>]) -> Self {
        let max_inset = groups
            .iter()
            .map(|g| GROUP_PAD * (1 + n(levels_below(groups, &g.id, 0))))
            .max()
            .unwrap_or(0);
        let x0 = MARGIN.max(max_inset + 6);
        let grid_w = BAND_W - 2 * x0;
        let slots = n(SLOTS);
        let most = n(chans.iter().map(Vec::len).max().unwrap_or(0));
        let widest = (grid_w - slots * MIN_BOX) / (slots - 1);
        let channel = (20 + LANE * (most - 1).max(0)).max(MIN_CHANNEL).min(widest);
        let chan_step = if most > 1 {
            ((channel - 20) / (most - 1)).clamp(2, LANE)
        } else {
            LANE
        };
        Self {
            x0,
            width: grid_w,
            box_w: (grid_w - (slots - 1) * channel) / slots,
            channel,
            chan_step,
        }
    }

    fn slot_x(&self, slot: usize) -> i32 {
        self.x0 + n(slot) * (self.box_w + self.channel)
    }

    /// Lane `j` of the channel left of slot `k`: the middle first, then alternately right and left.
    fn lane_x(&self, k: usize, j: usize) -> i32 {
        let j = n(j);
        let side = if j % 2 == 1 { 1 } else { -1 };
        self.slot_x(k) - self.channel / 2 + side * self.chan_step * ((j + 1) / 2)
    }
}

/// The placed rows: boxes, frames, band headings, and the y of each gap's first lane.
struct Sheet {
    nodes: Vec<PlacedNode>,
    frames: Vec<PlacedGroup>,
    col_x: Vec<i32>,
    col_y: Vec<i32>,
    gap_y: Vec<i32>,
    /// The y the next thing goes at.
    bottom: i32,
}

impl Sheet {
    /// Close the innermost open container at the current y.
    fn close_frame(
        &mut self,
        groups: &[Group],
        grid: &Grid,
        open: &mut Vec<(String, i32)>,
        gap: i32,
    ) {
        let Some((id, top)) = open.pop() else {
            return;
        };
        if let Some(g) = groups.iter().find(|g| g.id == id) {
            let bottom = self.bottom - gap + GROUP_PAD;
            self.frames.push(frame(
                groups,
                g,
                grid.x0,
                grid.width,
                top,
                bottom,
                open.len(),
            ));
        }
        self.bottom += GROUP_PAD;
    }

    /// Make room for the lanes of gap `g`.
    fn lanes_zone(&mut self, gaps: &[Vec<String>], g: usize) {
        self.gap_y[g] = self.bottom + 6;
        if !gaps[g].is_empty() {
            self.bottom += 12 + LANE * (n(gaps[g].len()) - 1);
        }
    }

    /// The y of `origin`'s lane in gap `g`.
    fn lane_y(&self, gaps: &[Vec<String>], g: usize, origin: &str) -> i32 {
        self.gap_y[g] + LANE * n(gaps[g].iter().position(|o| o == origin).unwrap_or(0))
    }

    fn rect(&self, id: &str) -> Option<Rect> {
        self.nodes.iter().find(|p| p.id == id).map(|p| p.rect)
    }
}

/// One box of a row.
pub(super) fn place_box(item: &ColumnItem, x: i32, top: i32, box_w: i32, min_h: i32) -> PlacedNode {
    let lines = wrap(
        &item.label,
        text_room(box_w, item.icon.is_some(), item.form),
        item.shape == Shape::Source,
    );
    let h = box_height(
        lines.len(),
        item.members.len(),
        item.when.is_some(),
        !item.tags.is_empty() || item.files > 0,
        min_h,
    );
    let item = item.clone();
    PlacedNode {
        id: item.id,
        shape: item.shape,
        form: item.form,
        stereotype: item.stereotype,
        lines,
        when: item.when,
        rect: Rect {
            x,
            y: top,
            w: box_w,
            h,
        },
        color: item.color,
        dotted: item.dotted,
        icon: item.icon,
        tags: item.tags,
        files: item.files,
        groups: item.groups,
        mark: None,
        members: item.members,
    }
}

/// Rows top to bottom, with the containers' frames, the band headings and the gaps' lanes.
fn place(plan: &Plan<'_>, groups: &[Group], grid: &Grid, spacing: Spacing) -> Sheet {
    let mut sheet = Sheet {
        nodes: Vec::new(),
        frames: Vec::new(),
        col_x: Vec::new(),
        col_y: Vec::new(),
        gap_y: vec![0; plan.rows.len() + 1],
        bottom: TOP - HEAD_H,
    };
    let mut open: Vec<(String, i32)> = Vec::new();
    let mut band: Option<usize> = None;
    for (r, row) in plan.rows.iter().enumerate() {
        let groups_now = row.items.first().map_or_default(|i| i.groups.clone());
        let new_band = band != Some(row.band);
        let common = if new_band {
            0
        } else {
            open.iter()
                .zip(&groups_now)
                .take_while(|(o, g)| &o.0 == *g)
                .count()
        };
        while open.len() > common {
            sheet.close_frame(groups, grid, &mut open, spacing.gap);
        }
        sheet.lanes_zone(&plan.gaps, r);
        // A wrapped row has no heading under the lanes: leave room for the last piece and its head.
        if !new_band && common == groups_now.len() && !plan.gaps[r].is_empty() {
            sheet.bottom += WRAP_ROOM;
        }
        if new_band {
            band = Some(row.band);
            sheet.col_x.push(grid.x0);
            sheet.col_y.push(sheet.bottom + HEAD_H - 8);
            sheet.bottom += HEAD_H;
        }
        for g in &groups_now[common..] {
            open.push((g.clone(), sheet.bottom));
            sheet.bottom += GROUP_HEAD;
        }
        let mut row_h = 0;
        for (slot, item) in row.items.iter().enumerate() {
            let node = place_box(
                item,
                grid.slot_x(slot),
                sheet.bottom,
                grid.box_w,
                spacing.min_h,
            );
            row_h = row_h.max(node.rect.h);
            sheet.nodes.push(node);
        }
        sheet.bottom += row_h + spacing.gap;
    }
    while !open.is_empty() {
        sheet.close_frame(groups, grid, &mut open, spacing.gap);
    }
    sheet.lanes_zone(&plan.gaps, plan.rows.len());
    sheet
}

/// Writes the points of the planned lines on the placed sheet.
struct Router<'p, 'm> {
    plan: &'p Plan<'m>,
    grid: &'p Grid,
    sheet: &'p Sheet,
}

impl Router<'_, '_> {
    /// The polyline of one line: down out of the origin, along its lane of the exit gap, through a channel and the
    /// entry gap when the target is not in the next row, down into the target.
    fn route(&self, w: &Wire) -> Option<Vec<(i32, i32)>> {
        let (from, to) = (self.sheet.rect(&w.origin)?, self.sheet.rect(&w.target)?);
        let gaps = &self.plan.gaps;
        let ax = from.x + from.w / 2 - EXIT_DX;
        let landings = self
            .plan
            .wires
            .iter()
            .filter(|o| o.target == w.target)
            .count();
        let room = (to.w / 2 - 10) / n(landings).max(1);
        let bx = to.x + to.w / 2 + 4 + n(w.landing) * room.clamp(2, 8);
        let ey = self.sheet.lane_y(gaps, w.exit_gap, &w.origin);
        let mut pts = vec![(ax, from.y + from.h), (ax, ey)];
        if let Route::Channel(k) = w.route {
            let j = self.plan.chans[k]
                .iter()
                .position(|o| *o == w.origin)
                .unwrap_or(0);
            let cx = self.grid.lane_x(k, j);
            let gy = self.sheet.lane_y(gaps, w.entry_gap, &w.origin);
            pts.extend([(cx, ey), (cx, gy), (bx, gy)]);
        } else {
            pts.push((bx, ey));
        }
        pts.push((bx, to.y - 2));
        Some(pts)
    }

    /// One trunk per source; each branch carries its whole line.
    fn trunks(&self, sources: &[Source<'_>]) -> Vec<Trunk> {
        let mut trunks: Vec<Trunk> = Vec::new();
        for (mark, src) in sources.iter().enumerate() {
            let Some(at) = self.sheet.rect(src.id) else {
                continue;
            };
            let branches: Vec<Branch> = self
                .plan
                .wires
                .iter()
                .filter(|w| w.edge.is_none() && w.origin == src.id)
                .filter_map(|w| {
                    let points = self.route(w)?;
                    let (x_end, tip) = points.last().copied()?;
                    Some(Branch {
                        y: tip,
                        x_end,
                        id: w.target.clone(),
                        via: None,
                        points,
                    })
                })
                .collect();
            let (sx, sy) = (at.x + at.w / 2 - EXIT_DX, at.y + at.h);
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

    /// The flow lines, each label level on the run into its target (said once per target and text).
    fn edges(&self, model: &Model) -> Vec<PlacedEdge> {
        let wires = &self.plan.wires;
        let out_count = |origin: &str| wires.iter().filter(|w| w.origin == origin).count();
        let mut edges: Vec<PlacedEdge> = Vec::new();
        let mut taken: Vec<(i32, i32, i32)> = Vec::new();
        let mut said: Vec<(&str, &str)> = Vec::new();
        for w in wires {
            let Some(i) = w.edge else {
                continue;
            };
            let (Some(e), Some(points)) = (self.plan.live.get(i), self.route(w)) else {
                continue;
            };
            let repeat = said.contains(&(e.to.as_str(), e.label.as_str()));
            said.push((e.to.as_str(), e.label.as_str()));
            let label = if repeat {
                String::new()
            } else {
                e.label.clone()
            };
            // The label sits on the last level run, the one into the target.
            let last = points.len();
            let (run_from, run_to) = (points[last - 3], points[last - 2]);
            let label_at = if label.is_empty() {
                (run_to.0, run_to.1 + 4)
            } else {
                let x = label_x(&mut taken, run_to.1, run_from.0, run_to.0, &label);
                (x, run_to.1 + 4)
            };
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
                color: line_color(model, e),
                joints: if out_count(&e.from) > 1 {
                    points.get(2).copied().into_iter().collect()
                } else {
                    Vec::new()
                },
                points,
                label_at,
                back: w.back,
                same: false,
                label_turn: LabelTurn::Flat,
                mark: None,
                merged: 0,
                kind: String::new(),
            });
        }
        edges
    }
}

/// Lay the model out in bands.
pub(super) fn layout(input: Input<'_, '_>, spacing: Spacing) -> Placed {
    let model = input.model;
    let mut input = input;
    let [collectors, outputs, consumers] = std::mem::take(&mut input.roles);
    // An empty band has no rows, so no heading position: drop its heading too, or the later ones shift.
    let (heads, bands): (Vec<&'static str>, Vec<_>) = [
        ("Джерела", source_items(input.sources, model)),
        ("Вхідні дані", collectors),
        ("Результати", outputs),
        ("Споживачі", consumers),
    ]
    .into_iter()
    .filter(|(_, items)| !items.is_empty())
    .unzip();
    let plan = plan(&input, rows_of(bands));
    let grid = Grid::new(&model.groups, &plan.chans);
    let sheet = place(&plan, &model.groups, &grid, spacing);
    let router = Router {
        plan: &plan,
        grid: &grid,
        sheet: &sheet,
    };
    let trunks = router.trunks(input.sources);
    let edges = router.edges(model);
    Placed {
        width: BAND_W,
        bottom: sheet.bottom,
        nodes: sheet.nodes,
        groups: sheet.frames,
        trunks,
        edges,
        col_x: sheet.col_x,
        col_heads: heads,
        col_y: sheet.col_y,
        warnings: Vec::new(),
    }
}

/// A container frame across the whole grid (a band's container is a strip of rows).
fn frame(
    groups: &[Group],
    g: &Group,
    x0: i32,
    width: i32,
    top: i32,
    bottom: i32,
    depth: usize,
) -> PlacedGroup {
    let inset = GROUP_PAD * (1 + n(levels_below(groups, &g.id, 0)));
    PlacedGroup {
        id: g.id.clone(),
        label: g.label.clone(),
        icon: g.icon.clone().or_else(|| Some("📁".to_owned())),
        color: g.color.clone(),
        rect: Rect {
            x: x0 - inset,
            y: top,
            w: width + 2 * inset,
            h: bottom - top,
        },
        parent: g.parent.clone(),
        depth,
    }
}

/// Where a level label goes along the run `x1..x2` at `y`: the first free spot from the middle outwards; `taken`
/// holds `(y, left, right)` of the labels already placed.
fn label_x(taken: &mut Vec<(i32, i32, i32)>, y: i32, x1: i32, x2: i32, label: &str) -> i32 {
    let len = metrics::width(label, 11, false) + 12;
    let (lo, hi) = (x1.min(x2), x1.max(x2));
    // A label wider than the canvas has no room to move in: it is centred on the canvas.
    let margin = len / 2 + 4;
    let mid = if margin > BAND_W - margin {
        BAND_W / 2
    } else {
        i32::midpoint(lo, hi).clamp(margin, BAND_W - margin)
    };
    let free = |x: i32, taken: &[(i32, i32, i32)]| {
        taken
            .iter()
            .all(|&(ty, l, r)| (ty - y).abs() > 16 || x + len / 2 < l || x - len / 2 > r)
    };
    let mut best = mid;
    'search: for k in 0..=40 {
        for dir in [1, -1] {
            let x = mid + dir * k * 8;
            let fits = x - len / 2 >= 4 && x + len / 2 <= BAND_W - 4;
            if fits && free(x, taken) {
                best = x;
                break 'search;
            }
        }
    }
    taken.push((y, best - len / 2, best + len / 2));
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_row_starts_when_full_or_the_container_changes() {
        let item = |id: &str, g: &[&str]| ColumnItem {
            id: id.to_owned(),
            shape: Shape::Datum,
            form: None,
            stereotype: None,
            label: id.to_owned(),
            when: None,
            color: String::new(),
            dotted: false,
            icon: None,
            groups: g.iter().map(|s| (*s).to_owned()).collect(),
            tags: Vec::new(),
            files: 0,
            members: Vec::new(),
        };
        let band = vec![
            item("a", &[]),
            item("b", &[]),
            item("c", &[]),
            item("d", &[]),
            item("e", &["g"]),
        ];
        let rows = rows_of(vec![band]);
        let sizes: Vec<usize> = rows.iter().map(|r| r.items.len()).collect();
        assert_eq!(sizes, vec![3, 1, 1]);
    }

    #[test]
    fn lanes_are_one_per_origin() {
        let mut l = Vec::new();
        assert_eq!(lane(&mut l, "a"), 0);
        assert_eq!(lane(&mut l, "b"), 1);
        assert_eq!(lane(&mut l, "a"), 0);
    }

    #[test]
    fn the_channel_nearest_both_ends_wins() {
        let chans = vec![Vec::new(); SLOTS];
        assert_eq!(pick_channel(&chans, "o", 0, 0), 1);
        assert_eq!(pick_channel(&chans, "o", 2, 2), 2);
    }
}
