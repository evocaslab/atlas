//! Model validation, including the source rule: in a lineage model (see [`Model::uses_lineage`]) every data node
//! names its sources or says `unknown: true`.

use std::collections::BTreeSet;

use crate::model::{FULL_VIEW, Kind, Model, POS_GRID, POS_MAX, Pos, Role, UNKNOWN_ID};

/// One validation problem with a hint for the fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// What the problem is about (`node bot`, `edge a -> b`).
    pub at: String,
    /// What is wrong.
    pub message: String,
    /// How to fix it.
    pub hint: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {} (fix: {})", self.at, self.message, self.hint)
    }
}

/// A manual offset must sit on the grid and stay within reach.
fn check_pos(pos: Option<Pos>, at: &str, out: &mut Vec<Problem>) {
    let Some(p) = pos else {
        return;
    };
    let ok = |v: i32| v % POS_GRID == 0 && v.abs() <= POS_MAX;
    if !ok(p.dx) || !ok(p.dy) {
        out.push(problem(
            at,
            &format!(
                "`pos: {{dx: {}, dy: {}}}` is off the grid or too far",
                p.dx, p.dy
            ),
            &format!("use multiples of {POS_GRID} between -{POS_MAX} and {POS_MAX}"),
        ));
    }
}

fn problem(at: &str, message: &str, hint: &str) -> Problem {
    Problem {
        at: at.to_owned(),
        message: message.to_owned(),
        hint: hint.to_owned(),
    }
}

fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s.chars().skip(1).all(|c| c.is_ascii_hexdigit())
}

/// Each division needs its own marker shape, and one shape is kept for the unknown source.
fn check_marker_room(model: &Model, out: &mut Vec<Problem>) {
    if model.divisions.len() >= crate::svg::MARKERS {
        out.push(problem(
            "divisions",
            "too many divisions: each needs its own marker shape and one is kept for the unknown source",
            "merge divisions or add marker shapes in svg::marker",
        ));
    }
}

/// Check a model; an empty list means it is valid.
#[must_use]
pub fn validate(model: &Model) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut ids = BTreeSet::new();
    let division_ids: BTreeSet<&str> = model.divisions.iter().map(|d| d.id.as_str()).collect();
    let view_ids: BTreeSet<&str> = model
        .views
        .iter()
        .map(|v| v.id.as_str())
        .chain([FULL_VIEW])
        .collect();

    check_structure(model, &mut out);
    let mut terms = BTreeSet::new();
    for g in &model.glossary {
        if g.term.trim().is_empty() || g.full.trim().is_empty() || !terms.insert(g.term.as_str()) {
            out.push(problem(
                &format!("glossary {}", g.term),
                "term or meaning is empty, or the term is listed twice",
                "give every glossary entry a unique `term` and a `full` meaning",
            ));
        }
    }
    for g in &model.groups {
        if g.color.as_deref().is_some_and(|c| !is_color(c)) {
            out.push(problem(
                &format!("group {}", g.id),
                "colour is not #RRGGBB",
                "write it like \"#0072B2\" (quoted)",
            ));
        }
    }
    for d in &model.divisions {
        let at = format!("division {}", d.id);
        if d.id == UNKNOWN_ID || !ids.insert(d.id.as_str()) {
            out.push(problem(
                &at,
                "id is reserved or used twice",
                "give the division its own id",
            ));
        }
        if !is_color(&d.color) {
            out.push(problem(
                &at,
                "colour is not #RRGGBB",
                "write it like \"#E69F00\" (quoted)",
            ));
        }
        check_views(&d.views, &view_ids, &at, &mut out);
        check_pos(d.pos, &at, &mut out);
    }
    for n in &model.nodes {
        let at = format!("node {}", n.id);
        if n.id == UNKNOWN_ID || !ids.insert(n.id.as_str()) {
            out.push(problem(
                &at,
                "id is reserved or used twice",
                "give the node its own id",
            ));
        }
        check_views(&n.views, &view_ids, &at, &mut out);
        check_pos(n.pos, &at, &mut out);
        check_node_sources(model, n, &division_ids, &at, &mut out);
        if n.role != Role::Collector && !model.edges.iter().any(|e| e.to == n.id) {
            out.push(problem(
                &at,
                "an output or consumer nobody feeds",
                "add an edge `{from: <earlier node>, to: this}`",
            ));
        }
        if let Some((message, hint)) = kind_role_fix(n.kind, n.role) {
            out.push(problem(&at, &message, &hint));
        }
    }
    check_edges(model, &mut out);
    out
}

