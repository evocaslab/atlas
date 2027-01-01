//! Deterministic layout: three pinned columns, one bus trunk per source, orthogonal lines. No force layout:
//! the order is the order in the model file, all coordinates are integers.

use crate::model::{
    BoxShape, Group, Kind, Model, Node, Role, UNKNOWN_COLOR, UNKNOWN_ID, UNKNOWN_LABEL,
};
use crate::{RenderError, metrics};

mod auto;
mod bands;
mod clash;
mod cross;
mod groups;
mod layers;
mod nudge;
mod order;

pub use auto::{PALETTE, assign as assign_auto_colours};
pub use clash::{ClashLevel, ColourClash, colour_clashes};
pub use cross::crossings;
pub use groups::FrameTheme;

const MARGIN: i32 = 40;
const TOP: i32 = 90;
const COL0_W: i32 = 170;
const GUTTER0: i32 = 190;
const COL1_W: i32 = 270;
const GUTTER1: i32 = 240;
/// Gutter between the two halves of the collector column.
const GUTTER_AB: i32 = 260;
/// Collector columns with at least this many boxes are split in two.
const SPLIT_FROM: usize = 8;
const COL2_W: i32 = 230;
const GUTTER2: i32 = 220;
const COL3_W: i32 = 230;
const GAP: i32 = 22;
const LINE_H: i32 = 16;
const TEXT_SIZE: i32 = 13;
const PAD: i32 = 24;
const KEY_GAP: i32 = 40;
/// Width kept left of the text for an icon.
pub const ICON_W: i32 = 22;
/// Height of a container header.
const GROUP_HEAD: i32 = 34;
/// How far a container frame reaches around its boxes.
const GROUP_PAD: i32 = 14;
/// The room around and inside the frames of a `layout: by-group` picture, in pixels. The defaults are the built-in
/// look; [`layout_themed`] takes another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupTheme {
    /// How far a frame reaches around its boxes: more than in the other layouts, as there are few big frames.
    pub pad: i32,
    /// Extra room between two boxes of a layer, so a label and a frame edge never touch a box.
    pub gap: i32,
}

impl GroupTheme {
    /// The built-in look.
    pub const DEFAULT: Self = Self { pad: 22, gap: 6 };
}

impl Default for GroupTheme {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// How far a container frame reaches around its boxes in this model.
const fn group_pad(model: &Model, theme: GroupTheme) -> i32 {
    if model.layout.is_some() {
        theme.pad
    } else {
        GROUP_PAD
    }
}

/// The room between two boxes of a layer in this model.
const fn box_gap(model: &Model, theme: GroupTheme, gap: i32) -> i32 {
    if model.layout.is_some() {
        gap + theme.gap
    } else {
        gap
    }
}

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// Left.
    pub x: i32,
    /// Top.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
}

impl Rect {
    const fn cy(self) -> i32 {
        self.y + self.h / 2
    }
}

/// The box shape, which carries the node kind without colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A source (rounded pill).
    Source,
    /// A document (folded corner).
    Document,
    /// Data that is not a file (plain box).
    Datum,
    /// A program (double border).
    Program,
    /// An operation (hexagon).
    Operation,
}

/// A placed box.
#[derive(Debug, Clone)]
pub struct PlacedNode {
    /// Model id (`unknown` for the built-in node).
    pub id: String,
    /// Shape.
    pub shape: Shape,
    /// Wrapped label lines.
    pub lines: Vec<String>,
    /// The "when" cue under the label.
    pub when: Option<String>,
    /// A shape set for the kind in the model (`kinds:`); drawn instead of `shape`.
    pub form: Option<BoxShape>,
    /// The «kind» text drawn above the title (`kinds: {stereotype: true}`).
    pub stereotype: Option<String>,
    /// Box.
    pub rect: Rect,
    /// Stroke colour.
    pub color: String,
    /// Dotted border (unknown source).
    pub dotted: bool,
    /// An emoji or short symbol before the label.
    pub icon: Option<String>,
    /// Format tags of the document parts, drawn along the bottom edge.
    pub tags: Vec<String>,
    /// Files and links attached to the box and its parts (a 📎 chip when above 0).
    pub files: usize,
    /// The containers it sits in, outermost first.
    pub groups: Vec<String>,
    /// A diff mark (added, removed, changed); none for an ordinary picture.
    pub mark: Option<Mark>,
    /// The compartment rows under the title (attributes); empty for an ordinary box.
    pub members: Vec<String>,
}

/// A diff mark on a box or a line (see [`crate::diff`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// New in the second model.
    Added,
    /// Only in the first model.
    Removed,
    /// In both, with different content.
    Changed,
}

/// A container frame around neighbouring boxes of one column.
#[derive(Debug, Clone)]
pub struct PlacedGroup {
    /// Group id.
    pub id: String,
    /// Header text.
    pub label: String,
    /// Icon before the header text.
    pub icon: Option<String>,
    /// `#RRGGBB` from the model, if set.
    pub color: Option<String>,
    /// Frame.
    pub rect: Rect,
    /// The container it sits in, if any.
    pub parent: Option<String>,
    /// How many containers enclose it.
    pub depth: usize,
}

/// Cut a column of collectors into two of about equal length, at a top-level group boundary when there is one.
fn split_items(items: Vec<ColumnItem>) -> (Vec<ColumnItem>, Vec<ColumnItem>) {
    if items.len() < SPLIT_FROM {
        return (items, Vec::new());
    }
    let mid = items.len() / 2;
    let top = |i: usize| items[i].groups.first().cloned();
    let cut = (1..items.len())
        .filter(|&i| top(i) != top(i - 1) || top(i).is_none())
        .min_by_key(|&i| i.abs_diff(mid))
        .filter(|&i| i.abs_diff(mid) <= items.len() / 4)
        .unwrap_or(mid);
    let mut first = items;
    let second = first.split_off(cut);
    (first, second)
}

/// One source's bus: a stub out of the box, a vertical spine and horizontal branches.
#[derive(Debug, Clone)]
pub struct Trunk {
    /// Division id.
    pub id: String,
    /// Label (second cue besides colour).
    pub label: String,
    /// Line colour.
    pub color: String,
    /// Dotted (unknown source).
    pub dotted: bool,
    /// Marker shape index (third cue besides colour and label, see `svg::marker`).
    pub mark: usize,
    /// Stub from the box: `(x_from, y, x_spine)`.
    pub stub: (i32, i32, i32),
    /// Spine: `(x, y_top, y_bottom)`.
    pub spine: (i32, i32, i32),
    /// Branches into the targets.
    pub branches: Vec<Branch>,
}

/// One branch of a trunk: straight into a target, or round the first collector column through a corridor.
#[derive(Debug, Clone)]
pub struct Branch {
    /// Where the line meets the target's side.
    pub y: i32,
    /// Where it ends (the arrow tip).
    pub x_end: i32,
    /// Target node id.
    pub id: String,
    /// `(corridor_y, lane_x)`: leave the spine at the corridor height, run to the lane, then go to `y`.
    pub via: Option<(i32, i32)>,
    /// The whole routed line from the source box to the arrow tip (bands); empty in columns, where `stub`, `spine`,
    /// `y`, `x_end` and `via` say where it runs. When set, the trunk's `stub` and `spine` are unused.
    pub points: Vec<(i32, i32)>,
}

/// A flow line between a collector and an output.
#[derive(Debug, Clone)]
pub struct PlacedEdge {
    /// From id.
    pub from: String,
    /// To id.
    pub to: String,
    /// Label.
    pub label: String,
    /// Hover text of the line (empty: none).
    pub description: String,
    /// Solid when covered, dotted when not.
    pub covered: bool,
    /// Style and width set in the model (none: the defaults).
    pub style: Option<crate::model::LineStyle>,
    /// Width set in the model.
    pub width: Option<u8>,
    /// The end of the line set in the model (none: the filled triangle).
    pub arrow: Option<crate::model::ArrowStyle>,
    /// Cardinality text by the first box (empty: none).
    pub from_card: String,
    /// Cardinality text by the last box (empty: none).
    pub to_card: String,
    /// Line colour: that of the one source it carries, a neutral dark when sources are mixed.
    pub color: String,
    /// Orthogonal polyline.
    pub points: Vec<(i32, i32)>,
    /// Points where a branch leaves a bus shared with other lines of the same origin.
    pub joints: Vec<(i32, i32)>,
    /// Centre of the label, which is written rotated along the vertical lane.
    pub label_at: (i32, i32),
    /// A return line: it goes back to the same or an earlier column, round below the boxes.
    pub back: bool,
    /// Joins two boxes of one column: it runs down the gutter on the right and ends on the target's right side.
    pub same: bool,
    /// Which way the label reads.
    pub label_turn: LabelTurn,
    /// A diff mark (added, removed, changed); none for an ordinary picture.
    pub mark: Option<Mark>,
    /// How many model lines it stands for; a count badge is drawn from 2 up.
    pub merged: u32,
    /// The model's `kind` word, for the key; empty: none.
    pub kind: String,
}

