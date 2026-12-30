//! Behaviour diagrams: **flowchart**, **state** and **sequence** (the algorithm kinds), drawn as SVG.
//!
//! The information model of the rest of this crate is a data-bus picture (sources, columns, flows). A behaviour is a
//! different thing: steps, decisions, states and messages. It is its own small model, told apart by the top-level
//! `kind:` key (an information model has none), kept in the same `*.diagram.yaml` files and strict YAML subset.
//! Same input, byte-identical SVG: ranks by longest path, crossings reduced by deterministic barycentre sweeps, no
//! randomness, text widths from a fixed per-character estimate (no font is loaded).
//!
//! ```yaml
//! kind: flowchart            # flowchart | state | sequence
//! title: "Event loop"
//! description: "optional text alternative; one is generated from the structure without it"
//! direction: TB              # flowchart and state: TB (default) or LR
//! nodes:                     # flowchart: process (default) | decision | terminal; state: state (default) | start | end
//!   - {id: a, label: "Next event?", shape: decision}
//! edges:
//!   - {from: a, to: b, label: "yes"}
//! participants: [...]        # sequence only
//! steps: [...]               # sequence only: messages and notes in time order
//! ```

/// `writeln!` into a `String`, which cannot fail.
macro_rules! emit {
    ($out:expr, $($arg:tt)*) => {{
        use std::fmt::Write as _;
        writeln!($out, $($arg)*).unwrap_or_default();
    }};
}

/// `write!` into a `String`, which cannot fail.
macro_rules! put {
    ($out:expr, $($arg:tt)*) => {{
        use std::fmt::Write as _;
        write!($out, $($arg)*).unwrap_or_default();
    }};
}

mod flow;
mod sequence;
mod text;

pub use text::Text;

use crate::svg::BORDER_STRONG;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::RenderError;

/// Which behaviour picture a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum BehaviorKind {
    /// Steps and decisions: boxes, diamonds and rounded terminals joined by labelled arrows.
    Flowchart,
    /// States and transitions: rounded boxes, an initial dot and a final ring.
    State,
    /// Participants with lifelines and messages in time order.
    Sequence,
}

/// Which way the ranks run in a flowchart or a state diagram.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Direction {
    /// Top to bottom (the default).
    #[default]
    TB,
    /// Left to right.
    LR,
}

/// The look of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// A rectangle: one step (flowchart default).
    Process,
    /// A diamond: a question; every arrow leaving it carries a label (flowchart).
    Decision,
    /// A stadium: where the algorithm starts or ends (flowchart).
    Terminal,
    /// A rounded box: one state (state default).
    State,
    /// A filled dot: the initial state (state).
    Start,
    /// A ring with a dot: the final state (state).
    End,
}

/// A step, decision, terminal or state.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// Referenced by `edges:`; letters, digits, `_` and `-`.
    pub id: String,
    /// The text in the shape; `\n` breaks a line, long lines wrap by themselves. Empty for `start` and `end`.
    #[serde(default)]
    pub label: Text,
    /// Default `process` (flowchart) or `state` (state diagram).
    #[serde(default)]
    pub shape: Option<Shape>,
}

/// An arrow between two nodes.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Edge {
    /// Source node id.
    pub from: String,
    /// Target node id (may equal `from`: a self-transition).
    pub to: String,
    /// Text on the arrow (`yes`, an event, a guard).
    #[serde(default)]
    pub label: Text,
}

/// A column of a sequence diagram: who sends and receives.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Participant {
    /// Referenced by `steps:`; letters, digits, `_` and `-`.
    pub id: String,
    /// Shown in the box at the top and the bottom of the lifeline (`\n` breaks a line).
    pub label: Text,
}

/// How a message arrow looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum MessageStyle {
    /// A solid line with a filled head: a call (default).
    #[default]
    Call,
    /// A dashed line with an open head: the answer.
    Reply,
    /// A solid line with an open head: no answer is waited for.
    Async,
}

/// One row of a sequence diagram: a message (`from`, `to`, `label`) or a note (`note`, `over`).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// Sender (a message).
    #[serde(default)]
    pub from: Option<String>,
    /// Receiver; equal to `from` draws a call to itself.
    #[serde(default)]
    pub to: Option<String>,
    /// Text above the arrow.
    #[serde(default)]
    pub label: Text,
    /// Arrow look, `call` by default.
    #[serde(default)]
    pub style: MessageStyle,
    /// The text of a note.
    #[serde(default)]
    pub note: Option<Text>,
    /// The participant ids a note is drawn over (one, or two to span them).
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub over: Vec<String>,
}

