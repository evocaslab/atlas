//! `atlas export mermaid|plantuml|likec4|evocaslab-atlas-diagram`: deterministic text from the model (sorted ids, no timestamps).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

use crate::load::{Doc, Workspace};
use evocaslab_atlas_diagram::flow::{
    Corners as FlowCorners, Direction as FlowDirection, FlowChart, FlowEdge, FlowLane, FlowNode,
    Shape as FlowShape, Theme as FlowTheme, Tier, tier_lines,
};
use evocaslab_atlas_diagram::icons;

mod likec4;
mod mermaid;
mod mermaid_flow;
mod plantuml;

pub use likec4::likec4;
pub use mermaid::mermaid;
pub use plantuml::plantuml;

use crate::model::{Direction, Element, Kind, LineStyle, Pick, Relation, View, ViewStyle, Wrap};
use crate::query::Index;

/// Why an export could not run.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// `--view` named a view that does not exist.
    #[error("no view `{wanted}`; the views are: {known}")]
    UnknownView {
        /// What was asked for.
        wanted: String,
        /// The existing ids, comma separated.
        known: String,
    },
    /// The workspace has no views.
    #[error("the workspace has no views; add views/<id>.yaml")]
    NoViews,
}

/// A view resolved to its members and arrows.
struct Resolved<'a> {
    view: &'a View,
    members: BTreeSet<&'a str>,
    elements: BTreeMap<&'a str, &'a Element>,
    relations: Vec<&'a Relation>,
}

fn resolve<'a>(ws: &'a Workspace, index: &Index<'a>, view: &'a Doc<View>) -> Resolved<'a> {
    let members = index.view_members(&view.value.include, &view.value.exclude);
    let elements: BTreeMap<&str, &Element> = ws
        .elements
        .iter()
        .filter(|e| members.contains(e.value.id.as_str()))
        .map(|e| (e.value.id.as_str(), &e.value))
        .collect();
    let mut relations: Vec<&Relation> = ws
        .relations
        .iter()
        .map(|r| &r.value)
        .filter(|r| members.contains(r.from.as_str()) && members.contains(r.to.as_str()))
        .collect();
    relations.sort_by(|a, b| a.id.cmp(&b.id));
    Resolved {
        view: &view.value,
        members,
        elements,
        relations,
    }
}

fn select<'a>(ws: &'a Workspace, only: Option<&str>) -> Result<Vec<&'a Doc<View>>, ExportError> {
    let mut views: Vec<&Doc<View>> = ws.views.iter().collect();
    views.sort_by(|a, b| a.value.id.cmp(&b.value.id));
    if views.is_empty() {
        return Err(ExportError::NoViews);
    }
    match only {
        None => Ok(views),
        Some(wanted) => {
            let known = views
                .iter()
                .map(|v| v.value.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let found: Vec<&Doc<View>> =
                views.into_iter().filter(|v| v.value.id == wanted).collect();
            if found.is_empty() {
                Err(ExportError::UnknownView {
                    wanted: wanted.to_owned(),
                    known,
                })
            } else {
                Ok(found)
            }
        }
    }
}

/// Children of each member that is itself a member, and the roots (members whose parent is not shown).
fn tree<'a>(r: &Resolved<'a>) -> (Vec<&'a str>, BTreeMap<&'a str, Vec<&'a str>>) {
    let mut roots = Vec::new();
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (&id, e) in &r.elements {
        match e.parent.as_deref().and_then(|p| r.members.get(p).copied()) {
            Some(p) => children.entry(p).or_default().push(id),
            None => roots.push(id),
        }
    }
    (roots, children)
}

/// Whether the resolved view is drawn as a flowchart: its `style` (`flow` or `state`), else when a member carries one
/// of [`FLOW_TAGS`].
fn is_flow_view(r: &Resolved<'_>) -> bool {
    match r.view.style {
        Some(ViewStyle::Flow | ViewStyle::State) => true,
        Some(ViewStyle::C4 | ViewStyle::Context | ViewStyle::Timeline) => false,
        None => r
            .elements
            .values()
            .any(|e| e.tags.iter().any(|t| FLOW_TAGS.contains(&t.as_str()))),
    }
}

// ------------------------------------------------------------- evocaslab-atlas-diagram

/// What [`diagram_model()`] could not carry over, so the caller can say it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DiagramNotes {
    /// Relations dropped because no line can be drawn: an end is a frame that holds the other end, or both ends are
    /// one element.
    pub dropped_relations: Vec<String>,
    /// Anything else the reader should know about the picture, one sentence each.
    pub warnings: Vec<String>,
}

