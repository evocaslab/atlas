//! `atlas export mermaid|likec4|evocaslab-atlas-diagram`: deterministic text from the model (sorted ids, no timestamps).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::load::{Doc, Workspace};
use evocaslab_atlas_diagram::flow::{
    Corners as FlowCorners, Direction as FlowDirection, FlowChart, FlowEdge, FlowLane, FlowNode,
    Shape as FlowShape, Theme as FlowTheme,
};

mod mermaid_flow;

use crate::model::{Direction, Element, Kind, LineStyle, Relation, View, ViewStyle};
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

// ---------------------------------------------------------------- Mermaid

fn mm_id(id: &str) -> String {
    let mut out = String::from("n_");
    for c in id.chars() {
        match c {
            '.' => out.push_str("__"),
            '-' => out.push('_'),
            other => out.push(other),
        }
    }
    out
}

fn mm_text(text: &str) -> String {
    text.replace('"', "#quot;")
        .replace('<', "#lt;")
        .replace('>', "#gt;")
}

fn mm_label(e: &Element) -> String {
    let mut label = mm_text(&e.name);
    if let Some(tech) = &e.tech {
        write!(label, "<br/><small>[{}]</small>", mm_text(tech)).unwrap_or_default();
    }
    label
}

fn mm_node(out: &mut String, e: &Element, depth: usize) {
    let (open, close) = match e.kind {
        Kind::Person => ("([", "])"),
        Kind::Store => ("[(", ")]"),
        Kind::System | Kind::Container | Kind::Component | Kind::ExternalSystem => ("[", "]"),
    };
    writeln!(
        out,
        "{}{}{open}\"{}\"{close}",
        "    ".repeat(depth),
        mm_id(&e.id),
        mm_label(e)
    )
    .unwrap_or_default();
}

fn mm_emit(
    out: &mut String,
    r: &Resolved<'_>,
    children: &BTreeMap<&str, Vec<&str>>,
    id: &str,
    depth: usize,
) {
    let Some(e) = r.elements.get(id) else {
        return;
    };
    match children.get(id) {
        Some(kids) => {
            let pad = "    ".repeat(depth);
            writeln!(out, "{pad}subgraph {}[\"{}\"]", mm_id(id), mm_label(e)).unwrap_or_default();
            for kid in kids {
                mm_emit(out, r, children, kid, depth + 1);
            }
            writeln!(out, "{pad}end").unwrap_or_default();
        }
        None => mm_node(out, e, depth),
    }
}

fn mm_class(kind: Kind) -> &'static str {
    match kind {
        Kind::Person => "person",
        Kind::Store => "store",
        Kind::ExternalSystem => "external",
        Kind::System | Kind::Container | Kind::Component => "service",
    }
}

fn mermaid_view(r: &Resolved<'_>) -> String {
    let mut out = String::new();
    let direction = r.view.direction.unwrap_or(Direction::Lr);
    writeln!(out, "flowchart {}", direction.as_str()).unwrap_or_default();
    writeln!(out, "    accTitle: {}", mm_text(&r.view.title)).unwrap_or_default();
    writeln!(
        out,
        "    accDescr: Generated by atlas from view {}.",
        r.view.id
    )
    .unwrap_or_default();
    let (roots, children) = tree(r);
    for id in &roots {
        mm_emit(&mut out, r, &children, id, 1);
    }
    out.push('\n');
    for rel in &r.relations {
        let arrow = if rel.is_async { "-.->" } else { "-->" };
        let text = match (&rel.label, &rel.tech) {
            (Some(l), Some(t)) => Some(format!("{} [{}]", mm_text(l), mm_text(t))),
            (Some(l), None) => Some(mm_text(l)),
            (None, Some(t)) => Some(format!("[{}]", mm_text(t))),
            (None, None) => None,
        };
        let line = match text {
            Some(t) => format!("{} {arrow}|\"{t}\"| {}", mm_id(&rel.from), mm_id(&rel.to)),
            None => format!("{} {arrow} {}", mm_id(&rel.from), mm_id(&rel.to)),
        };
        writeln!(out, "    {line}").unwrap_or_default();
    }
    out.push('\n');
    let classes = [
        (
            "person",
            "fill:#F2E6ED,stroke:#A8558A,stroke-width:2px,color:#1B1F24",
        ),
        (
            "service",
            "fill:#D9EAF3,stroke:#0072B2,stroke-width:2px,color:#1B1F24",
        ),
        (
            "store",
            "fill:#E0ECE0,stroke:#2E7D32,stroke-width:2px,color:#1B1F24",
        ),
        (
            "external",
            "fill:#E9E9E9,stroke:#6E6E6E,stroke-width:2px,color:#1B1F24,stroke-dasharray:5 3",
        ),
    ];
    for (class, style) in classes {
        let ids: Vec<String> = r
            .elements
            .values()
            .filter(|e| mm_class(e.kind) == class)
            .map(|e| mm_id(&e.id))
            .collect();
        if !ids.is_empty() {
            writeln!(out, "    classDef {class} {style}").unwrap_or_default();
            writeln!(out, "    class {} {class}", ids.join(",")).unwrap_or_default();
        }
    }
    out
}