/// An operation is a consumer and a consumer is an operation: when a node breaks that, the message names what it has
/// and the hint is the one line that fixes it (both ways are listed, the likelier first).
fn kind_role_fix(kind: Kind, role: Role) -> Option<(String, String)> {
    let word = |s: &dyn std::fmt::Debug| format!("{s:?}").to_lowercase();
    let (k, r) = (word(&kind), word(&role));
    if kind == Kind::Operation && role != Role::Consumer {
        Some((
            format!("`kind: operation` with `role: {r}`: an operation is a consumer"),
            format!(
                "set `role: consumer` (or, to keep `role: {r}`, change `kind: operation` to `kind: program`)"
            ),
        ))
    } else if kind != Kind::Operation && role == Role::Consumer {
        Some((
            format!("`role: consumer` with `kind: {k}`: a consumer is an operation"),
            format!(
                "set `kind: operation` (or, to keep `kind: {k}`, change `role: consumer` to `role: output`)"
            ),
        ))
    } else {
        None
    }
}

/// A node's `sources` and `unknown`: who may have them, and that they name divisions.
fn check_node_sources(
    model: &Model,
    n: &crate::model::Node,
    division_ids: &BTreeSet<&str>,
    at: &str,
    out: &mut Vec<Problem>,
) {
    // A document made from other boxes (a line ends at it) needs no source of its own.
    let derived = model.edges.iter().any(|e| e.to == n.id);
    let can_have_source =
        matches!(n.kind, Kind::Document | Kind::Datum) && n.role == Role::Collector;
    // The source rule holds only for a lineage model (one that names sources); a structure, class or table picture
    // has no sources to name, and an `unknown: true` there would only draw a meaningless "source unknown" fan.
    let needs_source = can_have_source && !derived && model.uses_lineage();
    if needs_source && n.sources.is_empty() && !n.unknown {
        out.push(problem(
            at,
            "no source",
            "add `sources: [<division id>]`, or `unknown: true` if the source is not known",
        ));
    }
    if n.unknown && !n.sources.is_empty() {
        out.push(problem(
            at,
            "both `unknown: true` and `sources`",
            "keep only one of them",
        ));
    }
    if !can_have_source && (n.unknown || !n.sources.is_empty()) {
        out.push(problem(
            at,
            "only a collector document or datum has `sources`",
            "put the source on the collector it comes from and draw an edge",
        ));
    }
    for s in &n.sources {
        if !division_ids.contains(s.as_str()) {
            out.push(problem(
                at,
                &format!("source `{s}` is not a division"),
                "add the division or fix the id",
            ));
        }
    }
}

/// Whether the group `frame` is `group` or one of its parents (a loop in the parents stops after a few levels).
fn holds(model: &Model, frame: &str, group: Option<&str>) -> bool {
    let mut cur = group;
    for _ in 0..9 {
        let Some(id) = cur else {
            return false;
        };
        if id == frame {
            return true;
        }
        cur = model
            .groups
            .iter()
            .find(|g| g.id == id)
            .and_then(|g| g.parent.as_deref());
    }
    false
}

fn check_edges(model: &Model, out: &mut Vec<Problem>) {
    for e in &model.edges {
        let at = format!("edge {} -> {}", e.from, e.to);
        let from = model.nodes.iter().find(|n| n.id == e.from);
        let to = model.nodes.iter().find(|n| n.id == e.to);
        match (from, to) {
            (Some(f), Some(t)) => {
                if f.id == t.id {
                    out.push(problem(
                        &at,
                        "an edge goes from a box to itself",
                        "remove it or point it at another box",
                    ));
                }
            }
            _ => out.push(problem(
                &at,
                "an end is not a node",
                "use node ids in `from` and `to`",
            )),
        }
        for (frame, end, node) in [
            (&e.from_frame, "from_frame", &from),
            (&e.to_frame, "to_frame", &to),
        ] {
            if let Some(frame) = frame
                && !node.is_some_and(|n| holds(model, frame, n.group.as_deref()))
            {
                out.push(problem(
                    &at,
                    &format!("{end} {frame:?} is not a group around that box"),
                    "name a group the box sits in, directly or through its parents",
                ));
            }
        }
        if e.width.is_some_and(|w| !(1..=8).contains(&w)) {
            out.push(problem(
                &at,
                "width is outside 1 to 8",
                "use `width: 1` to `8`",
            ));
        }
    }
    for (kind, style) in &model.kinds {
        if style.line_width.is_some_and(|w| !(1..=8).contains(&w)) {
            out.push(problem(
                &format!("kinds {kind:?}"),
                "line_width is outside 1 to 8",
                "use `line_width: 1` to `8`",
            ));
        }
    }
}

