//! A diff between two models: which boxes and lines were added, removed or changed, as a list and as a picture.
//!
//! Boxes are matched by id (a source is a box too), lines by `from>to` (several between the same two boxes one by
//! one, see [`EdgeChange::key`]). The picture is the new model with the removed boxes and lines of the old one merged
//! in, each marked ([`Mark`]) so that it reads without colour.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::RenderError;
use crate::layout::{self, Density, Layout, Mark, Orientation};
use crate::model::{
    Attachment, Division, Edge, MAX_ATTACHMENT, Model, Node, Role, ViewDef, attachment_type,
    media_type,
};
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
    /// `from>to`; the second and later line between the same two boxes is `from>to#2`, `#3`, ...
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

/// Where a changed line is: its index in the new model's lines, or (a removed one) in the old model's.
#[derive(Debug, Clone, Copy)]
enum At {
    New(usize),
    Old(usize),
}

/// Index and fields of each line, per `from>to`, in model order.
fn edge_map(m: &Model) -> BTreeMap<String, Vec<(usize, Value)>> {
    let mut map: BTreeMap<String, Vec<(usize, Value)>> = BTreeMap::new();
    for (i, e) in m.edges.iter().enumerate() {
        let value = serde_json::to_value(e).unwrap_or(Value::Null);
        map.entry(edge_key(e)).or_default().push((i, value));
    }
    map
}