/// Whether the resolved view is drawn as a flowchart: its `style` (`flow` or `state`), else when a member carries one
/// of [`FLOW_TAGS`].
fn is_flow_view(r: &Resolved<'_>) -> bool {
    match r.view.style {
        Some(ViewStyle::Flow | ViewStyle::State) => true,
        Some(ViewStyle::C4 | ViewStyle::Context) => false,
        None => r
            .elements
            .values()
            .any(|e| e.tags.iter().any(|t| FLOW_TAGS.contains(&t.as_str()))),
    }
}

/// One Mermaid chart per selected view (all views, sorted by id, when `only` is `None`): a `stateDiagram-v2` for a
/// `state` view (composite states for frames, `[*]` for initial and final nodes, `event [guard] / action` on the
/// transitions), a shaped flowchart for a `flow` view (a `subgraph` per swimlane, `{}` decisions, circles for start and
/// end, the guard in the edge text), and the C4 flowchart for every other view.
/// With several views each chart starts with a `%% view <id>` comment and charts are separated by a blank line.
///
/// # Errors
///
/// [`ExportError`] for an unknown view or a workspace without views.
pub fn mermaid(ws: &Workspace, only: Option<&str>) -> Result<String, ExportError> {
    let index = Index::new(ws);
    let views = select(ws, only)?;
    let mut charts: Vec<String> = Vec::new();
    for v in views {
        let r = resolve(ws, &index, v);
        let body = if is_flow_view(&r) {
            let chart = flow_chart(ws, &v.value.id, None, false)?;
            let direction = match r.view.direction {
                None | Some(Direction::Tb) => "TB",
                Some(other) => other.as_str(),
            };
            if r.view.style == Some(ViewStyle::State) {
                let joins: BTreeSet<&str> = r
                    .elements
                    .values()
                    .filter(|e| e.tags.iter().any(|t| t == "join"))
                    .map(|e| e.id.as_str())
                    .collect();
                mermaid_flow::state(&chart, &r.view.id, direction, &joins)
            } else {
                mermaid_flow::activity(&chart, &r.view.id, direction)
            }
        } else {
            mermaid_view(&r)
        };
        charts.push(if only.is_some() {
            body
        } else {
            format!("%% view {}\n{body}", v.value.id)
        });
    }
    Ok(charts.join("\n"))
}

// ---------------------------------------------------------------- LikeC4

fn c4_name(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn c4_text(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\'', "\\'")
}

fn c4_path(ws: &Workspace, id: &str) -> String {
    let parents: BTreeMap<&str, &str> = ws
        .elements
        .iter()
        .filter_map(|e| e.value.parent.as_deref().map(|p| (e.value.id.as_str(), p)))
        .collect();
    let mut chain = vec![c4_name(id)];
    let mut current = id;
    let mut guard = 0_usize;
    while let Some(&p) = parents.get(current) {
        guard += 1;
        if guard > parents.len() {
            break;
        }
        chain.push(c4_name(p));
        current = p;
    }
    chain.reverse();
    chain.join(".")
}