/// Which way a line's label reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabelTurn {
    /// Turned a quarter, along a vertical lane (columns).
    #[default]
    Up,
    /// Level, along a horizontal run (bands).
    Flat,
    /// Level, on a pill centred on `label_at`, padded by [`FrameTheme::label_pad`] (`orientation: by-group`).
    Pill,
}

/// A key entry for a source.
#[derive(Debug, Clone)]
pub struct KeyDivision {
    /// Label.
    pub label: String,
    /// Colour.
    pub color: String,
    /// Dotted.
    pub dotted: bool,
    /// Marker shape index, the same as on the trunk.
    pub mark: usize,
    /// Icon of the source.
    pub icon: Option<String>,
}

/// The finished layout.
#[derive(Debug, Clone)]
pub struct Layout {
    /// The shape set per node kind in `kinds:` (source, document, datum, program, operation), for the legend.
    pub kind_forms: [Option<BoxShape>; 5],
    /// The caption per node kind in the same order, in the model's language ([`Model::kind_legend`]).
    pub kind_legends: [String; 5],
    /// Language of the legend and the headings.
    pub lang: crate::model::Lang,
    /// Title.
    pub title: String,
    /// View name shown under the title.
    pub view: String,
    /// The id of that view (or [`crate::model::FULL_VIEW`]): what renders it again, as `view` may be a label.
    pub view_id: String,
    /// Canvas width.
    pub width: i32,
    /// Canvas height.
    pub height: i32,
    /// Top of the key.
    pub key_y: i32,
    /// Boxes, columns left to right.
    pub nodes: Vec<PlacedNode>,
    /// Container frames, drawn behind the boxes.
    pub groups: Vec<PlacedGroup>,
    /// Bus trunks.
    pub trunks: Vec<Trunk>,
    /// Flow lines.
    pub edges: Vec<PlacedEdge>,
    /// Sources shown, for the key.
    pub key_divisions: Vec<KeyDivision>,
    /// Column x positions, left to right: sources and collectors always; results and consumers only when they hold boxes.
    pub col_x: Vec<i32>,
    /// The heading of each column in `col_x`.
    pub col_heads: Vec<&'static str>,
    /// The baseline of each heading in `col_x` (one row at the top in columns, one per band in bands).
    pub col_y: Vec<i32>,
    /// Notes about manual offsets (`pos:`) that could not be applied as written; empty when all fit.
    pub warnings: Vec<String>,
    /// The orientation this layout was made in, so the page can start in the same state.
    pub orientation: Orientation,
}

fn n(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(i32::MAX)
}

/// The smallest size a label is drawn at: a single word that is too wide at the label size shrinks down to this, and
/// a word that is still too wide is broken with a hyphen.
pub const MIN_TEXT_SIZE: i32 = 10;

/// Room a box shape's glyph takes at the right of the text, on top of the usual right margin (the glyph sits at the top
/// right: a component's two bars start 25 px from the edge, an artifact's page 22, an actor's arms 18).
#[must_use]
pub const fn form_reserve(form: Option<BoxShape>) -> i32 {
    match form {
        Some(BoxShape::Component) => 14,
        Some(BoxShape::Artifact) => 11,
        Some(BoxShape::Actor) => 7,
        _ => 0,
    }
}

/// The width a box `w` px wide leaves for text: its margins, the icon at the left and the glyph of its shape.
#[must_use]
pub const fn text_room(w: i32, has_icon: bool, form: Option<BoxShape>) -> i32 {
    w - PAD - if has_icon { ICON_W } else { 0 } - form_reserve(form)
}

/// The size to draw `text` at so it fits `room` px: the label size, or smaller down to [`MIN_TEXT_SIZE`].
#[must_use]
pub fn fit_size(text: &str, room: i32, bold: bool) -> i32 {
    let mut size = TEXT_SIZE;
    while size > MIN_TEXT_SIZE && metrics::width(text, size, bold) > room {
        size -= 1;
    }
    size
}

/// `word` cut into pieces that fit `room` px at the smallest size, every piece but the last ending in a hyphen; a word
/// that fits (shrunk, if need be) stays whole.
fn break_word(word: &str, room: i32, bold: bool) -> Vec<String> {
    if metrics::width(word, MIN_TEXT_SIZE, bold) <= room {
        return vec![word.to_owned()];
    }
    let mut pieces: Vec<String> = Vec::new();
    let mut piece = String::new();
    for c in word.chars() {
        let grown = format!("{piece}{c}-");
        if !piece.is_empty() && metrics::width(&grown, MIN_TEXT_SIZE, bold) > room {
            piece.push('-');
            pieces.push(std::mem::take(&mut piece));
        }
        piece.push(c);
    }
    pieces.push(piece);
    pieces
}

/// Wrap `text` so each line is at most `max_px` wide at the label size. A single word that is too wide stays whole
/// when it fits at a smaller size (see [`fit_size`]) and is broken with a hyphen when it does not.
fn wrap(text: &str, max_px: i32, bold: bool) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(last) if metrics::width(&format!("{last} {word}"), TEXT_SIZE, bold) <= max_px => {
                last.push(' ');
                last.push_str(word);
            }
            _ => lines.extend(break_word(word, max_px, bold)),
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Height of one compartment row.
pub const MEMBER_H: i32 = 14;

fn box_height(lines: usize, members: usize, has_when: bool, has_tags: bool, min: i32) -> i32 {
    let compartment = if members == 0 {
        0
    } else {
        n(members) * MEMBER_H + 1
    };
    let extra = compartment + i32::from(has_when) * LINE_H + i32::from(has_tags) * (LINE_H + 2);
    (n(lines) * LINE_H + 18 + extra).max(min)
}

/// Spread of `count` lines on one box edge: the offset of line `pos` from the centre.
fn spread(pos: usize, count: usize) -> i32 {
    (2 * n(pos) - (n(count) - 1)) * 4
}

fn shape_of(kind: Kind) -> Shape {
    match kind {
        Kind::Source | Kind::Document => Shape::Document,
        Kind::Datum => Shape::Datum,
        Kind::Program => Shape::Program,
        Kind::Operation => Shape::Operation,
    }
}

struct Source<'a> {
    id: &'a str,
    label: &'a str,
    color: &'a str,
    dotted: bool,
    icon: Option<&'a str>,
    group: Option<&'a str>,
}

/// One box to place in a column.
#[derive(Clone)]
struct ColumnItem {
    id: String,
    shape: Shape,
    form: Option<BoxShape>,
    stereotype: Option<String>,
    label: String,
    when: Option<String>,
    color: String,
    dotted: bool,
    icon: Option<String>,
    groups: Vec<String>,
    tags: Vec<String>,
    files: usize,
    members: Vec<String>,
}

/// The containers around `group`, outermost first (a parent loop stops after a few levels).
fn chain(groups: &[Group], group: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = group;
    while let Some(id) = cur {
        if out.iter().any(|o| o == id) || out.len() > 8 {
            break;
        }
        out.push(id.to_owned());
        cur = groups
            .iter()
            .find(|g| g.id == id)
            .and_then(|g| g.parent.as_deref());
    }
    out.reverse();
    out
}

/// How many container levels sit below `id` (0 when it holds boxes only).
fn levels_below(groups: &[Group], id: &str, guard: usize) -> usize {
    if guard > 8 {
        return 0;
    }
    groups
        .iter()
        .filter(|g| g.parent.as_deref() == Some(id))
        .map(|g| 1 + levels_below(groups, &g.id, guard + 1))
        .max()
        .unwrap_or(0)
}