fn check_structure(model: &Model, out: &mut Vec<Problem>) {
    check_marker_room(model, out);
    check_groups_and_parts(model, out);
}

fn check_groups_and_parts(model: &Model, out: &mut Vec<Problem>) {
    let mut group_ids = BTreeSet::new();
    for g in &model.groups {
        if !group_ids.insert(g.id.as_str()) {
            out.push(problem(
                &format!("group {}", g.id),
                "id used twice",
                "give the group its own id",
            ));
        }
    }
    for g in &model.groups {
        let at = format!("group {}", g.id);
        if let Some(p) = &g.parent {
            if !group_ids.contains(p.as_str()) {
                out.push(problem(
                    &at,
                    &format!("parent `{p}` is not defined"),
                    "add it under `groups:`",
                ));
            } else if parent_loops(model, &g.id) {
                out.push(problem(
                    &at,
                    "the parent chain loops",
                    "a container cannot sit inside itself",
                ));
            }
        }
    }
    for d in &model.divisions {
        if let Some(g) = &d.group
            && !group_ids.contains(g.as_str())
        {
            out.push(problem(
                &format!("division {}", d.id),
                &format!("group `{g}` is not defined"),
                "add it under `groups:`",
            ));
        }
    }
    check_attachments("model", &model.attachments, out);
    for n in &model.nodes {
        let at = format!("node {}", n.id);
        if let Some(g) = &n.group
            && !group_ids.contains(g.as_str())
        {
            out.push(problem(
                &at,
                &format!("group `{g}` is not defined"),
                "add it under `groups:`",
            ));
        }
        check_attachments(&at, &n.attachments, out);
        for part in &n.parts {
            check_attachments(
                &format!("{at}, part `{}`", part.name),
                &part.attachments,
                out,
            );
            if part.name.trim().is_empty() {
                out.push(problem(
                    &at,
                    "a part has no name",
                    "give each part a `name`",
                ));
            }
            for (file, (media, _)) in part.images.iter().zip(&part.image_data) {
                if media.is_empty() {
                    out.push(problem(
                        &at,
                        &format!("picture `{file}` has an unknown type"),
                        "use png, jpg, gif, webp or svg",
                    ));
                }
            }
        }
    }
}

fn check_views(views: &[String], known: &BTreeSet<&str>, at: &str, out: &mut Vec<Problem>) {
    for v in views {
        if !known.contains(v.as_str()) {
            out.push(problem(
                at,
                &format!("view `{v}` is not defined"),
                "add it under `views:`",
            ));
        }
    }
}

/// True when following `parent` from this group comes back to it.
fn parent_loops(model: &Model, start: &str) -> bool {
    let mut cur = start;
    for _ in 0..=model.groups.len() {
        let Some(p) = model
            .groups
            .iter()
            .find(|g| g.id == cur)
            .and_then(|g| g.parent.as_deref())
        else {
            return false;
        };
        if p == start {
            return true;
        }
        cur = p;
    }
    true
}

fn check_attachments(at: &str, list: &[crate::model::Attachment], out: &mut Vec<Problem>) {
    for a in list {
        if a.name.trim().is_empty() {
            out.push(problem(at, "an attachment has no name", "give it a `name`"));
        }
        if a.file.is_some() && a.url.is_some()
            || a.file.is_none() && a.url.is_none() && a.text.trim().is_empty()
        {
            out.push(problem(
                at,
                &format!(
                    "attachment `{}` needs a `text`, a `file` or a `url` (not both a file and a url)",
                    a.name
                ),
                "write `text:`, embed a file with `file:` or link with `url:`",
            ));
        }
        if let Some(u) = &a.url
            && !(u.starts_with("https://") || u.starts_with("http://"))
        {
            out.push(problem(
                at,
                &format!("attachment `{}` has a url that is not http(s)", a.name),
                "use an https:// link",
            ));
        }
    }
}
