//! The input model: divisions (sources), data nodes, flows between them, and audience views.
//!
//! The file is a strict YAML 1.2 subset (`crate::yaml::from_str_strict`): quoted strings, no anchors.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::RenderError;

/// Id of the built-in "source unknown" node; no division may use it.
pub const UNKNOWN_ID: &str = "unknown";
/// Label of the built-in "source unknown" node.
pub const UNKNOWN_LABEL: &str = "Джерело невідоме";
/// Line colour of unknown sources (dotted).
pub const UNKNOWN_COLOR: &str = "#7B3294";
/// At most this many boxes get a dotted line from the built-in "source unknown" node; with more, the node and its
/// lines are left out and each such box keeps only its dotted border (one key entry explains it).
pub const UNKNOWN_FAN_MAX: usize = 3;
/// The view that shows every node.
pub const FULL_VIEW: &str = "full";

fn default_true() -> bool {
    true
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_true(b: &bool) -> bool {
    *b
}

/// The whole file.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Model {
    /// Diagram title.
    pub title: String,
    /// Named audience views besides the implicit `full`.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub views: Vec<ViewDef>,
    /// Sources, drawn on the left in this order. Read from the `nodes:` entries with `kind: source`; a
    /// `divisions:` section in the file is refused.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub divisions: Vec<Division>,
    /// Containers that frame related nodes of one column (`group:` on a node names one).
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub groups: Vec<Group>,
    /// Data and programs, drawn in columns by role in this order.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub nodes: Vec<Node>,
    /// Flows from a node to a node in a later column.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub edges: Vec<Edge>,
    /// Files and links for the whole diagram (the source page, charts), listed in the page's panel.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub attachments: Vec<Attachment>,
    /// Abbreviations and terms: shown in the page's model panel and under any box that uses them.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub glossary: Vec<GlossaryEntry>,
    /// Per node kind drawing options (box shape, stereotype text). Without an entry a kind keeps its built-in look.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub kinds: BTreeMap<Kind, KindStyle>,
    /// Language of the legend, column headings and captions the renderer writes (`en` by default, or `uk`).
    #[serde(default)]
    pub lang: Lang,
    /// How the picture starts: `columns` (the default; roles side by side), `bands`, `layers` (long chains and
    /// graphs) or `by-group` (each top-level container as one frame with routed lines; not the same picture as
    /// `layout: by-group`). The page's orientation button and `render --orientation` override it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<crate::layout::Orientation>,
    /// How the boxes are arranged beyond the orientation: `by-group` draws every top-level group as ONE frame, in the
    /// order its edges give, and makes `layers` the starting orientation (see [`LayoutMode`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutMode>,
    /// `layers` orientation: cut the layers into rows of this many, so a long chain reads in rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<u32>,
    /// Whether a document or datum without a `when` shows the "time not stated" badge (information-model diagrams:
    /// `true`, the default). Atlas C4 views set `default_when: false`: their boxes have no "when".
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub default_when: bool,
    /// Where the model was read from (file name); names the downloaded edits file.
    #[serde(skip)]
    pub source_name: String,
    /// The edits applied on load (JSON text), so the page can keep adding to them.
    #[serde(skip)]
    pub edits_json: String,
    /// Ids of the sources written `color: auto`; their `color` holds the chosen one.
    #[serde(skip)]
    pub auto_colours: Vec<String>,
}

/// A glossary entry: a short term (an abbreviation), what it stands for and an explanation.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GlossaryEntry {
    /// The term as written in labels and descriptions (`БПС`).
    pub term: String,
    /// What it stands for (`Безпілотні системи`).
    pub full: String,
    /// An optional longer explanation.
    #[serde(default)]
    pub detail: String,
}

/// An audience view name.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ViewDef {
    /// Id used by `--view` and by `views:` lists.
    pub id: String,
    /// Human name.
    pub label: String,
}