/// The drawing options of a kind: the shape set for it and the «kind» text.
fn kind_style(model: &Model, kind: Kind) -> (Option<BoxShape>, Option<String>) {
    let (shape, stereotype) = model
        .kinds
        .get(&kind)
        .map_or((None, false), |s| (s.shape, s.stereotype));
    let name = match kind {
        Kind::Source => "source",
        Kind::Document => "document",
        Kind::Datum => "datum",
        Kind::Program => "program",
        Kind::Operation => "operation",
    };
    (shape, stereotype.then(|| format!("«{name}»")))
}

fn source_items(sources: &[Source<'_>], model: &Model) -> Vec<ColumnItem> {
    let groups = &model.groups;
    let (form, stereotype) = kind_style(model, Kind::Source);
    let items: Vec<ColumnItem> = sources
        .iter()
        .map(|s| ColumnItem {
            id: s.id.to_owned(),
            shape: Shape::Source,
            form,
            stereotype: stereotype.clone(),
            label: s.label.to_owned(),
            when: None,
            color: s.color.to_owned(),
            dotted: s.dotted,
            icon: s.icon.map(str::to_owned),
            groups: chain(groups, s.group),
            tags: Vec::new(),
            files: 0,
            members: Vec::new(),
        })
        .collect();
    keep_together(&items, 0)
}

/// Members of one container sit together, at the place of the first member; nested containers do the same one
/// level down.
fn keep_together(items: &[ColumnItem], depth: usize) -> Vec<ColumnItem> {
    let mut out: Vec<ColumnItem> = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for item in items {
        match item.groups.get(depth) {
            None => out.push(item.clone()),
            Some(g) if !done.contains(&g.as_str()) => {
                done.push(g);
                let members: Vec<ColumnItem> = items
                    .iter()
                    .filter(|i| i.groups.get(depth) == Some(g))
                    .cloned()
                    .collect();
                out.extend(keep_together(&members, depth + 1));
            }
            Some(_) => {}
        }
    }
    out
}

fn column_items(visible: &[&Node], role: Role, model: &Model) -> Vec<ColumnItem> {
    let groups = &model.groups;
    let items: Vec<ColumnItem> = visible
        .iter()
        .copied()
        .filter(|n| n.role == role)
        .map(|n| {
            let group_color = group_color(model, n.group.as_deref());
            let color = if n.unknown {
                UNKNOWN_COLOR
            } else {
                group_color.as_deref().unwrap_or("#444444")
            };
            let mut tags: Vec<String> = Vec::new();
            for part in &n.parts {
                let tag = part.format.tag().to_owned();
                if !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
            let (form, stereotype) = kind_style(model, n.kind);
            ColumnItem {
                id: n.id.clone(),
                shape: shape_of(n.kind),
                form,
                stereotype,
                label: n.label.clone(),
                when: n.when.clone().or_else(|| {
                    (model.default_when
                        && matches!(n.kind, Kind::Document | Kind::Datum)
                        && n.role != Role::Consumer
                        && n.members.is_empty())
                    .then(|| NO_WHEN.to_owned())
                }),
                color: color.to_owned(),
                dotted: n.unknown,
                icon: n
                    .icon
                    .clone()
                    .or_else(|| Some(default_icon(n.kind).to_owned())),
                groups: chain(groups, n.group.as_deref()),
                tags,
                files: n.attachments.len()
                    + n.parts.iter().map(|p| p.attachments.len()).sum::<usize>(),
                members: n.members.clone(),
            }
        })
        .collect();
    keep_together(&items, 0)
}

/// Stack the items top-down in one column, with a frame and a header around each container (nested containers
/// get wider frames outwards); returns the y below the last box.
fn place_column(
    placed: &mut Vec<PlacedNode>,
    frames: &mut Vec<PlacedGroup>,
    groups: &[Group],
    items: Vec<ColumnItem>,
    x: i32,
    w: i32,
    spacing: Spacing,
) -> i32 {
    let gap = spacing.gap;
    let mut y = TOP;
    let mut open: Vec<(String, i32)> = Vec::new();
    let close_one = |frames: &mut Vec<PlacedGroup>, open: &mut Vec<(String, i32)>, y: i32| -> i32 {
        let Some((id, top)) = open.pop() else {
            return 0;
        };
        if let Some(g) = groups.iter().find(|g| g.id == id) {
            let inset = GROUP_PAD * (1 + n(levels_below(groups, &id, 0)));
            frames.push(PlacedGroup {
                id,
                label: g.label.clone(),
                icon: g.icon.clone().or_else(|| Some("📁".to_owned())),
                color: g.color.clone(),
                rect: Rect {
                    x: x - inset,
                    y: top,
                    w: w + 2 * inset,
                    h: y - gap + GROUP_PAD - top,
                },
                parent: g.parent.clone(),
                depth: open.len(),
            });
        }
        // Room under a top-level frame for the corridors that run in the gap below it.
        if open.is_empty() {
            GROUP_PAD + 18
        } else {
            GROUP_PAD
        }
    };
    for item in items {
        let common = open
            .iter()
            .zip(&item.groups)
            .take_while(|(o, g)| &o.0 == *g)
            .count();
        while open.len() > common {
            y += close_one(frames, &mut open, y);
        }
        for g in &item.groups[common..] {
            open.push((g.clone(), y));
            y += GROUP_HEAD;
        }
        let text_w = text_room(w, item.icon.is_some(), item.form);
        let lines = wrap(&item.label, text_w, item.shape == Shape::Source);
        let h = box_height(
            lines.len(),
            item.members.len(),
            item.when.is_some(),
            !item.tags.is_empty() || item.files > 0,
            spacing.min_h,
        );
        placed.push(PlacedNode {
            id: item.id,
            shape: item.shape,
            form: item.form,
            stereotype: item.stereotype,
            lines,
            when: item.when,
            rect: Rect { x, y, w, h },
            color: item.color,
            dotted: item.dotted,
            icon: item.icon,
            tags: item.tags,
            files: item.files,
            groups: item.groups,
            mark: None,
            members: item.members,
        });
        y += h + gap;
    }
    while !open.is_empty() {
        y += close_one(frames, &mut open, y);
    }
    y
}

/// The sources shown in a view: divisions with a visible target, plus the built-in unknown source when needed.
fn collect_sources<'a>(
    model: &'a Model,
    view: &str,
    targets_of: &dyn Fn(&str) -> Vec<&'a Node>,
    has_unknown: bool,
) -> Vec<Source<'a>> {
    let mut sources: Vec<Source<'a>> = model
        .divisions
        .iter()
        .filter(|d| Model::in_view(&d.views, view) && !targets_of(&d.id).is_empty())
        .map(|d| Source {
            id: &d.id,
            label: &d.label,
            color: &d.color,
            dotted: false,
            icon: d.icon.as_deref(),
            group: d.group.as_deref(),
        })
        .collect();
    if has_unknown {
        sources.push(Source {
            id: UNKNOWN_ID,
            label: UNKNOWN_LABEL,
            color: UNKNOWN_COLOR,
            dotted: true,
            icon: None,
            group: None,
        });
    }
    sources
}

/// Column positions and headings: sources and collectors always, results and consumers only when they hold boxes.
fn column_geometry(
    split: bool,
    outputs: bool,
    consumers: bool,
) -> (Vec<(i32, i32)>, Vec<&'static str>) {
    let mut v = vec![(MARGIN, COL0_W)];
    let mut heads = vec!["Джерела", "Вхідні дані"];
    let mut x = MARGIN + COL0_W + GUTTER0;
    v.push((x, COL1_W));
    x += COL1_W;
    if split {
        x += GUTTER_AB;
        v.push((x, COL1_W));
        heads.push("Вхідні дані (далі)");
        x += COL1_W;
    }
    x += GUTTER1;
    if outputs {
        v.push((x, COL2_W));
        heads.push("Результати");
        x += COL2_W + GUTTER2;
    }
    if consumers {
        v.push((x, COL3_W));
        heads.push("Споживачі");
    }
    (v, heads)
}

/// How tightly the boxes are stacked in a column: `Compact` trades air for height, so a tall picture fits a wide screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    /// The usual spacing.
    #[default]
    Normal,
    /// Smaller gaps and lower boxes.
    Compact,
}

#[derive(Debug, Clone, Copy)]
struct Spacing {
    gap: i32,
    min_h: i32,
    groups: GroupTheme,
}