/// The lines that differ. Several lines may join the same two boxes: equal ones are paired first, the others in model
/// order. The key of the second and later line of a pair of boxes ends in `#2`, `#3`, ...: by its place in the new
/// model, a removed line after all of those.
fn edge_changes(old: &Model, new: &Model) -> Vec<(At, EdgeChange)> {
    let (a, b) = (edge_map(old), edge_map(new));
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    let mut out = Vec::new();
    for key in keys {
        let mut olds = a.get(key).cloned().unwrap_or_default();
        let news = b.get(key).map_or(&[][..], Vec::as_slice);
        let numbered = |n: usize| {
            if n == 0 {
                key.clone()
            } else {
                format!("{key}#{}", n + 1)
            }
        };
        let mut unpaired = Vec::new();
        for (n, (i, y)) in news.iter().enumerate() {
            match olds.iter().position(|(_, x)| x == y) {
                Some(at) => {
                    olds.remove(at);
                }
                None => unpaired.push((n, *i, y)),
            }
        }
        let mut olds = olds.into_iter();
        for (n, i, y) in unpaired {
            let change = match olds.next() {
                None => Change::Added,
                Some((_, x)) => {
                    let fields = field_changes(&x, y, &["from", "to"]);
                    if fields.is_empty() {
                        continue;
                    }
                    Change::Changed(fields)
                }
            };
            let key = numbered(n);
            out.push((At::New(i), EdgeChange { key, change }));
        }
        for (n, (i, _)) in olds.enumerate() {
            let key = numbered(news.len() + n);
            let change = Change::Removed;
            out.push((At::Old(i), EdgeChange { key, change }));
        }
    }
    out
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
    out.edges = edge_changes(old, new).into_iter().map(|c| c.1).collect();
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
    // A kept collector that lost a removed source gets it back, or the source would have no line and not be drawn.
    for n in m.nodes.iter_mut().filter(|n| n.role == Role::Collector) {
        if let Some(was) = old.nodes.iter().find(|x| x.id == n.id) {
            let lost = was
                .sources
                .iter()
                .filter(|s| gone_divisions.iter().any(|d| &d.id == *s) && !n.sources.contains(s));
            let lost: Vec<String> = lost.cloned().collect();
            n.sources.extend(lost);
        }
    }
    m.divisions.extend(gone_divisions);
    m.nodes.extend(gone_nodes);
    let gone_edges = edge_changes(old, new)
        .into_iter()
        .filter_map(|(at, _)| match at {
            At::Old(i) => old.edges.get(i).cloned(),
            At::New(_) => None,
        });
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

/// The model as it was at a git revision. Its `example_file`s, attachments and images are read from the working tree,
/// so they do not show up as changes; one that has since been deleted is left empty.
///
/// # Errors
///
/// As [`git_show`], plus the errors of [`Model::load_text`] other than a file that cannot be read.
pub fn load_at_rev(rev: &str, file: &std::path::Path) -> Result<Model, RenderError> {
    let text = git_show(rev, file)?;
    match Model::load_text(&text, file) {
        Err(RenderError::Io(..)) => load_what_is_there(&text, file),
        loaded => loaded,
    }
}

/// [`Model::load_text`] that skips the files it cannot read (or that are too large to embed).
fn load_what_is_there(text: &str, file: &std::path::Path) -> Result<Model, RenderError> {
    let mut model = Model::parse(text)?;
    model.source_name = file
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let base = file.parent().unwrap_or_else(|| std::path::Path::new("."));
    let attach = |list: &mut [Attachment]| {
        for a in list {
            a.data = a.file.as_ref().and_then(|f| {
                // omma:ignore RS017 the user's own model names the files to embed (SECURITY.md)
                let bytes = std::fs::read(base.join(f)).ok()?;
                (bytes.len() <= MAX_ATTACHMENT).then(|| (attachment_type(f).to_owned(), bytes))
            });
        }
    };
    // omma:ignore RS017 the user's own model names the files to embed (SECURITY.md)
    let read = |f: &str| std::fs::read_to_string(base.join(f)).unwrap_or_default();
    attach(&mut model.attachments);
    for node in &mut model.nodes {
        attach(&mut node.attachments);
        if let Some(f) = &node.example_file {
            node.example = read(f);
        }
        for part in &mut node.parts {
            attach(&mut part.attachments);
            if let Some(f) = &part.example_file {
                part.example = read(f);
            }
            part.image_data = part
                .images
                .iter()
                .filter_map(|i| {
                    // omma:ignore RS017 the user's own model names the files to embed (SECURITY.md)
                    let bytes = std::fs::read(base.join(i)).ok()?;
                    Some((media_type(i).to_owned(), bytes))
                })
                .collect();
        }
    }
    Ok(model)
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
    for n in &mut placed.nodes {
        n.mark = node_marks.get(n.id.as_str()).copied();
    }
    mark_edges(&model, &mut placed, old, new);
    Ok((model, placed, d))
}

/// Put the marks on the drawn lines. The layout draws lines that differ only in their label as one, so the lines of
/// `model` are grouped the same way; a drawn line whose members carry different marks is marked as changed.
fn mark_edges(model: &Model, placed: &mut Layout, old: &Model, new: &Model) {
    let mut marks: Vec<Option<Mark>> = vec![None; model.edges.len()];
    let mut removed = new.edges.len();
    for (at, change) in edge_changes(old, new) {
        // `merged` appends the removed lines after the new ones, in this order.
        let i = match at {
            At::New(i) => i,
            At::Old(_) => {
                removed += 1;
                removed - 1
            }
        };
        if let Some(m) = marks.get_mut(i) {
            *m = Some(mark_of(&change.change));
        }
    }
    let look = |e: &Edge| Edge {
        label: String::new(),
        merged: 0,
        ..e.clone()
    };
    let mut drawn: Vec<(Edge, Option<Mark>)> = Vec::new();
    for (e, mark) in model.edges.iter().zip(marks) {
        let key = look(e);
        match drawn.iter_mut().find(|g| g.0 == key) {
            Some(g) if g.1 != mark => g.1 = Some(Mark::Changed),
            Some(_) => {}
            None => drawn.push((key, mark)),
        }
    }
    let mut used = vec![false; drawn.len()];
    for pe in &mut placed.edges {
        let found = drawn.iter().zip(&mut used).find(|((e, _), used)| {
            let (style, width) = model.edge_line(e);
            !**used
                && e.from == pe.from
                && e.to == pe.to
                && e.covered == pe.covered
                && e.color.as_ref().is_none_or(|c| *c == pe.color)
                && (style, width) == (pe.style, pe.width)
                && e.arrow == pe.arrow
                && e.kind == pe.kind
                && e.from_card == pe.from_card
                && e.to_card == pe.to_card
        });
        if let Some(((_, mark), used)) = found {
            *used = true;
            pe.mark = *mark;
        }
    }
}
