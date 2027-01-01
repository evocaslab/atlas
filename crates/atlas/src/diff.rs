//! `atlas diff <rev-a> <rev-b>`: what changed in the model between two git revisions, and the SVG of the views it touched.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::load::{self, Severity, Workspace};
use crate::model::{Element, LineStyle, Relation, View};
use crate::query::Index;
use crate::render::{self, Format};

/// An id present in both revisions whose content differs, with the names of the fields that differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    /// The element, relation or view id.
    pub id: String,
    /// Field names (`name`, `tech`, `tags`, ...).
    pub fields: Vec<&'static str>,
}

/// Added, removed and changed ids of one kind of thing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Delta {
    /// Only in the new revision.
    pub added: Vec<String>,
    /// Only in the old revision.
    pub removed: Vec<String>,
    /// In both, with different content.
    pub changed: Vec<Changed>,
}

impl Delta {
    /// Nothing differs.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// The difference between two revisions of one model.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelDiff {
    /// Elements.
    pub elements: Delta,
    /// Relations.
    pub relations: Delta,
    /// View definitions.
    pub views: Delta,
    /// Views (in the new revision) whose definition, members or relations differ: the ones worth drawing.
    pub changed_views: Vec<String>,
}

impl ModelDiff {
    /// Nothing differs.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.relations.is_empty() && self.views.is_empty()
    }

    /// The plain-text report.
    #[must_use]
    pub fn to_text(&self, a: &str, b: &str) -> String {
        if self.is_empty() && self.changed_views.is_empty() {
            return format!("atlas diff {a}..{b}: no change\n");
        }
        let mut out = format!("atlas diff {a}..{b}\n");
        for (name, d) in [
            ("elements", &self.elements),
            ("relations", &self.relations),
            ("views", &self.views),
        ] {
            writeln!(
                out,
                "{name}: +{} -{} ~{}",
                d.added.len(),
                d.removed.len(),
                d.changed.len()
            )
            .unwrap_or_default();
            for id in &d.added {
                writeln!(out, "  + {id}").unwrap_or_default();
            }
            for id in &d.removed {
                writeln!(out, "  - {id}").unwrap_or_default();
            }
            for c in &d.changed {
                writeln!(out, "  ~ {}: {}", c.id, c.fields.join(", ")).unwrap_or_default();
            }
        }
        writeln!(out, "changed views: {}", self.changed_views.join(", ")).unwrap_or_default();
        out
    }

    /// The JSON report.
    #[must_use]
    pub fn to_json(&self, a: &str, b: &str) -> Value {
        let delta = |d: &Delta| -> Value {
            let changed: Vec<Value> = d
                .changed
                .iter()
                .map(|c| json!({"id": c.id, "fields": c.fields}))
                .collect();
            json!({"added": d.added, "removed": d.removed, "changed": changed})
        };
        json!({
            "from": a,
            "to": b,
            "elements": delta(&self.elements),
            "relations": delta(&self.relations),
            "views": delta(&self.views),
            "changed_views": self.changed_views,
        })
    }
}