impl Density {
    const fn spacing(self) -> Spacing {
        match self {
            Self::Normal => Spacing {
                gap: GAP,
                min_h: 36,
                groups: GroupTheme::DEFAULT,
            },
            Self::Compact => Spacing {
                gap: 10,
                min_h: 28,
                groups: GroupTheme::DEFAULT,
            },
        }
    }
}

/// Lay the model out for one view.
///
/// # Errors
///
/// Returns [`RenderError::UnknownView`] when the view is not defined. The model is not validated here; call
/// [`crate::validate::validate`] first.
pub fn layout(model: &Model, view: &str) -> Result<Layout, RenderError> {
    layout_with(model, view, Density::Normal)
}

/// How the roles are arranged: side by side (a wide screen, print) or stacked (a phone held upright).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize, serde::Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    /// Four columns left to right: sources, collectors, results, consumers.
    #[default]
    Columns,
    /// The same roles as horizontal bands top to bottom, boxes left to right in rows within about 760 px.
    Bands,
    /// Layers left to right by the longest path from the boxes nothing points to, for chains of many steps.
    Layers,
    /// Each top-level container as one frame, the frames left to right in the order of the lines between them;
    /// return lines run on lanes under the frames, labels lie level on pills ([`FrameTheme`] holds the spacing).
    #[serde(rename = "by-group")]
    ByGroup,
}

/// Like [`layout`], with a chosen vertical density.
///
/// # Errors
///
/// Returns [`RenderError::UnknownView`] when the view is not defined.
pub fn layout_with(model: &Model, view: &str, density: Density) -> Result<Layout, RenderError> {
    layout_in(model, view, density, model.start_orientation())
}

/// Like [`layout_with`], with a chosen orientation.
///
/// # Errors
///
/// Returns [`RenderError::UnknownView`] when the view is not defined.
pub fn layout_in(
    model: &Model,
    view: &str,
    density: Density,
    orientation: Orientation,
) -> Result<Layout, RenderError> {
    layout_themed(model, view, density, orientation, GroupTheme::default())
}

/// Like [`layout_in`], with the frame spacing of `theme` (read by `layout: by-group` models).
///
/// # Errors
///
/// Returns [`RenderError::UnknownView`] when the view is not defined.
pub fn layout_themed(
    model: &Model,
    view: &str,
    density: Density,
    orientation: Orientation,
    theme: GroupTheme,
) -> Result<Layout, RenderError> {
    let d = Spacing {
        groups: theme,
        ..density.spacing()
    };
    if view != crate::model::FULL_VIEW && !model.views.iter().any(|v| v.id == view) {
        return Err(RenderError::UnknownView(view.to_owned()));
    }
    let merged = merge_parallel(model);
    let model = merged.as_ref().unwrap_or(model);
    let visible: Vec<&Node> = model
        .nodes
        .iter()
        .filter(|n| Model::in_view(&n.views, view))
        .collect();
    let targets_of = |div: &str| -> Vec<&Node> {
        visible
            .iter()
            .copied()
            .filter(|n| n.role == Role::Collector && n.sources.iter().any(|s| s == div))
            .collect()
    };
    let mut unknown_targets: Vec<&Node> = visible
        .iter()
        .copied()
        .filter(|n| n.role == Role::Collector && n.unknown)
        .collect();
    // Past a few boxes the fan from one "source unknown" node is a wall of lines: the boxes keep their dotted border.
    if unknown_targets.len() > crate::model::UNKNOWN_FAN_MAX {
        unknown_targets.clear();
    }
    let sources = collect_sources(model, view, &targets_of, !unknown_targets.is_empty());
    let consumers = column_items(&visible, Role::Consumer, model);
    let outputs = column_items(&visible, Role::Output, model);
    let collectors = column_items(&visible, Role::Collector, model);
    // By-group frames boxes by their containers and needs no sources, so only columns and bands are redirected.
    if matches!(orientation, Orientation::Columns | Orientation::Bands) && model.layers_only() {
        let mut shown = layout_themed(model, view, density, Orientation::Layers, theme)?;
        shown.warnings.push(
            "columns and bands need a model with sources: this one is drawn in layers".to_owned(),
        );
        return Ok(shown);
    }
    if orientation == Orientation::Bands {
        let placed = bands::layout(
            bands::Input {
                model,
                sources: &sources,
                unknown_targets: &unknown_targets,
                targets_of: &targets_of,
                roles: [collectors, outputs, consumers],
            },
            d,
        );
        return Ok(finish(model, view, &sources, placed, (d, orientation)));
    }
    if orientation == Orientation::ByGroup {
        let placed = groups::layout(
            bands::Input {
                model,
                sources: &sources,
                unknown_targets: &unknown_targets,
                targets_of: &targets_of,
                roles: [collectors, outputs, consumers],
            },
            d,
        );
        return Ok(finish(model, view, &sources, placed, (d, orientation)));
    }
    if orientation == Orientation::Layers {
        let placed = layers::layout(
            bands::Input {
                model,
                sources: &sources,
                unknown_targets: &unknown_targets,
                targets_of: &targets_of,
                roles: [collectors, outputs, consumers],
            },
            d,
        );
        return Ok(finish(model, view, &sources, placed, (d, orientation)));
    }
    let targets = Targets {
        unknown: &unknown_targets,
        of: &targets_of,
    };
    let placed = columns_layout(
        model,
        d,
        &visible,
        &sources,
        &targets,
        [collectors, outputs, consumers],
    );
    Ok(finish(model, view, &sources, placed, (d, orientation)))
}

/// Lines with the same ends and the same look would lie side by side saying one thing: they become one line that
/// counts them, its label their different labels. `None` when the model has no such lines.
fn merge_parallel(model: &Model) -> Option<Model> {
    let look = |e: &crate::model::Edge| crate::model::Edge {
        label: String::new(),
        merged: 0,
        ..e.clone()
    };
    let mut groups: Vec<(crate::model::Edge, Vec<&crate::model::Edge>)> = Vec::new();
    for e in &model.edges {
        let key = look(e);
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(group) => group.1.push(e),
            None => groups.push((key, vec![e])),
        }
    }
    if groups.len() == model.edges.len() {
        return None;
    }
    let edges = groups
        .into_iter()
        .map(|(mut one, all)| {
            let mut said: Vec<&str> = Vec::new();
            for e in &all {
                if !e.label.is_empty() && !said.contains(&e.label.as_str()) {
                    said.push(&e.label);
                }
            }
            one.label = said.join(", ");
            one.merged = u32::try_from(all.len()).unwrap_or(u32::MAX);
            one
        })
        .collect();
    Some(Model {
        edges,
        ..model.clone()
    })
}

/// The Columns orientation: order the boxes and lanes, stack the columns, apply the manual offsets, route the lines.
fn columns_layout<'a>(
    model: &Model,
    d: Spacing,
    visible: &[&Node],
    sources: &[Source<'a>],
    targets: &Targets<'a, '_>,
    [collectors, outputs, consumers]: [Vec<ColumnItem>; 3],
) -> Placed {
    let (first_half, second_half) = split_items(collectors);
    let split = !second_half.is_empty();
    let (cols, col_heads) = column_geometry(split, !outputs.is_empty(), !consumers.is_empty());
    let last = cols.last().copied().unwrap_or((MARGIN, COL0_W));
    let width = last.0 + last.1 + MARGIN;

    let g = &model.groups;
    let optional = [second_half, outputs, consumers]
        .into_iter()
        .filter(|c| !c.is_empty());
    let columns: Vec<Vec<ColumnItem>> = [source_items(sources, model), first_half]
        .into_iter()
        .chain(optional)
        .collect();
    let ctx = order::Ctx {
        cols: &cols,
        groups: g,
        spacing: d,
        sources,
        targets,
        edges: &model.edges,
    };
    let chosen = order::arrange(
        &ctx,
        columns,
        &order::neighbours(visible, &model.edges),
        split,
    );
    let lanes = chosen.lanes;
    let mut placed: Vec<PlacedNode> = Vec::new();
    let mut frames: Vec<PlacedGroup> = Vec::new();
    let bottom = chosen
        .columns
        .into_iter()
        .zip(&cols)
        .map(|(items, &(x, w))| place_column(&mut placed, &mut frames, g, items, x, w, d))
        .max()
        .unwrap_or(TOP);
    let nudged = nudge_boxes(
        model,
        &mut placed,
        &mut frames,
        &cols,
        (width, bottom),
        d.gap,
    );
    let col_of = |id: &str| nudged.home.iter().find(|h| h.0 == id).map_or(0, |h| h.1);
    let columns = Columns {
        cols: &cols,
        of: &col_of,
    };
    let trunks = place_trunks(&placed, &frames, sources, targets, &columns, &lanes);
    let edges = place_edges(
        &placed,
        &frames,
        &model.edges,
        &columns,
        nudged.bottom,
        &|e| line_color(model, e),
    );
    let col_y = vec![COL_HEAD_Y; cols.len()];
    Placed {
        width: nudged.width,
        bottom: nudged.bottom + 12 * n(edges.iter().filter(|e| e.back).count()),
        nodes: placed,
        groups: frames,
        trunks,
        edges,
        col_x: cols.iter().map(|c| c.0).collect(),
        col_heads,
        col_y,
        warnings: nudged.warnings,
    }
}