fn c4_element(out: &mut String, ws: &Workspace, id: &str, depth: usize) {
    let Some(e) = ws
        .elements
        .iter()
        .find(|e| e.value.id == id)
        .map(|d| &d.value)
    else {
        return;
    };
    let pad = "  ".repeat(depth);
    let kids: Vec<&str> = ws
        .elements
        .iter()
        .filter(|k| k.value.parent.as_deref() == Some(id))
        .map(|k| k.value.id.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let head = format!(
        "{pad}{} = {} '{}'",
        c4_name(id),
        e.kind.as_str().replace('-', "_"),
        c4_text(&e.name)
    );
    if kids.is_empty() && e.tech.is_none() && e.description.is_none() {
        writeln!(out, "{head}").unwrap_or_default();
        return;
    }
    writeln!(out, "{head} {{").unwrap_or_default();
    if let Some(tech) = &e.tech {
        writeln!(out, "{pad}  technology '{}'", c4_text(tech)).unwrap_or_default();
    }
    if let Some(d) = &e.description {
        writeln!(out, "{pad}  description '{}'", c4_text(d.trim())).unwrap_or_default();
    }
    for kid in kids {
        c4_element(out, ws, kid, depth + 1);
    }
    writeln!(out, "{pad}}}").unwrap_or_default();
}

/// The whole model as one `LikeC4` (`.c4`) file: specification, model, and one view per selected view.
/// Views list their members explicitly (the predicates were evaluated here), so the result does not depend on
/// `LikeC4`'s own predicate semantics.
///
/// # Errors
///
/// [`ExportError`] for an unknown view or a workspace without views.
pub fn likec4(ws: &Workspace, only: Option<&str>) -> Result<String, ExportError> {
    let index = Index::new(ws);
    let views = select(ws, only)?;
    let mut out = String::new();
    out.push_str(
        "// Generated by atlas from the atlas/0 model. Do not edit; change the model files.\n",
    );
    out.push_str("specification {\n");
    for kind in Kind::ALL {
        writeln!(out, "  element {}", kind.as_str().replace('-', "_")).unwrap_or_default();
    }
    out.push_str("}\n\nmodel {\n");
    let mut roots: Vec<&str> = ws
        .elements
        .iter()
        .filter(|e| {
            e.value
                .parent
                .as_deref()
                .is_none_or(|p| !ws.elements.iter().any(|x| x.value.id == p))
        })
        .map(|e| e.value.id.as_str())
        .collect();
    roots.sort_unstable();
    for id in roots {
        c4_element(&mut out, ws, id, 1);
    }
    let ids = index.all_ids();
    let mut relations: Vec<&Relation> = ws
        .relations
        .iter()
        .map(|r| &r.value)
        .filter(|r| ids.contains(r.from.as_str()) && ids.contains(r.to.as_str()))
        .collect();
    relations.sort_by(|a, b| a.id.cmp(&b.id));
    out.push('\n');
    for r in relations {
        let label = r.label.as_deref().unwrap_or("");
        write!(
            out,
            "  {} -> {} '{}'",
            c4_path(ws, &r.from),
            c4_path(ws, &r.to),
            c4_text(label)
        )
        .unwrap_or_default();
        let mut body = Vec::new();
        if let Some(t) = &r.tech {
            body.push(format!("technology '{}'", c4_text(t)));
        }
        if r.is_async {
            body.push("style { line dashed }".to_owned());
        }
        if body.is_empty() {
            out.push('\n');
        } else {
            writeln!(out, " {{ {} }}", body.join(" ")).unwrap_or_default();
        }
    }
    out.push_str("}\n\nviews {\n");
    for v in views {
        let r = resolve(ws, &index, v);
        writeln!(out, "  view {} {{", c4_name(&r.view.id)).unwrap_or_default();
        writeln!(out, "    title '{}'", c4_text(&r.view.title)).unwrap_or_default();
        for id in &r.members {
            writeln!(out, "    include {}", c4_path(ws, id)).unwrap_or_default();
        }
        out.push_str("  }\n");
    }
    out.push_str("}\n");
    Ok(out)
}

// ------------------------------------------------------------- evocaslab-atlas-diagram

/// What [`diagram_model()`] could not carry over, so the caller can say it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DiagramNotes {
    /// Relations dropped because an end is a container drawn as a frame (`evocaslab-atlas-diagram` edges join boxes).
    pub dropped_relations: Vec<String>,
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
        if !icon.is_empty() {
            map.insert("icon".to_owned(), icon.into());
        }
        let detail = diagram_detail(e, lang);
        if !detail.is_empty() {
            map.insert("detail".to_owned(), detail.into());
        }
        if let Some(p) = diagram_frame(r, e, is_group) {
            map.insert("group".to_owned(), p.into());
        }
    }
    (kind, yaml_line(&node))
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