fn yaml_str(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| String::from("\"\""))
}

fn yaml_line(value: &serde_json::Value) -> String {
    format!("  - {value}\n")
}

fn diagram_detail(e: &Element, lang: Option<&str>) -> String {
    let uk = lang == Some("uk");
    let mut parts: Vec<String> = Vec::new();
    if let Some(d) = &e.description {
        parts.push(say(&e.description_labels, lang, d).trim().to_owned());
    }
    if let Some(t) = &e.tech {
        parts.push(format!(
            "{} {t}.",
            if uk {
                "Технологія:"
            } else {
                "Technology:"
            }
        ));
    }
    if !e.sources.is_empty() {
        let refs: Vec<String> = e
            .sources
            .iter()
            .map(|s| format!("{} {}", s.kind.as_str(), s.reference))
            .collect();
        parts.push(format!(
            "{} {}.",
            if uk { "Код:" } else { "Code:" },
            refs.join("; ")
        ));
    }
    parts.join(" ")
}

/// The frame parent of an element: its `parent` when that is shown as a frame in this view.
fn diagram_frame<'a>(
    r: &Resolved<'a>,
    e: &'a Element,
    is_group: &dyn Fn(&str) -> bool,
) -> Option<&'a str> {
    e.parent
        .as_deref()
        .filter(|p| is_group(p) && r.members.contains(p))
}

/// Technologies that make a container a database, so it gets the database shape although its kind is `container`.
const DATABASE_TECH: [&str; 7] = [
    "postgres", "sqlite", "mysql", "mariadb", "redis", "mongodb", "database",
];

fn is_database_tech(tech: Option<&str>) -> bool {
    tech.is_some_and(|t| {
        let t = t.to_lowercase();
        DATABASE_TECH.iter().any(|d| t.contains(d))
    })
}

/// One box: its `kinds:` name (for the legend block) and its YAML line.
fn diagram_node(
    r: &Resolved<'_>,
    e: &Element,
    (has_in, has_out): (bool, bool),
    is_group: &dyn Fn(&str) -> bool,
    lang: Option<&str>,
) -> (&'static str, String) {
    let role_if_in = if has_in { "output" } else { "collector" };
    let (kind, role, icon) = match e.kind {
        Kind::Store => ("datum", role_if_in, "🗄️"),
        Kind::Person | Kind::ExternalSystem if has_in && !has_out => (
            "operation",
            "consumer",
            if e.kind == Kind::Person {
                "👤"
            } else {
                "🌐"
            },
        ),
        Kind::Person => ("program", role_if_in, "👤"),
        Kind::ExternalSystem => ("program", role_if_in, "🌐"),
        Kind::Container | Kind::Component if is_database_tech(e.tech.as_deref()) => {
            ("datum", role_if_in, "🗄️")
        }
        Kind::System | Kind::Container | Kind::Component => ("program", role_if_in, ""),
    };
    let mut tags: Vec<&str> = vec![e.kind.as_str()];
    tags.extend(e.tags.iter().map(String::as_str));
    let mut node = serde_json::json!({
        "id": e.id, "kind": kind, "role": role, "label": say(&e.labels, lang, &e.name), "tags": tags
    });
    if let Some(map) = node.as_object_mut() {
        let icon = match e.icon.as_deref() {
            Some(value) => icons::resolve(value),
            None => Some(icon).filter(|i| !i.is_empty()),
        };
        if let Some(icon) = icon {
            map.insert("icon".to_owned(), icon.into());
        }
        let detail = diagram_detail(e, lang);
        if !detail.is_empty() {
            map.insert("detail".to_owned(), detail.into());
        }
        let rows = tier_rows(e, lang);
        if !rows.is_empty() {
            map.insert("members".to_owned(), rows.into());
        }
        if let Some(p) = diagram_frame(r, e, is_group) {
            map.insert("group".to_owned(), p.into());
        }
    }
    (kind, yaml_line(&node))
}

/// A step with a time budget in a box view: limit, measured time and effect are rows under the title; a time over
/// the limit also gets a sign, so it does not rest on the words alone.
fn tier_rows(e: &Element, lang: Option<&str>) -> Vec<String> {
    let Some(t) = tier_of(e) else {
        return Vec::new();
    };
    let over = t
        .took
        .zip(t.limit)
        .is_some_and(|(took, limit)| took > limit);
    tier_lines(&t, lang == Some("uk"))
        .into_iter()
        .enumerate()
        .flat_map(|(i, row)| {
            let row = if over && i == 1 {
                format!("▲ {row}")
            } else {
                row
            };
            wrap_row(&row)
        })
        .collect()
}