/// The Columns placement after the manual offsets.
struct Nudged {
    /// The column each box was placed in; a manual offset moves the box, not its lanes.
    home: Vec<(String, usize)>,
    width: i32,
    bottom: i32,
    warnings: Vec<String>,
}

/// Record each box's home column, apply the `pos` offsets and grow the canvas to hold them.
fn nudge_boxes(
    model: &Model,
    placed: &mut [PlacedNode],
    frames: &mut [PlacedGroup],
    cols: &[(i32, i32)],
    (width, bottom): (i32, i32),
    gap: i32,
) -> Nudged {
    let home: Vec<(String, usize)> = placed
        .iter()
        .map(|p| {
            let c = cols.iter().position(|c| c.0 == p.rect.x).unwrap_or(0);
            (p.id.clone(), c)
        })
        .collect();
    let outcome = nudge::apply(model, placed, frames);
    let (mut width, mut bottom) = (width, bottom);
    if outcome.moved {
        let rects = || {
            placed
                .iter()
                .map(|p| p.rect)
                .chain(frames.iter().map(|f| f.rect))
        };
        width = width.max(rects().map(|r| r.x + r.w).max().unwrap_or(0) + MARGIN);
        bottom = bottom.max(rects().map(|r| r.y + r.h).max().unwrap_or(0) + gap);
    }
    Nudged {
        home,
        width,
        bottom,
        warnings: outcome.warnings,
    }
}

/// Baseline of the column headings.
const COL_HEAD_Y: i32 = 82;

/// One entry of the key, for every orientation: only what the picture uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyEntry {
    /// A box shape in use, with its index in [`Layout::kind_forms`].
    Shape(Shape, usize),
    /// A line from a known source (the arrow shows the direction).
    Flow,
    /// A line from an unknown source (dotted).
    Unknown,
    /// A box whose source is unknown (dotted border), when no "source unknown" node is drawn.
    UnknownBox,
    /// A line style set in the model (`kinds:` or `style:`) and used by a line.
    Line(crate::model::LineStyle),
    /// The lines of one `kind` word: their colour and pattern.
    Kind {
        /// The kind.
        word: String,
        /// The lines' colour.
        color: String,
        /// The lines' pattern; `None` is solid.
        style: Option<crate::model::LineStyle>,
    },
    /// A line that is not covered (dotted).
    NotCovered,
    /// The date chips: a box has `when:`. A wide entry.
    When,
    /// The format tags in use, in the order of [`FORMAT_TAGS`]. A wide entry.
    Formats(Vec<String>),
    /// The prose on source colours and icons: the picture has sources. A wide entry.
    SourceProse,
}

impl KeyEntry {
    /// Wide entries take a row of their own under the grid; the rest are one cell each (height 0 here).
    #[must_use]
    pub const fn wide_height(&self) -> i32 {
        match self {
            Self::When => 52,
            Self::Formats(_) => 44,
            Self::SourceProse => 54,
            _ => 0,
        }
    }
}

/// Every format tag the key can show, in key order.
pub const FORMAT_TAGS: [&str; 9] = [
    "W", "X", "GDoc", "GSheet", "GSlides", "PPT", "PDF", "TXT", "TXT+IMG",
];

/// Width of one key cell.
pub const KEY_ENTRY_W: i32 = 290;
/// Height of one key row.
pub const KEY_PITCH: i32 = 26;

/// The height of the key box for these entries on a canvas this wide.
#[must_use]
pub fn key_height(entries: &[KeyEntry], width: i32) -> i32 {
    let cells = entries.iter().filter(|e| e.wide_height() == 0).count();
    let wide: i32 = entries.iter().map(KeyEntry::wide_height).sum();
    let rows = n(cells.div_ceil(small_key_columns(width)));
    20 + rows * KEY_PITCH + wide
}

/// The key's entries, one function for every orientation: the shapes in use (in the order of the full list), the
/// line kinds in use, then the wide rows (dates, formats, source prose) only when the picture has what they explain.
#[must_use]
pub fn key_entries(
    nodes: &[PlacedNode],
    trunks: &[Trunk],
    edges: &[PlacedEdge],
    sources: &[KeyDivision],
) -> Vec<KeyEntry> {
    let shapes = [
        Shape::Source,
        Shape::Document,
        Shape::Datum,
        Shape::Program,
        Shape::Operation,
    ];
    let mut out: Vec<KeyEntry> = shapes
        .iter()
        .enumerate()
        .filter(|(_, s)| nodes.iter().any(|p| p.shape == **s))
        .map(|(i, s)| KeyEntry::Shape(*s, i))
        .collect();
    if !edges.is_empty() || !trunks.is_empty() {
        out.push(KeyEntry::Flow);
    }
    if trunks.iter().any(|t| t.dotted) {
        out.push(KeyEntry::Unknown);
    } else if nodes.iter().any(|p| p.dotted && p.id != UNKNOWN_ID) {
        out.push(KeyEntry::UnknownBox);
    }
    for style in [
        crate::model::LineStyle::Dashed,
        crate::model::LineStyle::Dotted,
    ] {
        if edges
            .iter()
            .any(|e| e.style == Some(style) && e.kind.is_empty())
        {
            out.push(KeyEntry::Line(style));
        }
    }
    let kinds: std::collections::BTreeSet<_> = edges
        .iter()
        .filter(|e| !e.kind.is_empty())
        .map(|e| {
            (
                &e.kind,
                &e.color,
                e.style == Some(crate::model::LineStyle::Dashed),
                e.style == Some(crate::model::LineStyle::Dotted),
            )
        })
        .collect();
    out.extend(kinds.into_iter().map(|(word, color, dashed, dotted)| {
        let style = if dashed {
            Some(crate::model::LineStyle::Dashed)
        } else {
            dotted.then_some(crate::model::LineStyle::Dotted)
        };
        KeyEntry::Kind {
            word: word.clone(),
            color: color.clone(),
            style,
        }
    }));
    if edges.iter().any(|e| !e.covered) {
        out.push(KeyEntry::NotCovered);
    }
    if nodes.iter().any(|p| p.when.is_some()) {
        out.push(KeyEntry::When);
    }
    let formats: Vec<String> = FORMAT_TAGS
        .iter()
        .filter(|t| nodes.iter().any(|p| p.tags.iter().any(|x| x == **t)))
        .map(|t| (*t).to_owned())
        .collect();
    if !formats.is_empty() {
        out.push(KeyEntry::Formats(formats));
    }
    // Source colours show on the trunks, so no trunks means nothing to explain.
    if !sources.is_empty() && !trunks.is_empty() {
        out.push(KeyEntry::SourceProse);
    }
    out
}

/// How many small-key entries fit side by side on a canvas this wide.
#[must_use]
pub fn small_key_columns(width: i32) -> usize {
    usize::try_from((width - 84) / KEY_ENTRY_W)
        .unwrap_or(1)
        .max(1)
}

/// What an arrangement places; [`finish`] adds the title and the key.
struct Placed {
    width: i32,
    /// The y below the last box and line.
    bottom: i32,
    nodes: Vec<PlacedNode>,
    groups: Vec<PlacedGroup>,
    trunks: Vec<Trunk>,
    edges: Vec<PlacedEdge>,
    col_x: Vec<i32>,
    col_heads: Vec<&'static str>,
    col_y: Vec<i32>,
    warnings: Vec<String>,
}

