//! Make one view's SVG safe to sit beside others in a document: ids start with a prefix, each box and frame has an
//! anchor, a box carries its tags and, when asked, its link, and a box with an inside view says so (the embedding
//! contract in `docs/format.md`).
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

/// `text` as the value of an attribute.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The first link of each element of the workspace with the kind `kind`, by element id.
///
/// # Errors
///
/// A message when a link is neither relative nor `http`, `https` or `mailto`: a page that holds the picture must not
/// run a script from it.
fn targets<'a>(ws: &'a Workspace, kind: &str) -> Result<BTreeMap<&'a str, &'a str>, String> {
    let mut found = BTreeMap::new();
    for element in ws.elements.iter().map(|d| &d.value) {
        let Some(link) = element.links.iter().find(|l| l.kind == kind) else {
            continue;
        };
        let target = link.reference.as_str();
        let scheme = target
            .split(['/', '?', '#'])
            .next()
            .and_then(|head| head.split_once(':'))
            .map(|(scheme, _)| scheme.to_ascii_lowercase());
        if scheme.is_some_and(|s| !matches!(s.as_str(), "http" | "https" | "mailto")) {
            return Err(format!(
                "element {}: link `{target}` is neither relative nor http, https or mailto",
                element.id
            ));
        }
        found.insert(element.id.as_str(), target);
    }
    Ok(found)
}

/// The first link of the asked kind for each element, by element id; none when the caller asked for no links.
///
/// # Errors
///
/// A message when a link is neither relative nor `http`, `https` or `mailto`, and when links are asked for a picture
/// without a prefix (`marked` is false).
pub fn asked_targets<'a>(
    ws: &'a Workspace,
    kind: Option<&str>,
    marked: bool,
) -> Result<BTreeMap<&'a str, &'a str>, String> {
    match kind {
        None => Ok(BTreeMap::new()),
        Some(_) if !marked => Err("links need an id prefix".to_owned()),
        Some(kind) => targets(ws, kind),
    }
}

/// The byte where the group that `inside` is the content of ends (its `</g>`).
fn group_end(inside: &str) -> Option<usize> {
    let mut depth = 1_usize;
    for (at, _) in inside.match_indices('<') {
        let (_, tag) = inside.split_at_checked(at)?;
        if tag.starts_with("</g>") {
            depth -= 1;
            if depth == 0 {
                return Some(at);
            }
        } else if tag.starts_with("<g ") || tag.starts_with("<g>") {
            depth += 1;
        }
    }
    None
}

/// `svg`, already marked under `prefix`, with the content of each box in `targets` inside a link. A linked box is no
/// button any more, and a picture with links is a group: the inside of an image is hidden from a screen reader.
#[must_use]
pub fn link(svg: &str, prefix: &str, targets: &BTreeMap<&str, &str>) -> String {
    let mut out = svg.to_owned();
    let mut linked = false;
    for (element, target) in targets {
        let Some((before, rest)) = out.split_once(&format!("<g id=\"{prefix}/{element}\" ")) else {
            continue;
        };
        let Some((tag, inside)) = rest.split_once('>') else {
            continue;
        };
        let Some((content, after)) = group_end(inside).and_then(|end| inside.split_at_checked(end))
        else {
            continue;
        };
        let tag = tag
            .replace(" role=\"button\"", "")
            .replace(" tabindex=\"0\"", "");
        let href = escape(target);
        out = format!(
            "{before}<g id=\"{prefix}/{element}\" {tag}><a href=\"{href}\">{content}</a>{after}"
        );
        linked = true;
    }
    if linked {
        out = out.replacen(" role=\"img\"", " role=\"group\"", 1);
    }
    out
}

/// `svg` (one view drawn as SVG) with the embedding marks under `prefix`.
#[must_use]
pub fn mark(svg: &str, ws: &Workspace, view: &str, prefix: &str) -> String {
    let insides = insides(ws, view);
    let tags: BTreeMap<&str, &[String]> = ws
        .elements
        .iter()
        .map(|d| (d.value.id.as_str(), d.value.tags.as_slice()))
        .filter(|(_, tags)| !tags.is_empty())
        .collect();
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
            if let Some(tags) = tags.get(element) {
                write!(out, "data-atlas-tags=\"{}\" ", escape(&tags.join(" "))).unwrap_or_default();
            }
        }
        out.push_str("class=\"");
        out.push_str(part);
    }
    out
}