/// A file or a link kept with the model: embedded in the HTML page as a download, or linked by address.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    /// Shown as the link text.
    pub name: String,
    /// File relative to the model file; embedded as a `data:` link.
    #[serde(default)]
    pub file: Option<String>,
    /// An address to link to instead of embedding (`https://…`).
    #[serde(default)]
    pub url: Option<String>,
    /// What the attachment is.
    #[serde(default)]
    pub detail: String,
    /// A long text kept in the model; alone it is the whole attachment, beside an image or a file it is the
    /// description shown under it.
    #[serde(default)]
    pub text: String,
    /// `false` keeps the embedded file out of an export made with `--documents marked`.
    #[serde(default = "yes")]
    pub export: bool,
    /// The file read from `file`: media type and bytes.
    #[serde(skip)]
    pub data: Option<(String, Vec<u8>)>,
}

/// The most bytes one embedded attachment may have; larger files are linked by `url` instead.
pub const MAX_ATTACHMENT: usize = 4 * 1024 * 1024;

/// A container: a labelled frame around nodes of one column that belong together; it may sit inside another.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// Referenced by `group:` on a node.
    pub id: String,
    /// Shown in the frame header.
    pub label: String,
    /// An emoji or a short symbol before the label.
    #[serde(default)]
    pub icon: Option<String>,
    /// `#RRGGBB`: tints the frame and header, colours the borders of the boxes inside and the lines that leave
    /// boxes without a source.
    #[serde(default)]
    pub color: Option<String>,
    /// Text for the click panel.
    #[serde(default)]
    pub detail: String,
    /// Free labels for `--hide` (for example `bot`); a tag hides everything that carries it.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub tags: Vec<String>,
    /// The container (`groups:` id) this one sits in.
    #[serde(default)]
    pub parent: Option<String>,
}

/// A source of data (a division, a team); it owns one coloured bus trunk.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Division {
    /// Referenced by `sources:`.
    pub id: String,
    /// Shown in the box and the key.
    pub label: String,
    /// Line colour, `#RRGGBB`.
    pub color: String,
    /// An emoji or a short symbol shown in the box and the key.
    #[serde(default)]
    pub icon: Option<String>,
    /// Views that show it; empty means all.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub views: Vec<String>,
    /// Text for the click panel.
    #[serde(default)]
    pub detail: String,
    /// Free labels for `--hide` (for example `bot`); a tag hides everything that carries it.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub tags: Vec<String>,
    /// The container (`groups:` id) the source sits in.
    #[serde(default)]
    pub group: Option<String>,
    /// A manual offset from the automatic place (columns layout only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<Pos>,
}

/// The grid step of a manual offset (`pos:`), the dot grid the page draws.
pub const POS_GRID: i32 = 24;
/// The largest manual offset either way, in pixels.
pub const POS_MAX: i32 = 480;

/// A manual offset of a box from its automatic place, in pixels: `pos: {dx: 48, dy: -24}`. Both are multiples of
/// [`POS_GRID`] within ±[`POS_MAX`]; the columns layout applies it after the automatic placement, the bands layout
/// ignores it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Pos {
    /// To the right (negative: to the left).
    #[serde(default)]
    pub dx: i32,
    /// Down (negative: up).
    #[serde(default)]
    pub dy: i32,
}

/// How one node kind is drawn (`kinds:` in the file).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct KindStyle {
    /// The kind's caption in the key and in a box's description, per language (`legend: {uk: "Таблиця", en:
    /// "Table"}`); without it the built-in caption (see [`Model::kind_legend`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<KindLegend>,
    /// The box shape; without it the kind's built-in shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<BoxShape>,
    /// Draw the kind name as «kind» above the title.
    #[serde(default)]
    pub stereotype: bool,
    /// Line style of the edges whose source box has this kind, unless the edge sets its own `style`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_style: Option<LineStyle>,
    /// Line width (1 to 8) of those edges, unless the edge sets its own `width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_width: Option<u8>,
}

/// A model's own caption for a kind, in Ukrainian and English; one given serves both languages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct KindLegend {
    /// The Ukrainian caption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uk: Option<String>,
    /// The English caption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en: Option<String>,
}

/// A UML-like box shape a kind can be set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum BoxShape {
    /// A plain rectangle.
    Rect,
    /// A rectangle with large rounded corners.
    Rounded,
    /// A rectangle with the component icon (two bars on a box) at the top right.
    Component,
    /// A rectangle with a page icon (artifact) at the top right.
    Artifact,
    /// A cylinder (data store).
    Database,
    /// A note: a rectangle with a folded corner and its fold lines.
    Note,
    /// A rectangle with a stick figure at the top right.
    Actor,
}