fn finish(
    model: &Model,
    view: &str,
    sources: &[Source<'_>],
    mut p: Placed,
    (d, orientation): (Spacing, Orientation),
) -> Layout {
    // Line style, width and end: the edge's own, else the defaults of the kind of its source box (`kinds:`).
    // Several lines of different looks may join one pair of boxes: each placed line takes its own, in model order.
    let mut used = vec![false; model.edges.len()];
    for pe in &mut p.edges {
        if let Some((i, me)) = model.edges.iter().enumerate().find(|(i, e)| {
            !used[*i]
                && e.from == pe.from
                && e.to == pe.to
                && e.covered == pe.covered
                && e.color.as_ref().is_none_or(|c| *c == pe.color)
        }) {
            used[i] = true;
            pe.merged = me.merged;
            pe.kind.clone_from(&me.kind);
            (pe.style, pe.width) = model.edge_line(me);
            pe.arrow = me.arrow;
            pe.from_card.clone_from(&me.from_card);
            pe.to_card.clone_from(&me.to_card);
        }
    }
    let key_divisions = sources
        .iter()
        .enumerate()
        .map(|(mark, s)| KeyDivision {
            label: s.label.to_owned(),
            color: s.color.to_owned(),
            dotted: s.dotted,
            mark,
            icon: s.icon.map(str::to_owned),
        })
        .collect::<Vec<_>>();
    let key_y = p.bottom + KEY_GAP - d.gap;
    let entries = key_entries(&p.nodes, &p.trunks, &p.edges, &key_divisions);
    let height = key_y + key_height(&entries, p.width) + MARGIN;
    Layout {
        title: model.title.clone(),
        lang: model.lang,
        kind_forms: [
            Kind::Source,
            Kind::Document,
            Kind::Datum,
            Kind::Program,
            Kind::Operation,
        ]
        .map(|k| model.kinds.get(&k)?.shape),
        kind_legends: [
            Kind::Source,
            Kind::Document,
            Kind::Datum,
            Kind::Program,
            Kind::Operation,
        ]
        .map(|k| model.kind_legend(k)),
        view_id: view.to_owned(),
        view: model
            .views
            .iter()
            .find(|v| v.id == view)
            .map_or_else(|| view.to_owned(), |v| v.label.clone()),
        width: p.width,
        height,
        key_y,
        nodes: p.nodes,
        groups: p.groups,
        trunks: p.trunks,
        edges: p.edges,
        key_divisions,
        col_x: p.col_x,
        col_heads: p.col_heads,
        col_y: p.col_y,
        warnings: p.warnings,
        orientation,
    }
}

fn rect_of(placed: &[PlacedNode], id: &str) -> Option<Rect> {
    placed.iter().find(|p| p.id == id).map(|p| p.rect)
}

/// The boxes each source feeds.
struct Targets<'a, 'f> {
    /// Boxes of the unknown source.
    unknown: &'f [&'a Node],
    /// Boxes of one division.
    of: &'f dyn Fn(&str) -> Vec<&'a Node>,
}

/// Column geometry, and the column each box was placed in (a manual offset does not change it).
struct Columns<'f> {
    cols: &'f [(i32, i32)],
    of: &'f dyn Fn(&str) -> usize,
}

/// How the corridor lanes in the gutter between the two collector columns follow the spine lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Via {
    /// The rightmost spine gets the leftmost lane (nested).
    Nested,
    /// Same order as the spines; the leftmost spine takes the highest corridor (lines rising to their targets).
    StairDown,
    /// Same order as the spines; the leftmost spine takes the lowest corridor (lines falling to their targets).
    StairUp,
}

/// The lane of each source's spine (by its index among the sources, 0 = leftmost) and how corridor lanes follow.
#[derive(Debug, Clone)]
struct Lanes {
    slot: Vec<usize>,
    via: Via,
}

/// One trunk per source: a stub out of the box, a spine in the first gutter, a branch into each target.
fn place_trunks(
    placed: &[PlacedNode],
    frames: &[PlacedGroup],
    sources: &[Source<'_>],
    targets: &Targets<'_, '_>,
    columns: &Columns<'_>,
    lanes: &Lanes,
) -> Vec<Trunk> {
    let (cols, col_of) = (columns.cols, columns.of);
    let x0 = MARGIN;
    let mut used: Vec<i32> = Vec::new();
    let step = ((GUTTER0 - 60) / n(sources.len()).max(1)).clamp(6, 24);
    // Spines stay right of every source box, also of one moved to the right.
    let right = placed
        .iter()
        .filter(|p| col_of(&p.id) == 0)
        .map(|p| p.rect.x + p.rect.w + 18)
        .max()
        .unwrap_or(0);
    let base = (x0 + COL0_W + 30).max(right);
    let slot_of = |k: usize| lanes.slot.get(k).copied().unwrap_or(k);
    let targets_of = |s: &Source<'_>| -> Vec<&Node> {
        if s.id == UNKNOWN_ID {
            targets.unknown.to_vec()
        } else {
            (targets.of)(s.id)
        }
    };
    // All branches of one source into the second collector column share one corridor and one lane (a trunk): the
    // corridor nearest the middle of those targets. Corridors are handed out in lane order.
    let mut by_slot: Vec<usize> = (0..sources.len()).collect();
    by_slot.sort_by_key(|&k| slot_of(k));
    if lanes.via == Via::StairUp {
        by_slot.reverse();
    }
    let last = n(sources.len().saturating_sub(1));
    let mut shared: Vec<Option<(i32, i32)>> = vec![None; sources.len()];
    for &k in &by_slot {
        let far: Vec<i32> = targets_of(&sources[k])
            .iter()
            .filter(|t| col_of(&t.id) == 2)
            .filter_map(|t| rect_of(placed, &t.id))
            .map(Rect::cy)
            .collect();
        let slot = n(slot_of(k));
        let lane = if lanes.via == Via::Nested {
            slot
        } else {
            last - slot
        };
        shared[k] = cols.get(2).filter(|_| !far.is_empty()).map(|c| {
            let near = far.iter().sum::<i32>() / n(far.len());
            (
                corridor(placed, frames, cols[1], near, &mut used),
                c.0 - 24 - 6 * lane,
            )
        });
    }
    let mut trunks = Vec::new();
    for (k, s) in sources.iter().enumerate() {
        let Some(src) = rect_of(placed, s.id) else {
            continue;
        };
        let tx = base + n(slot_of(k)) * step;
        let targets = targets_of(s);
        let shared = shared[k];
        let mut branches = Vec::new();
        for t in targets {
            let Some(r) = rect_of(placed, &t.id) else {
                continue;
            };
            // Incoming bus lines on this target, in source order.
            let incoming: Vec<&str> = sources
                .iter()
                .filter(|o| {
                    if o.id == UNKNOWN_ID {
                        t.unknown
                    } else {
                        t.sources.iter().any(|x| x == o.id)
                    }
                })
                .map(|o| o.id)
                .collect();
            let pos = incoming.iter().position(|i| *i == s.id).unwrap_or(0);
            let y = r.cy() + spread(pos, incoming.len());
            // A target in the second collector column: round the first one, through the shared corridor and lane.
            let via = shared.filter(|_| col_of(&t.id) == 2);
            branches.push(Branch {
                y,
                x_end: r.x - 2,
                id: t.id.clone(),
                via,
                points: Vec::new(),
            });
        }
        let ys = branches
            .iter()
            .map(|b| b.via.map_or(b.y, |v| v.0))
            .chain([src.cy()]);
        let top = ys.clone().min().unwrap_or_else(|| src.cy());
        let bottom = ys.max().unwrap_or_else(|| src.cy());
        trunks.push(Trunk {
            id: s.id.to_owned(),
            label: s.label.to_owned(),
            color: s.color.to_owned(),
            dotted: s.dotted,
            mark: k,
            stub: (src.x + src.w, src.cy(), tx),
            spine: (tx, top, bottom),
            branches,
        });
    }

    trunks
}

