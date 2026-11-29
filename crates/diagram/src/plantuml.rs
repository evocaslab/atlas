//! `PlantUML` text export of an information model (`render --format puml`).
//!
//! Sources become `actor`s coloured like their bus line, documents `artifact`s, data `database`s, programs and
//! operations `component`s, containers nested `package`s, and lines `-->` arrows with their label, style and width.
//! The output is deterministic: model order, no timestamps.

use std::collections::{BTreeMap, BTreeSet};

use crate::RenderError;
use crate::model::{ArrowStyle, BoxShape, FULL_VIEW, Kind, LineStyle, Model};

/// Make `s` safe inside a double-quoted `PlantUML` name or a label: quotes escaped, line breaks become spaces.
fn text(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\n', '\r'], " ")
}

/// Alias made of `prefix` and the id with every non-alphanumeric character as `_`; unique within `used`.
fn alias(prefix: &str, id: &str, used: &mut BTreeSet<String>) -> String {
    let body: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let base = format!("{prefix}_{body}");
    let mut name = base.clone();
    let mut n = 2;
    while !used.insert(name.clone()) {
        name = format!("{base}_{n}");
        n += 1;
    }
    name
}

/// Append `text` as one line indented by `depth` levels.
fn line(out: &mut String, depth: usize, text: &str) {
    for _ in 0..depth {
        out.push_str("  ");
    }
    out.push_str(text);
    out.push('\n');
}

struct Ctx<'a> {
    model: &'a Model,
    sources: Vec<usize>,
    nodes: Vec<usize>,
    aliases: BTreeMap<String, String>,
    groups: BTreeMap<String, String>,
}

impl Ctx<'_> {
    fn source_alias(&self, id: &str) -> Option<&String> {
        self.aliases.get(&format!("s:{id}"))
    }

    fn node_alias(&self, id: &str) -> Option<&String> {
        self.aliases.get(&format!("n:{id}"))
    }

    /// Whether the container, or one inside it, holds a visible member.
    fn group_has_content(&self, id: &str) -> bool {
        let m = self.model;
        self.sources
            .iter()
            .any(|&i| m.divisions[i].group.as_deref() == Some(id))
            || self
                .nodes
                .iter()
                .any(|&i| m.nodes[i].group.as_deref() == Some(id))
            || m.groups
                .iter()
                .any(|g| g.parent.as_deref() == Some(id) && self.group_has_content(&g.id))
    }

    fn members(&self, out: &mut String, group: Option<&str>, depth: usize) {
        let m = self.model;
        for &i in &self.sources {
            let d = &m.divisions[i];
            if d.group.as_deref() == group
                && let Some(a) = self.source_alias(&d.id)
            {
                let (word, st) = box_keyword(m, Kind::Source);
                line(
                    out,
                    depth,
                    &format!("{word} \"{}\" as {a}{st} {}", text(&d.label), d.color),
                );
            }
        }
        for &i in &self.nodes {
            let n = &m.nodes[i];
            if n.group.as_deref() == group
                && let Some(a) = self.node_alias(&n.id)
            {
                let (shape, st) = box_keyword(m, n.kind);
                line(
                    out,
                    depth,
                    &format!("{shape} \"{}\" as {a}{st}", text(&n.label)),
                );
            }
        }
        for g in &m.groups {
            if g.parent.as_deref() == group
                && self.group_has_content(&g.id)
                && let Some(a) = self.groups.get(&g.id)
            {
                line(
                    out,
                    depth,
                    &format!("package \"{}\" as {a} {{", text(&g.label)),
                );
                self.members(out, Some(&g.id), depth + 1);
                line(out, depth, "}");
            }
        }
    }
}

/// The `PlantUML` keyword and the `<<stereotype>>` suffix of a box of `kind`: the shape from `kinds:` when it sets
/// one, else the built-in keyword.
fn box_keyword(model: &Model, kind: Kind) -> (&'static str, String) {
    let style = model.kinds.get(&kind).cloned().unwrap_or_default();
    let builtin = match kind {
        Kind::Source => "actor",
        Kind::Program | Kind::Operation => "component",
        Kind::Document => "artifact",
        Kind::Datum => "database",
    };
    let word = style.shape.map_or(builtin, |s| match s {
        BoxShape::Rect | BoxShape::Rounded => "rectangle",
        BoxShape::Component => "component",
        BoxShape::Artifact => "artifact",
        BoxShape::Database => "database",
        BoxShape::Note => "note",
        BoxShape::Actor => "actor",
    });
    let name = match kind {
        Kind::Source => "source",
        Kind::Document => "document",
        Kind::Datum => "datum",
        Kind::Program => "program",
        Kind::Operation => "operation",
    };
    let stereotype = if style.stereotype {
        format!(" <<{name}>>")
    } else {
        String::new()
    };
    (word, stereotype)
}