/// What a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A source of data (a division, a team): no column, one coloured bus trunk; needs `color`.
    Source,
    /// A document (Word, Excel, a sheet); needs a source.
    Document,
    /// Data that is not a file (a chat, a layer); needs a source.
    Datum,
    /// A program that reads or makes data.
    Program,
    /// An operation (a line of work) that uses the reports.
    Operation,
}

/// Which column a node sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Receives the bus lines from the sources (middle column).
    Collector,
    /// The third column: what is produced.
    Output,
    /// The last column: who or what uses the results (operations, recipients).
    Consumer,
}

impl Role {
    const fn default_role() -> Self {
        Self::Collector
    }

    /// Column order: collectors, outputs, consumers; an edge goes to a higher rank.
    #[must_use]
    pub const fn rank(self) -> usize {
        match self {
            Self::Collector => 0,
            Self::Output => 1,
            Self::Consumer => 2,
        }
    }
}

/// A data or program node.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// Unique id.
    pub id: String,
    /// Kind.
    pub kind: Kind,
    /// Column (a source has none).
    #[serde(default = "Role::default_role")]
    pub role: Role,
    /// Line colour of a source, `#RRGGBB`, or `auto` to have one chosen.
    #[serde(default)]
    pub color: Option<String>,
    /// Shown in the box.
    pub label: String,
    /// When it arrives or is made (for example "щодня"); the "when" cue under the box.
    #[serde(default)]
    pub when: Option<String>,
    /// Division ids it comes from.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub sources: Vec<String>,
    /// The source is not known (draws the dotted purple line).
    #[serde(default)]
    pub unknown: bool,
    /// Views that show it; empty means all.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub views: Vec<String>,
    /// Text for the click panel.
    #[serde(default)]
    pub detail: String,
    /// Free labels for `--hide` (for example `bot`); a tag hides everything that carries it.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub tags: Vec<String>,
    /// Example text for the click panel.
    #[serde(default)]
    pub example: String,
    /// File with the example text, relative to the model file.
    #[serde(default)]
    pub example_file: Option<String>,
    /// An emoji or a short symbol shown in the box.
    #[serde(default)]
    pub icon: Option<String>,
    /// The container (`groups:` id) the box sits in.
    #[serde(default)]
    pub group: Option<String>,
    /// The pieces the document is made of (a Word file, an Excel sheet, a PDF, text with pictures).
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub parts: Vec<Part>,
    /// Files and links that belong to the node as a whole.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub attachments: Vec<Attachment>,
    /// `false` keeps this node's example and parts out of an export made with `--documents marked`.
    #[serde(default = "yes")]
    pub export: bool,
    /// A manual offset from the automatic place (columns layout only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<Pos>,
    /// Rows of a compartment under the title (attributes of a class or columns of a table, one text per row, for
    /// example `id INTEGER PK`); a line below the title separates them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub members: Vec<String>,
}

/// The file format of a document part; it shows as a tag on the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// A Word file.
    Word,
    /// An Excel file.
    Excel,
    /// A Google Docs document.
    GoogleDoc,
    /// A Google Sheets spreadsheet.
    GoogleSheet,
    /// A Google Slides presentation.
    GoogleSlides,
    /// A `PowerPoint` presentation.
    Powerpoint,
    /// A PDF.
    Pdf,
    /// Plain text.
    Text,
    /// Text with pictures.
    TextImages,
    /// A picture only.
    Image,
    /// Anything else.
    Other,
}

