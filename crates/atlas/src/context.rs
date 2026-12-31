//! DDD context maps: elements tagged `context` are bounded contexts, relations between them carry a `pattern`
//! (`from` is downstream, `to` upstream), each context has a `glossary`. This module checks that, finds words with two
//! meanings, and writes the tables of `docs/architecture/context-map.md` from the model (or checks the page against it).
//!
//! The page keeps its hand-written prose; the generated parts sit between `<!-- atlas:NAME begin -->` and
//! `<!-- atlas:NAME end -->` markers, `NAME` being `contexts`, `relations` or `glossary`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::load::{Code, Doc, Finding, Workspace};
use crate::model::Element;

/// `writeln!` into a `String` (which cannot fail).
macro_rules! put {
    ($out:expr, $($arg:tt)*) => {
        writeln!($out, $($arg)*).unwrap_or_default()
    };
}

/// The tag that makes an element a bounded context.
pub const CONTEXT_TAG: &str = "context";

/// Whether the element is a bounded context.
#[must_use]
pub fn is_context(e: &Element) -> bool {
    e.tags.iter().any(|t| t == CONTEXT_TAG)
}

/// The contexts of a workspace, sorted by id.
#[must_use]
pub fn contexts(ws: &Workspace) -> Vec<&Doc<Element>> {
    let mut found: Vec<&Doc<Element>> = ws
        .elements
        .iter()
        .filter(|e| is_context(&e.value))
        .collect();
    found.sort_by(|a, b| a.value.id.cmp(&b.value.id));
    found
}

/// Checks for context models: a source on every context, clean glossaries, patterns only between contexts.
pub fn validate(ws: &Workspace, out: &mut Vec<Finding>) {
    let ctx_ids: BTreeSet<&str> = ws
        .elements
        .iter()
        .filter(|e| is_context(&e.value))
        .map(|e| e.value.id.as_str())
        .collect();
    for e in &ws.elements {
        let v = &e.value;
        if is_context(v) {
            if v.sources.is_empty() {
                out.push(Finding::error(Code::ContextWithoutSource,
                    &e.file,
                    format!("context `{}` has no `sources:` entry; add the crate, folder or file it lives in", v.id),
                ));
            }
            if v.paths.is_empty() {
                out.push(Finding::warning(Code::ContextWithoutPaths,
                    &e.file,
                    format!("context `{}` has no `paths:`, so the drift check cannot see its code; list the files and folders it owns", v.id),
                ));
            }
        }
        let mut seen = BTreeSet::new();
        for t in &v.glossary {
            if t.term.trim().is_empty() || t.meaning.trim().is_empty() {
                out.push(Finding::error(
                    Code::Glossary,
                    &e.file,
                    format!(
                        "glossary of `{}` has an entry with an empty term or meaning; fill both",
                        v.id
                    ),
                ));
            }
            if !seen.insert(t.term.trim().to_lowercase()) {
                out.push(Finding::error(
                    Code::Glossary,
                    &e.file,
                    format!(
                        "glossary of `{}` lists `{}` twice; one meaning per word in a context",
                        v.id, t.term
                    ),
                ));
            }
        }
    }
    for r in &ws.relations {
        let v = &r.value;
        let between = ctx_ids.contains(v.from.as_str()) && ctx_ids.contains(v.to.as_str());
        if v.pattern.is_some() && !between {
            out.push(Finding::error(Code::PatternMisplaced,
                &r.file,
                format!("`pattern` is for a relation between two contexts, but `{}` or `{}` is not tagged `{CONTEXT_TAG}`; drop the pattern or tag the element", v.from, v.to),
            ));
        }
        if between && v.pattern.is_none() {
            out.push(Finding::warning(Code::PatternMissing,
                &r.file,
                format!("relation `{}` joins two contexts but names no `pattern`; add one (shared-kernel, customer-supplier, conformist, anticorruption-layer, open-host-service, published-language, partnership)", v.id),
            ));
        }
    }
}

/// One word that two or more contexts define with different meanings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Homonym {
    /// The word, as the first context spells it.
    pub term: String,
    /// `(context id, meaning here)`, sorted by context id.
    pub meanings: Vec<(String, String)>,
}