/// The whole file.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Behavior {
    /// `flowchart`, `state` or `sequence`.
    pub kind: BehaviorKind,
    /// Heading drawn on the picture and the accessible name.
    pub title: Text,
    /// The text alternative (what the picture says). Generated from the structure when empty.
    #[serde(default)]
    pub description: Text,
    /// The default language of the content (`uk`, `en`, `en-GB`): plain strings are written in it, it is the
    /// fallback when a translation is missing, and every translation map must contain it.
    #[serde(default)]
    pub lang: Option<String>,
    /// The language the content was resolved to (set by `parse_lang`; not part of the file).
    #[serde(skip)]
    pub shown_lang: Option<String>,
    /// Flowchart and state: the direction the ranks run in.
    #[serde(default)]
    pub direction: Direction,
    /// Flowchart and state: the nodes in reading order (it decides ties in the layout).
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub nodes: Vec<Node>,
    /// Flowchart and state: the arrows.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub edges: Vec<Edge>,
    /// Sequence: the columns, left to right.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub participants: Vec<Participant>,
    /// Sequence: messages and notes, top to bottom.
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub steps: Vec<Step>,
}

/// Only the `kind:` key, to tell a behaviour from an information model.
#[derive(Deserialize)]
struct Probe {
    #[serde(default)]
    kind: Option<String>,
}

/// Whether the text is a behaviour file (a top-level `kind:` key); an information model has none.
#[must_use]
pub fn is_behavior(text: &str) -> bool {
    crate::yaml::from_str::<Probe>(text)
        .ok()
        .and_then(|p| p.kind)
        .is_some()
}

impl Behavior {
    /// Parse a behaviour file (strict YAML subset).
    ///
    /// # Errors
    ///
    /// [`RenderError::Parse`] with the YAML message.
    pub fn parse(text: &str) -> Result<Self, RenderError> {
        Self::parse_lang(text, None)
    }

    /// Parse a behaviour file and show its content in `wanted` (`en`, `en-GB`); a text without that translation
    /// falls back to the file's default `lang`, then to the plain text. `None` shows the default language.
    ///
    /// # Errors
    ///
    /// [`RenderError::Parse`] with the YAML message.
    pub fn parse_lang(text: &str, wanted: Option<&str>) -> Result<Self, RenderError> {
        let mut b: Self =
            crate::yaml::from_str_strict(text).map_err(|e| RenderError::Parse(e.to_string()))?;
        b.show(wanted);
        Ok(b)
    }

    /// Every piece of content, to resolve or check.
    fn texts_mut(&mut self) -> Vec<&mut Text> {
        let mut all: Vec<&mut Text> = vec![&mut self.title, &mut self.description];
        all.extend(self.nodes.iter_mut().map(|n| &mut n.label));
        all.extend(self.edges.iter_mut().map(|e| &mut e.label));
        all.extend(self.participants.iter_mut().map(|p| &mut p.label));
        for s in &mut self.steps {
            all.push(&mut s.label);
            all.extend(s.note.as_mut());
        }
        all
    }

    /// Show the content in `wanted` (see [`Behavior::parse_lang`]).
    pub fn show(&mut self, wanted: Option<&str>) {
        let default = self.lang.clone();
        for t in self.texts_mut() {
            t.pick(wanted, default.as_deref());
        }
        self.shown_lang = wanted.map(str::to_owned).or(default);
    }

    /// The language codes any text has a translation for, sorted.
    #[must_use]
    pub fn languages(&self) -> Vec<String> {
        let mut copy = self.clone();
        let codes: BTreeSet<String> = copy
            .texts_mut()
            .into_iter()
            .flat_map(|t| t.translations().keys().cloned().collect::<Vec<_>>())
            .collect();
        codes.into_iter().collect()
    }

