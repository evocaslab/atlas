//! Make one view's SVG safe to sit beside others in a document: ids start with a prefix, each box and frame has an
//! anchor, and a box with an inside view says so (the embedding contract in `docs/format.md`).
//!
//! It works on the markup the renderers write, where every attribute value is escaped, so the patterns here cannot
//! match a label.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::load::Workspace;

/// The prefix to use: `asked`, or the view id when it is empty.
///
/// # Errors
///
/// A message when the prefix holds a character other than ASCII letters, digits, `_`, `.` and `-` (a space would
/// split `aria-labelledby`, a quote would end the attribute).
pub fn prefix<'a>(asked: &'a str, view: &'a str) -> Result<&'a str, String> {
    let p = if asked.is_empty() { view } else { asked };
    let fine = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
    if p.chars().all(fine) {
        Ok(p)
    } else {
        Err(format!(
            "id prefix `{p}`: use ASCII letters, digits, `_`, `.` and `-`"
        ))
    }
}

/// Element id to the view that shows its inside: another view whose `include` has `parent = <id>`. The first by view
/// id wins when several do.
fn insides<'a>(ws: &'a Workspace, view: &str) -> BTreeMap<&'a str, &'a str> {
    let mut found: BTreeMap<&str, &str> = BTreeMap::new();
    for v in ws.views.iter().map(|v| &v.value).filter(|v| v.id != view) {
        for predicate in &v.include {
            let Some((key, id)) = predicate.split_once('=') else {
                continue;
            };
            if key.trim() == "parent" {
                let to = found.entry(id.trim()).or_insert(v.id.as_str());
                *to = (*to).min(v.id.as_str());
            }
        }
    }
    found
}

/// The value of `attribute` in the text of one opening tag.
fn value<'a>(tag: &'a str, attribute: &str) -> Option<&'a str> {
    let (_, rest) = tag.split_once(&format!(" {attribute}=\""))?;
    rest.split_once('"').map(|(v, _)| v)
}

/// `svg` (one view drawn as SVG) with the embedding marks under `prefix`.
#[must_use]
pub fn mark(svg: &str, ws: &Workspace, view: &str, prefix: &str) -> String {
    let insides = insides(ws, view);
    let named = svg
        .replacen("<svg ", &format!("<svg data-atlas=\"{view}\" "), 1)
        .replacen(
            "aria-labelledby=\"svg-title svg-desc\"",
            &format!("aria-labelledby=\"{prefix}-title {prefix}-desc\""),
            1,
        )
        .replacen(
            "<title id=\"svg-title\">",
            &format!("<title id=\"{prefix}-title\">"),
            1,
        )
        .replacen(
            "<desc id=\"svg-desc\">",
            &format!("<desc id=\"{prefix}-desc\">"),
            1,
        );
    let mut parts = named.split("<g class=\"");
    let mut out = parts.next().unwrap_or_default().to_owned();
    // A frame cut into rows is drawn once per row: only the first one is the anchor.
    let mut anchored: BTreeSet<&str> = BTreeSet::new();
    for part in parts {
        let tag = part.split_once('>').map_or(part, |(tag, _)| tag);
        let class = tag.split_once('"').map_or("", |(class, _)| class);
        let element = match class.split_whitespace().next() {
            Some("node" | "group") => value(tag, "data-id"),
            Some("m-node") => value(tag, "data-n"),
            _ => None,
        };
        out.push_str("<g ");
        if let Some(element) = element {
            if anchored.insert(element) {
                // Writing to a `String` cannot fail.
                write!(out, "id=\"{prefix}/{element}\" ").unwrap_or_default();
            }
            if let Some(inside) = insides.get(element) {
                write!(out, "data-atlas-view=\"{inside}\" ").unwrap_or_default();
            }
        }
        out.push_str("class=\"");
        out.push_str(part);
    }
    out
}
