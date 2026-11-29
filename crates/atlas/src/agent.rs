//! `atlas query depends-on|used-by|impact <id>` and `atlas summary <view>`: short answers an agent reads before it
//! changes code. Both come as plain text; the query also as JSON.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::context;
use crate::export::ExportError;
use crate::load::{Doc, Workspace};
use crate::model::{Element, SourceKind};
use crate::query::{Index, Predicate};
use crate::tags::glob_match;

/// Which question a query asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// Everything the element reaches through relations, transitively.
    DependsOn,
    /// Everything that reaches the element through relations, transitively.
    UsedBy,
    /// Everything that reaches the element or its descendants, transitively, minus the subtree itself.
    Impact,
}

impl Question {
    /// The word used on the command line and in the output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DependsOn => "depends-on",
            Self::UsedBy => "used-by",
            Self::Impact => "impact",
        }
    }
}

/// The answer to one query: the asked element and the elements found, sorted by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The question asked.
    pub question: Question,
    /// The element asked about.
    pub id: String,
    /// The elements found.
    pub found: Vec<Element>,
}

/// Answer one query.
///
/// # Errors
///
/// A message naming the unknown id and some ids that exist.
pub fn query(ws: &Workspace, question: Question, id: &str) -> Result<Answer, String> {
    let index = Index::new(ws);
    if !index.all_ids().contains(id) {
        return Err(unknown_id(&index, id));
    }
    let ids: BTreeSet<&str> = match question {
        Question::DependsOn => index.eval(&Predicate::DependsOn(id.to_owned())),
        Question::UsedBy => index.used_by(id),
        Question::Impact => index.impact(id),
    };
    let mut found: Vec<Element> = ws
        .elements
        .iter()
        .filter(|e| ids.contains(e.value.id.as_str()))
        .map(|e| e.value.clone())
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Answer {
        question,
        id: id.to_owned(),
        found,
    })
}

fn unknown_id(index: &Index<'_>, id: &str) -> String {
    let known: Vec<&str> = index.all_ids().into_iter().take(12).collect();
    format!(
        "no element `{id}`; some ids that exist: {}",
        known.join(", ")
    )
}

impl Answer {
    /// One line per element: `id (kind, name)`, under a header with the count.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "{} {}: {} element(s)\n",
            self.id,
            self.question.as_str(),
            self.found.len()
        );
        for e in &self.found {
            writeln!(out, "  {} ({}, {})", e.id, e.kind.as_str(), e.name).unwrap_or_default();
        }
        out
    }

    /// `{"question", "id", "found": [{"id", "kind", "name", "tech"}]}`, ids sorted.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let found: Vec<Value> = self
            .found
            .iter()
            .map(|e| json!({"id": e.id, "kind": e.kind.as_str(), "name": e.name, "tech": e.tech}))
            .collect();
        json!({"question": self.question.as_str(), "id": self.id, "found": found})
    }
}