/// A compartment row cut at spaces into rows a box has room for (a box cuts a longer one off with an ellipsis).
fn wrap_row(row: &str) -> Vec<String> {
    const CHARS: usize = 22;
    let mut out: Vec<String> = Vec::new();
    for word in row.split_whitespace() {
        match out.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= CHARS => {
                line.push(' ');
                line.push_str(word);
            }
            _ => out.push(word.to_owned()),
        }
    }
    out
}

fn diagram_group(
    r: &Resolved<'_>,
    e: &Element,
    is_group: &dyn Fn(&str) -> bool,
    lang: Option<&str>,
) -> String {
    let mut g = serde_json::json!({"id": e.id, "label": say(&e.labels, lang, &e.name)});
    if let Some(map) = g.as_object_mut() {
        let detail = diagram_detail(e, lang);
        if !detail.is_empty() {
            map.insert("detail".to_owned(), detail.into());
        }
        if let Some(p) = diagram_frame(r, e, is_group) {
            map.insert("parent".to_owned(), p.into());
        }
    }
    yaml_line(&g)
}

/// One relation as drawn: its ends are boxes; an end that is a frame is the first box inside it plus the frame's id
/// (`from_frame`, `to_frame`), which tells the layout to draw the line up to the frame's border.
struct DrawnRelation<'a> {
    rel: &'a Relation,
    from: &'a str,
    to: &'a str,
    from_frame: Option<&'a str>,
    to_frame: Option<&'a str>,
}

/// The first box inside the frame `id` (the id itself when it is a box).
fn first_box<'a>(children: &BTreeMap<&'a str, Vec<&'a str>>, mut id: &'a str) -> &'a str {
    while let Some(&first) = children.get(id).and_then(|c| c.first()) {
        id = first;
    }
    id
}

/// Whether `id` is `frame` or lies inside it.
fn is_inside<'a>(children: &BTreeMap<&'a str, Vec<&'a str>>, frame: &str, id: &str) -> bool {
    frame == id
        || children
            .get(frame)
            .is_some_and(|c| c.iter().any(|&k| is_inside(children, k, id)))
}

fn diagram_edge(
    d: &DrawnRelation<'_>,
    lang: Option<&str>,
    tones: &BTreeMap<String, String>,
) -> String {
    let rel = d.rel;
    let said = rel
        .label
        .as_deref()
        .map(|l| say(&rel.labels, lang, l).to_owned());
    let label = match (&said, &rel.tech) {
        (Some(l), _) if rel.pattern.is_some() => {
            format!("{} ({l})", rel.pattern.map_or("", |p| p.as_str()))
        }
        (None, _) if rel.pattern.is_some() => rel.pattern.map_or("", |p| p.as_str()).to_owned(),
        (Some(l), Some(t)) => format!("{l} [{t}]"),
        (Some(l), None) => l.clone(),
        (None, Some(t)) => format!("[{t}]"),
        (None, None) => String::new(),
    };
    let mut edge = serde_json::json!({"from": d.from, "to": d.to, "label": label});
    if let Some(map) = edge.as_object_mut() {
        if let Some(text) = &rel.description {
            let text = say(&rel.description_labels, lang, text).trim();
            map.insert("description".to_owned(), text.into());
        }
        if let Some(f) = d.from_frame {
            map.insert("from_frame".to_owned(), f.into());
        }
        if let Some(f) = d.to_frame {
            map.insert("to_frame".to_owned(), f.into());
        }
    }
    if rel.is_async
        && let Some(map) = edge.as_object_mut()
    {
        map.insert("style".to_owned(), "dotted".into());
    }
    // An explicit colour wins; else a kind that says how it went (green, red, orange).
    let own = rel
        .color
        .as_deref()
        .filter(|c| crate::model::is_hex_colour(c));
    let by_kind = rel
        .kind
        .as_deref()
        .filter(|_| own.is_none())
        .and_then(|kind| {
            let colour = evocaslab_atlas_diagram::flow::tone_colour(tones, kind)?;
            Some((kind, colour))
        });
    if let Some((kind, _)) = by_kind
        && let Some(map) = edge.as_object_mut()
    {
        map.insert("kind".to_owned(), kind.into());
        // An async line stays dotted.
        if let Some(pattern) = evocaslab_atlas_diagram::flow::tone_pattern(tones, kind)
            && !rel.is_async
        {
            map.insert("style".to_owned(), serde_json::json!(pattern));
        }
    }
    let colour = own.or_else(|| by_kind.map(|(_, colour)| colour));
    if let Some(c) = colour
        && let Some(map) = edge.as_object_mut()
    {
        map.insert("color".to_owned(), c.into());
    }
    yaml_line(&edge)
}