/// Flow lines from collectors to outputs, one lane each in the second gutter.
/// Where the rotated label of a lane goes: along the vertical part, the first free spot from the middle outwards.
/// `taken` holds `(x, top, bottom)` of the labels already placed; a spot is free when no label within 14 px sideways
/// overlaps it.
fn label_y(taken: &mut Vec<(i32, i32, i32)>, lx: i32, ay: i32, by: i32, label: &str) -> i32 {
    let len = metrics::width(label, 11, false) + 6;
    let (lo, hi) = (ay.min(by), ay.max(by));
    let mid = i32::midpoint(lo, hi);
    let free = |y: i32, taken: &[(i32, i32, i32)]| {
        taken
            .iter()
            .all(|&(x, t, b)| (x - lx).abs() > 14 || y + len / 2 < t || y - len / 2 > b)
    };
    let mut best = mid;
    'search: for k in 0..=40 {
        for dir in [1, -1] {
            let y = mid + dir * k * 8;
            let inside = y - len / 2 >= lo - 2 && y + len / 2 <= hi + 2;
            if (inside || k == 0) && free(y, taken) {
                best = y;
                break 'search;
            }
        }
    }
    taken.push((lx, best - len / 2, best + len / 2));
    best
}

/// The y of a horizontal corridor through the column at `x`: just below the box nearest to `near`, but never inside a
/// container's frame (a line through a container runs over its boxes and border): the gap under a container's frame
/// is used instead. Lines sharing a corridor are 6 px apart.
fn corridor(
    placed: &[PlacedNode],
    frames: &[PlacedGroup],
    (x, w): (i32, i32),
    near: i32,
    used: &mut Vec<i32>,
) -> i32 {
    // Boxes across the column's width: its own, and any moved into it.
    let across = |p: &&PlacedNode| p.rect.x < x + w && x < p.rect.x + p.rect.w;
    let inside = |y: i32| {
        frames.iter().any(|f| {
            f.rect.x <= x && x < f.rect.x + f.rect.w && f.rect.y < y && y < f.rect.y + f.rect.h
        })
    };
    let mut free: Vec<i32> = placed
        .iter()
        .filter(across)
        .map(|p| p.rect.y + p.rect.h + 5)
        .chain(
            frames
                .iter()
                .filter(|f| f.rect.x <= x && x < f.rect.x + f.rect.w)
                .map(|f| f.rect.y + f.rect.h + 12),
        )
        .filter(|y| !inside(*y))
        .collect();
    if free.is_empty() {
        free = placed
            .iter()
            .filter(across)
            .map(|p| p.rect.y + p.rect.h + 5)
            .collect();
    }
    let base = free
        .into_iter()
        .min_by_key(|y| (y - near).abs())
        .unwrap_or(near);
    let k = n(used.iter().filter(|u| (**u - base).abs() < 18).count());
    used.push(base + 6 * k);
    base + 6 * k
}

/// The `color:` of a group, else of the nearest enclosing group that has one.
fn group_color<'a>(model: &'a Model, mut id: Option<&'a str>) -> Option<String> {
    let mut hops = 0;
    while let Some(cur) = id {
        let g = model.groups.iter().find(|g| g.id == cur)?;
        if g.color.is_some() {
            return g.color.clone();
        }
        id = g.parent.as_deref();
        hops += 1;
        if hops > model.groups.len() {
            return None;
        }
    }
    None
}

/// Colour of one line: its own `color:` when the model sets one, else the colour of what leaves its source.
fn line_color(model: &Model, e: &crate::model::Edge) -> String {
    e.color
        .clone()
        .unwrap_or_else(|| edge_color(model, &e.from))
}

/// The sources that reach box `id` along the edges (in the order found), and whether an unknown one does.
fn origin_divisions<'a>(model: &'a Model, id: &'a str) -> (Vec<&'a str>, bool) {
    let mut seen: Vec<&str> = Vec::new();
    let mut stack = vec![id];
    let mut divisions: Vec<&str> = Vec::new();
    let mut unknown = false;
    while let Some(cur) = stack.pop() {
        if seen.contains(&cur) {
            continue;
        }
        seen.push(cur);
        if let Some(n) = model.nodes.iter().find(|n| n.id == cur) {
            unknown |= n.unknown;
            for d in &n.sources {
                if !divisions.contains(&d.as_str()) {
                    divisions.push(d);
                }
            }
        }
        stack.extend(
            model
                .edges
                .iter()
                .filter(|e| e.to == cur)
                .map(|e| e.from.as_str()),
        );
    }
    (divisions, unknown)
}

/// Colour of the lines that leave `id`: the colour of its one source, else its group's colour, else a neutral dark.
fn edge_color(model: &Model, id: &str) -> String {
    let (divisions, unknown) = origin_divisions(model, id);
    if divisions.is_empty() && !unknown {
        let own = model.nodes.iter().find(|n| n.id == id);
        if let Some(c) = group_color(model, own.and_then(|n| n.group.as_deref())) {
            return c;
        }
    }
    match (divisions.as_slice(), unknown) {
        ([one], false) => model
            .divisions
            .iter()
            .find(|d| d.id == *one)
            .map_or_else(|| MIXED_COLOR.to_owned(), |d| d.color.clone()),
        ([], true) => UNKNOWN_COLOR.to_owned(),
        _ => MIXED_COLOR.to_owned(),
    }
}

/// The "when" of a document or datum whose time is not stated (drawn as an open question).
pub const NO_WHEN: &str = "час не вказано";

/// Lines that carry several sources.
pub const MIXED_COLOR: &str = "#24292F";

/// Lanes used in each gutter: one per origin that crosses it.
fn count_lanes(
    live: &[&crate::model::Edge],
    gutters: usize,
    col_of: &dyn Fn(&str) -> usize,
) -> Vec<i32> {
    let mut lanes = vec![0_i32; gutters];
    let mut counted: Vec<(&str, usize)> = Vec::new();
    for e in live {
        let (ca, cb) = (col_of(&e.from), col_of(&e.to));
        for (g, n) in lanes.iter_mut().enumerate().take(cb).skip(ca) {
            if !counted.contains(&(e.from.as_str(), g)) {
                counted.push((e.from.as_str(), g));
                *n += 1;
            }
        }
    }
    lanes
}

fn live_edges<'a>(
    placed: &[PlacedNode],
    model_edges: &'a [crate::model::Edge],
) -> Vec<&'a crate::model::Edge> {
    let shown = |id: &str| rect_of(placed, id).is_some();
    model_edges
        .iter()
        .filter(|e| shown(&e.from) && shown(&e.to))
        .collect()
}

fn gutter_width(cols: &[(i32, i32)], g: usize) -> i32 {
    match (cols.get(g), cols.get(g + 1)) {
        (Some(a), Some(b)) => b.0 - a.0 - a.1,
        _ => GUTTER2,
    }
}

/// A return line leaves to the right, runs below every box and comes in from the left.
fn return_line(a: Rect, b: Rect, by: i32, bottom: i32, r: i32, color: String) -> PlacedEdge {
    let lx_out = a.x + a.w + 10 + 5 * (r % 4);
    let lx_in = b.x - 10 - 5 * (r % 4);
    let cy = bottom + 10 + 12 * r;
    PlacedEdge {
        from: String::new(),
        to: String::new(),
        label: String::new(),
        description: String::new(),
        covered: false,
        style: None,
        width: None,
        arrow: None,
        from_card: String::new(),
        to_card: String::new(),
        color,
        points: vec![
            (a.x + a.w, a.cy()),
            (lx_out, a.cy()),
            (lx_out, cy),
            (lx_in, cy),
            (lx_in, by),
            (b.x - 2, by),
        ],
        joints: Vec::new(),
        label_at: (lx_in - 5, 0),
        back: true,
        same: false,
        label_turn: LabelTurn::Up,
        mark: None,
        merged: 0,
        kind: String::new(),
    }
}

/// A line between two boxes of one column: right out of the first, down a lane, left into the target's right side.
fn same_column_line(a: Rect, b: Rect, (ay, by): (i32, i32), lx: i32, color: String) -> PlacedEdge {
    PlacedEdge {
        from: String::new(),
        to: String::new(),
        label: String::new(),
        description: String::new(),
        covered: false,
        style: None,
        width: None,
        arrow: None,
        from_card: String::new(),
        to_card: String::new(),
        color,
        points: vec![(a.x + a.w, ay), (lx, ay), (lx, by), (b.x + b.w + 2, by)],
        joints: Vec::new(),
        label_at: (lx - 5, 0),
        back: false,
        same: true,
        label_turn: LabelTurn::Up,
        mark: None,
        merged: 0,
        kind: String::new(),
    }
}