/// A short text for one view: title, members by kind, and the relations among them.
///
/// # Errors
///
/// [`ExportError::UnknownView`] listing the known views.
pub fn summary(ws: &Workspace, view: &str) -> Result<String, ExportError> {
    let Some(v) = ws.views.iter().find(|v| v.value.id == view) else {
        let mut known: Vec<&str> = ws.views.iter().map(|v| v.value.id.as_str()).collect();
        known.sort_unstable();
        return Err(ExportError::UnknownView {
            wanted: view.to_owned(),
            known: known.join(", "),
        });
    };
    let index = Index::new(ws);
    let members = index.view_members(&v.value.include, &v.value.exclude);
    let mut elements: Vec<&Element> = ws
        .elements
        .iter()
        .map(|e| &e.value)
        .filter(|e| members.contains(e.id.as_str()))
        .collect();
    elements.sort_by(|a, b| a.id.cmp(&b.id));
    let mut relations: Vec<_> = ws
        .relations
        .iter()
        .map(|r| &r.value)
        .filter(|r| members.contains(r.from.as_str()) && members.contains(r.to.as_str()))
        .collect();
    relations.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = format!(
        "View {} \"{}\": {} elements, {} relations\n",
        v.value.id,
        v.value.title,
        elements.len(),
        relations.len()
    );
    out.push_str("Elements:\n");
    for e in &elements {
        let tech = e
            .tech
            .as_deref()
            .map_or_else(String::new, |t| format!(", {t}"));
        let parent = e
            .parent
            .as_deref()
            .map_or_else(String::new, |p| format!(" in {p}"));
        writeln!(
            out,
            "  {} ({}{tech}): {}{parent}",
            e.id,
            e.kind.as_str(),
            e.name
        )
        .unwrap_or_default();
        if !e.paths.is_empty() {
            writeln!(out, "    paths: {}", e.paths.join(", ")).unwrap_or_default();
        }
    }
    if !relations.is_empty() {
        out.push_str("Relations:\n");
    }
    for r in relations {
        let label = r
            .label
            .as_deref()
            .map_or_else(String::new, |l| format!(": {l}"));
        let how = if r.is_async { " (async)" } else { "" };
        writeln!(out, "  {} -> {}{label}{how}", r.from, r.to).unwrap_or_default();
    }
    Ok(out)
}

/// How many relations, glossary words and links a `where` answer names before it says "+N more".
const WHERE_CAP: usize = 6;

/// How many contexts `list` names before it says "+N more".
const LIST_CAP: usize = 40;

/// The context that owns one file, with what an agent needs to know before it edits there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    /// The context id.
    pub id: String,
    /// The context name.
    pub name: String,
    /// The `paths:`/`sources:` entry that matched (the longest one).
    pub matched: String,
    /// `-> other (pattern)` for a relation the context is downstream in, `<- other` for upstream.
    pub relations: Vec<String>,
    /// The words the context owns.
    pub terms: Vec<String>,
    /// `kind:ref` of the context's links.
    pub links: Vec<String>,
}

/// The answer to `where <path>`: the path and its owner, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// The path asked, normalized (no `./`, no trailing `/`).
    pub path: String,
    /// The owning context; `None` when no context claims the path.
    pub owner: Option<Owner>,
}

/// The `paths:` entries of a context plus its folder, file and crate sources, as repo-relative patterns.
fn claims(e: &Element) -> Vec<String> {
    let sources = e.sources.iter().filter_map(|s| match s.kind {
        SourceKind::Folder | SourceKind::File => Some(s.reference.clone()),
        SourceKind::Crate if s.reference.contains('/') => Some(s.reference.clone()),
        SourceKind::Crate => Some(format!("crates/{}", s.reference)),
        _ => None,
    });
    e.paths
        .iter()
        .cloned()
        .chain(sources)
        .map(|p| normalize(&p))
        .filter(|p| !p.is_empty())
        .collect()
}

fn normalize(path: &str) -> String {
    path.trim()
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_owned()
}

/// The match length of one pattern against a path, or `None`: the pattern is the path, a folder above it, or a glob
/// (`*` is any run of characters) that matches it or a folder above it. Longer (more literal characters) is better.
fn match_len(pattern: &str, path: &str) -> Option<usize> {
    let hit = if pattern.contains('*') {
        glob_match(pattern, path) || glob_match(&format!("{pattern}/*"), path)
    } else {
        path == pattern
            || path
                .strip_prefix(pattern)
                .is_some_and(|r| r.starts_with('/'))
    };
    hit.then(|| pattern.chars().filter(|c| *c != '*').count())
}

