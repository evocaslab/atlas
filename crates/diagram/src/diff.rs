//! A diff between two models: which boxes and lines were added, removed or changed, as a list and as a picture.
//!
//! Boxes are matched by id (a source is a box too), lines by `from>to`. The picture is the new model with the
//! removed boxes and lines of the old one merged in, each marked ([`Mark`]) so that it reads without colour.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::RenderError;
use crate::layout::{self, Density, Layout, Mark, Orientation};
use crate::model::{Division, Edge, Model, Node, ViewDef};
use crate::{fold, select, validate};

/// What happened to one box or line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Only in the new model.
    Added,
    /// Only in the old model.
    Removed,
    /// In both; the fields that differ, each with its old and new value.
    Changed(Vec<FieldChange>),
}

/// One field that differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldChange {
    /// The field name (`label`, `sources`, `group`, ...).
    pub field: String,
    /// The old value, as short JSON.
    pub old: String,
    /// The new value, as short JSON.
    pub new: String,
}

/// A box (or a source) that differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeChange {
    /// Box id.
    pub id: String,
    /// Its label (the new one, the old one for a removed box).
    pub label: String,
    /// What happened.
    pub change: Change,
}

/// A line that differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeChange {
    /// `from>to`.
    pub key: String,
    /// What happened.
    pub change: Change,
}

/// Every difference between two models.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff {
    /// Boxes, by id.
    pub nodes: Vec<NodeChange>,
    /// Lines, by key.
    pub edges: Vec<EdgeChange>,
}

const fn mark_of(c: &Change) -> Mark {
    match c {
        Change::Added => Mark::Added,
        Change::Removed => Mark::Removed,
        Change::Changed(_) => Mark::Changed,
    }
}

/// Fields of a box as JSON.
fn node_value(n: &Node) -> Value {
    serde_json::to_value(n).unwrap_or(Value::Null)
}

/// Fields of a source as JSON, with `kind: source` so a box that turns into a source differs.
fn division_value(d: &Division) -> Value {
    let mut v = serde_json::to_value(d).unwrap_or(Value::Null);
    if let Value::Object(m) = &mut v {
        m.insert("kind".to_owned(), Value::String("source".to_owned()));
    }
    v
}

/// Id -> (label, fields) of every box and source.
fn node_map(m: &Model) -> BTreeMap<String, (String, Value)> {
    let mut map = BTreeMap::new();
    for d in &m.divisions {
        map.insert(d.id.clone(), (d.label.clone(), division_value(d)));
    }
    for n in &m.nodes {
        map.insert(n.id.clone(), (n.label.clone(), node_value(n)));
    }
    map
}

/// The edge key, `from>to`.
#[must_use]
pub fn edge_key(e: &Edge) -> String {
    format!("{}>{}", e.from, e.to)
}

fn edge_map(m: &Model) -> BTreeMap<String, Value> {
    let mut map = BTreeMap::new();
    for e in &m.edges {
        map.entry(edge_key(e))
            .or_insert_with(|| serde_json::to_value(e).unwrap_or(Value::Null));
    }
    map
}

fn short(v: Option<&Value>) -> String {
    let text = v.map_or_else(|| "-".to_owned(), ToString::to_string);
    if text.chars().count() > 48 {
        let cut: String = text.chars().take(45).collect();
        format!("{cut}...")
    } else {
        text
    }
}

/// The fields whose values differ; none when the two are equal. `skip` names fields that are not compared.
fn field_changes(old: &Value, new: &Value, skip: &[&str]) -> Vec<FieldChange> {
    let (Some(a), Some(b)) = (old.as_object(), new.as_object()) else {
        return Vec::new();
    };
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    keys.into_iter()
        .filter(|k| !skip.contains(&k.as_str()))
        .filter_map(|k| {
            let (x, y) = (a.get(k), b.get(k));
            let same = x == y || (x.is_none_or(Value::is_null) && y.is_none_or(Value::is_null));
            (!same).then(|| FieldChange {
                field: k.clone(),
                old: short(x),
                new: short(y),
            })
        })
        .collect()
}