/// The view as an `evocaslab-atlas-diagram` model (YAML, JSON-quoted strings, one entry per line).
///
/// Mapping: a member with members inside it becomes a `groups:` frame (nested by `parent`), so relations that end at
/// it are dropped (listed in [`DiagramNotes`] and in a header comment); every other member is a node. Stores are `datum`
/// boxes (`kinds:` shape database; so is a container or component whose `tech` names a database such as PostgreSQL or
/// SQLite), people and external systems that only receive are `operation` consumers (shape
/// actor), the rest are `program` boxes (shape component). The column role comes from the relations: no incoming
/// relation is a collector, a sink person or external system a consumer, everything else an output. The model names
/// no sources, so `evocaslab-atlas-diagram` treats it as a structure picture: no source rule and no "source unknown" node (a
/// collector store used to say `unknown: true`, which drew one dotted line from that node to every table).
/// Async relations are dotted.
///
/// # Errors
///
/// [`ExportError`] for an unknown view or a workspace without views.
pub fn diagram_model(ws: &Workspace, view: &str) -> Result<(String, DiagramNotes), ExportError> {
    diagram_model_in(ws, view, None)
}

/// [`diagram_model()`] with the texts in `lang` where the files give one (`labels`, `description-labels`), and the words
/// the renderer writes itself (legend, captions) in `uk` or English.
///
/// # Errors
///
/// [`ExportError`] for an unknown view or a workspace without views.
pub fn diagram_model_in(
    ws: &Workspace,
    view: &str,
    lang: Option<&str>,
) -> Result<(String, DiagramNotes), ExportError> {
    let index = Index::new(ws);
    let selected = select(ws, Some(view))?;
    let Some(v) = selected.first() else {
        return Err(ExportError::NoViews);
    };
    let r = resolve(ws, &index, v);
    let (_, children) = tree(&r);
    let is_group = |id: &str| children.contains_key(id);
    let mut dropped = DiagramNotes::default();
    let mut edges: Vec<DrawnRelation<'_>> = Vec::new();
    for rel in &r.relations {
        let (from, to) = (rel.from.as_str(), rel.to.as_str());
        // A relation between a frame and something inside it, or from a frame to itself, has no line to draw.
        if is_inside(&children, from, to) || is_inside(&children, to, from) {
            dropped.dropped_relations.push(rel.id.clone());
        } else {
            edges.push(DrawnRelation {
                rel,
                from: first_box(&children, from),
                to: first_box(&children, to),
                from_frame: is_group(from).then_some(from),
                to_frame: is_group(to).then_some(to),
            });
        }
    }
    let incoming: BTreeSet<&str> = edges.iter().map(|e| e.to).collect();
    let outgoing: BTreeSet<&str> = edges.iter().map(|e| e.from).collect();
    let mut used: BTreeSet<&str> = BTreeSet::new();
    let mut boxes = String::new();
    let mut frames = String::new();
    for (&id, e) in &r.elements {
        if is_group(id) {
            frames.push_str(&diagram_group(&r, e, &is_group, lang));
        } else {
            let flow = (incoming.contains(id), outgoing.contains(id));
            let (kind, line) = diagram_node(&r, e, flow, &is_group, lang);
            used.insert(kind);
            boxes.push_str(&line);
        }
    }
    let mut out = String::new();
    out.push_str(
        "# Generated by atlas from the atlas/0 model. Do not edit; change the model files.\n",
    );
    writeln!(out, "# View {}.", r.view.id).unwrap_or_default();
    if !dropped.dropped_relations.is_empty() {
        writeln!(
            out,
            "# Not drawn (a frame and what it holds): {}.",
            dropped.dropped_relations.join(", ")
        )
        .unwrap_or_default();
    }
    writeln!(
        out,
        "title: {}",
        yaml_str(say(&r.view.labels, lang, &r.view.title))
    )
    .unwrap_or_default();
    writeln!(
        out,
        "lang: {}",
        if lang == Some("uk") { "uk" } else { "en" }
    )
    .unwrap_or_default();
    // Columns is built for data flow; containment graphs and chains read in Layers.
    out.push_str("orientation: layers\n");
    // A target shape needs the layout to pick the number, so only `render` honours it.
    if let Some(Wrap::Steps(steps)) = r.view.wrap {
        writeln!(out, "wrap: {steps}").unwrap_or_default();
    }
    // C4 boxes have no "when": no "time not stated" badge.
    out.push_str("default_when: false\n");
    if !used.is_empty() {
        out.push_str("kinds:\n");
        for (kind, shape) in [
            ("datum", "database"),
            ("operation", "actor"),
            ("program", "component"),
        ] {
            if used.contains(kind) {
                writeln!(out, "  {kind}: {{shape: {shape}}}").unwrap_or_default();
            }
        }
    }
    if !frames.is_empty() {
        out.push_str("groups:\n");
        out.push_str(&frames);
    }
    out.push_str("nodes:\n");
    out.push_str(&boxes);
    if !edges.is_empty() {
        let tones = tones_of(r.view);
        out.push_str("edges:\n");
        for d in &edges {
            out.push_str(&diagram_edge(d, lang, &tones));
        }
    }
    Ok((out, dropped))
}