/// Compare two loaded workspaces.
#[must_use]
pub fn diff(old: &Workspace, new: &Workspace) -> ModelDiff {
    let elements = delta(
        &by_id(old.elements.iter().map(|d| (&d.value.id, &d.value))),
        &by_id(new.elements.iter().map(|d| (&d.value.id, &d.value))),
        element_fields,
    );
    let relations = delta(
        &by_id(old.relations.iter().map(|d| (&d.value.id, &d.value))),
        &by_id(new.relations.iter().map(|d| (&d.value.id, &d.value))),
        relation_fields,
    );
    let views = delta(
        &by_id(old.views.iter().map(|d| (&d.value.id, &d.value))),
        &by_id(new.views.iter().map(|d| (&d.value.id, &d.value))),
        view_fields,
    );
    let changed_views = new
        .views
        .iter()
        .filter(|v| view_content(old, &v.value.id) != view_content(new, &v.value.id))
        .map(|v| v.value.id.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    ModelDiff {
        elements,
        relations,
        views,
        changed_views,
    }
}

type Content = Option<(
    View,
    Vec<Element>,
    Vec<Relation>,
    Option<LineStyle>,
    Option<i32>,
)>;

/// A view with the elements and relations it resolves to, or `None` when the workspace has no such view.
fn view_content(ws: &Workspace, id: &str) -> Content {
    let v = ws.views.iter().find(|v| v.value.id == id)?;
    let members = Index::new(ws).view_members(&v.value.include, &v.value.exclude);
    let mut elements: Vec<Element> = ws
        .elements
        .iter()
        .map(|e| &e.value)
        // a timeline also shows the elements its steps name
        .filter(|e| members.contains(e.id.as_str()) || v.value.steps.iter().any(|s| s.element == e.id))
        .cloned()
        .collect();
    elements.sort_by(|a, b| a.id.cmp(&b.id));
    let mut relations: Vec<Relation> = ws
        .relations
        .iter()
        .map(|r| &r.value)
        .filter(|r| members.contains(r.from.as_str()) && members.contains(r.to.as_str()))
        .cloned()
        .collect();
    relations.sort_by(|a, b| a.id.cmp(&b.id));
    // The workspace's line defaults are part of what a view looks like.
    let manifest = &ws.manifest.value;
    Some((
        v.value.clone(),
        elements,
        relations,
        v.value.line_style.or(manifest.line_style),
        v.value.corner_radius.or(manifest.corner_radius),
    ))
}

fn by_id<'a, T>(items: impl Iterator<Item = (&'a String, &'a T)>) -> BTreeMap<&'a str, &'a T> {
    items.map(|(id, t)| (id.as_str(), t)).collect()
}

fn delta<T>(
    old: &BTreeMap<&str, &T>,
    new: &BTreeMap<&str, &T>,
    fields: fn(&T, &T) -> Vec<&'static str>,
) -> Delta {
    let mut d = Delta::default();
    for (&id, &n) in new {
        match old.get(id) {
            None => d.added.push(id.to_owned()),
            Some(&o) => {
                let f = fields(o, n);
                if !f.is_empty() {
                    d.changed.push(Changed {
                        id: id.to_owned(),
                        fields: f,
                    });
                }
            }
        }
    }
    d.removed = old
        .keys()
        .filter(|id| !new.contains_key(*id))
        .map(|id| (*id).to_owned())
        .collect();
    d
}