impl Format {
    /// The short tag text on the box.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Word => "W",
            Self::Excel => "X",
            Self::GoogleDoc => "GDoc",
            Self::GoogleSheet => "GSheet",
            Self::GoogleSlides => "GSlides",
            Self::Powerpoint => "PPT",
            Self::Pdf => "PDF",
            Self::Text => "TXT",
            Self::TextImages => "TXT+IMG",
            Self::Image => "IMG",
            Self::Other => "…",
        }
    }

    /// The name in the panel.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Word => "Word",
            Self::Excel => "Excel",
            Self::GoogleDoc => "Google Docs",
            Self::GoogleSheet => "Google Sheets",
            Self::GoogleSlides => "Google Slides",
            Self::Powerpoint => "PowerPoint",
            Self::Pdf => "PDF",
            Self::Text => "текст",
            Self::TextImages => "текст із зображеннями",
            Self::Image => "зображення",
            Self::Other => "інше",
        }
    }
}

/// One piece of a document: its name, format and an optional example (text and pictures).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// Shown in the panel.
    pub name: String,
    /// File format.
    pub format: Format,
    /// What the piece holds.
    #[serde(default)]
    pub detail: String,
    /// Example text.
    #[serde(default)]
    pub example: String,
    /// File with the example text, relative to the model file.
    #[serde(default)]
    pub example_file: Option<String>,
    /// Picture files, relative to the model file (`png`, `jpg`, `gif`, `webp`, `svg`).
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub images: Vec<String>,
    /// `false` keeps this part's content out of an export made with `--documents marked`.
    #[serde(default = "yes")]
    pub export: bool,
    /// Files and links that belong to this piece.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub attachments: Vec<Attachment>,
    /// The pictures read from `images`: media type and bytes.
    #[serde(skip)]
    pub image_data: Vec<(String, Vec<u8>)>,
}

/// A flow from a node to a node in a later column.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Edge {
    /// Start node id.
    pub from: String,
    /// End node id, in a later column.
    pub to: String,
    /// Short label on the line.
    #[serde(default)]
    pub label: String,
    /// Longer words about the line, shown on hover (a `<title>`), never drawn.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// `false` draws it dotted: not covered today.
    #[serde(default = "yes")]
    pub covered: bool,
    /// Line style; unset keeps the default (solid, dotted when the source is unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<LineStyle>,
    /// Line width in pixels (1 to 8); unset keeps 2.5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u8>,
    /// The end of the line; unset keeps the filled triangle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<ArrowStyle>,
    /// Line colour as `#RRGGBB`; unset keeps the colour of the line's source. The label's frame and the head follow it,
    /// so the label reads as part of its own line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The word the key gives for lines of this `color` and `style` (`blocked`); empty: no key line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// Cardinality (or any short text) written at the start of the line, by the `from` box (`1`, `0..1`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from_card: String,
    /// Cardinality written at the end of the line, by the `to` box (`0..*`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to_card: String,
    /// A group that contains `from`: the line starts at that frame's border, not at the box (the box only places it).
    /// Layers layout only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_frame: Option<String>,
    /// A group that contains `to`: the line ends at that frame's border, not at the box. Layers layout only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_frame: Option<String>,
    /// How many lines of the model this one stands for in a picture; set by the layout, never read from a file.
    #[serde(skip)]
    pub merged: u32,
}

/// How the end of a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum ArrowStyle {
    /// No head: the line just ends at the box.
    None,
    /// An open head: two strokes (UML association).
    Open,
    /// A filled triangle (the default).
    Filled,
    /// A filled diamond (UML composition).
    Diamond,
}

/// How the boxes are grouped on the page (`layout:` in the model file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum LayoutMode {
    /// A top-level group is one frame, never split by the role of its boxes: the groups follow each other left to
    /// right in the order of the lines between them, and the boxes of a group follow each other inside its frame.
    /// The starting orientation is `layers` unless the model names another.
    #[serde(rename = "by-group")]
    ByGroup,
}

/// The language of the texts the renderer writes itself (legend, column headings, captions).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    /// Ukrainian.
    Uk,
    /// English (the default).
    #[default]
    En,
}

/// How a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum LineStyle {
    /// An unbroken line.
    Solid,
    /// Long dashes.
    Dashed,
    /// Round dots.
    Dotted,
}

const fn yes() -> bool {
    true
}

fn read_text(p: &Path) -> Result<String, RenderError> {
    std::fs::read_to_string(p).map_err(|e| RenderError::Io(p.display().to_string(), e))
}

/// The media type of a picture file by its extension.
#[must_use]
pub fn media_type(file: &str) -> &'static str {
    let ext = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        _ => "",
    }
}