// ---------------------------------------------------------------- flowchart

/// The text in `lang` when the files have one, else the default.
fn say<'a>(labels: &'a BTreeMap<String, String>, lang: Option<&str>, default: &'a str) -> &'a str {
    lang.and_then(|l| labels.get(l))
        .map_or(default, String::as_str)
}

/// The tags that pick a flow shape; a view without `style` whose member carries one is drawn as a flowchart.
pub const FLOW_TAGS: &[&str] = &[
    "step", "decision", "terminal", "start", "end", "initial", "final", "merge", "choice", "fork",
    "join", "note", "state", "call",
];

/// Lanes in the order of the flow: by the earliest step of each, counted along the longest path from the start. An arrow
/// that closes a loop does not count, and a side input (nothing leads to it) stands right before the step it feeds, not
/// at the start. Steps equally far along keep the order of a breadth-first walk.
fn order_lanes(lanes: &mut [FlowLane], nodes: &[FlowNode], edges: &[FlowEdge]) {
    let index: BTreeMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let mut next = vec![Vec::new(); nodes.len()];
    let mut entered = vec![false; nodes.len()];
    for e in edges {
        if let (Some(&from), Some(&to)) = (index.get(e.from.as_str()), index.get(e.to.as_str())) {
            next[from].push(to);
            entered[to] = true;
        }
    }
    // From the `initial` nodes, which a flow may loop back to; then from every node nothing leads to; then the rest.
    let initial = |i: &usize| nodes[*i].shape == FlowShape::Initial;
    let roots: Vec<usize> = (0..nodes.len())
        .filter(initial)
        .chain((0..nodes.len()).filter(|&i| !entered[i]))
        .collect();
    let mut walk = Walk {
        next: &next,
        open: vec![false; nodes.len()],
        done: vec![false; nodes.len()],
        forward: vec![Vec::new(); nodes.len()],
        finished: Vec::with_capacity(nodes.len()),
    };
    for i in roots.iter().copied().chain(0..nodes.len()) {
        walk.from(i);
    }
    let mut layer = vec![0_usize; nodes.len()];
    for &v in walk.finished.iter().rev() {
        for &w in &walk.forward[v] {
            layer[w] = layer[w].max(layer[v] + 1);
        }
    }
    let side: Vec<bool> = (0..nodes.len())
        .map(|i| !entered[i] && !initial(&i) && !walk.forward[i].is_empty())
        .collect();
    for i in (0..nodes.len()).filter(|&i| side[i]) {
        if let Some(first) = walk.forward[i].iter().map(|&w| layer[w]).min() {
            layer[i] = first.saturating_sub(1);
        }
    }

    let mut queue: VecDeque<usize> = roots.into();
    if queue.is_empty() && !nodes.is_empty() {
        queue.push_back(0);
    }
    let mut rank: Vec<Option<usize>> = vec![None; nodes.len()];
    let mut ranked = 0;
    while let Some(i) = queue.pop_front() {
        if rank[i].is_none() {
            rank[i] = Some(ranked);
            ranked += 1;
            queue.extend(next[i].iter().copied());
        }
    }
    // Lanes the flow never reaches keep their place after the others.
    lanes.sort_by_key(|l| {
        (0..nodes.len())
            .filter(|&i| nodes[i].lane.as_deref() == Some(l.id.as_str()))
            .filter_map(|i| rank[i].map(|r| (layer[i], side[i], r)))
            .min()
            .unwrap_or((usize::MAX, false, usize::MAX))
    });
}