fn diagram_edge(rel: &Relation, lang: Option<&str>) -> String {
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
    let mut edge = serde_json::json!({"from": rel.from, "to": rel.to, "label": label});
    if rel.is_async
        && let Some(map) = edge.as_object_mut()
    {
        map.insert("style".to_owned(), "dotted".into());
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
    let mut edges: Vec<&Relation> = Vec::new();
    for rel in &r.relations {
        if is_group(&rel.from) || is_group(&rel.to) || rel.from == rel.to {
            dropped.dropped_relations.push(rel.id.clone());
        } else {
            edges.push(rel);
        }
    }
    let incoming: BTreeSet<&str> = edges.iter().map(|e| e.to.as_str()).collect();
    let outgoing: BTreeSet<&str> = edges.iter().map(|e| e.from.as_str()).collect();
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
            "# Not drawn (an end is a frame): {}.",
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
        out.push_str("edges:\n");
        for rel in edges {
            out.push_str(&diagram_edge(rel, lang));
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

/// Lanes in the order the flow first uses them: a breadth-first walk from the start along the arrows.
fn order_lanes(lanes: &mut [FlowLane], nodes: &[FlowNode], edges: &[FlowEdge]) {
    let mut seen = vec![false; nodes.len()];
    let index = |id: &str| nodes.iter().position(|n| n.id == id);
    let mut queue: std::collections::VecDeque<usize> = (0..nodes.len())
        .filter(|&i| !edges.iter().any(|e| e.to == nodes[i].id))
        .collect();
    if queue.is_empty() && !nodes.is_empty() {
        queue.push_back(0);
    }
    let mut used: Vec<String> = Vec::new();
    while let Some(i) = queue.pop_front() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        if let Some(l) = &nodes[i].lane
            && !used.contains(l)
        {
            used.push(l.clone());
        }
        queue.extend(
            edges
                .iter()
                .filter(|e| e.from == nodes[i].id)
                .filter_map(|e| index(&e.to)),
        );
    }
    // Lanes the flow never reaches keep their place after the others.
    lanes.sort_by_key(|l| used.iter().position(|u| *u == l.id).unwrap_or(usize::MAX));
}

/// The shape a tag asks for; with none, a step (a state in a `state` view).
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
fn arrow_text(rel: &Relation, lang: Option<&str>) -> String {
    let mut parts: Vec<String> = Vec::new();
    let label = say(&rel.labels, lang, rel.label.as_deref().unwrap_or_default());
    if !label.is_empty() {
        parts.push(label.to_owned());
    }
    if let Some(g) = &rel.guard {
        parts.push(format!("[{}]", say(&rel.guard_labels, lang, g)));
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

/// The arrows of a flowchart view.
fn flow_edges(r: &Resolved<'_>, lang: Option<&str>) -> Vec<FlowEdge> {
    r.relations
        .iter()
        .map(|rel| FlowEdge {
            id: rel.id.clone(),
            from: rel.from.clone(),
            to: rel.to.clone(),
            label: arrow_text(rel, lang),
            dashed: rel.is_async,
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
    let views: BTreeMap<&str, &View> = ws
        .views
        .iter()
        .map(|d| (d.value.id.as_str(), &d.value))
        .collect();
    let mut lanes: Vec<FlowLane> = Vec::new();
    let mut add_lane = |id: &str, title: String| {
        if !lanes.iter().any(|l| l.id == id) {
            lanes.push(FlowLane {
                id: id.to_owned(),
                title,
            });
        }
        Some(id.to_owned())
    };
    let mut nodes: Vec<FlowNode> = Vec::new();
    for (id, e) in &r.elements {
        let frame = children.contains_key(*id);
        if frame && !state {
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
        });
    }
    let edges = flow_edges(&r, lang);
    order_lanes(&mut lanes, &nodes, &edges);
    let heading = say(&r.view.labels, lang, &r.view.title).to_owned();
    Ok(FlowChart {
        title: title.then(|| heading.clone()),
        alt: Some(heading),
        lanes,
        legend: r.view.legend,
        lang: lang.map(str::to_owned),
        theme: FlowTheme::default(),
        marks: false,
        interactive: false,
        corners: corners_of(r.view.line_style.or(ws.manifest.value.line_style)),
        corner_radius: r.view.corner_radius.or(ws.manifest.value.corner_radius),
        direction: match r.view.direction {
            None | Some(Direction::Tb) => FlowDirection::Tb,
            Some(Direction::Bt) => FlowDirection::Bt,
            Some(Direction::Lr) => FlowDirection::Lr,
            Some(Direction::Rl) => FlowDirection::Rl,
        },
        nodes,
        edges,
    })
}