/// The media type of an attachment by its extension; unknown files download as plain bytes.
#[must_use]
pub fn attachment_type(file: &str) -> &'static str {
    let ext = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("pdf") => "application/pdf",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("csv") => "text/csv",
        Some("txt") => "text/plain",
        Some("md") => "text/markdown",
        Some("json") => "application/json",
        Some("zip") => "application/zip",
        _ => {
            let m = media_type(file);
            if m.is_empty() {
                "application/octet-stream"
            } else {
                m
            }
        }
    }
}

fn load_attachments(list: &mut [Attachment], base: &Path) -> Result<(), RenderError> {
    for a in list {
        if let Some(file) = &a.file {
            let p = base.join(file);
            let bytes =
                std::fs::read(&p).map_err(|e| RenderError::Io(p.display().to_string(), e))?;
            if bytes.len() > MAX_ATTACHMENT {
                return Err(RenderError::Parse(format!(
                    "file `{file}` of attachment `{}` is larger than 4 MB; link it by `url`",
                    a.name
                )));
            }
            a.data = Some((attachment_type(file).to_owned(), bytes));
        }
    }
    Ok(())
}

impl Model {
    /// Whether the model traces where its data comes from (the information-model use): it has a source division, a
    /// box with `sources:`, or a box that says `unknown: true`. Only then do the source rule and the built-in
    /// "source unknown" node apply.
    #[must_use]
    pub fn uses_lineage(&self) -> bool {
        !self.divisions.is_empty()
            || self
                .nodes
                .iter()
                .any(|n| n.unknown || !n.sources.is_empty())
    }

    /// The orientation the picture starts in: the model's own, else `layers` for `layout: by-group`, else columns.
    #[must_use]
    pub fn start_orientation(&self) -> crate::layout::Orientation {
        self.orientation.unwrap_or_else(|| {
            if self.layout.is_some() {
                crate::layout::Orientation::Layers
            } else {
                crate::layout::Orientation::Columns
            }
        })
    }

    /// Whether only the `layers` layout is offered: a model that starts in layers and has no lineage, as an exported
    /// box view does. `columns` and `bands` are built for sources and their lines, and clip and overlap such a picture.
    #[must_use]
    pub fn layers_only(&self) -> bool {
        self.start_orientation() == crate::layout::Orientation::Layers && !self.uses_lineage()
    }

    /// The caption of a node kind in the key and in a box's description, in the model's language: the model's own
    /// (`kinds: {<kind>: {legend: {uk, en}}}`, the other language when only one is given), else the built-in one. The
    /// built-in caption of `source` is the neutral "Source" in a lineage model ([`Self::uses_lineage`]) and the generic
    /// "Group" in any other; a model that means divisions says so (`source: {legend: {uk: "Підрозділ або джерело",
    /// en: "Division or source"}}`).
    #[must_use]
    pub fn kind_legend(&self, kind: Kind) -> String {
        fn pick<'a>(lang: Lang, uk: Option<&'a str>, en: Option<&'a str>) -> Option<&'a str> {
            match lang {
                Lang::Uk => uk.or(en),
                Lang::En => en.or(uk),
            }
        }
        let own = self.kinds.get(&kind).and_then(|k| k.legend.as_ref());
        let blank = |s: &&str| !s.trim().is_empty();
        if let Some(text) = own.and_then(|l| {
            pick(
                self.lang,
                l.uk.as_deref().filter(blank),
                l.en.as_deref().filter(blank),
            )
        }) {
            return text.to_owned();
        }
        let (uk, en) = match kind {
            Kind::Source if self.uses_lineage() => ("Джерело", "Source"),
            Kind::Source => ("Група", "Group"),
            Kind::Document => ("Документ", "Document"),
            Kind::Datum => ("Дані, не файл", "Data, not a file"),
            Kind::Program => ("Програма", "Program"),
            Kind::Operation => ("Операція", "Operation"),
        };
        pick(self.lang, Some(uk), Some(en)).unwrap_or(uk).to_owned()
    }