/// A depth-first walk that sets the loop-closing arrows apart.
struct Walk<'a> {
    next: &'a [Vec<usize>],
    open: Vec<bool>,
    done: Vec<bool>,
    /// `next` without the arrows that lead back into the path being walked.
    forward: Vec<Vec<usize>>,
    /// Nodes in the order their walk ended: the reverse is a topological order of `forward`.
    finished: Vec<usize>,
}

impl Walk<'_> {
    fn from(&mut self, v: usize) {
        if self.done[v] || self.open[v] {
            return;
        }
        self.open[v] = true;
        let next = self.next;
        for &w in &next[v] {
            if !self.open[w] {
                self.from(w);
                self.forward[v].push(w);
            }
        }
        self.open[v] = false;
        self.done[v] = true;
        self.finished.push(v);
    }
}

/// The shape a tag asks for; with none, a step (a state in a `state` view).
/// The icon of a flow box: the one the element names, else `question` for a decision.
fn flow_icon(e: &Element, state: bool) -> Option<String> {
    let fallback = (flow_shape(e, state) == FlowShape::Decision).then_some("question");
    let value = e.icon.as_deref().or(fallback)?;
    icons::resolve(value).map(str::to_owned)
}

fn flow_shape(e: &Element, state: bool) -> FlowShape {
    let has = |names: &[&str]| e.tags.iter().any(|t| names.contains(&t.as_str()));
    if has(&["initial"]) {
        FlowShape::Initial
    } else if has(&["final"]) {
        FlowShape::Final
    } else if has(&["decision"]) {
        FlowShape::Decision
    } else if has(&["merge", "choice"]) {
        FlowShape::Merge
    } else if has(&["fork", "join"]) {
        FlowShape::Bar
    } else if has(&["note"]) {
        FlowShape::Note
    } else if has(&["terminal", "start", "end"]) {
        FlowShape::Terminal
    } else if has(&["state"]) || (state && !has(&["step"])) {
        FlowShape::State
    } else {
        FlowShape::Step
    }
}

/// The words on an arrow: `label [guard] / action`, each part in `lang` when the files have it.
///
/// `order` is the place of the guard among the `cases` of a `pick: first` decision; it is written before the guard.
fn arrow_text(rel: &Relation, lang: Option<&str>, order: Option<usize>) -> String {
    let mut parts: Vec<String> = Vec::new();
    let label = say(&rel.labels, lang, rel.label.as_deref().unwrap_or_default());
    if !label.is_empty() {
        parts.push(label.to_owned());
    }
    if let Some(g) = &rel.guard {
        let number = order.map_or_else(String::new, |n| format!("{n}. "));
        parts.push(format!("[{number}{}]", say(&rel.guard_labels, lang, g)));
    } else if rel.default && label.is_empty() {
        // A label already names the outcome ("refused: fix"); `[else]` after it is noise.
        let word = if lang == Some("uk") {
            "інакше"
        } else {
            "else"
        };
        parts.push(format!("[{word}]"));
    }
    if let Some(a) = &rel.action {
        parts.push(format!("/ {}", say(&rel.action_labels, lang, a)));
    }
    parts.join(" ")
}

/// Whether the view is drawn as a flowchart: its `style` (`flow` or `state`), else when a member carries one of
/// [`FLOW_TAGS`].
#[must_use]
pub fn is_flow(ws: &Workspace, view: &str) -> bool {
    let index = Index::new(ws);
    let Ok(selected) = select(ws, Some(view)) else {
        return false;
    };
    let Some(v) = selected.first() else {
        return false;
    };
    is_flow_view(&resolve(ws, &index, v))
}

/// The bends a `line_style` asks for (rounded when unset).
const fn corners_of(style: Option<LineStyle>) -> FlowCorners {
    match style {
        Some(LineStyle::Sharp) => FlowCorners::Sharp,
        Some(LineStyle::Rounded) | None => FlowCorners::Rounded,
    }
}

/// The name of a free lane (one that is no element) in `lang`: the view's `lane-labels`, else the lane id.
fn lane_title(view: &View, id: &str, lang: Option<&str>) -> String {
    let said = lang.and_then(|g| view.lane_labels.get(id)?.get(g));
    said.map_or_else(|| id.to_owned(), Clone::clone)
}