/// The arrow for a line: `-->`, or `-[dashed,thickness=3]->` when it has a style or a width; `end` picks the head
/// (`->` filled, `-` none, `->>` open, `-*` diamond).
fn arrow(
    style: Option<LineStyle>,
    covered: bool,
    width: Option<u8>,
    end: Option<ArrowStyle>,
) -> String {
    let style = style.or_else(|| (!covered).then_some(LineStyle::Dotted));
    let mut parts: Vec<String> = Vec::new();
    match style {
        Some(LineStyle::Dashed) => parts.push("dashed".to_owned()),
        Some(LineStyle::Dotted) => parts.push("dotted".to_owned()),
        Some(LineStyle::Solid) | None => {}
    }
    if let Some(w) = width {
        parts.push(format!("thickness={w}"));
    }
    let tail = match end.unwrap_or(ArrowStyle::Filled) {
        ArrowStyle::Filled => ">",
        ArrowStyle::None => "",
        ArrowStyle::Open => ">>",
        ArrowStyle::Diamond => "*",
    };
    if parts.is_empty() {
        format!("--{tail}")
    } else {
        format!("-[{}]-{tail}", parts.join(","))
    }
}

/// Write the model, as seen in `view`, as `PlantUML` text.
///
/// Nodes outside the view and lines to them are left out. A source feeds each of its boxes by an implicit solid
/// arrow, so the bus structure survives; lines from `edges:` follow with their label, style and width.
///
/// # Errors
///
/// Returns [`RenderError::UnknownView`] when the view is not defined.
pub fn render(model: &Model, view: &str) -> Result<String, RenderError> {
    if view != FULL_VIEW && !model.views.iter().any(|v| v.id == view) {
        return Err(RenderError::UnknownView(view.to_owned()));
    }
    let sources: Vec<usize> = (0..model.divisions.len())
        .filter(|&i| Model::in_view(&model.divisions[i].views, view))
        .collect();
    let nodes: Vec<usize> = (0..model.nodes.len())
        .filter(|&i| Model::in_view(&model.nodes[i].views, view))
        .collect();
    let mut used = BTreeSet::new();
    let mut aliases = BTreeMap::new();
    for &i in &sources {
        let id = &model.divisions[i].id;
        aliases.insert(format!("s:{id}"), alias("s", id, &mut used));
    }
    for &i in &nodes {
        let id = &model.nodes[i].id;
        aliases.insert(format!("n:{id}"), alias("n", id, &mut used));
    }
    let mut groups = BTreeMap::new();
    for g in &model.groups {
        groups.insert(g.id.clone(), alias("g", &g.id, &mut used));
    }
    let ctx = Ctx {
        model,
        sources,
        nodes,
        aliases,
        groups,
    };

    let mut out = String::from("@startuml\n");
    line(&mut out, 0, &format!("title {}", text(&model.title)));
    line(&mut out, 0, "left to right direction");
    ctx.members(&mut out, None, 0);
    for &i in &ctx.nodes {
        let n = &model.nodes[i];
        let Some(to) = ctx.node_alias(&n.id) else {
            continue;
        };
        for s in &n.sources {
            if let Some(from) = ctx.source_alias(s) {
                line(&mut out, 0, &format!("{from} --> {to}"));
            }
        }
    }
    for e in &model.edges {
        let (Some(from), Some(to)) = (ctx.node_alias(&e.from), ctx.node_alias(&e.to)) else {
            continue;
        };
        let (style, width) = model.edge_line(e);
        let mut l = format!("{from} {} {to}", arrow(style, e.covered, width, e.arrow));
        if !e.label.is_empty() {
            l.push_str(" : ");
            l.push_str(&text(&e.label));
        }
        line(&mut out, 0, &l);
    }
    out.push_str("@enduml\n");
    Ok(out)
}