/// Words that appear in several contexts with different meanings, sorted by word (case-insensitive).
#[must_use]
pub fn homonyms(ws: &Workspace) -> Vec<Homonym> {
    let mut by_term: BTreeMap<String, Homonym> = BTreeMap::new();
    for c in contexts(ws) {
        for t in &c.value.glossary {
            let entry = by_term
                .entry(t.term.trim().to_lowercase())
                .or_insert_with(|| Homonym {
                    term: t.term.trim().to_owned(),
                    meanings: Vec::new(),
                });
            entry
                .meanings
                .push((c.value.id.clone(), t.meaning.trim().to_owned()));
        }
    }
    by_term
        .into_values()
        .filter(|h| {
            h.meanings.len() > 1
                && h.meanings
                    .iter()
                    .any(|(_, m)| *m != h.meanings.first().map_or_default(|f| f.1.clone()))
        })
        .collect()
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

fn name_of(ws: &Workspace, id: &str) -> String {
    ws.elements
        .iter()
        .find(|e| e.value.id == id)
        .map_or_else(|| id.to_owned(), |e| e.value.name.clone())
}

fn contexts_table(ws: &Workspace) -> String {
    let mut out = String::from(
        "| Context | Kind | Language (words it owns) | Code | Stores it owns |\n| --- | --- | --- | --- | --- |\n",
    );
    for c in contexts(ws) {
        let v = &c.value;
        let kind = ["core", "supporting", "generic"]
            .into_iter()
            .find(|k| v.tags.iter().any(|t| t == k))
            .unwrap_or("-");
        let words: Vec<&str> = v.glossary.iter().map(|t| t.term.as_str()).collect();
        let code: Vec<String> = v.paths.iter().map(|p| format!("`{p}`")).collect();
        let stores: Vec<String> = v.stores.iter().map(|p| format!("`{p}`")).collect();
        let or_none = |list: Vec<String>| {
            if list.is_empty() {
                "none".to_owned()
            } else {
                list.join(", ")
            }
        };
        put!(
            out,
            "| **{}** | {kind} | {} | {} | {} |",
            cell(&v.name),
            cell(&words.join(", ")),
            cell(&or_none(code)),
            cell(&or_none(stores)),
        );
    }
    out
}

fn relations_table(ws: &Workspace) -> String {
    let ctx: BTreeSet<&str> = contexts(ws).iter().map(|c| c.value.id.as_str()).collect();
    let mut rels: Vec<_> = ws
        .relations
        .iter()
        .map(|r| &r.value)
        .filter(|r| ctx.contains(r.from.as_str()) && ctx.contains(r.to.as_str()))
        .collect();
    rels.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = String::from(
        "| From (downstream) | To (upstream) | Pattern | What flows | Through | Smell |\n| --- | --- | --- | --- | --- | --- |\n",
    );
    for r in rels {
        let pattern = r.pattern.map_or("-", |p| p.as_str());
        put!(
            out,
            "| {} | {} | **{pattern}** | {} | {} | {} |",
            cell(&name_of(ws, &r.from)),
            cell(&name_of(ws, &r.to)),
            cell(r.label.as_deref().unwrap_or("")),
            cell(r.through.as_deref().unwrap_or("")),
            cell(r.smell.as_deref().map_or("", |s| s)),
        );
    }
    out
}

fn glossary_table(ws: &Workspace) -> String {
    let mut out = String::from("| Context | Word | Meaning here |\n| --- | --- | --- |\n");
    for c in contexts(ws) {
        for t in &c.value.glossary {
            put!(
                out,
                "| {} | {} | {} |",
                cell(&c.value.name),
                cell(&t.term),
                cell(&t.meaning)
            );
        }
    }
    let same = homonyms(ws);
    if !same.is_empty() {
        out.push_str("\nSame word, different meaning:\n\n");
        for h in same {
            let parts: Vec<String> = h
                .meanings
                .iter()
                .map(|(id, m)| format!("{}: {m}", name_of(ws, id)))
                .collect();
            put!(out, "- **{}**: {}", h.term, parts.join("; "));
        }
    }
    out
}

/// The generated blocks by marker name.
#[must_use]
pub fn blocks(ws: &Workspace) -> BTreeMap<&'static str, String> {
    BTreeMap::from([
        ("contexts", contexts_table(ws)),
        ("relations", relations_table(ws)),
        ("glossary", glossary_table(ws)),
    ])
}

fn markers(name: &str) -> (String, String) {
    (
        format!("<!-- atlas:{name} begin -->"),
        format!("<!-- atlas:{name} end -->"),
    )
}

/// Replace every generated block of `text` with the model's version; markers that are missing are an error.
///
/// # Errors
///
/// A message naming the missing marker.
pub fn write_doc(ws: &Workspace, text: &str) -> Result<String, String> {
    let mut result = text.to_owned();
    for (name, body) in blocks(ws) {
        let (begin, end) = markers(name);
        let b = result
            .find(&begin)
            .ok_or_else(|| format!("marker `{begin}` is missing; add the begin and end markers where the {name} table goes"))?;
        let e = result
            .find(&end)
            .filter(|&e| e > b)
            .ok_or_else(|| format!("marker `{end}` is missing or before its begin marker"))?;
        let (head, _) = result.split_at_checked(b).unwrap_or_default();
        let (_, tail) = result.split_at_checked(e).unwrap_or_default();
        result = format!("{head}{begin}\n\n{}\n{tail}", body.trim_end());
    }
    Ok(result)
}

/// Check that the generated blocks of `text` equal the model's.
#[must_use]
pub fn check_doc(ws: &Workspace, file: &str, text: &str) -> Vec<Finding> {
    match write_doc(ws, text) {
        Err(message) => vec![Finding::error(Code::StalePage, file, message)],
        Ok(fresh) if fresh == text => Vec::new(),
        Ok(_) => vec![Finding::error(
            Code::StalePage,
            file,
            "the generated tables differ from the model; run `evocaslab-atlas context-map <workspace> --page <file> --write` and commit the result",
        )],
    }
}

/// The glossaries and the words with two meanings as an HTML fragment, to sit beside a rendered context view.
#[must_use]
pub fn glossary_html(ws: &Workspace) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let mut out = String::from("<aside class=\"atlas-glossary\"><h2>Glossary</h2>\n");
    for h in homonyms(ws) {
        let parts: Vec<String> = h
            .meanings
            .iter()
            .map(|(id, m)| format!("{}: {}", esc(&name_of(ws, id)), esc(m)))
            .collect();
        put!(
            out,
            "<p class=\"homonym\"><strong>{}</strong> means different things: {}</p>",
            esc(&h.term),
            parts.join("; ")
        );
    }
    for c in contexts(ws) {
        if c.value.glossary.is_empty() {
            continue;
        }
        put!(out, "<h3>{}</h3>\n<dl>", esc(&c.value.name));
        for t in &c.value.glossary {
            put!(out, "<dt>{}</dt><dd>{}</dd>", esc(&t.term), esc(&t.meaning));
        }
        out.push_str("</dl>\n");
    }
    out.push_str("</aside>\n");
    out
}