fn pick(pairs: &[(&'static str, bool)]) -> Vec<&'static str> {
    pairs
        .iter()
        .filter(|(_, differs)| *differs)
        .map(|(name, _)| *name)
        .collect()
}

fn element_fields(a: &Element, b: &Element) -> Vec<&'static str> {
    // Every field is named, so that a new one cannot be left out of the diff.
    let Element {
        id: _id,
        kind: a_kind,
        name: a_name,
        parent: a_parent,
        tech: a_tech,
        tags: a_tags,
        sources: a_sources,
        links: a_links,
        description: a_description,
        labels: a_labels,
        description_labels: a_description_labels,
        lane: a_lane,
        icon: a_icon,
        decision: a_decision,
        calls: a_calls,
        at: a_at,
        glossary: a_glossary,
        paths: a_paths,
        stores: a_stores,
        limit: a_limit,
        took: a_took,
        effect: a_effect,
    } = a;
    let Element {
        id: _id,
        kind: b_kind,
        name: b_name,
        parent: b_parent,
        tech: b_tech,
        tags: b_tags,
        sources: b_sources,
        links: b_links,
        description: b_description,
        labels: b_labels,
        description_labels: b_description_labels,
        lane: b_lane,
        icon: b_icon,
        decision: b_decision,
        calls: b_calls,
        at: b_at,
        glossary: b_glossary,
        paths: b_paths,
        stores: b_stores,
        limit: b_limit,
        took: b_took,
        effect: b_effect,
    } = b;
    pick(&[
        ("kind", a_kind != b_kind),
        ("name", a_name != b_name),
        ("parent", a_parent != b_parent),
        ("tech", a_tech != b_tech),
        ("tags", a_tags != b_tags),
        ("sources", a_sources != b_sources),
        ("links", a_links != b_links),
        ("description", a_description != b_description),
        ("labels", a_labels != b_labels),
        (
            "description-labels",
            a_description_labels != b_description_labels,
        ),
        ("lane", a_lane != b_lane),
        ("icon", a_icon != b_icon),
        ("decision", a_decision != b_decision),
        ("calls", a_calls != b_calls),
        ("at", a_at != b_at),
        ("glossary", a_glossary != b_glossary),
        ("paths", a_paths != b_paths),
        ("stores", a_stores != b_stores),
        ("limit", a_limit != b_limit),
        ("took", a_took != b_took),
        ("effect", a_effect != b_effect),
    ])
}

fn relation_fields(a: &Relation, b: &Relation) -> Vec<&'static str> {
    // Every field is named, so that a new one cannot be left out of the diff.
    let Relation {
        id: _id,
        from: a_from,
        to: a_to,
        label: a_label,
        tech: a_tech,
        is_async: a_is_async,
        labels: a_labels,
        description: a_description,
        description_labels: a_description_labels,
        guard: a_guard,
        guard_labels: a_guard_labels,
        action: a_action,
        action_labels: a_action_labels,
        default: a_default,
        kind: a_kind,
        color: a_color,
        pattern: a_pattern,
        through: a_through,
        smell: a_smell,
    } = a;
    let Relation {
        id: _id,
        from: b_from,
        to: b_to,
        label: b_label,
        tech: b_tech,
        is_async: b_is_async,
        labels: b_labels,
        description: b_description,
        description_labels: b_description_labels,
        guard: b_guard,
        guard_labels: b_guard_labels,
        action: b_action,
        action_labels: b_action_labels,
        default: b_default,
        kind: b_kind,
        color: b_color,
        pattern: b_pattern,
        through: b_through,
        smell: b_smell,
    } = b;
    pick(&[
        ("from", a_from != b_from),
        ("to", a_to != b_to),
        ("label", a_label != b_label),
        ("tech", a_tech != b_tech),
        ("async", a_is_async != b_is_async),
        ("labels", a_labels != b_labels),
        ("description", a_description != b_description),
        (
            "description-labels",
            a_description_labels != b_description_labels,
        ),
        ("guard", a_guard != b_guard),
        ("guard-labels", a_guard_labels != b_guard_labels),
        ("action", a_action != b_action),
        ("action-labels", a_action_labels != b_action_labels),
        ("default", a_default != b_default),
        ("kind", a_kind != b_kind),
        ("color", a_color != b_color),
        ("pattern", a_pattern != b_pattern),
        ("through", a_through != b_through),
        ("smell", a_smell != b_smell),
    ])
}

fn view_fields(a: &View, b: &View) -> Vec<&'static str> {
    // Every field is named, so that a new one cannot be left out of the diff.
    let View {
        id: _id,
        title: a_title,
        include: a_include,
        exclude: a_exclude,
        direction: a_direction,
        wrap: a_wrap,
        covers: a_covers,
        style: a_style,
        labels: a_labels,
        steps: a_steps,
        lane_labels: a_lane_labels,
        lane_title: a_lane_title,
        lane_title_labels: a_lane_title_labels,
        kind_tones: a_kind_tones,
        lane_icons: a_lane_icons,
        lane_order: a_lane_order,
        legend: a_legend,
        line_style: a_line_style,
        corner_radius: a_corner_radius,
    } = a;
    let View {
        id: _id,
        title: b_title,
        include: b_include,
        exclude: b_exclude,
        direction: b_direction,
        wrap: b_wrap,
        covers: b_covers,
        style: b_style,
        labels: b_labels,
        steps: b_steps,
        lane_labels: b_lane_labels,
        lane_title: b_lane_title,
        lane_title_labels: b_lane_title_labels,
        kind_tones: b_kind_tones,
        lane_icons: b_lane_icons,
        lane_order: b_lane_order,
        legend: b_legend,
        line_style: b_line_style,
        corner_radius: b_corner_radius,
    } = b;
    pick(&[
        ("title", a_title != b_title),
        ("include", a_include != b_include),
        ("exclude", a_exclude != b_exclude),
        ("direction", a_direction != b_direction),
        ("wrap", a_wrap != b_wrap),
        ("covers", a_covers != b_covers),
        ("style", a_style != b_style),
        ("labels", a_labels != b_labels),
        ("steps", a_steps != b_steps),
        ("lane-labels", a_lane_labels != b_lane_labels),
        ("lane-title", a_lane_title != b_lane_title),
        (
            "lane-title-labels",
            a_lane_title_labels != b_lane_title_labels,
        ),
        ("kind-tones", a_kind_tones != b_kind_tones),
        ("lane-icons", a_lane_icons != b_lane_icons),
        ("lane-order", a_lane_order != b_lane_order),
        ("legend", a_legend != b_legend),
        ("line_style", a_line_style != b_line_style),
        ("corner_radius", a_corner_radius != b_corner_radius),
    ])
}

fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    // `-C` names the repo; a GIT_DIR from a calling git hook would override it.
    let out = Command::new("git")
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        // `dir` may be a hostile checkout: its .git/config must not run a command (`core.fsmonitor`).
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Load the workspace folder as it was at a git revision (a commit, branch or tag), reading blobs without a checkout.
///
/// # Errors
///
/// A message when git cannot resolve the revision, the folder is not in it, or its model does not load.
pub fn load_rev(workspace: &Path, rev: &str) -> Result<Workspace, String> {
    let spec = format!("{rev}^{{commit}}");
    git(workspace, &["rev-parse", "--verify", "--quiet", &spec])
        .map_err(|_| format!("revision `{rev}` is not a commit in this repo"))?;
    let listing = git(
        workspace,
        &["ls-tree", "-r", "--name-only", "-z", rev, "--", "."],
    )?;
    let mut files: Vec<(String, String)> = Vec::new();
    for path in String::from_utf8_lossy(&listing).split('\0') {
        let wanted = path == "atlas.yaml"
            || ["elements/", "relations/", "views/", "layout/"]
                .iter()
                .any(|p| path.starts_with(p));
        if !wanted {
            continue;
        }
        let blob = git(workspace, &["show", &format!("{rev}:./{path}")])?;
        files.push((path.to_owned(), String::from_utf8_lossy(&blob).into_owned()));
    }
    if files.is_empty() {
        return Err(format!(
            "`{}` has no atlas workspace at revision `{rev}`",
            workspace.display()
        ));
    }
    let (ws, findings) = load::load_texts(&files).map_err(|e| format!("at `{rev}`: {e}"))?;
    if let Some(f) = findings.iter().find(|f| f.severity == Severity::Error) {
        return Err(format!("at `{rev}`: {f}"));
    }
    Ok(ws)
}

/// Draw the views of `ws` named in `views` as SVG files `<dir>/<view>.svg` (the layers layout of `evocaslab-atlas-diagram`).
/// Returns the written paths.
///
/// # Errors
///
/// A message naming the view and the cause (export, model, layout or file error).
pub fn render_views(ws: &Workspace, views: &[String], dir: &Path) -> Result<Vec<PathBuf>, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut written = Vec::new();
    for view in views {
        let (svg, _) = render::render_view(ws, view, Format::Svg)?;
        let path = dir.join(format!("{view}.svg"));
        fs::write(&path, svg).map_err(|e| format!("{}: {e}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}
