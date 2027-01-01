//! Flowcharts and UML-style activity and state diagrams, laid out in layers and written as plain SVG.
//!
//! A [`FlowChart`] is neutral (no icons, no source columns). The layout is a small layered one: cycle edges are found
//! by a depth-first walk and drawn as loop-back lanes at the side, the other edges get layers by the longest path, an
//! order that limits crossings, and x positions that keep the main path straight.
//!
//! On top of the flowchart shapes (step, decision, terminal) it draws the UML activity and state vocabulary: initial
//! and final nodes, merge diamonds, fork and join bars, notes attached by a dotted line, the call-behaviour rake,
//! rounded states, composite states (boxes inside boxes, laid out level by level) and partitions (swimlanes). An
//! optional legend lists the shapes the chart uses. Colours come in a light and a dark palette (`prefers-color-scheme`
//! by default), and every picture carries a `<title>` and a `<desc>` for screen readers.
//!
//! The text uses basic glyphs only ([`plain`] replaces `<=`-style symbols) and every symbol (circles, bars, the rake)
//! is drawn, never a font glyph, so a renderer without a symbol font draws no empty boxes. Same input, byte-identical
//! output.

#![expect(
    clippy::many_single_char_names,
    clippy::cast_precision_loss,
    clippy::manual_midpoint,
    reason = "geometry code: x, y, w, h and small closures read better than long names"
)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::metrics;

mod fold;
mod lines;

pub use fold::fold;
pub use kinds::{tone_colour, tone_pattern};
pub use lines::Audit;
pub use tier::{Tier, tier_lines};

// Writing to a `String` cannot fail.
macro_rules! put {
    ($out:expr, $($arg:tt)*) => {
        $out.write_fmt(format_args!($($arg)*)).unwrap_or_default()
    };
}

mod align;
mod draw;
mod drawn;
mod graph;
mod kinds;
mod labels;
mod lanes;
mod order;
mod route;
mod rows;
mod seat;
mod size;
mod style;
mod tier;

use align::{pav, straighten_chains, straighten_jogs};
use draw::write_svg;
use drawn::into_drawn;
use graph::{level_graph, port_groups};
use labels::{LabelHolder, Scene, along, label_place, own_start, pull_guards, spread_labels};
use lanes::{lane_bands, lane_index};
use order::{Slots, back_edges, layers, order_layers, place_x, slots, span_bars};
use route::{
    Grid, Routed, Rows, belly_tracks, channels, label_room, loop_plan, route_forward, route_loops,
    route_notes, route_ports, slide_labels,
};
use size::{Boxed, Sizes, box_sizes};
use style::{Role, dark_style, line_paint, paint};

/// The look of one box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Shape {
    /// A rounded rectangle: something is done (an action).
    #[default]
    Step,
    /// A diamond with the question inside: a decision with guarded branches.
    Decision,
    /// A pill: where the flow starts or ends, with words.
    Terminal,
    /// A filled circle: the UML initial node.
    Initial,
    /// The UML final node: a double-bordered pill holding its outcome name, or a ring with a dot when it has no text.
    Final,
    /// A small empty diamond: branches join again (UML merge, or a choice point in a state machine).
    Merge,
    /// A thick bar: a fork into parallel branches, or a join of them.
    Bar,
    /// A box with a folded corner, joined to the box it explains by a dotted line.
    Note,
    /// A rounded state of a state machine; a state with states inside is drawn as a composite box.
    State,
}

impl Shape {
    const fn diamond(self) -> bool {
        matches!(self, Self::Decision | Self::Merge)
    }

    /// A symbol, not a box of words (a final node holds its name all the same).
    const fn wordless(self) -> bool {
        matches!(self, Self::Initial | Self::Final | Self::Merge | Self::Bar)
    }
}

/// The way the layers run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Direction {
    /// Top to bottom (the default for flows).
    #[default]
    Tb,
    /// Bottom to top.
    Bt,
    /// Left to right.
    Lr,
    /// Right to left.
    Rl,
}

/// Which palette the SVG uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Theme {
    /// Light colours, switched to the dark palette by `prefers-color-scheme: dark` (a renderer without CSS media
    /// queries keeps the light one).
    #[default]
    Auto,
    /// Light colours only.
    Light,
    /// Dark colours only.
    Dark,
}

/// One box.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FlowNode {
    /// Unique id.
    pub id: String,
    /// The text in the box (the tooltip of a shape drawn without words).
    pub text: String,
    /// The shape.
    pub shape: Shape,
    /// The partition (swimlane) id it sits in; see [`FlowChart::lanes`].
    pub lane: Option<String>,
    /// The id of the composite state that holds it; the holder is drawn as a box around its nodes.
    pub parent: Option<String>,
    /// It calls another diagram: the UML rake is drawn in the corner.
    pub calls: bool,
    /// Extra tooltip text, such as the diagram it calls.
    pub tip: Option<String>,
    /// The name of a drawn icon (in [`crate::icons::ICONS`]) shown in the box; a shape without words shows none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Short lines drawn small under the text of a decision (what it tests, how it picks); other shapes draw none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub detail: Vec<String>,
    /// Time limit, measured time and effect, drawn as rows under the title of a step, state or terminal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<Tier>,
}

/// One arrow.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FlowEdge {
    /// Stable id of the arrow (a page script and `data-atlas-id` name it); empty for none.
    pub id: String,
    /// Id of the box it leaves.
    pub from: String,
    /// Id of the box it enters.
    pub to: String,
    /// Words on the arrow (a guard is written `[cond]`, a transition `event [guard] / action`); empty for none.
    pub label: String,
    /// Drawn dashed.
    pub dashed: bool,
    /// The `else` outcome of a decision: drawn with a slash near the box it leaves.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
    /// What sort of relation it is, in a word (`step`, `feedback`): its own colour, line pattern and legend line;
    /// empty for the plain arrow.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// How many arrows this one stands for in a picture (a count badge from 2 up); set by the renderer.
    #[serde(skip)]
    pub merged: u32,
}

/// One partition (swimlane).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FlowLane {
    /// The id nodes name in [`FlowNode::lane`].
    pub id: String,
    /// The heading of the lane.
    pub title: String,
    /// A drawn icon before the heading: a name of [`crate::icons`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// A whole flowchart.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FlowChart {
    /// A heading above the picture; `None` draws none (the default for a picture inside another screen).
    pub title: Option<String>,
    /// The text alternative (`<title>` and `aria-label`); `None` uses the title, else "Flowchart".
    pub alt: Option<String>,
    /// The direction of the layers.
    pub direction: Direction,
    /// Cut a long chart into rows of about this many layers (see the `rows` module); `None` is one row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrap: Option<u32>,
    /// The boxes, in the order they are first met.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub nodes: Vec<FlowNode>,
    /// The arrows, in the order of the branches.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub edges: Vec<FlowEdge>,
    /// What a relation kind means: `good`, `bad`, `warning` or `neutral`, over what its own word says.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub tones: BTreeMap<String, String>,
    /// The partitions, left to right (top to bottom when the layers run sideways). Nodes without a lane go to an
    /// untitled one after them. Empty: no partitions.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub lanes: Vec<FlowLane>,
    /// What the lanes are (`Stage`): drawn as a heading over them and named so in the legend.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lane_title: Option<String>,
    /// Draw a small legend of the shapes used below the picture.
    pub legend: bool,
    /// Language of the legend words (`uk` has its own; anything else is English).
    pub lang: Option<String>,
    /// The palette.
    pub theme: Theme,
    /// Mark boxes, arrows and partitions with ids, roles and `tabindex` for a page script (fold, highlight). Off for
    /// the static picture, whose bytes this does not touch.
    pub marks: bool,
    /// Embed a small `<style>` and `<script>` in the picture: hover or focus lights a box and its neighbours, and a
    /// play button steps through the path. Implies `marks`; the picture is still complete without the script.
    pub interactive: bool,
    /// How the bends of the lines are drawn.
    pub corners: Corners,
    /// Radius in pixels of a rounded bend; `None` is `CORNER` (8). Ignored for sharp corners.
    pub corner_radius: Option<i32>,
}

/// The bends of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Corners {
    /// Right angles (the default of the static picture, whose bytes this keeps).
    #[default]
    Sharp,
    /// Small arcs of `CORNER` pixels.
    Rounded,
}

/// Radius of a rounded bend.
const CORNER: i32 = 8;

const FONT: &str = "DejaVu Sans, Noto Sans, Arial, Helvetica, sans-serif";
const TEXT: i32 = 13;
const LINE: i32 = 16;
const MARGIN: i32 = 16;
const SIBLING_GAP: i32 = 34;
const LAYER_GAP: i32 = 30;
const TRACK: i32 = 12;
const LANE: i32 = 14;
const LABEL_WRAP: i32 = 130;
const LANE_GAP: i32 = 28;
const COMPOSITE_PAD: i32 = 14;