/// Compare two models. Boxes are ordered by id, lines by key.
#[must_use]
pub fn diff(old: &Model, new: &Model) -> Diff {
    let (a, b) = (node_map(old), node_map(new));
    let mut out = Diff::default();
    let ids: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for id in ids {
        match (a.get(id), b.get(id)) {
            (None, Some((label, _))) => out.nodes.push(NodeChange {
                id: id.clone(),
                label: label.clone(),
                change: Change::Added,
            }),
            (Some((label, _)), None) => out.nodes.push(NodeChange {
                id: id.clone(),
                label: label.clone(),
                change: Change::Removed,
            }),
            (Some((_, x)), Some((label, y))) => {
                let fields = field_changes(x, y, &[]);
                if !fields.is_empty() {
                    out.nodes.push(NodeChange {
                        id: id.clone(),
                        label: label.clone(),
                        change: Change::Changed(fields),
                    });
                }
            }
            (None, None) => {}
        }
    }
    let (a, b) = (edge_map(old), edge_map(new));
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for key in keys {
        let change = match (a.get(key), b.get(key)) {
            (None, Some(_)) => Change::Added,
            (Some(_), None) => Change::Removed,
            (Some(x), Some(y)) => {
                let fields = field_changes(x, y, &["from", "to"]);
                if fields.is_empty() {
                    continue;
                }
                Change::Changed(fields)
            }
            (None, None) => continue,
        };
        out.edges.push(EdgeChange {
            key: key.clone(),
            change,
        });
    }
    out
}

impl Diff {
    /// No difference at all.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.edges.is_empty()
    }

    /// How many boxes and lines differ.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.nodes.len() + self.edges.len()
    }

    /// A plain list, one line per change: `+ node id "label"`, `- edge a>b`, `~ node id: field old -> new; ...`.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        for n in &self.nodes {
            out.push_str(&line("node", &n.id, Some(&n.label), &n.change));
        }
        for e in &self.edges {
            out.push_str(&line("edge", &e.key, None, &e.change));
        }
        out
    }
}

fn line(what: &str, id: &str, label: Option<&str>, change: &Change) -> String {
    let sign = match change {
        Change::Added => '+',
        Change::Removed => '-',
        Change::Changed(_) => '~',
    };
    let mut s = format!("{sign} {what} {id}");
    match change {
        Change::Changed(fields) => {
            let list: Vec<String> = fields
                .iter()
                .map(|f| format!("{} {} -> {}", f.field, f.old, f.new))
                .collect();
            s = format!("{s}: {}", list.join("; "));
        }
        _ => {
            if let Some(l) = label {
                s = format!("{s} \"{l}\"");
            }
        }
    }
    s.push('\n');
    s
}

/// The new model with the removed boxes and lines of the old one added back, so one picture shows both.
fn merged(old: &Model, new: &Model, d: &Diff) -> Model {
    let mut m = new.clone();
    let removed: BTreeSet<&str> = d
        .nodes
        .iter()
        .filter(|n| n.change == Change::Removed)
        .map(|n| n.id.as_str())
        .collect();
    let gone_divisions: Vec<Division> = old
        .divisions
        .iter()
        .filter(|x| removed.contains(x.id.as_str()))
        .cloned()
        .collect();
    let gone_nodes: Vec<Node> = old
        .nodes
        .iter()
        .filter(|x| removed.contains(x.id.as_str()))
        .cloned()
        .collect();
    // Containers a removed box sits in must exist in the picture, with the ones around them.
    let mut want: Vec<String> = gone_nodes
        .iter()
        .filter_map(|x| x.group.clone())
        .chain(gone_divisions.iter().filter_map(|x| x.group.clone()))
        .collect();
    while let Some(id) = want.pop() {
        if m.groups.iter().any(|g| g.id == id) {
            continue;
        }
        if let Some(g) = old.groups.iter().find(|g| g.id == id) {
            if let Some(p) = &g.parent {
                want.push(p.clone());
            }
            m.groups.push(g.clone());
        }
    }
    m.divisions.extend(gone_divisions);
    m.nodes.extend(gone_nodes);
    let removed_edges: BTreeSet<&str> = d
        .edges
        .iter()
        .filter(|e| e.change == Change::Removed)
        .map(|e| e.key.as_str())
        .collect();
    let gone_edges: Vec<Edge> = old
        .edges
        .iter()
        .filter(|e| removed_edges.contains(edge_key(e).as_str()))
        .cloned()
        .collect();
    m.edges.extend(gone_edges);
    let gone_views: Vec<ViewDef> = old
        .views
        .iter()
        .filter(|v| !m.views.iter().any(|x| x.id == v.id))
        .cloned()
        .collect();
    m.views.extend(gone_views);
    m
}

