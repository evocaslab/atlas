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
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::metrics;

mod fold;
mod lines;

pub use fold::fold;
pub use lines::Audit;

// Writing to a `String` cannot fail.
macro_rules! put {
    ($out:expr, $($arg:tt)*) => {
        $out.write_fmt(format_args!($($arg)*)).unwrap_or_default()
    };
}

mod align;
mod draw;
mod labels;
mod lanes;
mod order;
mod route;

use align::{pav, straighten_chains, straighten_jogs};
use draw::write_svg;
use labels::{LabelHolder, label_place, spread_labels};
use lanes::{lane_bands, lane_index};
use order::{Slots, back_edges, layers, order_layers, place_x, slots, span_bars};
use route::{
    Grid, Routed, Rows, belly_tracks, channels, label_room, loop_plan, route_forward, route_loops,
    route_notes, route_ports, slide_labels,
};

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
    /// A ring with a dot: the UML final node.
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

    /// Drawn without words inside: the text becomes the tooltip.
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
}

/// One partition (swimlane).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FlowLane {
    /// The id nodes name in [`FlowNode::lane`].
    pub id: String,
    /// The heading of the lane.
    pub title: String,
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
    /// The boxes, in the order they are first met.
    pub nodes: Vec<FlowNode>,
    /// The arrows, in the order of the branches.
    pub edges: Vec<FlowEdge>,
    /// The partitions, left to right (top to bottom when the layers run sideways). Nodes without a lane go to an
    /// untitled one after them. Empty: no partitions.
    pub lanes: Vec<FlowLane>,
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

/// What a drawn part is, for its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Bg,
    Ink,
    Muted,
    Arrow,
    Head,
    Halo,
    Step,
    Decision,
    Terminal,
    State,
    Note,
    Solid,
    Ring,
    LaneHead,
    LaneBody,
    Composite,
    Legend,
}

const ROLES: [Role; 17] = [
    Role::Bg,
    Role::Ink,
    Role::Muted,
    Role::Arrow,
    Role::Head,
    Role::Halo,
    Role::Step,
    Role::Decision,
    Role::Terminal,
    Role::State,
    Role::Note,
    Role::Solid,
    Role::Ring,
    Role::LaneHead,
    Role::LaneBody,
    Role::Composite,
    Role::Legend,
];

impl Role {
    const fn class(self) -> &'static str {
        match self {
            Self::Bg => "f-bg",
            Self::Ink => "f-ink",
            Self::Muted => "f-muted",
            Self::Arrow => "f-arrow",
            Self::Head => "f-head",
            Self::Halo => "f-halo",
            Self::Step => "f-step",
            Self::Decision => "f-decision",
            Self::Terminal => "f-terminal",
            Self::State => "f-state",
            Self::Note => "f-note",
            Self::Solid => "f-solid",
            Self::Ring => "f-ring",
            Self::LaneHead => "f-lanehead",
            Self::LaneBody => "f-lanebody",
            Self::Composite => "f-composite",
            Self::Legend => "f-legend",
        }
    }

    /// Fill and stroke in the light or dark palette. Text on every fill keeps a contrast of at least 7:1.
    const fn colours(self, dark: bool) -> (Option<&'static str>, Option<&'static str>) {
        match (self, dark) {
            (Self::Bg, false) => (Some("#FFFFFF"), None),
            (Self::Bg, true) => (Some("#0F141A"), None),
            // The halo is text in the page colour with a stroke of the same colour: the dark rule must repaint both,
            // or a light stroke stays behind the letters on a dark page.
            (Self::Halo, false) => (Some("#FFFFFF"), Some("#FFFFFF")),
            (Self::Halo, true) => (Some("#0F141A"), Some("#0F141A")),
            (Self::Ink, false) => (Some("#1A202C"), None),
            (Self::Ink, true) => (Some("#E6EDF3"), None),
            (Self::Muted | Self::Head, false) => (Some("#4A5568"), None),
            (Self::Muted | Self::Head, true) => (Some("#A9B4C2"), None),
            (Self::Arrow, false) => (None, Some("#4A5568")),
            (Self::Arrow, true) => (None, Some("#A9B4C2")),
            (Self::Step, false) => (Some("#EAF1FB"), Some("#3B6FB6")),
            (Self::Step, true) => (Some("#16263B"), Some("#7DA9E8")),
            (Self::Decision, false) => (Some("#FFF3D1"), Some("#B7791F")),
            (Self::Decision, true) => (Some("#33270C"), Some("#E2B04A")),
            (Self::Terminal, false) => (Some("#E1F3E5"), Some("#2F855A")),
            (Self::Terminal, true) => (Some("#11291B"), Some("#5FBF85")),
            (Self::State, false) => (Some("#F1EBFB"), Some("#6B46C1")),
            (Self::State, true) => (Some("#231B38"), Some("#A88BEB")),
            (Self::Note, false) => (Some("#FFFBE6"), Some("#8A8A70")),
            (Self::Note, true) => (Some("#29261A"), Some("#A3A08A")),
            (Self::Solid, false) => (Some("#1A202C"), Some("#1A202C")),
            (Self::Solid, true) => (Some("#E6EDF3"), Some("#E6EDF3")),
            (Self::Ring, false) => (Some("#FFFFFF"), Some("#1A202C")),
            (Self::Ring, true) => (Some("#0F141A"), Some("#E6EDF3")),
            (Self::LaneHead, false) => (Some("#EEF1F5"), Some("#A0AEC0")),
            (Self::LaneHead, true) => (Some("#1B222C"), Some("#4A5568")),
            (Self::LaneBody, false) => (Some("#FFFFFF"), Some("#A0AEC0")),
            (Self::LaneBody | Self::Legend, true) => (Some("#0F141A"), Some("#4A5568")),
            (Self::Composite, false) => (Some("#FBF9FF"), Some("#6B46C1")),
            (Self::Composite, true) => (Some("#17132A"), Some("#A88BEB")),
            (Self::Legend, false) => (Some("#FFFFFF"), Some("#CBD5E0")),
        }
    }
}