/// Replace glyphs that many fonts lack (`<=`, arrows, ellipsis) with plain ASCII, so no renderer shows an empty box.
#[must_use]
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '≤' => out.push_str("<="),
            '≥' => out.push_str(">="),
            '≠' => out.push_str("!="),
            '≈' => out.push('~'),
            '→' | '⇒' => out.push_str("->"),
            '←' => out.push_str("<-"),
            '↑' => out.push('^'),
            '↓' => out.push('v'),
            '…' => out.push_str("..."),
            '−' | '–' => out.push('-'),
            '“' | '”' | '„' | '«' | '»' => out.push('"'),
            '‘' | '’' => out.push('\''),
            '\u{a0}' | '\u{202f}' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn wrap(text: &str, max_px: i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        let first = lines.len();
        for word in paragraph.split_whitespace() {
            let fits = lines.len() > first
                && lines
                    .last()
                    .is_some_and(|l| metrics::width(&format!("{l} {word}"), TEXT, false) <= max_px);
            match lines.last_mut() {
                Some(last) if fits => {
                    last.push(' ');
                    last.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn widest(lines: &[String]) -> i32 {
    lines
        .iter()
        .map(|l| metrics::width(l, TEXT, false))
        .max()
        .unwrap_or(0)
}

fn count(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(i32::MAX)
}

/// One slot in a layer: a real box or a dummy where a long arrow passes.
struct Item {
    real: Option<usize>,
    layer: usize,
    /// Size along the layer (layout x) and across layers (layout y).
    w: i32,
    h: i32,
    x: i32,
    lane: usize,
}

/// The least distance between the centres of two neighbours in one layer.
fn min_dist(a: &Item, b: &Item) -> i32 {
    let gap = if a.lane != b.lane {
        SIBLING_GAP + LANE_GAP
    } else if a.real.is_none() || b.real.is_none() {
        28
    } else {
        SIBLING_GAP
    };
    (a.w + b.w) / 2 + gap
}

/// How a line ends and looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Arrow,
    Dashed,
    /// The dotted line from a note, no head.
    Note,
}

/// One box placed in drawn coordinates (centre and size).
#[derive(Debug, Clone)]
struct Placed {
    node: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    lines: Vec<String>,
}

/// One partition in drawn coordinates: the whole band, its header and the title.
#[derive(Debug, Clone)]
struct Band {
    /// The lane id (`None` for the extra untitled lane).
    id: Option<String>,
    body: (i32, i32, i32, i32),
    head: (i32, i32, i32, i32),
    title: Vec<String>,
    /// The icon before the title.
    icon: Option<String>,
}

type Label = (i32, i32, bool, Vec<String>);

/// One level of the chart laid out in drawn coordinates (before the margin is applied).
#[derive(Debug, Clone, Default)]
struct Drawing {
    boxes: Vec<Placed>,
    routes: Vec<(Line, Vec<(i32, i32)>)>,
    /// The chart edge each route draws (`None` for a note line), same order as `routes`.
    route_edge: Vec<Option<usize>>,
    labels: Vec<Label>,
    /// The chart edge each label belongs to, same order as `labels`.
    label_edge: Vec<usize>,
    /// The heading of the line through each label that sits on it, same order as `labels`.
    seats: Vec<Option<seat::Heading>>,
    /// The words of the numbered labels, as (label index, words); the number is the position in this list plus one.
    key: Vec<(usize, String)>,
    bands: Vec<Band>,
    /// The inner drawing of each composite box, in its own coordinates.
    nested: BTreeMap<usize, Self>,
    /// Arrows that cross this composite's frame: (chart edge, enters the frame, route). The route runs between the
    /// inner state and the frame's first row (in) or last row (out); `draw` carries it on to the frame's border.
    ports: Vec<(usize, bool, usize)>,
    /// Routes drawn without an arrow head: the head belongs to the piece that reaches the state inside a frame.
    headless: Vec<usize>,
}

impl Drawing {
    /// Number the labels over the whole drawing, inner levels first: each level counted its own from 1, so two
    /// composite boxes side by side gave the same numbers.
    fn renumber(&mut self, next: &mut usize) {
        for inner in self.nested.values_mut() {
            inner.renumber(next);
        }
        for (i, _) in &self.key {
            if let Some(label) = self.labels.get_mut(*i) {
                label.3 = vec![next.to_string()];
                *next += 1;
            }
        }
    }

    /// The numbered labels of this level and of the levels inside it, as (number, words).
    fn key_entries(&self) -> Vec<(usize, String)> {
        let mut out: Vec<(usize, String)> =
            self.nested.values().flat_map(Self::key_entries).collect();
        out.extend(self.key.iter().filter_map(|(i, words)| {
            let number = self.labels.get(*i)?.3.first()?.parse().ok()?;
            Some((number, words.clone()))
        }));
        out.sort();
        out
    }
}

/// The rectangle a drawing covers: boxes, lines, labels and bands.
fn bounds(d: &Drawing) -> (i32, i32, i32, i32) {
    let (mut lo_x, mut lo_y, mut hi_x, mut hi_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    let mut grow = |x0: i32, y0: i32, x1: i32, y1: i32| {
        lo_x = lo_x.min(x0);
        lo_y = lo_y.min(y0);
        hi_x = hi_x.max(x1);
        hi_y = hi_y.max(y1);
    };
    for b in &d.boxes {
        grow(b.x - b.w / 2, b.y - b.h / 2, b.x + b.w / 2, b.y + b.h / 2);
    }
    for (_, pts) in &d.routes {
        for &(x, y) in pts {
            grow(x - 5, y - 5, x + 5, y + 5);
        }
    }
    for i in 0..d.labels.len() {
        let r = seat::plate(d, i).3;
        grow(r[0] - 2, r[1] - 2, r[2] + 2, r[3] + 2);
    }
    for band in &d.bands {
        let (x0, y0, x1, y1) = band.body;
        grow(x0, y0, x1, y1);
    }
    if lo_x == i32::MAX {
        (0, 0, 0, 0)
    } else {
        (lo_x, lo_y, hi_x, hi_y)
    }
}

/// The chart's nodes as a tree: children per holder (`None` is the top), in chart order.
#[derive(Clone)]
struct Tree {
    index: BTreeMap<String, usize>,
    parent: Vec<Option<usize>>,
    children: BTreeMap<Option<usize>, Vec<usize>>,
}

fn tree(chart: &FlowChart) -> Tree {
    let index: BTreeMap<String, usize> = chart
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();
    let mut parent: Vec<Option<usize>> = chart
        .nodes
        .iter()
        .map(|n| index.get(n.parent.as_ref()?).copied())
        .collect();
    // A parent chain that loops would never end: such a node goes to the top.
    for v in 0..parent.len() {
        let mut seen = 0;
        let mut at = parent[v];
        while let Some(p) = at {
            seen += 1;
            if p == v || seen > parent.len() {
                parent[v] = None;
                break;
            }
            at = parent[p];
        }
    }
    let mut children: BTreeMap<Option<usize>, Vec<usize>> = BTreeMap::new();
    for (v, p) in parent.iter().enumerate() {
        children.entry(*p).or_default().push(v);
    }
    Tree {
        index,
        parent,
        children,
    }
}

impl Tree {
    /// The ancestor of `v` (or `v` itself) that sits directly in `holder`, if `v` is inside `holder` at all.
    fn lift(&self, v: usize, holder: Option<usize>) -> Option<usize> {
        let mut at = v;
        for _ in 0..=self.parent.len() {
            if self.parent[at] == holder {
                return Some(at);
            }
            at = self.parent[at]?;
        }
        None
    }
}

/// Count what is wrong in the drawing of `chart`: lines through boxes, crossings without a bridge, labels on lines.
#[must_use]
pub fn audit(chart: &FlowChart) -> Audit {
    let chart = &merge_parallel(chart);
    let t = tree(chart);
    let d = layout_chart(chart, &t);
    lines::audit_drawing(&d, &|v| {
        (chart.nodes[v].id.clone(), chart.nodes[v].shape.diamond())
    })
}

/// Lay the chart out and write it as SVG.
#[must_use]
pub fn render(chart: &FlowChart) -> String {
    let chart = &merge_parallel(chart);
    let t = tree(chart);
    let drawing = layout_chart(chart, &t);
    write_svg(chart, &t, &drawing)
}

/// The width and height of the boxes and lines of `chart`, without its heading, legend or key.
#[must_use]
pub fn size(chart: &FlowChart) -> (i32, i32) {
    let chart = &merge_parallel(chart);
    let (x0, y0, x1, y1) = bounds(&layout_chart(chart, &tree(chart)));
    (x1 - x0, y1 - y0)
}

/// Whether `wrap` asks for more than one row and the chart has no place to cut it (or has partitions).
#[must_use]
pub fn cannot_wrap(chart: &FlowChart) -> bool {
    let chart = &merge_parallel(chart);
    chart.wrap.is_some() && rows::plan(chart, &tree(chart)).is_err()
}

/// Arrows with the same ends and line become one arrow, its labels one per line (two transitions between the same
/// states would otherwise lie on top of each other). Arrows of different kinds merge into one of no kind, so no colour
/// speaks for all of them, and each label line names its own.
fn merge_parallel(chart: &FlowChart) -> FlowChart {
    let mut groups: Vec<Vec<&FlowEdge>> = Vec::with_capacity(chart.edges.len());
    for e in &chart.edges {
        let same = |g: &&mut Vec<&FlowEdge>| {
            g.first()
                .is_some_and(|k| k.from == e.from && k.to == e.to && k.dashed == e.dashed)
        };
        match groups.iter_mut().find(same) {
            Some(group) => group.push(e),
            None => groups.push(vec![e]),
        }
    }
    let edges = groups.iter().filter_map(|g| merged(g)).collect();
    FlowChart {
        edges,
        marks: chart.marks || chart.interactive,
        ..chart.clone()
    }
}

/// The one arrow that stands for `group`; `None` for an empty group.
fn merged(group: &[&FlowEdge]) -> Option<FlowEdge> {
    let mut one = (*group.first()?).clone();
    let mixed = group.iter().any(|e| e.kind != one.kind);
    let lines: Vec<String> = group
        .iter()
        .map(
            |e| match (mixed && !e.kind.is_empty(), e.label.is_empty()) {
                (false, _) => e.label.clone(),
                (true, true) => format!("({})", e.kind),
                (true, false) => format!("{} ({})", e.label, e.kind),
            },
        )
        .filter(|line| !line.is_empty())
        .collect();
    one.label = lines.join("\n");
    one.merged = u32::try_from(group.len()).unwrap_or(u32::MAX);
    one.default = group.iter().any(|e| e.default);
    if mixed {
        one.kind.clear();
    }
    Some(one)
}

/// The whole chart, in one row or cut into several.
fn layout_chart(chart: &FlowChart, t: &Tree) -> Drawing {
    let mut drawing = arrange(chart, t);
    drawing.renumber(&mut 1);
    drawing
}

/// [`layout_chart`] before the labels are numbered over the whole of it.
fn arrange(chart: &FlowChart, t: &Tree) -> Drawing {
    let Ok(Some(plan)) = rows::plan(chart, t) else {
        return layout(chart, t, None);
    };
    let parts = plan
        .rows
        .iter()
        .map(|row| {
            let mut one = t.clone();
            if let Some(top) = one.children.get_mut(&None) {
                top.retain(|v| row.contains(v));
            }
            place(chart, &one, None)
        })
        .collect();
    let mut drawing = rows::compose(chart, &plan, parts);
    seat(chart, &mut drawing);
    drawing
}

/// Lay out one level of the chart: the direct members of `holder` (`None` is the top), composites first from inside.
fn layout(chart: &FlowChart, t: &Tree, holder: Option<usize>) -> Drawing {
    let mut drawing = place(chart, t, holder);
    seat(chart, &mut drawing);
    drawing
}

/// Move the labels onto their lines.
fn seat(chart: &FlowChart, drawing: &mut Drawing) {
    seat::seat_labels(drawing, &|ce| {
        let from = chart.edges.get(ce).map(|e| e.from.as_str());
        chart
            .nodes
            .iter()
            .any(|n| Some(n.id.as_str()) == from && n.shape.diamond())
    });
}

/// [`layout`] before the labels are seated.
fn place(chart: &FlowChart, t: &Tree, holder: Option<usize>) -> Drawing {
    let sideways = matches!(chart.direction, Direction::Lr | Direction::Rl);
    let g = level_graph(chart, t, holder);
    let Sizes {
        boxes,
        nested,
        port_off,
    } = box_sizes(chart, t, &g, sideways);
    let groups = port_groups(chart, &g.port_list, &port_off);
    let pairs: Vec<(usize, usize)> = g.edges.iter().map(|&(a, b, _)| (a, b)).collect();
    let starts: Vec<usize> = (0..g.members.len())
        .filter(|&v| chart.nodes[g.members[v]].shape == Shape::Initial)
        .collect();
    let back = back_edges(g.members.len(), &pairs, &starts);
    let laned = holder.is_none() && !chart.lanes.is_empty();
    let lane_of = lane_index(chart, &g, laned);
    let layer = layers(&pairs, &back, &g.anchor, groups.iter().any(|p| p.1));
    let Slots {
        mut items,
        chains,
        links,
        chain_edge,
    } = slots(&g, &boxes, &layer, &lane_of, &back, &groups, sideways);
    let order = order_layers(&items, &links, &layer, &g, &pairs, &back);
    let (parents, children) = place_x(&mut items, &order, &links, &g.anchor);
    // A long arrow keeps one track: its pass-through points (dummies) move to one x when every row has room,
    // so it does not step sideways layer by layer.
    straighten_chains(&mut items, &order, &chains);
    span_bars(&mut items, &order, &layer, &g.shapes, &parents, &children);
    let (lane_titles, band_x) = lane_bands(chart, &mut items, laned, sideways);
    straighten_jogs(&mut items, &order, &links, &g, &band_x);

    let grid = Grid {
        chart,
        g: &g,
        sideways,
        items: &items,
        order: &order,
        layer: &layer,
        children: &children,
        pairs: &pairs,
        back: &back,
        chains: &chains,
        chain_edge: &chain_edge,
        port_off: &port_off,
    };
    let (track_of, mut tracks_in_gap) = channels(&grid);
    let plan = loop_plan(&grid);
    let belly = belly_tracks(&grid, &plan, &mut tracks_in_gap);
    let (stub_room, drop_room) = label_room(&grid);
    let rows = Rows::new(&items, track_of, tracks_in_gap, stub_room, &drop_room);

    let mut out = Routed::default();
    route_forward(&grid, &rows, &mut out);
    route_ports(&grid, &rows, &groups, &mut out);
    route_loops(&grid, &rows, &plan, &belly, &mut out);
    route_notes(&grid, &rows, &mut out);
    slide_labels(&grid, &rows, &mut out);
    into_drawn(&grid, &rows, &boxes, nested, &lane_titles, &band_x, out)
}

/// One level's graph: its members (chart node indices), their shapes, the arrows between them, the notes attached to
/// them and the arrows that cross the level's frame.
struct Graph {
    members: Vec<usize>,
    shapes: Vec<Shape>,
    is_note: Vec<bool>,
    /// (from, to, chart edge index) between two members.
    edges: Vec<(usize, usize, usize)>,
    /// The box an attached note explains.
    anchor: Vec<Option<usize>>,
    /// (member, chart edge, enters) for each arrow between a member and a state outside the holder.
    port_list: Vec<(usize, usize, bool)>,
}

/// The offset of a composite's port from the box's centre across the layers, by (member, chart edge, enters).
type PortOffsets = BTreeMap<(usize, usize, bool), i32>;

/// Arrows that cross the frame to or from one state, as (member, enters, chart edges).
type PortGroup = (usize, bool, Vec<usize>);

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, shape: Shape) -> FlowNode {
        FlowNode {
            id: id.into(),
            text: format!("Text {id}"),
            shape,
            ..FlowNode::default()
        }
    }

    fn edge(a: &str, b: &str, label: &str) -> FlowEdge {
        FlowEdge {
            from: a.into(),
            to: b.into(),
            label: label.into(),
            dashed: false,
            default: false,
            id: String::new(),
            kind: String::new(),
            merged: 0,
        }
    }

    #[test]
    fn a_wide_bar_off_to_one_side_is_entered_from_below_the_diamond() {
        let chart = FlowChart::default();
        let g = Graph {
            members: vec![0, 1],
            shapes: vec![Shape::Decision, Shape::Bar],
            is_note: vec![false; 2],
            edges: vec![(0, 1, 0)],
            anchor: vec![None; 2],
            port_list: Vec::new(),
        };
        let slot = |v, layer, w, x| Item {
            real: Some(v),
            layer,
            w,
            h: 40,
            x,
            lane: 0,
        };
        // The bar's centre is well to the right, but it reaches under the diamond.
        let items = [slot(0, 0, 80, 0), slot(1, 1, 600, 150)];
        let grid = Grid {
            chart: &chart,
            g: &g,
            sideways: false,
            items: &items,
            order: &[vec![0], vec![1]],
            layer: &[0, 1],
            children: &[vec![1], Vec::new()],
            pairs: &[(0, 1)],
            back: &[false],
            chains: &[Some(vec![0, 1])],
            chain_edge: &[0],
            port_off: &PortOffsets::new(),
        };
        assert_eq!(grid.across(0, 1), None);
    }

    #[test]
    fn arrows_of_different_kinds_that_merge_take_no_kind_and_name_each_in_the_label() {
        let mut chart = loop_chart(Direction::Lr);
        chart.edges = [("release", "tag"), ("follow-up", "timer"), ("", "plain")]
            .map(|(kind, label)| FlowEdge {
                kind: kind.into(),
                ..edge("ask", "work", label)
            })
            .into();
        let merged = merge_parallel(&chart);
        assert_eq!(merged.edges.len(), 1);
        assert_eq!(merged.edges[0].kind, "");
        assert_eq!(
            merged.edges[0].label,
            "tag (release)\ntimer (follow-up)\nplain"
        );
    }

    #[test]
    fn the_default_arrow_has_a_slash_near_its_source_in_both_directions() {
        for direction in [Direction::Tb, Direction::Lr] {
            let mut chart = loop_chart(direction);
            assert!(!render(&chart).contains("data-mark"));
            chart.edges[0].default = true;
            let svg = render(&chart);
            let marks: Vec<&str> = svg
                .split('<')
                .filter(|t| t.contains("data-mark=\"default\""))
                .collect();
            assert_eq!(marks.len(), 1, "{svg}");
            assert_eq!(marks[0].matches(" class=").count(), 1, "{}", marks[0]);
        }
    }

    #[test]
    fn a_default_among_merged_arrows_is_not_lost() {
        let mut chart = loop_chart(Direction::Tb);
        let mut second = chart.edges[0].clone();
        second.default = true;
        chart.edges.push(second);
        assert_eq!(render(&chart).matches("data-mark=\"default\"").count(), 1);
    }

    #[test]
    fn arrows_of_one_kind_that_merge_keep_it() {
        let mut chart = loop_chart(Direction::Lr);
        chart.edges = ["tag", "timer"]
            .map(|label| FlowEdge {
                kind: "release".into(),
                ..edge("ask", "work", label)
            })
            .into();
        let merged = merge_parallel(&chart);
        assert_eq!(merged.edges[0].kind, "release");
        assert_eq!(merged.edges[0].label, "tag\ntimer");
    }

    #[test]
    fn an_arrow_kind_gives_the_line_the_label_frame_and_the_legend_one_colour_and_pattern() {
        let mut chart = loop_chart(Direction::Lr);
        chart.legend = true;
        for e in &mut chart.edges {
            e.kind = "step".into();
        }
        chart.edges[0].label = "go".into();
        chart.edges[1].kind = "feedback".into();
        let svg = render(&chart);
        // Sorted names: `feedback` takes the first style (solid), `step` the second (long dashes).
        // Neutral kinds are all grey; the pattern tells them apart.
        assert!(svg.contains(r##"class="k-line-3" stroke="#4A5568""##));
        assert!(svg.contains(r##"class="k-line-3" stroke="#4A5568" stroke-width="1.5""##));
        assert!(!svg.contains(r#"class="k-line-0""#) && !svg.contains(r#"class="k-line-1""#));
        assert!(svg.contains(r#"stroke-dasharray="9 4""#));
        assert!(svg.contains(r#"class="k-frame k-line-"#));
        assert!(svg.contains(">feedback</text>") && svg.contains(">step</text>"));
        assert!(svg.contains(".k-line-3{stroke:#AAB6C5}"));
    }

    /// The (x, y, width, height) of every label plate of a drawn chart.
    fn plates(svg: &str) -> Vec<[i32; 4]> {
        svg.split(r#"<rect class="f-halo f-plate" "#)
            .skip(1)
            .map(|tag| {
                ["x", "y", "width", "height"].map(|name| {
                    let from = tag.split(&format!(r#"{name}=""#)).nth(1).unwrap();
                    from.split('"').next().unwrap().parse().unwrap()
                })
            })
            .collect()
    }

    #[test]
    fn labels_of_a_left_to_right_chart_do_not_lie_on_each_other() {
        // Parcels: a straight line of steps, then a hub whose arrows share their first piece and part to three lanes.
        let in_lane = |id: &str, shape, lane: &str| FlowNode {
            lane: Some(lane.into()),
            ..node(id, shape)
        };
        let mut chart = loop_chart(Direction::Lr);
        chart.lanes = ["night", "order", "dock", "van", "pack", "label", "shop"]
            .map(|id| FlowLane {
                id: id.into(),
                title: id.into(),
                icon: None,
            })
            .into();
        chart.nodes = vec![
            in_lane("order", Shape::Initial, "order"),
            in_lane("pack", Shape::Step, "pack"),
            in_lane("tag", Shape::Step, "label"),
            in_lane("check", Shape::Step, "dock"),
            in_lane("dock", Shape::Step, "dock"),
            in_lane("van", Shape::Step, "van"),
            in_lane("shop", Shape::Final, "shop"),
            in_lane("night", Shape::Step, "night"),
            in_lane("done", Shape::Final, "night"),
        ];
        chart.edges = [
            ("order", "pack", "pick and pack"),
            ("pack", "tag", "weigh"),
            ("tag", "check", "scan"),
            ("check", "dock", "hand over"),
            ("dock", "van", "load on demand"),
            ("dock", "shop", "shelf is the stock"),
            ("dock", "night", "timers read dock"),
            ("van", "done", "count the loaded crate"),
            ("night", "done", "full count"),
            ("night", "order", "gaps filed as orders"),
        ]
        .map(|(a, b, text)| edge(a, b, text))
        .into();
        let all = plates(&render(&chart));
        assert_eq!(all.len(), 10);
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                let apart = a[0] + a[2] <= b[0]
                    || b[0] + b[2] <= a[0]
                    || a[1] + a[3] <= b[1]
                    || b[1] + b[3] <= a[1];
                assert!(apart, "{a:?} lies on {b:?}");
            }
        }
    }

    #[test]
    fn a_chart_without_arrow_kinds_draws_no_kind_styles() {
        assert!(!render(&loop_chart(Direction::Lr)).contains("k-line-"));
    }

    fn loop_chart(direction: Direction) -> FlowChart {
        FlowChart {
            direction,
            nodes: vec![
                node("start", Shape::Terminal),
                node("ask", Shape::Decision),
                node("work", Shape::Step),
                node("end", Shape::Terminal),
            ],
            edges: vec![
                edge("start", "ask", ""),
                edge("ask", "work", "yes"),
                edge("ask", "end", "no"),
                edge("work", "ask", ""),
            ],
            ..FlowChart::default()
        }
    }

    /// `start` forks to `left` and `right`, each with a box below; the one below `left` loops back to it, so the
    /// loop runs on the left. A note explains `noted`, and stands left of it.
    fn noted_loop(noted: &str) -> FlowChart {
        FlowChart {
            nodes: vec![
                node("start", Shape::Terminal),
                node("left", Shape::Step),
                node("right", Shape::Step),
                node("again", Shape::Step),
                node("other", Shape::Step),
                node("note", Shape::Note),
            ],
            edges: vec![
                edge("start", "left", ""),
                edge("start", "right", ""),
                edge("left", "again", ""),
                edge("right", "other", ""),
                edge("again", "left", ""),
                edge("note", noted, ""),
            ],
            ..FlowChart::default()
        }
    }

    /// The pieces of the loop of [`noted_loop`] that meet the note's box.
    fn loop_pieces_in_the_note(chart: &FlowChart) -> Vec<[(i32, i32); 2]> {
        let d = layout(chart, &tree(chart), None);
        let find = |v: usize| d.boxes.iter().find(|b| b.node == v);
        let (note, loops): (Vec<_>, Vec<_>) = (
            find(5).into_iter().collect(),
            d.route_edge
                .iter()
                .zip(&d.routes)
                .filter(|(e, _)| **e == Some(4))
                .collect(),
        );
        assert_eq!((note.len(), loops.len()), (1, 1), "a note and one loop");
        let n = note[0];
        let (x0, x1) = (n.x - n.w / 2, n.x + n.w / 2);
        let (y0, y1) = (n.y - n.h / 2, n.y + n.h / 2);
        loops[0]
            .1
            .1
            .windows(2)
            .filter(|w| {
                let (p, q) = (w[0], w[1]);
                p.0.max(q.0) >= x0 && p.0.min(q.0) <= x1 && p.1.max(q.1) >= y0 && p.1.min(q.1) <= y1
            })
            .map(|w| [w[0], w[1]])
            .collect()
    }

    #[test]
    fn a_loop_does_not_leave_its_box_through_the_box_note() {
        let chart = noted_loop("again");
        assert_eq!(
            loop_pieces_in_the_note(&chart),
            Vec::<[(i32, i32); 2]>::new()
        );
    }

    #[test]
    fn a_loop_does_not_enter_its_target_through_the_target_note() {
        let chart = noted_loop("left");
        assert_eq!(
            loop_pieces_in_the_note(&chart),
            Vec::<[(i32, i32); 2]>::new()
        );
    }

    fn size(svg: &str) -> (i32, i32) {
        let num = |key: &str| -> i32 {
            let at = svg.find(key).unwrap_or_default() + key.len();
            svg.get(at..)
                .unwrap_or_default()
                .split('"')
                .next()
                .unwrap_or_default()
                .parse()
                .unwrap_or_default()
        };
        (num(" width=\""), num(" height=\""))
    }

    type Rect = (usize, i32, i32, i32, i32);

    fn boxes(chart: &FlowChart) -> Vec<Rect> {
        let t = tree(chart);
        let d = layout(chart, &t, None);
        d.boxes
            .iter()
            .map(|b| {
                (
                    b.node,
                    b.x - b.w / 2,
                    b.y - b.h / 2,
                    b.x + b.w / 2,
                    b.y + b.h / 2,
                )
            })
            .collect()
    }

    fn find(bs: &[Rect], node: usize) -> Rect {
        bs.iter().copied().find(|b| b.0 == node).unwrap_or_default()
    }

    fn overlaps(bs: &[Rect]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (i, a) in bs.iter().enumerate() {
            for b in &bs[i + 1..] {
                if a.1 < b.3 && b.1 < a.3 && a.2 < b.4 && b.2 < a.4 {
                    out.push((a.0, b.0));
                }
            }
        }
        out
    }

    #[test]
    fn shapes_follow_the_kind_and_no_icon_or_legend_is_drawn() {
        let svg = render(&loop_chart(Direction::Tb));
        assert!(svg.contains("<polygon"), "a diamond for the decision");
        assert!(svg.contains(r#"rx="6""#), "a rounded step");
        assert!(!svg.contains("Program") && !svg.contains("View:"));
        assert!(
            !svg.contains(r#"class="f-legend""#),
            "no legend unless asked"
        );
    }

    #[test]
    fn tb_is_taller_than_lr_and_lr_is_wider_than_tb() {
        let (tw, th) = size(&render(&loop_chart(Direction::Tb)));
        let (lw, lh) = size(&render(&loop_chart(Direction::Lr)));
        assert!(th > lh && lw > tw, "tb {tw}x{th}, lr {lw}x{lh}");
    }

    #[test]
    fn a_loop_back_edge_stays_beside_the_boxes() {
        let (w, h) = size(&render(&loop_chart(Direction::Tb)));
        assert!(w < 420 && h < 420, "{w}x{h}");
    }

    #[test]
    fn a_loop_runs_on_the_side_where_its_target_has_no_neighbour() {
        // `a` has `b` on its right: a loop back to `a` must not go over `b` and cross its entry arrow.
        let chart = FlowChart {
            direction: Direction::Tb,
            nodes: vec![
                node("q", Shape::Decision),
                node("a", Shape::Step),
                node("b", Shape::Step),
                node("check", Shape::Decision),
                node("ok", Shape::Step),
                node("fix", Shape::Step),
            ],
            edges: vec![
                edge("q", "a", "no"),
                edge("q", "b", "yes"),
                edge("a", "check", ""),
                edge("check", "ok", "yes"),
                edge("check", "fix", "no"),
                edge("fix", "a", ""),
            ],
            ..FlowChart::default()
        };
        let t = tree(&chart);
        let d = layout(&chart, &t, None);
        let (left_of_a, right_of_b) = {
            let bs = boxes(&chart);
            (find(&bs, 1).1, find(&bs, 2).3)
        };
        let back = d
            .route_edge
            .iter()
            .position(|e| *e == Some(5))
            .and_then(|i| d.routes.get(i))
            .map_or_default(|(_, pts)| pts.clone());
        assert!(
            back.iter().any(|p| p.0 < left_of_a),
            "the loop stays on the free left side: {back:?}"
        );
        assert!(
            back.iter().all(|p| p.0 <= right_of_b),
            "the loop does not go round `b`: {back:?}"
        );
    }

    #[test]
    fn a_loop_lane_measures_its_label_room_from_the_box_it_leaves() {
        // `wide` sticks out past `ask`; the label needs room beside `ask`, not beyond `wide` as well.
        let mut wide = node("wide", Shape::Step);
        wide.text = "A step with a long text that wraps onto a second line".into();
        let chart = FlowChart {
            direction: Direction::Tb,
            nodes: vec![
                node("start", Shape::Terminal),
                node("work", Shape::Step),
                wide,
                node("ask", Shape::Decision),
                node("end", Shape::Terminal),
            ],
            edges: vec![
                edge("start", "work", ""),
                edge("work", "wide", ""),
                edge("wide", "ask", ""),
                edge("ask", "end", "yes"),
                edge("ask", "work", "no: try again from the very start"),
            ],
            ..FlowChart::default()
        };
        let t = tree(&chart);
        let d = layout(&chart, &t, None);
        let bs = boxes(&chart);
        let (wide_right, ask_right) = (find(&bs, 2).3, find(&bs, 3).3);
        let lane = d
            .route_edge
            .iter()
            .position(|e| *e == Some(4))
            .and_then(|i| d.routes.get(i))
            .and_then(|(_, pts)| pts.iter().map(|p| p.0).max())
            .unwrap_or_default();
        let label = widest(&wrap("no: try again from the very start", 150));
        assert!(
            lane > wide_right,
            "the lane clears `wide`: {lane} vs {wide_right}"
        );
        assert!(
            lane <= (ask_right + label + 16).max(wide_right + 26),
            "the lane stands no further out than the label needs: {lane}, ask {ask_right}, wide {wide_right}"
        );
    }

    #[test]
    fn arrows_out_of_one_box_leave_it_at_their_own_points() {
        for direction in [Direction::Tb, Direction::Lr] {
            let chart = FlowChart {
                nodes: ["from", "a", "b", "c", "d"]
                    .map(|id| node(id, Shape::Step))
                    .into(),
                edges: ["a", "b", "c", "d"].map(|to| edge("from", to, "")).into(),
                direction,
                ..FlowChart::default()
            };
            let t = tree(&chart);
            let d = layout(&chart, &t, None);
            let starts: std::collections::BTreeSet<(i32, i32)> = d
                .routes
                .iter()
                .filter_map(|(_, pts)| pts.first().copied())
                .collect();
            assert_eq!(starts.len(), 4, "{direction:?}: {:?}", d.routes);
            // Far enough apart to follow on a small screen.
            let across: Vec<i32> = starts
                .iter()
                .map(|p| if direction == Direction::Tb { p.0 } else { p.1 })
                .collect();
            for (i, a) in across.iter().enumerate() {
                for b in across.iter().skip(i + 1) {
                    assert!((a - b).abs() >= 7, "{direction:?}: {across:?}");
                }
            }
            // No two of them lie on each other anywhere.
            let pieces: Vec<_> = d
                .routes
                .iter()
                .enumerate()
                .flat_map(|(i, (_, pts))| pts.windows(2).map(move |w| (i, w[0], w[1])))
                .collect();
            let span = |a: i32, b: i32| (a.min(b), a.max(b));
            for &(i, p, q) in &pieces {
                for &(j, r, s) in pieces.iter().filter(|x| x.0 > i) {
                    let along = |line: [i32; 4], run: [i32; 4]| {
                        let (a, b) = (span(run[0], run[1]), span(run[2], run[3]));
                        line.iter().all(|&v| v == line[0]) && a.1.min(b.1) > a.0.max(b.0)
                    };
                    let on_each_other = along([p.0, q.0, r.0, s.0], [p.1, q.1, r.1, s.1])
                        || along([p.1, q.1, r.1, s.1], [p.0, q.0, r.0, s.0]);
                    assert!(
                        !on_each_other,
                        "{direction:?}: arrows {i} and {j} share {p:?}-{q:?} and {r:?}-{s:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_loop_back_does_not_start_on_the_arrow_that_goes_on() {
        for direction in [Direction::Tb, Direction::Lr] {
            let chart = FlowChart {
                nodes: ["a", "x", "b", "z", "c"]
                    .map(|id| node(id, Shape::Step))
                    .into(),
                edges: vec![
                    edge("a", "x", ""),
                    edge("a", "b", ""),
                    edge("a", "z", ""),
                    edge("b", "c", "goes on"),
                    edge("b", "a", "again"),
                ],
                direction,
                ..FlowChart::default()
            };
            let t = tree(&chart);
            let d = layout(&chart, &t, None);
            let first_piece = |ce: usize| {
                d.route_edge
                    .iter()
                    .position(|e| *e == Some(ce))
                    .and_then(|i| d.routes.get(i))
                    .map(|(_, pts)| (pts[0], pts[1]))
                    .expect("the edge is drawn")
            };
            let (on, back) = (first_piece(3), first_piece(4));
            assert_ne!(on.0, back.0, "{direction:?}: {:?}", d.routes);
        }
    }

    #[test]
    fn a_flow_reads_from_its_start_even_when_something_loops_back_to_it() {
        // The decision comes first by name, and every box has an arrow into it.
        let chart = FlowChart {
            nodes: vec![
                node("check", Shape::Decision),
                node("done", Shape::Step),
                node("start", Shape::Initial),
                node("write", Shape::Step),
            ],
            edges: vec![
                edge("start", "write", ""),
                edge("write", "check", ""),
                edge("check", "done", "pass"),
                edge("check", "write", "refused"),
                edge("done", "start", "next"),
            ],
            ..FlowChart::default()
        };
        let bs = boxes(&chart);
        // By chart index; `.2` is the top edge.
        let top = |i: usize| find(&bs, i).2;
        assert!(
            top(2) < top(3) && top(3) < top(0) && top(0) < top(1),
            "start, write, check, done: {bs:?}"
        );
    }

    #[test]
    fn a_refused_loop_leaves_a_decision_apart_from_the_arrow_that_goes_on() {
        // The arrow that goes on changes lane, so it takes a side corner of the diamond.
        let in_lane = |id: &str, shape, lane: &str| FlowNode {
            lane: Some(lane.into()),
            ..node(id, shape)
        };
        for direction in [Direction::Tb, Direction::Lr] {
            let chart = FlowChart {
                lanes: ["plan", "write", "send"]
                    .map(|id| FlowLane {
                        id: id.into(),
                        title: id.into(),
                        icon: None,
                    })
                    .into(),
                nodes: vec![
                    in_lane("start", Shape::Initial, "plan"),
                    in_lane("draft", Shape::Step, "write"),
                    in_lane("check", Shape::Decision, "write"),
                    in_lane("post", Shape::Step, "send"),
                ],
                edges: vec![
                    edge("start", "draft", ""),
                    edge("draft", "check", ""),
                    edge("check", "post", "pass"),
                    edge("check", "draft", "refused"),
                ],
                direction,
                ..FlowChart::default()
            };
            let t = tree(&chart);
            let d = layout(&chart, &t, None);
            let start_of = |ce: usize| {
                d.route_edge
                    .iter()
                    .position(|e| *e == Some(ce))
                    .and_then(|i| d.routes.get(i))
                    .and_then(|(_, pts)| pts.first().copied())
                    .expect("the edge is drawn")
            };
            let (on, back) = (start_of(2), start_of(3));
            assert_ne!(on, back, "{direction:?}: {:?}", d.routes);
        }
    }

    #[test]
    fn symbols_without_a_glyph_become_ascii() {
        assert_eq!(plain("u ≤ 1 → ok …"), "u <= 1 -> ok ...");
        let mut chart = loop_chart(Direction::Tb);
        chart.nodes[2].text = "p ≤ q".into();
        let svg = render(&chart);
        assert!(svg.contains("p &lt;= q") && !svg.contains('≤'));
    }

    #[test]
    fn output_is_deterministic_and_the_heading_is_drawn_only_on_request() {
        let chart = loop_chart(Direction::Tb);
        assert_eq!(render(&chart), render(&chart));
        assert!(!render(&chart).contains("font-weight=\"bold\""));
        let titled = FlowChart {
            title: Some("Loop".into()),
            ..chart
        };
        let svg = render(&titled);
        assert!(svg.contains("<title>Loop</title>") && svg.contains("font-weight=\"bold\""));
    }

    #[test]
    fn every_picture_has_a_text_alternative() {
        let mut chart = loop_chart(Direction::Tb);
        chart.alt = Some("The work loop".into());
        let svg = render(&chart);
        assert!(svg.contains(r#"role="img" aria-label="The work loop""#));
        assert!(svg.contains("<title>The work loop</title>"));
        assert!(svg.contains("<desc>Diagram, top to bottom: 4 boxes, 4 arrows."));
        assert!(svg.contains("Text ask -&gt; Text work (yes);"));
        assert!(
            svg.contains("<g><title>Text work</title>"),
            "a tooltip per box"
        );
    }

    #[test]
    fn uml_activity_nodes_are_drawn_as_shapes_not_glyphs() {
        let chart = FlowChart {
            nodes: vec![
                node("i", Shape::Initial),
                node("fork", Shape::Bar),
                node("a", Shape::Step),
                node("b", Shape::Step),
                node("join", Shape::Bar),
                node("m", Shape::Merge),
                // Nameless, so it stays the small ring and dot.
                FlowNode {
                    text: String::new(),
                    ..node("f", Shape::Final)
                },
            ],
            edges: vec![
                edge("i", "fork", ""),
                edge("fork", "a", ""),
                edge("fork", "b", ""),
                edge("a", "join", ""),
                edge("b", "join", ""),
                edge("join", "m", ""),
                edge("m", "f", "[done]"),
            ],
            ..FlowChart::default()
        };
        let svg = render(&chart);
        assert_eq!(
            svg.matches("<circle").count(),
            3,
            "initial dot, final ring and dot"
        );
        assert_eq!(
            svg.matches(r#"rx="2" class="f-solid""#).count(),
            2,
            "fork and join bars"
        );
        assert!(svg.contains("[done]"));
        assert!(
            !svg.contains(">Text i</tspan>") && !svg.contains(">Text m</tspan>"),
            "no words in the shapes"
        );
        assert!(
            svg.contains("<title>Text i</title>"),
            "the name is the tooltip"
        );
        let bs = boxes(&chart);
        assert!(overlaps(&bs).is_empty(), "{bs:?}");
        // The fork bar spans both branches.
        let (bar, a, b) = (find(&bs, 1), find(&bs, 2), find(&bs, 3));
        let (ax, bx) = ((a.1 + a.3) / 2, (b.1 + b.3) / 2);
        assert!(
            bar.1 < ax.min(bx) && bar.3 > ax.max(bx),
            "bar {bar:?}, a {ax}, b {bx}"
        );
    }

    #[test]
    fn a_note_sits_beside_its_box_with_a_dotted_line() {
        let mut chart = loop_chart(Direction::Tb);
        chart.nodes.push(FlowNode {
            id: "n".into(),
            text: "Runs once per agent".into(),
            shape: Shape::Note,
            ..FlowNode::default()
        });
        chart.edges.push(edge("n", "work", ""));
        let svg = render(&chart);
        assert!(
            svg.contains(r#"stroke-dasharray="2 3""#),
            "dotted attachment"
        );
        let bs = boxes(&chart);
        assert!(overlaps(&bs).is_empty(), "{bs:?}");
        let (note, work) = (find(&bs, 4), find(&bs, 2));
        assert!(note.3 <= work.1, "the note is left of its box");
        assert_eq!(note.2 + note.4, work.2 + work.4, "on the same row");
    }

    #[test]
    fn the_call_rake_is_drawn_with_lines() {
        let mut chart = loop_chart(Direction::Tb);
        chart.nodes[2].calls = true;
        chart.nodes[2].tip = Some("see flow-hit".into());
        let svg = render(&chart);
        // Every arrow is a path too: the rake is the one inside the calling box's own group.
        let group = svg
            .split_once("<title>Text work (see flow-hit)</title>")
            .and_then(|(_, rest)| rest.split_once("</g>"))
            .expect("the box has its title")
            .0;
        assert!(group.contains("<path d=\"M"), "the rake: {group}");
    }

    #[test]
    fn lanes_keep_their_boxes_in_separate_bands() {
        let mut chart = loop_chart(Direction::Tb);
        chart.lanes = vec![
            FlowLane {
                id: "red".into(),
                title: "Red side".into(),
                icon: None,
            },
            FlowLane {
                id: "blue".into(),
                title: "Blue side".into(),
                icon: None,
            },
        ];
        chart.nodes[0].lane = Some("red".into());
        chart.nodes[1].lane = Some("red".into());
        chart.nodes[2].lane = Some("blue".into());
        chart.nodes[3].lane = Some("red".into());
        let t = tree(&chart);
        let d = layout(&chart, &t, None);
        assert_eq!(d.bands.len(), 2);
        let inside = |node: usize, band: usize| {
            d.boxes.iter().any(|b| {
                let (x0, _, x1, _) = d.bands[band].body;
                b.node == node && b.x - b.w / 2 >= x0 && b.x + b.w / 2 <= x1
            })
        };
        assert!(inside(0, 0) && inside(1, 0) && inside(3, 0) && inside(2, 1));
        let svg = render(&chart);
        assert!(svg.contains("Red side") && svg.contains("Blue side"));
        assert_eq!(overlaps(&boxes(&chart)), Vec::new());
    }

    #[test]
    fn a_composite_state_holds_its_states() {
        let n = |id: &str, shape: Shape, parent: Option<&str>| FlowNode {
            parent: parent.map(Into::into),
            ..node(id, shape)
        };
        let chart = FlowChart {
            nodes: vec![
                n("i", Shape::Initial, None),
                n("alive", Shape::State, None),
                n("i2", Shape::Initial, Some("alive")),
                n("active", Shape::State, Some("alive")),
                n("inactive", Shape::State, Some("alive")),
                n("dead", Shape::State, None),
                n("f", Shape::Final, None),
            ],
            edges: vec![
                edge("i", "alive", ""),
                edge("i2", "active", ""),
                edge("active", "inactive", "hit [suppress]"),
                edge("inactive", "active", "wake / restore"),
                edge("inactive", "dead", "hit [destroy]"),
                edge("inactive", "dead", "timeout"),
                edge("dead", "f", ""),
            ],
            legend: true,
            ..FlowChart::default()
        };
        let merged = merge_parallel(&chart);
        assert_eq!(
            merged.edges.len(),
            chart.edges.len() - 1,
            "parallel arrows become one"
        );
        assert!(
            merged
                .edges
                .iter()
                .any(|e| e.label == "hit [destroy]\ntimeout")
        );
        assert_eq!(wrap("a b\nc", 400), ["a b", "c"]);
        let t = tree(&chart);
        let d = layout(&chart, &t, None);
        assert_eq!(d.boxes.len(), 4, "top level: i, alive, dead, f");
        assert_eq!(d.nested.get(&1).map(|i| i.boxes.len()), Some(3));
        let svg = render(&chart);
        assert!(svg.contains("f-composite") && svg.contains("hit [suppress]"));
        assert!(svg.contains("state with inner states"), "legend entry");
        assert_eq!(svg, render(&chart));
        for theme in [Theme::Auto, Theme::Dark] {
            let svg = render(&FlowChart {
                theme,
                nodes: [chart.nodes.clone(), vec![node("n", Shape::Note)]].concat(),
                edges: [chart.edges.clone(), vec![edge("n", "dead", "")]].concat(),
                ..chart.clone()
            });
            assert_eq!(repeated_attributes(&svg), Vec::<String>::new(), "{theme:?}");
        }
    }

    /// A drawn point (x, y).
    type Point = (i32, i32);

    /// The rectangle of node `id` in a marked SVG (x0, y0, x1, y1).
    fn rect_of(svg: &str, id: &str) -> (i32, i32, i32, i32) {
        let after = svg
            .split_once(&format!(r#"data-n="{id}""#))
            .map_or("", |(_, s)| s);
        let rect = after.split_once("<rect").map_or("", |(_, s)| s);
        let num = |key: &str| -> i32 {
            rect.split_once(&format!(r#" {key}=""#))
                .and_then(|(_, s)| s.split('"').next())
                .and_then(|s| s.parse().ok())
                .unwrap_or_default()
        };
        let (x, y) = (num("x"), num("y"));
        (x, y, x + num("width"), y + num("height"))
    }

    /// Per drawn piece of the arrow `from` -> `to` in a marked SVG: its first point and its head's tip, if it has one.
    fn arrow_parts(svg: &str, from: &str, to: &str) -> Vec<(Point, Option<Point>)> {
        let key = format!(r#"data-from="{from}" data-to="{to}""#);
        let pair = |s: &str| -> (i32, i32) {
            let mut it = s
                .split(|c: char| !(c.is_ascii_digit() || c == '-'))
                .filter_map(|v| v.parse::<i32>().ok());
            (it.next().unwrap_or_default(), it.next().unwrap_or_default())
        };
        svg.split(r#"<g class="m-edge""#)
            .skip(1)
            .filter(|g| g.contains(&key))
            .map(|g| {
                let g = g.split("</g>").next().unwrap_or_default();
                let start = g.split_once(r#"d="M"#).map_or((0, 0), |(_, s)| pair(s));
                let tip = g.split_once(r#"<polygon points=""#).map(|(_, s)| pair(s));
                (start, tip)
            })
            .collect()
    }

    fn on_border(p: (i32, i32), r: (i32, i32, i32, i32)) -> bool {
        let inside_x = r.0 - 2 <= p.0 && p.0 <= r.2 + 2;
        let inside_y = r.1 - 2 <= p.1 && p.1 <= r.3 + 2;
        let near = (p.0 - r.0).abs() <= 2
            || (p.0 - r.2).abs() <= 2
            || (p.1 - r.1).abs() <= 2
            || (p.1 - r.3).abs() <= 2;
        inside_x && inside_y && near
    }

    /// An arrow into or out of a state inside a composite ends at that state, not at the composite's frame: it runs
    /// into the frame and on to the inner state.
    #[test]
    fn arrows_into_a_composite_reach_the_inner_state() {
        let n = |id: &str, shape: Shape, parent: Option<&str>| FlowNode {
            parent: parent.map(Into::into),
            ..node(id, shape)
        };
        for direction in [Direction::Tb, Direction::Lr] {
            let chart = FlowChart {
                direction,
                marks: true,
                nodes: vec![
                    n("a", Shape::State, None),
                    n("frame", Shape::State, None),
                    n("x1", Shape::State, Some("frame")),
                    n("x2", Shape::State, Some("frame")),
                    n("x3", Shape::State, Some("frame")),
                    n("b", Shape::State, None),
                ],
                edges: vec![
                    edge("a", "x2", "enter"),
                    edge("a", "frame", "whole"),
                    edge("x1", "x2", ""),
                    edge("x2", "x3", ""),
                    edge("x3", "b", "leave"),
                    edge("b", "x1", "again"),
                ],
                ..FlowChart::default()
            };
            let svg = render(&chart);
            for (from, to, inner_end) in [("a", "x2", "x2"), ("b", "x1", "x1")] {
                let parts = arrow_parts(&svg, from, to);
                let tips: Vec<(i32, i32)> = parts.iter().filter_map(|p| p.1).collect();
                assert_eq!(
                    tips.len(),
                    1,
                    "{direction:?} {from}->{to}: one head, {parts:?}"
                );
                let r = rect_of(&svg, inner_end);
                assert!(
                    on_border(tips[0], r),
                    "{direction:?} {from}->{to}: head {:?} not on {inner_end} {r:?}",
                    tips[0]
                );
            }
            let parts = arrow_parts(&svg, "x3", "b");
            let r = rect_of(&svg, "x3");
            assert!(
                parts.iter().any(|p| on_border(p.0, r)),
                "{direction:?} x3->b starts at x3 {r:?}: {parts:?}"
            );
            assert_eq!(
                parts.iter().filter(|p| p.1.is_some()).count(),
                1,
                "{direction:?} x3->b: one head"
            );
            // An arrow to the composite itself still ends at its frame.
            let whole = arrow_parts(&svg, "a", "frame");
            assert_eq!(whole.len(), 1);
            let audit = audit(&chart);
            assert_eq!(audit.box_hits, 0, "{direction:?} {:?}", audit.notes);
        }
    }

    /// Two loops that leave one box print their labels apart, not on top of each other.
    #[test]
    fn labels_of_loops_from_one_box_do_not_overlap() {
        let chart = FlowChart {
            nodes: ["a", "b", "c", "d"]
                .iter()
                .map(|id| node(id, Shape::State))
                .collect(),
            edges: vec![
                edge("a", "b", ""),
                edge("b", "c", ""),
                edge("c", "d", ""),
                edge("d", "a", "check failed"),
                edge("d", "b", "expiry, release"),
            ],
            ..FlowChart::default()
        };
        let audit = audit(&chart);
        assert!(
            !audit.notes.iter().any(|n| n.ends_with("on a label")),
            "{:?}",
            audit.notes
        );
    }

    /// A loop that drops onto a box from above lands inside the box's top, not on its rounded corner.
    #[test]
    fn a_loop_over_a_neighbour_lands_inside_the_top_corner() {
        let chart = FlowChart {
            marks: true,
            nodes: ["s", "a", "b", "c", "d"]
                .iter()
                .map(|id| node(id, Shape::State))
                .collect(),
            // b sits between a and c: its loop goes over a neighbour and drops onto it.
            edges: vec![
                edge("s", "b", ""),
                edge("s", "a", ""),
                edge("s", "c", ""),
                edge("b", "d", ""),
                edge("a", "d", ""),
                edge("c", "d", ""),
                edge("d", "b", "back"),
            ],
            ..FlowChart::default()
        };
        let svg = render(&chart);
        for to in ["b"] {
            let r = rect_of(&svg, to);
            for (_, tip) in arrow_parts(&svg, "d", to) {
                let tip = tip.unwrap_or_default();
                assert!(on_border(tip, r), "d->{to} head {tip:?} on {r:?}");
                let on_top_or_bottom = (tip.1 - r.1).abs() <= 2 || (tip.1 - r.3).abs() <= 2;
                assert!(
                    !on_top_or_bottom || (r.0 + 8 <= tip.0 && tip.0 <= r.2 - 8),
                    "d->{to} head {tip:?} on a corner of {r:?}"
                );
            }
        }
    }

    /// Tags that carry one attribute twice (XML parsers such as resvg refuse them).
    fn repeated_attributes(svg: &str) -> Vec<String> {
        let mut bad = Vec::new();
        for tag in svg.split('<').filter_map(|s| s.split('>').next()) {
            let mut seen: Vec<&str> = Vec::new();
            for part in tag.split('"').step_by(2) {
                if let Some(name) = part
                    .trim()
                    .strip_suffix('=')
                    .and_then(|p| p.rsplit(' ').next())
                {
                    if seen.contains(&name) {
                        bad.push(tag.to_owned());
                    }
                    seen.push(name);
                }
            }
        }
        bad
    }

    #[test]
    fn the_legend_lists_only_the_shapes_used_in_the_language_asked() {
        let mut chart = loop_chart(Direction::Tb);
        chart.legend = true;
        let svg = render(&chart);
        for word in ["decision", "action", "start or end"] {
            assert!(svg.contains(word), "{word}");
        }
        assert!(!svg.contains("parallel split"), "no bar in the chart");
        chart.lang = Some("uk".into());
        assert!(render(&chart).contains("рішення"));
    }

    #[test]
    fn dark_colours_come_from_the_media_query_or_the_theme() {
        let mut chart = loop_chart(Direction::Tb);
        let auto = render(&chart);
        assert!(
            auto.contains("prefers-color-scheme: dark") && auto.contains(r##"fill="#FFFFFF""##)
        );
        chart.theme = Theme::Dark;
        let dark = render(&chart);
        assert!(!dark.contains("<style>") && dark.contains(r##"fill="#0F141A""##));
        chart.theme = Theme::Light;
        assert!(!render(&chart).contains("<style>"));
    }

    /// A decision whose `n` branches each lead to a step of its own, the labels `a`, `b`, `c`.
    fn decision(n: usize) -> FlowChart {
        let mut chart = FlowChart {
            nodes: vec![node("start", Shape::Step), node("ask", Shape::Decision)],
            edges: vec![edge("start", "ask", "")],
            ..FlowChart::default()
        };
        for (i, word) in ["no", "yes", "maybe"].iter().take(n).enumerate() {
            let id = format!("t{i}");
            chart.nodes.push(node(&id, Shape::Step));
            chart.edges.push(edge("ask", &id, word));
        }
        chart
    }

    #[test]
    fn decision_branch_labels_do_not_meet_each_other_a_line_or_a_box() {
        for n in [2, 3] {
            let chart = decision(n);
            let audit = audit(&chart);
            assert_eq!(audit.label_hits, 0, "{n}-way: {:?}", audit.notes);
            assert_eq!(audit.box_hits, 0, "{n}-way: {:?}", audit.notes);
        }
    }

    /// Two decisions in a row, long labels, and two named ends.
    fn parcel(direction: Direction) -> FlowChart {
        let named = |id: &str, shape: Shape, text: &str| FlowNode {
            text: text.into(),
            ..node(id, shape)
        };
        FlowChart {
            direction,
            marks: true,
            nodes: vec![
                node("start", Shape::Initial),
                named("known", Shape::Decision, "Is the sender known?"),
                named("run", Shape::Step, "Run the depot checks"),
                named("rules", Shape::Decision, "Do all policy rules hold?"),
                named("ok", Shape::Final, "Accepted"),
                named("bad", Shape::Final, "Held for review"),
            ],
            edges: vec![
                edge("start", "known", ""),
                edge("known", "run", "[yes]"),
                edge("known", "rules", "[no]"),
                edge("run", "rules", "checks that ran"),
                edge("rules", "ok", "[yes]"),
                edge("rules", "bad", "[no]"),
            ],
            ..FlowChart::default()
        }
    }

    const ALL_WAYS: [Direction; 4] = [Direction::Tb, Direction::Bt, Direction::Lr, Direction::Rl];

    #[test]
    fn two_final_nodes_show_their_names_and_stay_apart() {
        for direction in ALL_WAYS {
            let chart = parcel(direction);
            let svg = render(&chart);
            assert!(svg.contains(">Accepted<"), "{direction:?}");
            assert!(svg.contains(">Held for review<"), "{direction:?}");
            let (ok, bad) = (rect_of(&svg, "ok"), rect_of(&svg, "bad"));
            assert!(
                ok.2 <= bad.0 || bad.2 <= ok.0 || ok.3 <= bad.1 || bad.3 <= ok.1,
                "{direction:?}: {ok:?} {bad:?}"
            );
            for (to, end) in [("ok", ok), ("bad", bad)] {
                let tip = arrow_parts(&svg, "rules", to)[0].1;
                assert!(tip.is_some_and(|p| on_border(p, end)), "{direction:?} {to}");
            }
        }
    }

    #[test]
    fn the_legend_draws_a_named_end_as_the_pill_it_is() {
        let svg = render(&FlowChart {
            legend: true,
            ..parcel(Direction::Tb)
        });
        let legend = svg
            .split_once(r#"<g aria-hidden="true">"#)
            .and_then(|(_, rest)| rest.split_once("</g>"))
            .map_or("", |(legend, _)| legend);
        assert!(legend.contains(">end<"), "{legend}");
        // The start dot is the only circle: the end sample is a double pill, not a ring.
        assert_eq!(legend.matches("<circle").count(), 1, "{legend}");
    }

    #[test]
    fn branches_of_a_decision_leave_from_different_points() {
        for direction in ALL_WAYS {
            let svg = render(&parcel(direction));
            for (from, a, b) in [("known", "run", "rules"), ("rules", "ok", "bad")] {
                assert_ne!(
                    arrow_parts(&svg, from, a)[0].0,
                    arrow_parts(&svg, from, b)[0].0,
                    "{direction:?} {from}"
                );
            }
        }
    }

    #[test]
    fn no_label_overlaps_anything_or_covers_the_end_of_an_arrow() {
        for direction in ALL_WAYS {
            for chart in [parcel(direction), decision(2), decision(3)] {
                let found = audit(&chart);
                assert_eq!(found.label_hits, 0, "{direction:?}: {:?}", found.notes);
                assert_eq!(found.box_hits, 0, "{direction:?}: {:?}", found.notes);
                let merged = merge_parallel(&chart);
                let d = layout_chart(&merged, &tree(&merged));
                for i in 0..d.labels.len() {
                    let r = seat::plate(&d, i).3;
                    for (_, pts) in &d.routes {
                        for &(x, y) in pts.first().into_iter().chain(pts.last()) {
                            assert!(
                                x < r[0] - 4 || x > r[2] + 4 || y < r[1] - 4 || y > r[3] + 4,
                                "{direction:?}: {:?} covers the end ({x},{y})",
                                d.labels[i].3
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_edge_label_is_framed_alike() {
        // A guard out of a side corner keeps its words on its line, not a number with a key below.
        for direction in [Direction::Tb, Direction::Bt] {
            assert!(
                !render(&parcel(direction)).contains("f-key"),
                "{direction:?}"
            );
        }
        let svg = render(&parcel(Direction::Tb));
        let plates = svg.matches("f-halo f-plate").count();
        assert!(plates >= 5, "{plates}");
        assert_eq!(svg.matches(r#"data-frame="label""#).count(), plates);
    }

    /// Three arrows leave one box, run together and part: each label belongs on its own arrow's part.
    #[test]
    fn labels_of_arrows_that_share_a_trunk_sit_where_each_runs_alone() {
        for direction in [Direction::Lr, Direction::Tb] {
            let ids = ["scan", "sort", "pack", "main", "night", "tag", "done"];
            let chart = FlowChart {
                direction,
                nodes: ids.iter().map(|id| node(id, Shape::Step)).collect(),
                edges: vec![
                    edge("scan", "main", "arrive"),
                    edge("main", "sort", "sort the day"),
                    edge("sort", "pack", "fill"),
                    edge("pack", "night", "count"),
                    edge("main", "night", "timers read it"),
                    edge("main", "tag", "tag on demand"),
                    edge("main", "done", "that is all"),
                    edge("night", "scan", "gaps filed"),
                ],
                ..FlowChart::default()
            };
            let audit = audit(&chart);
            assert_eq!(audit.shared_labels, 0, "{direction:?}: {:?}", audit.notes);
            assert_eq!(audit.label_hits, 0, "{direction:?}: {:?}", audit.notes);
        }
    }

    /// A parcel depot with one lane per area: three labelled arrows leave the shelf together. The first label placed can
    /// only reach its own line after the next one has left the trunk.
    #[test]
    fn a_label_takes_its_own_line_after_the_one_blocking_it_has_moved() {
        let nodes = [
            ("in", "Door", "door", Shape::Initial),
            ("scan", "T0 intake", "dock", Shape::Step),
            ("weigh", "T1 weigh", "scales", Shape::Step),
            ("check", "T2 customs check", "hall", Shape::Step),
            ("shelf", "shelf", "hall", Shape::Step),
            ("night", "T4 nightly and weekly", "late", Shape::Step),
            ("van", "Loading gate", "yard", Shape::Step),
            ("done", "Done", "late", Shape::Final),
            ("gone", "Gone", "road", Shape::Final),
        ];
        let lanes = ["late", "door", "hall", "yard", "dock", "scales", "road"];
        let chart = FlowChart {
            direction: Direction::Lr,
            lanes: lanes
                .iter()
                .map(|id| FlowLane {
                    id: (*id).into(),
                    title: (*id).into(),
                    icon: None,
                })
                .collect(),
            nodes: nodes
                .iter()
                .map(|(id, text, lane, shape)| FlowNode {
                    text: (*text).into(),
                    lane: Some((*lane).into()),
                    ..node(id, *shape)
                })
                .collect(),
            edges: vec![
                edge("in", "scan", "carry it inside"),
                edge("scan", "weigh", "weigh"),
                edge("weigh", "check", "send"),
                edge("check", "shelf", "stack it up"),
                edge("shelf", "night", "clock reads shelf"),
                edge("shelf", "van", "load on demand"),
                edge("shelf", "gone", "shelving is the end"),
                edge("van", "done", "check the loaded crates"),
                edge("night", "done", "count them"),
                edge("night", "in", "findings filed as items"),
            ],
            ..FlowChart::default()
        };
        let audit = audit(&chart);
        assert_eq!(audit.shared_labels, 0, "{:?}", audit.notes);
        assert_eq!(audit.label_hits, 0, "{:?}", audit.notes);
    }

    /// A review state with three branches whose labels wrap to several lines and a loop back: the labels near the fan
    /// neither meet each other, a line nor a box (they used to overlap on the shared track).
    #[test]
    fn a_fan_of_long_labels_with_a_loop_keeps_its_labels_apart() {
        let ids = ["draft", "review", "ok", "no", "back", "end"];
        let mut chart = FlowChart {
            nodes: ids.iter().map(|id| node(id, Shape::State)).collect(),
            edges: vec![
                edge("draft", "review", "submit"),
                edge("review", "ok", "approve (not the maker)"),
                edge("review", "no", "reject (remark required)"),
                edge("review", "back", "return (remark required)"),
                edge("ok", "review", "edit voids approval"),
                edge("back", "end", "archive"),
                edge("ok", "end", "archive"),
                edge("no", "end", "archive"),
            ],
            ..FlowChart::default()
        };
        chart.direction = Direction::Tb;
        let audit = audit(&chart);
        assert_eq!(audit.label_hits, 0, "{:?}", audit.notes);
        assert_eq!(audit.box_hits, 0, "{:?}", audit.notes);
    }

    #[test]
    fn a_decision_label_has_an_inline_fill_and_no_outline_and_the_borders_are_thin() {
        let svg = render(&decision(2));
        let diamond = svg
            .lines()
            .find(|l| l.contains("f-decision"))
            .expect("a decision shape");
        assert!(diamond.contains(r#"stroke-width="1.5""#), "{diamond}");
        let at = svg.find("ask</tspan>").expect("the decision label");
        let (before, _) = svg.split_at(at);
        let (_, label) = before.rsplit_once("<text").expect("its text element");
        assert!(label.contains(r##"fill="#1A202C""##), "{label}");
        assert!(
            !label.contains("stroke"),
            "no outline on the label: {label}"
        );
        for w in svg.split("stroke-width=\"").skip(1) {
            let n: f32 = w.split('"').next().unwrap_or("0").parse().unwrap_or(0.0);
            assert!(n <= 4.0, "a border or halo is too heavy: {n}");
        }
    }

    #[test]
    fn the_border_scale_is_one_palette_entry() {
        assert_eq!(crate::svg::BORDER, "1");
        assert_eq!(crate::svg::BORDER_STRONG, "1.5");
    }

    #[test]
    fn the_halo_is_repainted_in_dark_so_no_white_outline_stays() {
        let svg = render(&decision(2));
        assert!(svg.contains(".f-halo{fill:#0F141A;stroke:#0F141A;}"));
        let mut chart = decision(2);
        chart.theme = Theme::Dark;
        let dark = render(&chart);
        assert!(
            !dark.contains(r##"stroke="#FFFFFF""##),
            "no white halo on dark"
        );
    }

    #[test]
    fn interactive_adds_hooks_style_and_script_and_the_static_picture_stays_plain() {
        let mut chart = decision(2);
        chart.edges[1].id = "ask--no--t0".into();
        let plain_svg = render(&chart);
        assert!(!plain_svg.contains("<script") && !plain_svg.contains("data-atlas-id"));
        chart.interactive = true;
        chart.lang = Some("uk".into());
        let svg = render(&chart);
        for want in [
            r#"data-atlas-id="ask""#,
            r#"data-atlas-id="ask--no--t0""#,
            r#"class="m-edge atlas-edge" data-from="ask" data-to="t0""#,
            r#"class="m-elabel atlas-label""#,
            "atlas-decision",
            "<script><![CDATA[",
            "prefers-reduced-motion",
            "Показати хід",
        ] {
            assert!(svg.contains(want), "missing {want}");
        }
        assert!(
            !svg.contains("http://") || svg.matches("http://").count() == 1,
            "only the namespace"
        );
    }

    #[test]
    fn pav_keeps_order_and_distances() {
        let placed = pav(&[100, 100, 100], &[20, 20]);
        assert_eq!(placed, vec![80, 100, 120]);
    }

    /// Charts that reach every step of `layout`: loops on both sides, fork and join bars, notes, lanes, composites
    /// with arrows through the frame (in, out and a loop), fans of labels, in all four directions.
    fn layout_charts() -> Vec<(String, FlowChart)> {
        let mut charts = Vec::new();
        for d in [Direction::Tb, Direction::Bt, Direction::Lr, Direction::Rl] {
            charts.push((format!("loop {d:?}"), loop_chart(d)));
        }
        charts.push(("activity Tb".into(), activity_chart(Direction::Tb)));
        charts.push(("activity Lr".into(), activity_chart(Direction::Lr)));
        for d in [Direction::Tb, Direction::Lr] {
            charts.push((format!("lanes {d:?}"), lanes_chart(d)));
        }
        for d in [Direction::Tb, Direction::Rl] {
            charts.push((format!("composite {d:?}"), composite_chart(d)));
        }
        for k in [2, 3] {
            let mut chart = decision(k);
            chart.direction = Direction::Bt;
            charts.push((format!("decision {k}"), chart));
        }
        charts.push(("fan".into(), fan_chart()));
        charts
    }

    /// An activity: fork and join bars, a step that calls another activity, a merge with a loop back.
    fn activity_chart(direction: Direction) -> FlowChart {
        FlowChart {
            direction,
            nodes: vec![
                node("i", Shape::Initial),
                node("fork", Shape::Bar),
                node("a", Shape::Step),
                FlowNode {
                    calls: true,
                    ..node("b", Shape::Step)
                },
                node("join", Shape::Bar),
                node("m", Shape::Merge),
                node("f", Shape::Final),
            ],
            edges: vec![
                edge("i", "fork", ""),
                edge("fork", "a", ""),
                edge("fork", "b", ""),
                edge("a", "join", ""),
                edge("b", "join", ""),
                edge("join", "m", ""),
                edge("m", "f", "[done]"),
                edge("m", "a", "[again]"),
            ],
            legend: true,
            ..FlowChart::default()
        }
    }

    /// The loop chart in two lanes, with a note attached to one box.
    fn lanes_chart(d: Direction) -> FlowChart {
        let mut chart = loop_chart(d);
        chart.lanes = vec![
            FlowLane {
                id: "red".into(),
                title: "Red side".into(),
                icon: None,
            },
            FlowLane {
                id: "blue".into(),
                title: "Blue side with a longer title".into(),
                icon: None,
            },
        ];
        chart.nodes[0].lane = Some("red".into());
        chart.nodes[1].lane = Some("red".into());
        chart.nodes[2].lane = Some("blue".into());
        chart.nodes.push(FlowNode {
            id: "n".into(),
            text: "Runs once per agent".into(),
            shape: Shape::Note,
            ..FlowNode::default()
        });
        chart.edges.push(edge("n", "work", ""));
        chart
    }

    /// Top to bottom, the title of a composite stands clear of the arrows that cross its top edge.
    #[test]
    fn a_composite_title_stays_clear_of_arrows_through_the_frame() {
        let n = |id: &str, shape: Shape, parent: Option<&str>| FlowNode {
            parent: parent.map(Into::into),
            text: id.to_owned(),
            ..node(id, shape)
        };
        let chart = FlowChart {
            direction: Direction::Tb,
            nodes: vec![
                n("a", Shape::State, None),
                n("Frame title", Shape::State, None),
                n("x1", Shape::State, Some("Frame title")),
            ],
            edges: vec![edge("a", "x1", "enter")],
            ..FlowChart::default()
        };
        let svg = render(&chart);
        let (before, _) = svg
            .split_once(">Frame title</tspan>")
            .unwrap_or_else(|| panic!("{svg}"));
        let tag = before.rsplit("<text").next().unwrap_or_default();
        assert!(!tag.contains("text-anchor=\"middle\""), "{tag}");
    }

    /// Composites two deep, with arrows into, out of and back through their frames.
    fn composite_chart(d: Direction) -> FlowChart {
        let n = |id: &str, shape: Shape, parent: Option<&str>| FlowNode {
            parent: parent.map(Into::into),
            ..node(id, shape)
        };
        FlowChart {
            direction: d,
            nodes: vec![
                n("i", Shape::Initial, None),
                n("alive", Shape::State, None),
                n("i2", Shape::Initial, Some("alive")),
                n("active", Shape::State, Some("alive")),
                n("inactive", Shape::State, Some("alive")),
                n("deep", Shape::State, Some("inactive")),
                n("dead", Shape::State, None),
                n("f", Shape::Final, None),
            ],
            edges: vec![
                edge("i", "alive", ""),
                edge("i2", "active", ""),
                edge("active", "inactive", "hit [suppress]"),
                edge("inactive", "active", "wake / restore"),
                edge("deep", "dead", "hit [destroy]"),
                edge("inactive", "dead", "timeout"),
                edge("dead", "active", "revive"),
                edge("dead", "deep", "sink"),
                edge("dead", "f", ""),
            ],
            ..FlowChart::default()
        }
    }

    /// A box with a fan of three labelled branches and loops back from them.
    fn fan_chart() -> FlowChart {
        let ids = ["draft", "review", "ok", "no", "back", "end"];
        FlowChart {
            nodes: ids.iter().map(|id| node(id, Shape::State)).collect(),
            edges: vec![
                edge("draft", "review", "submit"),
                edge("review", "ok", "approve (not the maker)"),
                edge("review", "no", "reject (remark required)"),
                edge("review", "back", "return (remark required)"),
                edge("ok", "review", "edit voids approval"),
                edge("no", "draft", "rework"),
                edge("back", "end", "archive"),
                edge("ok", "end", "archive"),
                edge("no", "end", "archive"),
            ],
            ..FlowChart::default()
        }
    }

    /// Characterization of `layout`: the SVG of every chart in [`layout_charts`] stays byte-identical
    /// (`UPDATE_GOLDEN=1` rewrites `tests/fixtures/golden-flow-layout.txt`).
    #[test]
    fn layout_output_is_pinned_by_a_golden() {
        let mut got = String::new();
        for (name, chart) in layout_charts() {
            // One newline after each picture, as the end-of-file hook keeps the file.
            for part in ["== ", &name, "\n", render(&chart).trim_end(), "\n"] {
                got.push_str(part);
            }
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/golden-flow-layout.txt");
        if std::env::var_os("UPDATE_GOLDEN").is_some() {
            std::fs::write(&path, &got).unwrap();
        }
        let want = std::fs::read_to_string(&path).unwrap();
        assert!(
            got == want,
            "flow layout changed; rerun with UPDATE_GOLDEN=1 and read the diff"
        );
    }

    #[test]
    fn an_unlabelled_arrow_between_rows_gets_no_label_box() {
        let chart = FlowChart {
            wrap: Some(2),
            nodes: ["a", "b", "c", "d"]
                .iter()
                .map(|id| node(id, Shape::State))
                .collect(),
            edges: vec![edge("a", "b", ""), edge("b", "c", ""), edge("c", "d", "")],
            ..FlowChart::default()
        };
        let d = layout_chart(&chart, &tree(&chart));
        assert_eq!(d.labels, Vec::new());
    }

    #[test]
    fn composites_side_by_side_do_not_repeat_label_numbers() {
        let long =
            "a very long label that cannot sit on its line because it wraps to many lines of text";
        let n = |id: &str, shape: Shape, parent: Option<&str>| FlowNode {
            parent: parent.map(Into::into),
            ..node(id, shape)
        };
        let chart = FlowChart {
            nodes: vec![
                n("s", Shape::State, None),
                n("a", Shape::State, Some("s")),
                n("b", Shape::State, Some("s")),
                n("t", Shape::State, None),
                n("c", Shape::State, Some("t")),
                n("d", Shape::State, Some("t")),
            ],
            edges: vec![
                edge("a", "b", long),
                edge("s", "t", ""),
                edge("c", "d", long),
            ],
            ..FlowChart::default()
        };
        let numbers: Vec<usize> = layout_chart(&chart, &tree(&chart))
            .key_entries()
            .iter()
            .map(|e| e.0)
            .collect();
        assert_eq!(numbers, [1, 2]);
    }

    #[test]
    fn folding_one_lane_keeps_the_parallel_arrows_of_another() {
        let lane = |id: &str| FlowLane {
            id: id.into(),
            title: id.into(),
            icon: None,
        };
        let within = |id: &str, l: &str| FlowNode {
            lane: Some(l.into()),
            ..node(id, Shape::State)
        };
        let chart = FlowChart {
            lanes: vec![lane("red"), lane("blue")],
            nodes: vec![within("a", "red"), within("b", "red"), within("c", "blue")],
            edges: vec![
                edge("a", "b", "one"),
                edge("a", "b", "two"),
                edge("b", "c", ""),
            ],
            ..FlowChart::default()
        };
        let folded = fold(&chart, &["blue".to_owned()]);
        assert_eq!(folded.edges.len(), 3, "{:?}", folded.edges);
    }

    #[test]
    fn loops_to_different_targets_do_not_share_a_line() {
        let chart = FlowChart {
            marks: true,
            nodes: ["t1", "t2", "w", "x", "y", "z"]
                .iter()
                .map(|id| node(id, Shape::State))
                .collect(),
            edges: [
                ("t1", "t2"),
                ("t2", "w"),
                ("t2", "x"),
                ("t2", "y"),
                ("t2", "z"),
                ("x", "t1"),
                ("y", "t2"),
                ("z", "t1"),
            ]
            .iter()
            .map(|(a, b)| edge(a, b, ""))
            .collect(),
            ..FlowChart::default()
        };
        let t = tree(&chart);
        let d = layout(&chart, &t, None);
        // The run under the row of each loop: the level piece after its first drop.
        let under = |from: usize, to: usize| {
            let ce = chart
                .edges
                .iter()
                .position(|e| e.from == chart.nodes[from].id && e.to == chart.nodes[to].id);
            d.route_edge
                .iter()
                .position(|e| *e == ce)
                .map(|i| d.routes[i].1[1].1)
        };
        assert_ne!(under(3, 0), under(4, 1), "{:?}", d.routes);
    }

    #[test]
    fn a_branch_into_a_composite_does_not_run_back_through_its_diamond() {
        let n = |id: &str, shape: Shape, parent: Option<&str>, words: usize| FlowNode {
            text: "Word ".repeat(words),
            parent: parent.map(Into::into),
            ..node(id, shape)
        };
        let chart = FlowChart {
            nodes: vec![
                n("d", Shape::Decision, None, 1),
                n("other", Shape::Step, None, 1),
                n("grp", Shape::State, None, 1),
                n("g1", Shape::State, Some("grp"), 2),
                n("g2", Shape::State, Some("grp"), 2),
                n("note", Shape::Note, None, 1),
            ],
            edges: vec![
                edge("d", "other", "no"),
                edge("d", "g1", "yes"),
                edge("note", "d", ""),
            ],
            ..FlowChart::default()
        };
        let drawing = layout(&chart, &tree(&chart), None);
        let diamond = drawing.boxes.iter().find(|b| b.node == 0).map(|b| b.x);
        let branch = drawing.route_edge.iter().position(|e| *e == Some(1));
        let (x, points) = (
            diamond.expect("the diamond is drawn"),
            &drawing.routes[branch.expect("the branch is routed")].1,
        );
        let (first, second) = (points[0], points[1]);
        // A branch that leaves by a side corner goes on away from the diamond, never back over it.
        assert!(
            first.1 != second.1 || (second.0 - first.0) * (first.0 - x) >= 0,
            "diamond at {x}: {points:?}"
        );
    }
}