/// The model file's text at a git revision (`git show REV:./name`, run in the file's folder).
///
/// # Errors
///
/// When git cannot run, the revision or the file is unknown, or the text is not UTF-8.
pub fn git_show(rev: &str, file: &std::path::Path) -> Result<String, RenderError> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(RenderError::Parse(format!("not a git revision: {rev:?}")));
    }
    let name = file
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let dir = match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => std::path::Path::new("."),
    };
    let out = std::process::Command::new("git")
        // A calling git hook's GIT_DIR would override `-C`; the checkout may be hostile: no `core.fsmonitor` command.
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(dir)
        .arg("show")
        .arg(format!("{rev}:./{name}"))
        .output()
        .map_err(|e| RenderError::Io("git".to_owned(), e))?;
    if !out.status.success() {
        return Err(RenderError::Parse(format!(
            "git show {rev}:{name}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    String::from_utf8(out.stdout).map_err(|e| RenderError::Parse(e.to_string()))
}

/// The model as it was at a git revision. Its `example_file`s and attachments are read from the working tree, so
/// they do not show up as changes.
///
/// # Errors
///
/// As [`git_show`], plus the errors of [`Model::load_text`].
pub fn load_at_rev(rev: &str, file: &std::path::Path) -> Result<Model, RenderError> {
    Model::load_text(&git_show(rev, file)?, file)
}

/// Apply `--hide` and `--fold` to both sides of a diff.
///
/// A token that only one side knows (a box added or removed since) applies to that side only; one that neither side
/// knows is an error, like in `render`.
///
/// The two are validated here, before narrowing, as in `render`: hiding a source leaves boxes without one. The merged
/// model is what is drawn and is judged first, so a side that lost a line still compares; merging can also break two
/// valid models (a source that became a box), so those pass too.
///
/// # Errors
///
/// Returns [`RenderError::Invalid`] when the merged model has problems and one of the two has its own, [`RenderError::UnknownHide`] or
/// [`RenderError::UnknownFold`] for a token neither model has.
pub fn narrow(
    old: &Model,
    new: &Model,
    hide: &[String],
    fold: &[String],
) -> Result<(Model, Model), RenderError> {
    let problems = validate::validate(&merged(old, new, &diff(old, new)));
    let valid = |m: &Model| validate::validate(m).is_empty();
    if !(problems.is_empty() || valid(old) && valid(new)) {
        return Err(RenderError::Invalid(problems));
    }
    let (mut old, mut new) = (old.clone(), new.clone());
    for token in hide {
        let one = std::slice::from_ref(token);
        match (select::hide(&old, one), select::hide(&new, one)) {
            (Err(e), Err(_)) => return Err(e),
            (o, n) => {
                old = o.unwrap_or(old);
                new = n.unwrap_or(new);
            }
        }
    }
    // One `fold` call per side: one at a time, a container inside an already folded one would be unknown.
    let has = |m: &Model, id: &String| m.groups.iter().any(|g| &g.id == id);
    if let Some(id) = fold.iter().find(|id| !has(&old, id) && !has(&new, id)) {
        return Err(RenderError::UnknownFold(id.clone()));
    }
    let on = |m: &Model| -> Vec<String> { fold.iter().filter(|id| has(m, id)).cloned().collect() };
    Ok((fold::fold(&old, &on(&old))?, fold::fold(&new, &on(&new))?))
}

/// Lay out the new model with the removed parts merged in and put the marks on the boxes and lines.
///
/// Returns the merged model (for the HTML page), the marked layout and the diff.
///
/// The models are not validated here: [`narrow`] does that.
///
/// # Errors
///
/// Returns [`RenderError::UnknownView`].
pub fn layout_marked(
    old: &Model,
    new: &Model,
    view: &str,
    orientation: Orientation,
) -> Result<(Model, Layout, Diff), RenderError> {
    let d = diff(old, new);
    let model = merged(old, new, &d);
    let mut placed = layout::layout_in(&model, view, Density::Normal, orientation)?;
    let node_marks: BTreeMap<&str, Mark> = d
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), mark_of(&n.change)))
        .collect();
    let edge_marks: BTreeMap<&str, Mark> = d
        .edges
        .iter()
        .map(|e| (e.key.as_str(), mark_of(&e.change)))
        .collect();
    for n in &mut placed.nodes {
        n.mark = node_marks.get(n.id.as_str()).copied();
    }
    for e in &mut placed.edges {
        let key = format!("{}>{}", e.from, e.to);
        e.mark = edge_marks.get(key.as_str()).copied();
    }
    Ok((model, placed, d))
}