/// Where along the target's side line `i` lands: lines into one box fan out around its middle.
fn landing_offset(live: &[&crate::model::Edge], i: usize) -> i32 {
    let same: Vec<usize> = (0..live.len())
        .filter(|&j| live[j].to == live[i].to)
        .collect();
    spread(same.iter().position(|j| *j == i).unwrap_or(0), same.len())
}

/// The first lane of each gutter: 30 px right of its column, and right of any box or frame a manual offset pushed
/// into the gutter (without offsets nothing sticks out, so this is the column's edge).
fn lane_floors(placed: &[PlacedNode], frames: &[PlacedGroup], columns: &Columns<'_>) -> Vec<i32> {
    let (cols, col_of) = (columns.cols, columns.of);
    cols.iter()
        .enumerate()
        .map(|(g, &(x, w))| {
            let out = placed
                .iter()
                .filter(|p| col_of(&p.id) == g)
                .map(|p| p.rect)
                .chain(
                    frames
                        .iter()
                        .map(|f| f.rect)
                        .filter(|r| r.x < x + w && x < r.x + r.w),
                )
                .map(|r| r.x + r.w + 12)
                .max()
                .unwrap_or(0);
            (x + w + 30).max(out)
        })
        .collect()
}

/// The edge's label the first time a (target, label) pair is seen, empty after that.
fn first_label<'a>(said: &mut Vec<(&'a str, &'a str)>, e: &'a crate::model::Edge) -> String {
    let key = (e.to.as_str(), e.label.as_str());
    if said.contains(&key) {
        return String::new();
    }
    said.push(key);
    e.label.clone()
}

/// How many return lines (or same-column lines, `same`) are placed already: the next one's lane.
fn return_lanes(edges: &[PlacedEdge], same: bool) -> usize {
    edges
        .iter()
        .filter(|x| x.same == same && (x.same || x.back))
        .count()
}

/// The height at which a line crosses the skipped column at `x`: the height it already runs at, unless a box or a
/// container's frame of this column is there; else a corridor.
fn through(
    placed: &[PlacedNode],
    frames: &[PlacedGroup],
    (x, w): (i32, i32),
    held: Option<i32>,
    near: i32,
    used: &mut Vec<i32>,
) -> i32 {
    let over = |r: Rect, y: i32| r.x < x + w && x < r.x + r.w && r.y <= y && y <= r.y + r.h;
    held.filter(|&y| {
        !placed.iter().any(|p| over(p.rect, y)) && !frames.iter().any(|f| over(f.rect, y))
    })
    .unwrap_or_else(|| corridor(placed, frames, (x, w), near, used))
}

fn place_edges(
    placed: &[PlacedNode],
    frames: &[PlacedGroup],
    model_edges: &[crate::model::Edge],
    columns: &Columns<'_>,
    bottom: i32,
    color_of: &dyn Fn(&crate::model::Edge) -> String,
) -> Vec<PlacedEdge> {
    let (cols, col_of) = (columns.cols, columns.of);
    let live = live_edges(placed, model_edges);
    // Lanes used in each gutter (gutter g lies right of column g): an edge uses one in every gutter it crosses.
    // Lines of one origin share one lane per gutter (a bus), so the lane is counted once per origin.
    let lanes = count_lanes(&live, cols.len(), col_of);
    let floor = lane_floors(placed, frames, columns);
    let mut bus: Vec<(&str, usize, i32)> = Vec::new();
    let mut next = vec![0_i32; cols.len()];
    let mut edges = Vec::new();
    let mut taken: Vec<(i32, i32, i32)> = Vec::new();
    let mut used: Vec<i32> = Vec::new();
    // One label per (target, label): the other lines into the same box say the same thing.
    let mut said: Vec<(&str, &str)> = Vec::new();
    for (i, e) in live.iter().enumerate() {
        let (Some(a), Some(b)) = (rect_of(placed, &e.from), rect_of(placed, &e.to)) else {
            continue;
        };
        let out_count = live.iter().filter(|o| o.from == e.from).count();
        let (ay, by) = (a.cy(), b.cy() + landing_offset(&live, i));
        let (ca, cb) = (col_of(&e.from), col_of(&e.to));
        let shown_label = first_label(&mut said, e);
        if ca >= cb {
            let lane = (ca == cb, return_lanes(&edges, ca == cb));
            let mut back = if lane.0 {
                let lx = a.x + a.w + 12 + 5 * (n(lane.1) % 5);
                same_column_line(a, b, (ay, by), lx, color_of(e))
            } else {
                return_line(a, b, by, bottom, n(lane.1), color_of(e))
            };
            let from_y = if lane.0 { ay } else { back.points[3].1 };
            back.label_at.1 = label_y(&mut taken, back.label_at.0 + 5, from_y, by, &shown_label);
            (back.from, back.to, back.covered) = (e.from.clone(), e.to.clone(), e.covered);
            back.label = shown_label;
            back.description.clone_from(&e.description);
            edges.push(back);
            continue;
        }
        let mut points = vec![(a.x + a.w, ay)];
        let mut cur = ay;
        let mut last_lane = (0, ay, by);
        for g in ca..cb {
            let step = ((gutter_width(cols, g) - 130) / lanes[g].max(1)).clamp(6, 22);
            let known = bus.iter().find(|b| b.0 == e.from.as_str() && b.1 == g);
            let lx = known.map_or_else(|| floor[g] + next[g] * step, |k| k.2);
            if known.is_none() {
                next[g] += 1;
                bus.push((e.from.as_str(), g, lx));
            }
            // The last lane turns into the target (and stays left of a target moved into the gutter).
            let (lx, to) = if g + 1 == cb {
                (lx.min(b.x - 12), by)
            } else {
                // Through a skipped column the line runs in a corridor below a box, not through the boxes.
                let held = (g > ca).then_some(cur);
                (
                    lx,
                    through(placed, frames, cols[g + 1], held, by, &mut used),
                )
            };
            points.push((lx, cur));
            points.push((lx, to));
            last_lane = (lx, cur, to);
            cur = to;
        }
        points.push((b.x - 2, by));
        edges.push(PlacedEdge {
            from: e.from.clone(),
            to: e.to.clone(),
            label: shown_label.clone(),
            description: e.description.clone(),
            covered: e.covered,
            style: e.style,
            width: e.width,
            arrow: e.arrow,
            from_card: String::new(),
            to_card: String::new(),
            color: color_of(e),
            joints: points
                .get(2)
                .copied()
                .filter(|_| out_count > 1)
                .into_iter()
                .collect(),
            points,
            label_at: (
                last_lane.0 - 5,
                label_y(
                    &mut taken,
                    last_lane.0,
                    last_lane.1,
                    last_lane.2,
                    &shown_label,
                ),
            ),
            back: false,
            same: false,
            label_turn: LabelTurn::Up,
            mark: None,
            merged: 0,
            kind: String::new(),
        });
    }

    separate_landings(&mut edges);
    edges
}

/// Move a line's landing run down by 4 px while it lies on top of another origin's horizontal run (two lines of
/// different origins drawn as one).
fn separate_landings(edges: &mut [PlacedEdge]) {
    let overlaps = |edges: &[PlacedEdge], i: usize| -> bool {
        let pts = &edges[i].points;
        let [.., (x1, y), (x2, _)] = pts.as_slice() else {
            return false;
        };
        let (lo, hi) = (*x1.min(x2), *x1.max(x2));
        edges.iter().enumerate().any(|(j, o)| {
            j != i
                && o.from != edges[i].from
                && o.points.windows(2).any(|w| {
                    w[0].1 == *y
                        && w[1].1 == *y
                        && w[0].0.min(w[1].0).max(lo) + 8 < w[0].0.max(w[1].0).min(hi)
                })
        })
    };
    for i in 0..edges.len() {
        if edges[i].back || edges[i].same || edges[i].points.len() < 3 {
            continue;
        }
        for _ in 0..6 {
            if !overlaps(edges, i) {
                break;
            }
            let len = edges[i].points.len();
            if edges[i].points[len - 2].1 != edges[i].points[len - 1].1 {
                break;
            }
            edges[i].points[len - 2].1 += 4;
            edges[i].points[len - 1].1 += 4;
        }
    }
}

/// The icon a box shows when the model gives none.
const fn default_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Source => "🏢",
        Kind::Document => "📄",
        Kind::Datum => "🗂",
        Kind::Program => "⚙",
        Kind::Operation => "▶",
    }
}