/// The context whose longest `paths:`/`sources:` entry contains `path`, with that entry; ties go to the first id.
fn owner_of<'a>(ctxs: &[&'a Doc<Element>], path: &str) -> Option<(&'a Doc<Element>, String)> {
    let mut best: Option<(usize, &'a Doc<Element>, String)> = None;
    for c in ctxs {
        for pattern in claims(&c.value) {
            let Some(len) = match_len(&pattern, path) else {
                continue;
            };
            if best.as_ref().is_none_or(|(l, _, _)| len > *l) {
                best = Some((len, c, pattern));
            }
        }
    }
    best.map(|(_, c, p)| (c, p))
}

fn relations_of(ws: &Workspace, id: &str) -> Vec<String> {
    let mut found: Vec<(&str, String)> = ws
        .relations
        .iter()
        .map(|r| &r.value)
        .filter_map(|r| {
            let pattern = r
                .pattern
                .map_or_else(String::new, |p| format!(" ({})", p.as_str()));
            if r.from == id {
                Some((r.id.as_str(), format!("-> {}{pattern}", r.to)))
            } else if r.to == id {
                Some((r.id.as_str(), format!("<- {}{pattern}", r.from)))
            } else {
                None
            }
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, text)| text).collect()
}

/// Which context owns the repo-relative `path`: the longest match over every context's `paths:` and
/// folder/file/crate `sources:`. A path no context claims gives `owner: None`, not an error.
#[must_use]
pub fn locate(ws: &Workspace, path: &str) -> Located {
    let path = normalize(path);
    let ctxs = context::contexts(ws);
    let owner = owner_of(&ctxs, &path).map(|(c, matched)| {
        let v = &c.value;
        Owner {
            id: v.id.clone(),
            name: v.name.clone(),
            matched,
            relations: relations_of(ws, &v.id),
            terms: v.glossary.iter().map(|t| t.term.clone()).collect(),
            links: v
                .links
                .iter()
                .map(|l| format!("{}:{}", l.kind, l.reference))
                .collect(),
        }
    });
    Located { path, owner }
}

/// How many of `files` (repo-relative) a context owns, and how many there are.
#[must_use]
pub fn owned_share(ws: &Workspace, files: &[String]) -> (usize, usize) {
    let ctxs = context::contexts(ws);
    let owned = files
        .iter()
        .filter(|f| owner_of(&ctxs, &normalize(f)).is_some())
        .count();
    (owned, files.len())
}

fn capped(label: &str, items: &[String], out: &mut String) {
    if items.is_empty() {
        return;
    }
    let shown: Vec<&str> = items.iter().take(WHERE_CAP).map(String::as_str).collect();
    let more = items.len().saturating_sub(WHERE_CAP);
    let tail = if more > 0 {
        format!(", +{more} more")
    } else {
        String::new()
    };
    writeln!(out, "  {label}: {}{tail}", shown.join(", ")).unwrap_or_default();
}

impl Located {
    /// A few lines: the owner and the entry that matched, then relations, words and links (each capped).
    #[must_use]
    pub fn to_text(&self) -> String {
        let Some(o) = &self.owner else {
            return format!(
                "{}: unowned (no context lists a path or source that contains it)\n",
                self.path
            );
        };
        let mut out = format!(
            "{}: owned by {} ({}), via {}\n",
            self.path, o.id, o.name, o.matched
        );
        capped("relations", &o.relations, &mut out);
        capped("words", &o.terms, &mut out);
        capped("links", &o.links, &mut out);
        out
    }

    /// `{"path", "owner": null | {"id","name","matched","relations","terms","links"}}`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let owner = self.owner.as_ref().map(|o| {
            json!({
                "id": o.id, "name": o.name, "matched": o.matched,
                "relations": o.relations, "terms": o.terms, "links": o.links,
            })
        });
        json!({"path": self.path, "owner": owner})
    }
}

/// One line per context: `id (name): N path(s)`, under a header with the count.
#[must_use]
pub fn list(ws: &Workspace) -> String {
    let ctxs = context::contexts(ws);
    let mut out = format!("{} context(s)\n", ctxs.len());
    for c in ctxs.iter().take(LIST_CAP) {
        let v = &c.value;
        let distinct: BTreeSet<String> = claims(v).into_iter().collect();
        writeln!(out, "  {} ({}): {} path(s)", v.id, v.name, distinct.len()).unwrap_or_default();
    }
    if ctxs.len() > LIST_CAP {
        writeln!(out, "  +{} more", ctxs.len() - LIST_CAP).unwrap_or_default();
    }
    out
}