    /// The line style and width of an edge: its own, else the `line_style` / `line_width` of the kind of its
    /// source box.
    #[must_use]
    pub fn edge_line(&self, e: &Edge) -> (Option<LineStyle>, Option<u8>) {
        let kind = self.nodes.iter().find(|n| n.id == e.from).map(|n| n.kind);
        let (style, width) = kind
            .and_then(|k| self.kinds.get(&k))
            .map_or((None, None), |s| (s.line_style, s.line_width));
        (e.style.or(style), e.width.or(width))
    }

    /// Parse model text.
    ///
    /// # Errors
    ///
    /// Returns the YAML message when the text is not a strict-subset model.
    pub fn parse(text: &str) -> Result<Self, RenderError> {
        let mut model: Self =
            crate::yaml::from_str_strict(text).map_err(|e| RenderError::Parse(e.to_string()))?;
        if !model.divisions.is_empty() {
            return Err(RenderError::Parse(
                "`divisions:` is gone: write each source as a `nodes:` entry with `kind: source` and a `color`"
                    .to_owned(),
            ));
        }
        model.split_sources()?;
        crate::layout::assign_auto_colours(&mut model);
        Ok(model)
    }

    /// Move the `kind: source` nodes into `divisions`.
    fn split_sources(&mut self) -> Result<(), RenderError> {
        let (sources, nodes): (Vec<Node>, Vec<Node>) = std::mem::take(&mut self.nodes)
            .into_iter()
            .partition(|n| n.kind == Kind::Source);
        self.nodes = nodes;
        for n in sources {
            let color = n.color.clone().ok_or_else(|| {
                RenderError::Parse(format!(
                    "source `{}` needs a `color: \"#RRGGBB\"` or `color: auto`",
                    n.id
                ))
            })?;
            if !n.sources.is_empty()
                || n.unknown
                || !n.parts.is_empty()
                || !n.attachments.is_empty()
                || !n.example.is_empty()
                || n.example_file.is_some()
                || n.when.is_some()
                || !n.members.is_empty()
            {
                return Err(RenderError::Parse(format!(
                    "source `{}` takes only id, label, color, icon, group, views, tags, detail and pos",
                    n.id
                )));
            }
            if color == "auto" {
                self.auto_colours.push(n.id.clone());
            }
            self.divisions.push(Division {
                id: n.id,
                label: n.label,
                color,
                icon: n.icon,
                views: n.views,
                detail: n.detail,
                tags: n.tags,
                group: n.group,
                pos: n.pos,
            });
        }
        Ok(())
    }

    /// Read a model file and the `example_file` texts next to it.
    ///
    /// # Errors
    ///
    /// Returns an error when a file cannot be read or the model does not parse.
    pub fn load(path: &Path) -> Result<Self, RenderError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| RenderError::Io(path.display().to_string(), e))?;
        Self::load_text(&text, path)
    }

    /// Parse model text that lives at `path` (it names the model and is the base of its `example_file`s,
    /// attachments and images, which are read from disk).
    ///
    /// # Errors
    ///
    /// Returns an error when a file cannot be read or the model does not parse.
    pub fn load_text(text: &str, path: &Path) -> Result<Self, RenderError> {
        let mut model = Self::parse(text)?;
        model.source_name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        load_attachments(&mut model.attachments, base)?;
        for node in &mut model.nodes {
            load_attachments(&mut node.attachments, base)?;
            if let Some(file) = &node.example_file {
                node.example = read_text(&base.join(file))?;
            }
            for part in &mut node.parts {
                load_attachments(&mut part.attachments, base)?;
                if let Some(file) = &part.example_file {
                    part.example = read_text(&base.join(file))?;
                }
                for image in &part.images {
                    let p = base.join(image);
                    let bytes = std::fs::read(&p)
                        .map_err(|e| RenderError::Io(p.display().to_string(), e))?;
                    part.image_data.push((media_type(image).to_owned(), bytes));
                }
            }
        }
        Ok(model)
    }

    /// Whether a list of view ids shows up in `view` (`full` shows everything, an empty list means all views).
    #[must_use]
    pub fn in_view(views: &[String], view: &str) -> bool {
        view == FULL_VIEW || views.is_empty() || views.iter().any(|v| v == view)
    }
}