/// Attributes for one role: a class (so the dark media query can repaint it) and the base colours.
fn paint(role: Role, theme: Theme) -> String {
    let (fill, stroke) = role.colours(theme == Theme::Dark);
    let mut out = format!(r#" class="{}""#, role.class());
    if let Some(f) = fill {
        put!(out, r#" fill="{f}""#);
    }
    if let Some(s) = stroke {
        put!(out, r#" stroke="{s}""#);
    }
    out
}

/// [`paint`] for a line drawn in a filled role's colours: the stroke only, `fill:none` inline so that neither a
/// second `fill` attribute nor the dark media query's class rule fills it.
fn line_paint(role: Role, theme: Theme) -> String {
    let (_, stroke) = role.colours(theme == Theme::Dark);
    let mut out = format!(r#" class="{}" style="fill:none""#, role.class());
    if let Some(s) = stroke {
        put!(out, r#" stroke="{s}""#);
    }
    out
}

fn dark_style() -> String {
    let mut css = String::from("<style>@media (prefers-color-scheme: dark){");
    for role in ROLES {
        let (fill, stroke) = role.colours(true);
        put!(css, ".{}{{", role.class());
        if let Some(f) = fill {
            put!(css, "fill:{f};");
        }
        if let Some(s) = stroke {
            put!(css, "stroke:{s};");
        }
        css.push('}');
    }
    css.push_str("}</style>");
    css
}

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

/// A box with its wrapped text and size, in the real (drawn) orientation.
#[derive(Debug, Clone)]
struct Boxed {
    lines: Vec<String>,
    w: i32,
    h: i32,
}

fn size_of(node: &FlowNode, sideways: bool, degree: usize) -> Boxed {
    let text = plain(&node.text);
    let rake = if node.calls { 16 } else { 0 };
    match node.shape {
        Shape::Step | Shape::Terminal | Shape::State | Shape::Note => {
            let lines = wrap(&text, if node.shape == Shape::Note { 180 } else { 200 });
            let pad = match node.shape {
                Shape::Terminal => 44,
                Shape::State => 32,
                _ => 28,
            };
            let min = if node.shape == Shape::Note { 60 } else { 84 };
            let w = (widest(&lines) + pad + rake).max(min);
            let h = (count(lines.len()) * LINE + 18).max(36);
            Boxed { lines, w, h }
        }
        Shape::Decision => {
            // The text rectangle has to fit in the diamond: tw / w + th / h <= 1. Try a few wraps, keep the smallest.
            let mut best: Option<Boxed> = None;
            for max in [110, 140, 170, 210, 260] {
                let lines = wrap(&text, max);
                let tw = widest(&lines);
                let th = count(lines.len()) * LINE;
                let w = (tw * 5 / 3 + 24).max(110);
                let h = (th * 5 / 2 + 8).max(64);
                let better = best.as_ref().is_none_or(|b| w * h < b.w * b.h);
                if better && w <= h * 3 {
                    best = Some(Boxed { lines, w, h });
                }
            }
            best.unwrap_or_else(|| {
                let lines = wrap(&text, 140);
                let w = widest(&lines) * 5 / 3 + 24;
                let h = count(lines.len()) * LINE * 5 / 2 + 8;
                Boxed { lines, w, h }
            })
        }
        Shape::Merge => Boxed {
            lines: Vec::new(),
            w: 30,
            h: 30,
        },
        Shape::Initial => Boxed {
            lines: Vec::new(),
            w: 22,
            h: 22,
        },
        Shape::Final => Boxed {
            lines: Vec::new(),
            w: 26,
            h: 26,
        },
        Shape::Bar => {
            let long = count(degree.max(2)).saturating_mul(44).max(64);
            let (w, h) = if sideways { (6, long) } else { (long, 6) };
            Boxed {
                lines: Vec::new(),
                w,
                h,
            }
        }
    }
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
    bands: Vec<Band>,
    /// The inner drawing of each composite box, in its own coordinates.
    nested: BTreeMap<usize, Self>,
    /// Arrows that cross this composite's frame: (chart edge, enters the frame, route). The route runs between the
    /// inner state and the frame's first row (in) or last row (out); `draw` carries it on to the frame's border.
    ports: Vec<(usize, bool, usize)>,
    /// Routes drawn without an arrow head: the head belongs to the piece that reaches the state inside a frame.
    headless: Vec<usize>,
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
    for (x, y, vertical, lines) in &d.labels {
        let r = label_place(*x, *y, *vertical, lines).3;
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
    let d = layout(chart, &t, None);
    lines::audit_drawing(&d, &|v| {
        (chart.nodes[v].id.clone(), chart.nodes[v].shape.diamond())
    })
}

/// Lay the chart out and write it as SVG.
#[must_use]
pub fn render(chart: &FlowChart) -> String {
    let chart = &merge_parallel(chart);
    let t = tree(chart);
    let drawing = layout(chart, &t, None);
    write_svg(chart, &t, &drawing)
}

/// Arrows with the same ends and line become one arrow, its labels one per line (two transitions between the same
/// states would otherwise lie on top of each other).
fn merge_parallel(chart: &FlowChart) -> FlowChart {
    let mut edges: Vec<FlowEdge> = Vec::with_capacity(chart.edges.len());
    for e in &chart.edges {
        match edges
            .iter_mut()
            .find(|k| k.from == e.from && k.to == e.to && k.dashed == e.dashed)
        {
            Some(k) if !e.label.is_empty() => {
                if !k.label.is_empty() {
                    k.label.push('\n');
                }
                k.label.push_str(&e.label);
            }
            Some(_) => {}
            None => edges.push(e.clone()),
        }
    }
    FlowChart {
        edges,
        marks: chart.marks || chart.interactive,
        ..chart.clone()
    }
}

/// Lay out one level of the chart: the direct members of `holder` (`None` is the top), composites first from inside.
fn layout(chart: &FlowChart, t: &Tree, holder: Option<usize>) -> Drawing {
    let sideways = matches!(chart.direction, Direction::Lr | Direction::Rl);
    let g = level_graph(chart, t, holder);
    let Sizes {
        boxes,
        nested,
        port_off,
    } = box_sizes(chart, t, &g, sideways);
    let groups = port_groups(chart, &g.port_list, &port_off);
    let pairs: Vec<(usize, usize)> = g.edges.iter().map(|&(a, b, _)| (a, b)).collect();
    let back = back_edges(g.members.len(), &pairs);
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
    belly_tracks(&grid, &plan, &mut tracks_in_gap);
    let (stub_room, drop_room) = label_room(&grid);
    let rows = Rows::new(&items, track_of, tracks_in_gap, stub_room, &drop_room);

    let mut out = Routed::default();
    route_forward(&grid, &rows, &mut out);
    route_ports(&grid, &rows, &groups, &mut out);
    route_loops(&grid, &rows, &plan, &mut out);
    route_notes(&grid, &rows, &mut out);
    if chart.direction == Direction::Tb {
        slide_labels(&grid, &rows, &mut out);
    }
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

/// Edges at this level (both ends inside the holder, lifted to its direct members), note attachments and ports.
fn level_graph(chart: &FlowChart, t: &Tree, holder: Option<usize>) -> Graph {
    let members: Vec<usize> = t.children.get(&holder).cloned().unwrap_or_default();
    let n = members.len();
    let local: BTreeMap<usize, usize> = members.iter().enumerate().map(|(i, &v)| (v, i)).collect();
    let shapes: Vec<Shape> = members.iter().map(|&m| chart.nodes[m].shape).collect();
    let is_note: Vec<bool> = shapes.iter().map(|&s| s == Shape::Note).collect();
    let mut edges: Vec<(usize, usize, usize)> = Vec::new();
    let mut anchor: Vec<Option<usize>> = vec![None; n];
    for (i, e) in chart.edges.iter().enumerate() {
        let (Some(&a), Some(&b)) = (t.index.get(&e.from), t.index.get(&e.to)) else {
            continue;
        };
        let (Some(la), Some(lb)) = (t.lift(a, holder), t.lift(b, holder)) else {
            continue;
        };
        if la == lb {
            continue;
        }
        let (la, lb) = (local[&la], local[&lb]);
        match (is_note[la], is_note[lb]) {
            (false, false) => edges.push((la, lb, i)),
            (true, false) if anchor[la].is_none() => anchor[la] = Some(lb),
            (false, true) if anchor[lb].is_none() => anchor[lb] = Some(la),
            _ => {}
        }
    }
    let port_list = holder.map_or_else(Vec::new, |h| level_ports(chart, t, h, &local, &is_note));
    Graph {
        members,
        shapes,
        is_note,
        edges,
        anchor,
        port_list,
    }
}

/// Ports: an arrow between a state inside composite `h` and one outside it runs on to the inner state. Its inner
/// part starts on an extra first row (in) or ends on an extra last row (out), where the outer part meets the frame.
fn level_ports(
    chart: &FlowChart,
    t: &Tree,
    h: usize,
    local: &BTreeMap<usize, usize>,
    is_note: &[bool],
) -> Vec<(usize, usize, bool)> {
    let holder = Some(h);
    let encloses = |v: usize| {
        let mut at = Some(h);
        for _ in 0..=t.parent.len() {
            let Some(p) = at else { break };
            if p == v {
                return true;
            }
            at = t.parent[p];
        }
        false
    };
    let mut port_list: Vec<(usize, usize, bool)> = Vec::new(); // (member, chart edge, enters)
    for (i, e) in chart.edges.iter().enumerate() {
        let (Some(&a), Some(&b)) = (t.index.get(&e.from), t.index.get(&e.to)) else {
            continue;
        };
        let (la, lb) = (t.lift(a, holder), t.lift(b, holder));
        let (inner, outer, enters) = match (la, lb) {
            (None, Some(lb)) => (lb, a, true),
            (Some(la), None) => (la, b, false),
            _ => continue,
        };
        let v = local[&inner];
        if !is_note[v] && chart.nodes[outer].shape != Shape::Note && !encloses(outer) {
            port_list.push((v, i, enters));
        }
    }
    port_list
}

/// The offset of a composite's port from the box's centre across the layers, by (member, chart edge, enters).
type PortOffsets = BTreeMap<(usize, usize, bool), i32>;

/// The boxes of one level: each member's size, the drawing inside each composite and the offsets of its ports.
struct Sizes {
    boxes: Vec<Boxed>,
    nested: BTreeMap<usize, Drawing>,
    port_off: PortOffsets,
}

/// Composite boxes: their inside first, then their size from it. Each port of the inside gets its offset from the
/// box's centre across the layers, so the outer arrow meets the frame where the inner one leaves it.
fn box_sizes(chart: &FlowChart, t: &Tree, g: &Graph, sideways: bool) -> Sizes {
    let mut nested: BTreeMap<usize, Drawing> = BTreeMap::new();
    let mut port_off: PortOffsets = BTreeMap::new();
    let mut boxes: Vec<Boxed> = Vec::with_capacity(g.members.len());
    for (v, &m) in g.members.iter().enumerate() {
        let degree = g.edges.iter().filter(|e| e.0 == v || e.1 == v).count();
        let mut size = size_of(&chart.nodes[m], sideways, degree);
        if t.children.contains_key(&Some(m)) {
            let inner = layout(chart, t, Some(m));
            let (x0, y0, x1, y1) = bounds(&inner);
            let title = wrap(&plain(&chart.nodes[m].text), 240);
            let head = count(title.len()) * LINE + 14;
            size = Boxed {
                w: (x1 - x0 + 2 * COMPOSITE_PAD).max(widest(&title) + 32),
                h: head + COMPOSITE_PAD + (y1 - y0) + COMPOSITE_PAD,
                lines: title,
            };
            // The same arithmetic as `draw` uses to place the inside in the frame.
            for &(ce, enters, ri) in &inner.ports {
                let pts = &inner.routes[ri].1;
                let Some(&(px, py)) = (if enters { pts.first() } else { pts.last() }) else {
                    continue;
                };
                let off = if sideways {
                    py - size.h / 2 + head + COMPOSITE_PAD - y0
                } else {
                    px - size.w / 2 + (size.w - (x1 - x0)) / 2 - x0
                };
                port_off.insert((v, ce, enters), off);
            }
            nested.insert(m, inner);
        }
        boxes.push(size);
    }
    Sizes {
        boxes,
        nested,
        port_off,
    }
}

/// Arrows that cross the frame to or from one state, as (member, enters, chart edges).
type PortGroup = (usize, bool, Vec<usize>);

/// Arrows that cross the frame to or from one state share one inner line (a bus), so a state with many arrows from
/// outside does not draw one line each through the frame. A state that is itself a composite shares only between
/// arrows that meet its own frame at one point.
fn port_groups(
    chart: &FlowChart,
    port_list: &[(usize, usize, bool)],
    port_off: &PortOffsets,
) -> Vec<PortGroup> {
    let mut port_groups: Vec<PortGroup> = Vec::new();
    let mut group_key: Vec<(usize, bool, Option<i32>, bool)> = Vec::new();
    for &(v, ce, enters) in port_list {
        let key = (
            v,
            enters,
            port_off.get(&(v, ce, enters)).copied(),
            chart.edges[ce].dashed,
        );
        if let Some(g) = group_key.iter().position(|k| *k == key) {
            port_groups[g].2.push(ce);
        } else {
            group_key.push(key);
            port_groups.push((v, enters, vec![ce]));
        }
    }
    port_groups
}

/// A point of layout space (x across the layer, y along the layers) in drawn space, for a level `total` long.
const fn to_drawn(direction: Direction, total: i32, (x, y): (i32, i32)) -> (i32, i32) {
    match direction {
        Direction::Tb => (x, y),
        Direction::Bt => (x, total - y),
        Direction::Lr => (y, x),
        Direction::Rl => (total - y, x),
    }
}

/// Into drawn space.
fn into_drawn(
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
    let head = band_x
        .iter()
        .map(|&(l, ..)| {
            if sideways {
                widest(&lane_titles[l]) + 20
            } else {
                count(lane_titles[l].len()) * LINE + 12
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
        });
    }
    bands
}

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
            id: String::new(),
        }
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
        assert!(svg.contains("<path d=\"M"), "the rake");
        assert!(svg.contains("<title>Text work (see flow-hit)</title>"));
    }

    #[test]
    fn lanes_keep_their_boxes_in_separate_bands() {
        let mut chart = loop_chart(Direction::Tb);
        chart.lanes = vec![
            FlowLane {
                id: "red".into(),
                title: "Red side".into(),
            },
            FlowLane {
                id: "blue".into(),
                title: "Blue side".into(),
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
            assert_eq!(repeated_attributes(&svg), Vec::<String>::new());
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
            },
            FlowLane {
                id: "blue".into(),
                title: "Blue side with a longer title".into(),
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
}