/// What the view says about the lanes: its `lane-order` over the flow's, and each lane's icon (`lane-icons`, else
/// the `icon` of the element the lane is).
fn finish_lanes(r: &Resolved<'_>, lanes: &mut [FlowLane]) {
    let place = |id: &str| r.view.lane_order.iter().position(|n| n == id);
    lanes.sort_by_key(|l| place(&l.id).unwrap_or(usize::MAX));
    for lane in lanes {
        let element = r.elements.get(lane.id.as_str());
        let own = element.and_then(|e| e.icon.as_ref());
        let value = r.view.lane_icons.get(&lane.id).or(own);
        lane.icon = value.and_then(|v| icons::resolve(v)).map(str::to_owned);
    }
}

/// The place (from 1) of an outcome's guard among the `cases` of its `pick: first` decision, else none.
fn case_number(from: Option<&Element>, rel: &Relation) -> Option<usize> {
    let block = from?.decision.as_ref()?;
    if block.pick != Pick::First {
        return None;
    }
    let guard = rel.guard.as_deref()?.to_lowercase();
    block
        .cases
        .iter()
        .position(|c| c.to_lowercase() == guard)
        .map(|i| i + 1)
}

/// The tooltip of a decision: how it picks and what it tests, in words.
fn decision_tip(r: &Resolved<'_>, e: &Element) -> Option<String> {
    let block = e.decision.as_ref()?;
    let outcomes = r.relations.iter().filter(|x| x.from == e.id).count();
    let badge = block.pick.badge(outcomes);
    Some(
        block
            .on
            .as_ref()
            .map_or_else(|| badge.clone(), |on| format!("{badge}, on {on}")),
    )
}

/// The text of an outcome arrow (`label [guard] / action`, `else` for the default) for the box exports, which draw
/// no decision: `None` for a relation that is no outcome, so it keeps their plain label.
fn outcome_text(from: Option<&Element>, rel: &Relation) -> Option<String> {
    (rel.guard.is_some() || rel.default).then(|| arrow_text(rel, None, case_number(from, rel)))
}

/// The lines under a decision in the picture: what it tests, then how it picks.
fn tier_of(e: &Element) -> Option<Tier> {
    let tier = Tier {
        limit: e.limit.map(|d| d.0),
        took: e.took.map(|d| d.0),
        effect: e.effect.clone(),
    };
    (tier != Tier::default()).then_some(tier)
}

fn decision_detail(r: &Resolved<'_>, e: &Element) -> Vec<String> {
    let Some(block) = e.decision.as_ref() else {
        return Vec::new();
    };
    let outcomes = r.relations.iter().filter(|x| x.from == e.id).count();
    let on = block.on.iter().map(|on| format!("on {on}"));
    on.chain([block.pick.badge(outcomes)]).collect()
}

/// The arrows of a flowchart view.
fn flow_edges(r: &Resolved<'_>, lang: Option<&str>) -> Vec<FlowEdge> {
    r.relations
        .iter()
        .map(|rel| FlowEdge {
            id: rel.id.clone(),
            from: rel.from.clone(),
            to: rel.to.clone(),
            label: arrow_text(
                rel,
                lang,
                case_number(r.elements.get(rel.from.as_str()).copied(), rel),
            ),
            dashed: rel.is_async,
            default: rel.default,
            kind: rel.kind.clone().unwrap_or_default(),
            merged: 0,
        })
        .collect()
}

/// One view as a flowchart for `evocaslab_atlas_diagram::flow`, text in `lang` when the files have it, the direction top to bottom
/// by default.
///
/// Frames (members with members inside): in a `state` view a composite state around its members; elsewhere a lane
/// when tagged `lane` or `partition`, else left out (and the arrows that end at it with it). An element's own `lane`
/// names its partition: an element of the view (its name is the heading) or a free heading.
///
/// # Errors
///
/// The view's direction as the chart's; top to bottom when it states none.
const fn flow_direction(direction: Option<Direction>) -> FlowDirection {
    match direction {
        None | Some(Direction::Tb) => FlowDirection::Tb,
        Some(Direction::Bt) => FlowDirection::Bt,
        Some(Direction::Lr) => FlowDirection::Lr,
        Some(Direction::Rl) => FlowDirection::Rl,
    }
}

/// The view's `kind-tones` as the words the chart takes.
fn tones_of(view: &View) -> BTreeMap<String, String> {
    view.kind_tones
        .iter()
        .map(|(kind, tone)| (kind.clone(), tone.as_str().to_owned()))
        .collect()
}

/// A numeric `wrap`. A shape needs the drawn size, so `render` picks the number.
const fn wrap_steps(wrap: Option<Wrap>) -> Option<u32> {
    match wrap {
        Some(Wrap::Steps(steps)) => Some(steps),
        _ => None,
    }
}