    /// Read and parse a behaviour file.
    ///
    /// # Errors
    ///
    /// [`RenderError::Io`] or [`RenderError::Parse`].
    pub fn load(path: &Path) -> Result<Self, RenderError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| RenderError::Io(path.display().to_string(), e))?;
        Self::parse(&text)
    }

    /// [`Behavior::load`] with the content shown in `wanted`.
    ///
    /// # Errors
    ///
    /// [`RenderError::Io`] or [`RenderError::Parse`].
    pub fn load_lang(path: &Path, wanted: Option<&str>) -> Result<Self, RenderError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| RenderError::Io(path.display().to_string(), e))?;
        Self::parse_lang(&text, wanted)
    }

    /// Read a file; `None` when it is not a behaviour file (an information model, which has no top-level `kind:`).
    ///
    /// # Errors
    ///
    /// [`RenderError::Io`], or [`RenderError::Parse`] when it is a behaviour file that does not parse.
    pub fn load_if_behavior(
        path: &Path,
        wanted: Option<&str>,
    ) -> Result<Option<Self>, RenderError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| RenderError::Io(path.display().to_string(), e))?;
        if is_behavior(&text) {
            Self::parse_lang(&text, wanted).map(Some)
        } else {
            Ok(None)
        }
    }

    /// The shape a node really has (`process` or `state` when none is set).
    #[must_use]
    pub fn shape_of(&self, node: &Node) -> Shape {
        node.shape.unwrap_or(if self.kind == BehaviorKind::State {
            Shape::State
        } else {
            Shape::Process
        })
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Every problem of the model, one line each; empty means it can be drawn.
#[must_use]
pub fn validate(b: &Behavior) -> Vec<String> {
    let mut out = Vec::new();
    if b.title.trim().is_empty() {
        out.push("`title` is empty".to_owned());
    }
    validate_translations(b, &mut out);
    if b.kind == BehaviorKind::Sequence {
        validate_sequence(b, &mut out);
    } else {
        validate_graph(b, &mut out);
    }
    out
}

/// Translation maps need a default language to fall back to, and every map must have a text in it.
fn validate_translations(b: &Behavior, out: &mut Vec<String>) {
    let mut copy = b.clone();
    let maps: Vec<BTreeSet<String>> = copy
        .texts_mut()
        .into_iter()
        .map(|t| t.translations().keys().cloned().collect::<BTreeSet<_>>())
        .filter(|codes| !codes.is_empty())
        .collect();
    if maps.is_empty() {
        return;
    }
    let Some(default) = &b.lang else {
        out.push(
            "texts have translations: set the default language with a top-level `lang:`".to_owned(),
        );
        return;
    };
    let missing = maps.iter().filter(|codes| !codes.contains(default)).count();
    if missing > 0 {
        out.push(format!(
            "{missing} translated text(s) have no `{default}` entry (the default language, `lang:`)"
        ));
    }
}

fn validate_graph(b: &Behavior, out: &mut Vec<String>) {
    let kind = if b.kind == BehaviorKind::State {
        "state"
    } else {
        "flowchart"
    };
    if !b.participants.is_empty() || !b.steps.is_empty() {
        out.push(format!(
            "a {kind} has `nodes` and `edges`; `participants` and `steps` belong to a sequence"
        ));
    }
    if b.nodes.is_empty() {
        out.push("`nodes` is empty".to_owned());
    }
    let mut ids = BTreeSet::new();
    for n in &b.nodes {
        if !valid_id(&n.id) {
            out.push(format!(
                "node id `{}`: use letters, digits, `_` and `-`",
                n.id
            ));
        } else if !ids.insert(n.id.as_str()) {
            out.push(format!("node id `{}` is used twice", n.id));
        }
        let shape = b.shape_of(n);
        let allowed = if b.kind == BehaviorKind::State {
            matches!(shape, Shape::State | Shape::Start | Shape::End)
        } else {
            matches!(shape, Shape::Process | Shape::Decision | Shape::Terminal)
        };
        if !allowed {
            out.push(format!(
                "node `{}`: shape {shape:?} does not exist in a {kind}",
                n.id
            ));
        }
        let dot = matches!(shape, Shape::Start | Shape::End);
        if !dot && n.label.trim().is_empty() {
            out.push(format!("node `{}` has no label", n.id));
        }
    }
    let mut incoming: BTreeMap<&str, usize> = BTreeMap::new();
    let mut outgoing: BTreeMap<&str, Vec<&Edge>> = BTreeMap::new();
    for e in &b.edges {
        for (end, id) in [("from", &e.from), ("to", &e.to)] {
            if !ids.contains(id.as_str()) {
                out.push(format!(
                    "edge {} -> {}: `{end}` names no node",
                    e.from, e.to
                ));
            }
        }
        *incoming.entry(e.to.as_str()).or_default() += 1;
        outgoing.entry(e.from.as_str()).or_default().push(e);
    }
    for n in &b.nodes {
        let outs = outgoing.get(n.id.as_str()).map_or(&[][..], Vec::as_slice);
        match b.shape_of(n) {
            Shape::Decision => {
                if outs.len() < 2 {
                    out.push(format!(
                        "decision `{}` needs at least two outgoing arrows",
                        n.id
                    ));
                }
                if outs.iter().any(|e| e.label.trim().is_empty()) {
                    out.push(format!(
                        "decision `{}`: every arrow leaving it needs a label (the answer)",
                        n.id
                    ));
                }
            }
            Shape::Start => {
                if incoming.contains_key(n.id.as_str()) {
                    out.push(format!("start `{}` has an incoming arrow", n.id));
                }
                if outs.is_empty() {
                    out.push(format!("start `{}` has no outgoing arrow", n.id));
                }
            }
            Shape::End if !outs.is_empty() => {
                out.push(format!("end `{}` has an outgoing arrow", n.id));
            }
            _ => {}
        }
    }
}

fn validate_sequence(b: &Behavior, out: &mut Vec<String>) {
    if !b.nodes.is_empty() || !b.edges.is_empty() {
        out.push(
            "a sequence has `participants` and `steps`; `nodes` and `edges` belong to a flowchart or a state diagram"
                .to_owned(),
        );
    }
    if b.participants.len() < 2 {
        out.push("a sequence needs at least two `participants`".to_owned());
    }
    let mut ids = BTreeSet::new();
    for p in &b.participants {
        if !valid_id(&p.id) {
            out.push(format!(
                "participant id `{}`: use letters, digits, `_` and `-`",
                p.id
            ));
        } else if !ids.insert(p.id.as_str()) {
            out.push(format!("participant id `{}` is used twice", p.id));
        }
        if p.label.trim().is_empty() {
            out.push(format!("participant `{}` has no label", p.id));
        }
    }
    if b.steps.is_empty() {
        out.push("`steps` is empty".to_owned());
    }
    for (i, s) in b.steps.iter().enumerate() {
        let at = i + 1;
        let known = |id: &String| ids.contains(id.as_str());
        match (&s.note, &s.from, &s.to) {
            (Some(note), None, None) => {
                if note.trim().is_empty() {
                    out.push(format!("step {at}: the note is empty"));
                }
                if s.over.is_empty() || s.over.len() > 2 {
                    out.push(format!("step {at}: a note goes `over` one or two participants"));
                }
                for id in s.over.iter().filter(|id| !known(id)) {
                    out.push(format!("step {at}: `over` names no participant `{id}`"));
                }
            }
            (None, Some(from), Some(to)) => {
                if s.label.trim().is_empty() {
                    out.push(format!("step {at}: a message needs a `label`"));
                }
                if !s.over.is_empty() {
                    out.push(format!("step {at}: `over` belongs to a note"));
                }
                for id in [from, to].into_iter().filter(|id| !known(id)) {
                    out.push(format!("step {at}: no participant `{id}`"));
                }
            }
            _ => out.push(format!(
                "step {at}: write either a message (`from`, `to`, `label`) or a note (`note`, `over`)"
            )),
        }
    }
}

/// The text alternative: the `description`, or one written from the structure.
#[must_use]
pub fn alt_text(b: &Behavior) -> String {
    if !b.description.trim().is_empty() {
        return b.description.trim().to_owned();
    }
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    if b.kind == BehaviorKind::Sequence {
        put!(out, "Sequence of {} participants. ", b.participants.len());
        for s in &b.steps {
            if let (Some(from), Some(to)) = (&s.from, &s.to) {
                put!(out, "{from} to {to}: {}. ", flat(&s.label));
            } else if let Some(note) = &s.note {
                put!(out, "Note over {}: {}. ", s.over.join(" and "), flat(note));
            }
        }
    } else {
        let name = if b.kind == BehaviorKind::State {
            "State diagram"
        } else {
            "Flowchart"
        };
        put!(out, "{name} with {} nodes. ", b.nodes.len());
        let label = |id: &str| {
            b.nodes.iter().find(|n| n.id == id).map_or_else(
                || id.to_owned(),
                |n| {
                    if n.label.trim().is_empty() {
                        n.id.clone()
                    } else {
                        flat(&n.label)
                    }
                },
            )
        };
        for e in &b.edges {
            let via = if e.label.trim().is_empty() {
                String::new()
            } else {
                format!(" ({})", flat(&e.label))
            };
            put!(out, "{} to {}{via}. ", label(&e.from), label(&e.to));
        }
    }
    out.trim_end().to_owned()
}

/// Validate and draw as SVG.
///
/// # Errors
///
/// [`RenderError::Parse`] listing the problems of [`validate`].
pub fn render_svg(b: &Behavior) -> Result<String, RenderError> {
    let problems = validate(b);
    if !problems.is_empty() {
        return Err(RenderError::Parse(problems.join("; ")));
    }
    Ok(match b.kind {
        BehaviorKind::Sequence => sequence::render(b),
        BehaviorKind::Flowchart | BehaviorKind::State => flow::render(b),
    })
}

// -------------------------------------------------------------------- shared drawing helpers

pub(crate) const FONT: &str = "DejaVu Sans, Arial, Helvetica, sans-serif";
pub(crate) const INK: &str = "#1B1F24";
pub(crate) const LINE: &str = "#444444";
pub(crate) const FONT_SIZE: i32 = 13;
pub(crate) const LINE_H: i32 = 18;
pub(crate) const MARGIN: i32 = 24;
/// Height of the heading band.
pub(crate) const HEADING_H: i32 = 40;

/// `usize` to `i32` without a cast (saturating).
pub(crate) fn n(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// Width of one line of text in pixels: a fixed estimate per character, wide for capitals and digits.
pub(crate) fn text_w(line: &str) -> i32 {
    line.chars()
        .map(|c| match c {
            'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '!' | '\'' | '|' | ' ' | '(' | ')' | '['
            | ']' | '/' => 4,
            'm' | 'w' | 'M' | 'W' | '@' => 11,
            c if c.is_ascii_uppercase() => 9,
            c if c.is_ascii() => 7,
            _ => 9,
        })
        .sum()
}

/// Split a label into lines: explicit breaks stay, a line longer than `max` characters wraps at spaces.
pub(crate) fn lines(label: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    for raw in label.split('\n') {
        let mut cur = String::new();
        for word in raw.split_whitespace() {
            if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > max {
                out.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        out.push(cur);
    }
    while out.len() > 1 && out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

/// Text size of wrapped lines: the widest line and the stacked height.
pub(crate) fn text_box(lines: &[String]) -> (i32, i32) {
    let w = lines.iter().map(|l| text_w(l)).max().unwrap_or(0);
    (w, n(lines.len()) * LINE_H)
}

/// A multi-line `<text>` centred at `(cx, cy)`.
pub(crate) fn text_block(cx: i32, cy: i32, lines: &[String], extra: &str) -> String {
    let top = cy - n(lines.len()) * LINE_H / 2 + LINE_H * 3 / 4 + 1;
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        if l.is_empty() {
            continue;
        }
        let y = top + n(i) * LINE_H;
        emit!(
            out,
            r#"<text x="{cx}" y="{y}" text-anchor="middle" font-size="{FONT_SIZE}" fill="{INK}"{extra}>{}</text>"#,
            crate::svg::esc(l)
        );
    }
    out
}

/// The `<svg>` wrapper with the accessible name and description.
pub(crate) fn wrap(b: &Behavior, w: i32, h: i32, body: &str) -> String {
    let title = crate::svg::esc(b.title.trim());
    let desc = crate::svg::esc(&alt_text(b));
    let lang = b
        .shown_lang
        .as_deref()
        .map_or_else(String::new, |l| format!(" lang=\"{}\"", crate::svg::esc(l)));
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg"{lang} viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-family="{FONT}" role="img" aria-labelledby="svg-title svg-desc">
<title id="svg-title">{title}</title>
<desc id="svg-desc">{desc}</desc>
<defs>
<marker id="head" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="9" markerHeight="9" orient="auto"><path d="M0,0 L10,5 L0,10 z" fill="{LINE}"/></marker>
<marker id="head-open" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="9" markerHeight="9" orient="auto"><path d="M0,0 L10,5 L0,10" fill="none" stroke="{LINE}" stroke-width="{BORDER_STRONG}"/></marker>
</defs>
<rect width="{w}" height="{h}" fill="#FFFFFF"/>
<text x="{MARGIN}" y="{y}" font-size="16" font-weight="bold" fill="{INK}">{title}</text>
{body}</svg>
"##,
        y = MARGIN + 8
    )
}