fn views_by_id(ws: &Workspace) -> BTreeMap<&str, &View> {
    ws.views
        .iter()
        .map(|d| (d.value.id.as_str(), &d.value))
        .collect()
}

/// The elements that only head a lane: such a one is the lane, not a box beside it. One with arrows is still a step.
fn lane_heads<'a>(r: &Resolved<'a>) -> BTreeSet<&'a str> {
    r.elements
        .values()
        .filter_map(|e| e.lane.as_deref())
        .filter(|l| !r.relations.iter().any(|x| x.from == *l || x.to == *l))
        .collect()
}

/// [`ExportError`] when the view does not exist.
pub fn flow_chart(
    ws: &Workspace,
    view: &str,
    lang: Option<&str>,
    title: bool,
) -> Result<FlowChart, ExportError> {
    let index = Index::new(ws);
    let selected = select(ws, Some(view))?;
    let Some(v) = selected.first() else {
        return Err(ExportError::NoViews);
    };
    let r = resolve(ws, &index, v);
    let state = r.view.style == Some(ViewStyle::State);
    let (_, children) = tree(&r);
    let tagged = |e: &Element, names: &[&str]| e.tags.iter().any(|t| names.contains(&t.as_str()));
    let is_lane = |id: &str| {
        !state
            && children.contains_key(id)
            && r.elements
                .get(id)
                .is_some_and(|e| tagged(e, &["lane", "partition"]))
    };
    let name_of = |id: &str| {
        r.elements
            .get(id)
            .map(|e| say(&e.labels, lang, &e.name).to_owned())
    };
    let views = views_by_id(ws);
    let mut lanes: Vec<FlowLane> = Vec::new();
    let mut add_lane = |id: &str, title: String| {
        if !lanes.iter().any(|l| l.id == id) {
            lanes.push(FlowLane {
                id: id.to_owned(),
                title,
                icon: None,
            });
        }
        Some(id.to_owned())
    };
    let lane_heads = lane_heads(&r);
    let mut nodes: Vec<FlowNode> = Vec::new();
    for (id, e) in &r.elements {
        let frame = children.contains_key(*id);
        if !state && (frame || lane_heads.contains(*id)) {
            continue;
        }
        let holder = e.parent.as_deref().filter(|p| r.members.contains(p));
        let lane_id = match (&e.lane, holder) {
            (Some(l), _) => add_lane(l, name_of(l).unwrap_or_else(|| lane_title(r.view, l, lang))),
            (None, Some(p)) if is_lane(p) => add_lane(p, name_of(p).unwrap_or_default()),
            _ => None,
        };
        let tip = e.calls.as_ref().map(|c| {
            let target = views
                .get(c.as_str())
                .map_or(c.as_str(), |w| say(&w.labels, lang, &w.title));
            let see = if lang == Some("uk") { "див." } else { "see" };
            format!("{see}: {target}")
        });
        let tip = tip.or_else(|| decision_tip(&r, e));
        nodes.push(FlowNode {
            id: (*id).to_owned(),
            text: say(&e.labels, lang, &e.name).to_owned(),
            shape: if frame {
                FlowShape::State
            } else {
                flow_shape(e, state)
            },
            lane: lane_id,
            parent: holder.filter(|_| state).map(str::to_owned),
            calls: e.calls.is_some() || tagged(e, &["call"]),
            tip,
            icon: flow_icon(e, state),
            detail: decision_detail(&r, e),
            tier: tier_of(e),
        });
    }
    let edges = flow_edges(&r, lang);
    order_lanes(&mut lanes, &nodes, &edges);
    finish_lanes(&r, &mut lanes);
    let heading = say(&r.view.labels, lang, &r.view.title).to_owned();
    Ok(FlowChart {
        title: title.then(|| heading.clone()),
        alt: Some(heading),
        tones: tones_of(r.view),
        lanes,
        lane_title: r
            .view
            .lane_title
            .as_ref()
            .map(|t| say(&r.view.lane_title_labels, lang, t).to_owned()),
        legend: r.view.legend,
        lang: lang.map(str::to_owned),
        theme: FlowTheme::default(),
        marks: false,
        interactive: false,
        corners: corners_of(r.view.line_style.or(ws.manifest.value.line_style)),
        corner_radius: r.view.corner_radius.or(ws.manifest.value.corner_radius),
        direction: flow_direction(r.view.direction),
        wrap: wrap_steps(r.view.wrap),
        nodes,
        edges,
    })
}
