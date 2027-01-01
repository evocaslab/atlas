//! Structural edits of the model's YAML text as small line patches.
//!
//! The model keeps one entry per line in flow style (`  - {id: x, kind: ...}`) under `groups:`,
//! `nodes:` (sources are nodes with `kind: source`) and `edges:`. An [`Op`] inserts, removes or changes exactly such lines, so comments, order and the rest of
//! the file stay byte for byte. The caller (the edit server) still parses, loads and validates the result before it
//! writes anything; a patch that breaks the model is refused there and the file stays as it was.

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::RenderError;
use crate::model::{POS_GRID, POS_MAX};

/// One structural edit.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    /// Append an entry to `groups` or `nodes` (a source is a node with `kind: source`); `fields` holds the keys (`id` is written first).
    Add {
        /// The section.
        section: String,
        /// The entry's keys: strings, booleans, lists of strings.
        fields: Map<String, Value>,
    },
    /// Remove a division, container or box by id, with the lines (`edges:`) that name a removed box.
    Delete {
        /// The id.
        id: String,
    },
    /// Append an edge.
    Connect {
        /// Start box.
        from: String,
        /// End box.
        to: String,
        /// Line label.
        #[serde(default)]
        label: String,
    },
    /// Remove an edge.
    Disconnect {
        /// Start box.
        from: String,
        /// End box.
        to: String,
    },
    /// Put a box, source or container just before another one of the same section (the order in the file is the order
    /// on the page).
    Order {
        /// The entry to move.
        id: String,
        /// The entry it goes in front of.
        before: String,
    },
    /// Change an id and every reference to it (`id`, `sources`, `group`, `parent`, `from`, `to`).
    Rename {
        /// The current id.
        id: String,
        /// The new id: letters, digits and underscores.
        to: String,
    },
    /// Set (or, with no value, remove) one plain key of a box, source or container: `kind`, `role`, `sources`, `unknown`, `tags`, `views`, `when`, `icon`, `detail`, `label`, `color`, `export`.
    Set {
        /// The id.
        id: String,
        /// The key.
        key: String,
        /// A string, a boolean or a list of strings; none removes the key.
        #[serde(default)]
        value: Option<Value>,
    },
    /// Change one key of one document part (`parts[index]`) of a box; no value removes the key.
    PartSet {
        /// The box id.
        id: String,
        /// Position in `parts`.
        index: usize,
        /// The key (`name`, `format`, `detail`, `example`, `export`).
        key: String,
        /// A string, a boolean or a list of strings; none removes the key.
        #[serde(default)]
        value: Option<Value>,
    },
    /// Append a document part to a box; `fields` holds its keys.
    PartAdd {
        /// The box id.
        id: String,
        /// The part's keys: strings, booleans, lists of strings.
        fields: Map<String, Value>,
    },
    /// Remove `parts[index]` of a box.
    PartDelete {
        /// The box id.
        id: String,
        /// Position in `parts`.
        index: usize,
    },
    /// Change one key of an edge (`label`, `covered`); no value removes the key (`covered` back to its default).
    EdgeSet {
        /// Start box.
        from: String,
        /// End box.
        to: String,
        /// The key.
        key: String,
        /// A string or a boolean; none removes the key.
        #[serde(default)]
        value: Option<Value>,
    },
    /// Change one key of a kind's entry under `kinds:` (`shape`, `stereotype`, `line_style`, `line_width`); no value
    /// removes the key, and the entry (and `kinds:`) when nothing is left.
    KindSet {
        /// The node kind (`document`, `datum`, `program`, `operation`, `source`).
        kind: String,
        /// The key.
        key: String,
        /// A string, a boolean or a number; none removes the key.
        #[serde(default)]
        value: Option<Value>,
    },
    /// Set or clear the top-level `lang:` line (`uk` or `en`); no value removes it (back to the default).
    LangSet {
        /// `uk` or `en`; none removes the line.
        #[serde(default)]
        value: Option<String>,
    },
    /// Set the diagram's `title:` line.
    Title {
        /// The new title.
        value: String,
    },
    /// Append an attachment (`name`, `file` or `url`, `detail`, `export`) to a box, to one of its parts or, with no
    /// `id`, to the model itself.
    AttachAdd {
        /// The box id; none targets the model's own `attachments: [...]` line.
        #[serde(default)]
        id: Option<String>,
        /// Position in the box's `parts`; none targets the box.
        #[serde(default)]
        part: Option<usize>,
        /// The attachment's keys: strings and booleans.
        fields: Map<String, Value>,
    },
    /// Remove the attachments called `name` from a box, one of its parts or the model.
    AttachDelete {
        /// The box id; none targets the model.
        #[serde(default)]
        id: Option<String>,
        /// Position in the box's `parts`; none targets the box.
        #[serde(default)]
        part: Option<usize>,
        /// The attachment's `name`.
        name: String,
    },
    /// Append a glossary entry (`glossary: [{term, full, detail}]`).
    GlossaryAdd {
        /// The abbreviation, as written in labels.
        term: String,
        /// What it stands for.
        full: String,
        /// An explanation, may be empty.
        #[serde(default)]
        detail: String,
    },
    /// Replace the glossary entry of `term` (the term itself may change).
    GlossarySet {
        /// The existing term.
        term: String,
        /// The term to store.
        new_term: String,
        /// What it stands for.
        full: String,
        /// An explanation, may be empty.
        #[serde(default)]
        detail: String,
    },
    /// Remove the glossary entry of `term`.
    GlossaryDelete {
        /// The existing term.
        term: String,
    },
    /// Several edits, applied in order to the text and checked once.
    Many {
        /// The edits.
        #[serde(deserialize_with = "crate::yaml::or_empty")]
        ops: Vec<Self>,
    },
    /// Put a box or a source into a container, or out of any (`group: null`); a container goes into a parent.
    Move {
        /// The id.
        id: String,
        /// The container id, or none.
        group: Option<String>,
    },
}

fn bad(msg: impl Into<String>) -> RenderError {
    RenderError::Patch(msg.into())
}

/// A top-level `key: value` of a one-line flow mapping, as byte offsets into the line.
struct Key {
    name: String,
    /// Start of the whole `key: value` segment.
    start: usize,
    /// End of the segment (before the comma).
    end: usize,
    /// Start of the value.
    value: usize,
}

/// Split `{a: 1, b: [x, y], c: "p, q"}` into its top-level keys, respecting quotes and brackets.
/// `s[a..b]`, or an empty string when the range is not on character boundaries.
fn sl(s: &str, a: usize, b: usize) -> &str {
    s.get(a..b).unwrap_or("")
}

fn keys(line: &str) -> Option<Vec<Key>> {
    let open = line.find('{')?;
    let close = line.rfind('}')?;
    if close <= open {
        return None;
    }
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0_u32;
    let mut quote: Option<u8> = None;
    let mut seg = open + 1;
    let mut colon: Option<usize> = None;
    let mut i = open + 1;
    let finish = |seg: usize, end: usize, colon: Option<usize>, out: &mut Vec<Key>| {
        if let Some(c) = colon {
            let lead = sl(line, seg, end).len() - sl(line, seg, end).trim_start().len();
            let start = seg + lead;
            let value =
                c + 1 + sl(line, c + 1, end).len() - sl(line, c + 1, end).trim_start().len();
            out.push(Key {
                // `flatten` quotes nested keys, so a name is compared without its quotes.
                name: scalar(sl(line, start, c)),
                start,
                end: start + sl(line, start, end).trim_end().len(),
                value,
            });
        }
    };
    while i < close {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && q == b'"' {
                i += 1;
            } else if b == q {
                quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'[' | b'{' => depth += 1,
                b']' | b'}' => depth = depth.saturating_sub(1),
                b':' if depth == 0 && colon.is_none() => colon = Some(i),
                b',' if depth == 0 => {
                    finish(seg, i, colon, &mut out);
                    seg = i + 1;
                    colon = None;
                }
                _ => {}
            }
        }
        i += 1;
    }
    finish(seg, close, colon, &mut out);
    Some(out)
}

/// The text of a scalar value without quotes.
fn scalar(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && (t.starts_with('"') && t.ends_with('"') || t.starts_with('\'') && t.ends_with('\''))
    {
        serde_json::from_str::<String>(t).unwrap_or_else(|_| sl(t, 1, t.len() - 1).to_owned())
    } else {
        t.to_owned()
    }
}

/// The value of a key on an entry line.
fn get(line: &str, key: &str) -> Option<String> {
    let ks = keys(line)?;
    let k = ks.iter().find(|k| k.name == key)?;
    Some(scalar(sl(line, k.value, k.end)))
}

/// A YAML double-quoted scalar (JSON escapes are valid YAML).
fn quote(s: &str) -> String {
    Value::String(s.to_owned()).to_string()
}

fn value_text(v: &Value) -> Result<String, RenderError> {
    match v {
        Value::String(s) => Ok(quote(s)),
        Value::Bool(b) => Ok(b.to_string()),
        Value::Number(n) if n.is_u64() => Ok(n.to_string()),
        Value::Array(a) => {
            let items: Result<Vec<String>, RenderError> = a.iter().map(value_text).collect();
            Ok(format!("[{}]", items?.join(", ")))
        }
        _ => Err(bad("a field must be a string, a boolean or a list")),
    }
}

/// The flow map of a manual offset, `{dx: N, dy: N}`; `None` for null or a zero offset (the key goes away).
/// Each value must be an integer on the grid and within reach ([`POS_GRID`], [`POS_MAX`]).
fn pos_text(v: &Value) -> Result<Option<String>, RenderError> {
    if v.is_null() {
        return Ok(None);
    }
    let map = v
        .as_object()
        .ok_or_else(|| bad("`pos` must be `{dx: N, dy: N}`"))?;
    if let Some(k) = map.keys().find(|k| *k != "dx" && *k != "dy") {
        return Err(bad(format!("`pos` has no key `{k}`; use dx and dy")));
    }
    let part = |k: &str| -> Result<i32, RenderError> {
        let Some(x) = map.get(k) else { return Ok(0) };
        x.as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .filter(|n| n % POS_GRID == 0 && n.abs() <= POS_MAX)
            .ok_or_else(|| {
                bad(format!(
                    "`pos.{k}` must be a multiple of {POS_GRID} between -{POS_MAX} and {POS_MAX}"
                ))
            })
    };
    let (dx, dy) = (part("dx")?, part("dy")?);
    Ok((dx != 0 || dy != 0).then(|| format!("{{dx: {dx}, dy: {dy}}}")))
}

/// Keys `Set` and `PartSet` may write: plain values only, never ids, edges or the part list.
const SET_KEYS: [&str; 14] = [
    "kind",
    "role",
    "sources",
    "unknown",
    "tags",
    "views",
    "when",
    "icon",
    "detail",
    "label",
    "color",
    "export",
    "example",
    "example_file",
];
const EDGE_KEYS: [&str; 5] = ["label", "covered", "style", "width", "arrow"];
const KIND_KEYS: [&str; 4] = ["shape", "stereotype", "line_style", "line_width"];
const ATTACH_KEYS: [&str; 5] = ["name", "file", "url", "detail", "text"];
const PART_KEYS: [&str; 6] = ["name", "format", "detail", "example", "export", "images"];

fn allowed(keys: &[&str], key: &str) -> Result<(), RenderError> {
    if keys.contains(&key) {
        Ok(())
    } else {
        Err(bad(format!("`{key}` cannot be edited here")))
    }
}

/// The `{...}` items of a one-line `parts: [...]` value, and where the value sits in the line.
fn part_items(line: &str) -> Option<(usize, usize, Vec<String>)> {
    list_items(line, "parts")
}

/// The items of a one-line `key: [...]` value, and where the value sits in the line.
fn list_items(line: &str, key: &str) -> Option<(usize, usize, Vec<String>)> {
    let ks = keys(line)?;
    let k = ks.iter().find(|k| k.name == key)?;
    let raw = sl(line, k.value, k.end);
    let inner = raw.strip_prefix('[')?.strip_suffix(']')?;
    let (mut items, mut depth, mut quote, mut cur) =
        (Vec::new(), 0_u32, None::<char>, String::new());
    let mut esc = false;
    for c in inner.chars() {
        if let Some(q) = quote {
            cur.push(c);
            if esc {
                esc = false;
            } else if c == '\\' && q == '"' {
                esc = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                items.push(cur.trim().to_owned());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        items.push(cur.trim().to_owned());
    }
    Some((k.value, k.end, items))
}

fn with_parts(line: &str, items: &[String]) -> Result<String, RenderError> {
    if items.is_empty() {
        return set_key(line, "parts", None);
    }
    set_key(line, "parts", Some(&format!("[{}]", items.join(", "))))
}

fn set_value(line: &str, key: &str, value: Option<&Value>) -> Result<String, RenderError> {
    let text = value.filter(|v| !v.is_null()).map(value_text).transpose()?;
    set_key(line, key, text.as_deref())
}

/// Lines of the text and the range of a top-level section's entry lines.
struct Section {
    /// Index of the `name:` header line.
    header: usize,
    /// Indices of one-line entries (`  - ...`).
    entries: Vec<usize>,
}

/// Whether the line is the next top-level key. A list may be written at column 0, so its items are not.
fn ends_section(line: &str) -> bool {
    line.starts_with(|c: char| !c.is_whitespace() && c != '#')
        && !(line == "-" || line.starts_with("- "))
}

fn section(lines: &[String], name: &str) -> Option<Section> {
    let header = lines
        .iter()
        .position(|l| l.trim_end() == format!("{name}:"))?;
    let mut entries = Vec::new();
    for (i, l) in lines.iter().enumerate().skip(header + 1) {
        if ends_section(l) {
            break;
        }
        if l.trim_start().starts_with("- ") {
            entries.push(i);
        }
    }
    Some(Section { header, entries })
}

fn find_entry(lines: &[String], id: &str) -> Option<(&'static str, usize)> {
    for name in ["nodes", "groups"] {
        if let Some(s) = section(lines, name) {
            for i in s.entries {
                if get(&lines[i], "id").as_deref() == Some(id) {
                    let source =
                        name == "nodes" && get(&lines[i], "kind").as_deref() == Some("source");
                    return Some((if source { "divisions" } else { name }, i));
                }
            }
        }
    }
    None
}

fn append(lines: &mut Vec<String>, name: &str, entry: String) {
    let empty = |l: &String| {
        l.strip_prefix(name)
            .and_then(|r| r.strip_prefix(':'))
            .is_some_and(|r| r.split('#').next().unwrap_or_default().trim() == "[]")
    };
    if let Some(s) = section(lines, name) {
        // The last entry may go on over several lines: the new one goes after all of the section's lines.
        let indent = |l: &str| l.len() - l.trim_start().len();
        let dash = s.entries.first().map_or(0, |&i| indent(&lines[i]));
        let mut at = s.entries.last().map_or(s.header, |l| *l) + 1;
        while at < lines.len() && !ends_section(&lines[at]) {
            at += 1;
        }
        while at > s.header + 1 && {
            let l = &lines[at - 1];
            l.trim().is_empty() || l.trim_start().starts_with('#') && indent(l) <= dash
        } {
            at -= 1;
        }
        // The new entry is written as the others are: one list cannot mix two indents.
        let entry = match s.entries.first() {
            Some(_) => format!("{}{}", " ".repeat(dash), entry.trim_start()),
            None => entry,
        };
        lines.insert(at, entry);
    } else if let Some(i) = lines.iter().position(empty) {
        lines[i] = format!("{name}:");
        lines.insert(i + 1, entry);
    } else {
        lines.push(format!("{name}:"));
        lines.push(entry);
    }
}

fn set_key(line: &str, key: &str, value: Option<&str>) -> Result<String, RenderError> {
    let ks = keys(line).ok_or_else(|| bad("the entry is not a one-line `{...}` mapping"))?;
    let found = ks.iter().position(|k| k.name == key);
    match (found, value) {
        (Some(i), Some(v)) => Ok(format!(
            "{}{v}{}",
            sl(line, 0, ks[i].value),
            sl(line, ks[i].end, line.len())
        )),
        (Some(i), None) => {
            // Drop the segment with one neighbouring comma.
            let (from, to) = if i + 1 < ks.len() {
                (ks[i].start, ks[i + 1].start)
            } else if i > 0 {
                (ks[i - 1].end, ks[i].end)
            } else {
                (ks[i].start, ks[i].end)
            };
            Ok(format!("{}{}", sl(line, 0, from), sl(line, to, line.len())))
        }
        (None, Some(v)) => {
            let close = line.rfind('}').ok_or_else(|| bad("the entry has no `}`"))?;
            let head = sl(line, 0, close).trim_end();
            let sep = if head.ends_with('{') { "" } else { ", " };
            Ok(format!(
                "{head}{sep}{key}: {v}{}",
                sl(line, close, line.len())
            ))
        }
        (None, None) => Ok(line.to_owned()),
    }
}

/// Replace the id in the reference keys of one entry line.
fn rename_in(line: &str, old: &str, new: &str) -> Result<String, RenderError> {
    let mut out = line.to_owned();
    for key in [
        "id",
        "group",
        "parent",
        "from",
        "to",
        "from_frame",
        "to_frame",
        "sources",
    ] {
        let Some(ks) = keys(&out) else { return Ok(out) };
        let Some(k) = ks.iter().find(|k| k.name == key) else {
            continue;
        };
        let raw = sl(&out, k.value, k.end).trim().to_owned();
        let replaced = if key == "sources" {
            let inner = raw.trim_start_matches('[').trim_end_matches(']');
            let items: Vec<String> = inner
                .split(',')
                .map(scalar)
                .filter(|x| !x.is_empty())
                .collect();
            if !items.iter().any(|x| x == old) {
                continue;
            }
            let items: Vec<String> = items
                .iter()
                .map(|x| quote(if x == old { new } else { x }))
                .collect();
            format!("[{}]", items.join(", "))
        } else if scalar(&raw) == old {
            quote(new)
        } else {
            continue;
        };
        out = set_key(&out, key, Some(&replaced))?;
    }
    Ok(out)
}

/// What a deleted entry leaves behind: a deleted container hands its boxes, sources, inner containers and edge frames
/// to its own parent; a deleted source leaves the `sources:` of every box (a collector left with none becomes `unknown: true`).
fn tidy_after_delete(
    lines: &mut [String],
    name: &str,
    id: &str,
    parent: Option<&str>,
) -> Result<(), RenderError> {
    let sections: &[&str] = match name {
        "groups" => &["groups", "nodes", "edges"],
        "divisions" => &["nodes"],
        _ => &[],
    };
    for sec in sections {
        let Some(s) = section(lines, sec) else {
            continue;
        };
        for i in s.entries {
            let keys: &[&str] = match *sec {
                "groups" => &["parent"],
                "edges" => &["from_frame", "to_frame"],
                _ => &["group"],
            };
            for key in keys {
                if name == "groups" && get(&lines[i], key).as_deref() == Some(id) {
                    let to = parent.map(quote);
                    lines[i] = set_key(&lines[i], key, to.as_deref())?;
                }
            }
            if name == "divisions" {
                lines[i] = drop_source(&lines[i], id)?;
            }
        }
    }
    Ok(())
}

fn drop_source(line: &str, id: &str) -> Result<String, RenderError> {
    let Some(raw) = get_raw(line, "sources") else {
        return Ok(line.to_owned());
    };
    let items: Vec<String> = raw
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(scalar)
        .filter(|x| !x.is_empty())
        .collect();
    if !items.iter().any(|x| x == id) {
        return Ok(line.to_owned());
    }
    let left: Vec<String> = items
        .iter()
        .filter(|x| *x != id)
        .map(|x| quote(x))
        .collect();
    let out = set_key(line, "sources", Some(&format!("[{}]", left.join(", "))))?;
    // Only a collector has sources, and `collector` is the role a box has when it names none.
    let collector = get(line, "role").is_none_or(|r| r == "collector");
    if left.is_empty() && collector && get(line, "unknown").as_deref() != Some("true") {
        return set_key(&out, "unknown", Some("true"));
    }
    Ok(out)
}

fn get_raw(line: &str, key: &str) -> Option<String> {
    let ks = keys(line)?;
    let k = ks.iter().find(|k| k.name == key)?;
    Some(sl(line, k.value, k.end).trim().to_owned())
}

/// Apply one edit to the YAML text and return the new text.
///
/// # Errors
///
/// [`RenderError::Patch`] when the target is missing, ambiguous or not a one-line entry. The result is not
/// validated here; the caller parses and validates it before it writes.
pub fn apply(text: &str, op: &Op) -> Result<String, RenderError> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    flatten_for(&mut lines, op)?;
    match op {
        Op::Add {
            section: name,
            fields,
        } => {
            if !["groups", "nodes"].contains(&name.as_str()) {
                return Err(bad(format!("cannot add to `{name}`")));
            }
            let id = fields
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("`id` is required"))?;
            if find_entry(&lines, id).is_some() {
                return Err(bad(format!("`{id}` already exists")));
            }
            let mut parts = vec![format!("id: {}", quote(id))];
            for (k, v) in fields.iter().filter(|(k, _)| *k != "id") {
                if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    return Err(bad(format!("bad key `{k}`")));
                }
                parts.push(format!("{k}: {}", value_text(v)?));
            }
            append(&mut lines, name, format!("  - {{{}}}", parts.join(", ")));
        }
        Op::Delete { id } => {
            let (name, i) =
                find_entry(&lines, id).ok_or_else(|| bad(format!("`{id}` not found")))?;
            let parent = get(&lines[i], "parent");
            lines.remove(i);
            tidy_after_delete(&mut lines, name, id, parent.as_deref())?;
            let edges = section(&lines, "edges").filter(|_| name == "nodes");
            if let Some(s) = edges {
                let names_it = |l: &String| {
                    get(l, "from").as_deref() == Some(id) || get(l, "to").as_deref() == Some(id)
                };
                lines = lines
                    .into_iter()
                    .enumerate()
                    .filter(|(i, l)| !(s.entries.contains(i) && names_it(l)))
                    .map(|(_, l)| l)
                    .collect();
            }
        }
        Op::Connect { from, to, label } => {
            let tail = if label.is_empty() {
                String::new()
            } else {
                format!(", label: {}", quote(label))
            };
            let entry = format!("  - {{from: {}, to: {}{tail}}}", quote(from), quote(to));
            append(&mut lines, "edges", entry);
        }
        Op::Disconnect { from, to } => {
            let s = section(&lines, "edges").ok_or_else(|| bad("no edges"))?;
            let i = s
                .entries
                .into_iter()
                .find(|&e| {
                    get(&lines[e], "from").as_deref() == Some(from)
                        && get(&lines[e], "to").as_deref() == Some(to)
                })
                .ok_or_else(|| bad(format!("no edge {from} → {to}")))?;
            lines.remove(i);
        }
        Op::Rename { id, to } => rename_all(&mut lines, id, to)?,
        Op::GlossaryAdd { .. } | Op::GlossarySet { .. } | Op::GlossaryDelete { .. } => {
            glossary_op(&mut lines, op)?;
        }
        Op::Many { .. }
        | Op::EdgeSet { .. }
        | Op::KindSet { .. }
        | Op::LangSet { .. }
        | Op::Title { .. }
        | Op::AttachAdd { .. }
        | Op::AttachDelete { .. }
        | Op::Set { .. }
        | Op::PartSet { .. }
        | Op::PartAdd { .. }
        | Op::PartDelete { .. } => {
            part_op(&mut lines, op)?;
        }
        Op::Order { id, before } => order(&mut lines, id, before)?,
        Op::Move { id, group } => {
            let (name, i) =
                find_entry(&lines, id).ok_or_else(|| bad(format!("`{id}` not found")))?;
            let key = if name == "groups" { "parent" } else { "group" };
            let value = group.as_deref().map(quote);
            lines[i] = set_key(&lines[i], key, value.as_deref())?;
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

/// Flatten the multi-line entries the edit needs (see [`flatten`]).
fn flatten_for(lines: &mut Vec<String>, op: &Op) -> Result<(), RenderError> {
    let mut wanted = Vec::new();
    op_names(op, &mut wanted);
    // A delete or rename also changes the entries that mention the id; the other edits only the entry they name.
    let references = matches!(op, Op::Delete { .. } | Op::Rename { .. });
    let sections: &[&str] = match op {
        Op::Disconnect { .. } | Op::EdgeSet { .. } => &["edges"],
        Op::GlossaryAdd { .. } | Op::GlossarySet { .. } | Op::GlossaryDelete { .. } => {
            &["glossary"]
        }
        _ if references => &["groups", "nodes", "edges"],
        _ => &["groups", "nodes"],
    };
    flatten(lines, &wanted, sections, references)?;
    Ok(())
}

/// The ids and terms an edit names (a `Many` applies its edits one by one, each flattening what it needs).
fn op_names(op: &Op, out: &mut Vec<String>) {
    match op {
        Op::Delete { id }
        | Op::Rename { id, .. }
        | Op::Set { id, .. }
        | Op::PartSet { id, .. }
        | Op::PartAdd { id, .. }
        | Op::PartDelete { id, .. }
        | Op::Move { id, .. } => out.push(id.clone()),
        Op::Order { id, before } => out.extend([id.clone(), before.clone()]),
        Op::Disconnect { from, to } | Op::EdgeSet { from, to, .. } => {
            out.extend([from.clone(), to.clone()]);
        }
        Op::AttachAdd { id, .. } | Op::AttachDelete { id, .. } => out.extend(id.clone()),
        Op::GlossaryAdd { term, .. }
        | Op::GlossarySet { term, .. }
        | Op::GlossaryDelete { term } => out.push(term.clone()),
        Op::Add { .. }
        | Op::Connect { .. }
        | Op::Title { .. }
        | Op::KindSet { .. }
        | Op::LangSet { .. }
        | Op::Many { .. } => {}
    }
}

/// Whether the entry is the one an edit names: its `id` or `term`, or an edge with both ends named.
fn is_named(section: &str, map: &Map<String, Value>, names: &[String]) -> bool {
    let has = |k: &str| {
        map.get(k)
            .and_then(Value::as_str)
            .is_some_and(|s| names.iter().any(|n| n == s))
    };
    match section {
        "edges" => has("from") && has("to"),
        "glossary" => has("term"),
        _ => has("id"),
    }
}

/// Whether any string anywhere in the value is one of `names`.
fn names_any(v: &Value, names: &[String]) -> bool {
    match v {
        Value::String(s) => names.contains(s),
        Value::Array(a) => a.iter().any(|x| names_any(x, names)),
        Value::Object(m) => m.values().any(|x| names_any(x, names)),
        _ => false,
    }
}

/// A value as a YAML flow node: any depth, strings quoted (multi-line text becomes an escaped one-line string).
fn flow(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(flow).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, x)| format!("{}: {}", quote(k), flow(x)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.to_string(),
    }
}

/// Number of leading spaces.
fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Rewrite the entries that an edit names and that span several lines (a block mapping, a flow mapping over several
/// lines, `|` and `>` text) as one-line flow entries, so the line patches below can find and change them. Other
/// entries stay byte for byte. An entry with a comment line inside is refused: it would be lost.
fn flatten(
    lines: &mut Vec<String>,
    names: &[String],
    sections: &[&str],
    references: bool,
) -> Result<(), RenderError> {
    if names.is_empty() {
        return Ok(());
    }
    for &name in sections {
        let Some(header) = lines
            .iter()
            .position(|l| l.trim_end() == format!("{name}:"))
        else {
            continue;
        };
        let mut at = header + 1;
        let mut entry_indent = None;
        while at < lines.len() {
            let line = &lines[at];
            if ends_section(line) {
                break;
            }
            let dash = line.trim_start().starts_with("- ");
            if !dash || entry_indent.is_some_and(|n| indent_of(line) != n) {
                at += 1;
                continue;
            }
            let indent = *entry_indent.get_or_insert_with(|| indent_of(line));
            let mut end = at + 1;
            while end < lines.len()
                && (lines[end].trim().is_empty()
                    || lines[end].trim_start().starts_with('#')
                    || indent_of(&lines[end]) > indent)
            {
                end += 1;
            }
            while end > at + 1
                && (lines[end - 1].trim().is_empty()
                    || lines[end - 1].trim_start().starts_with('#'))
            {
                end -= 1;
            }
            if end > at + 1 {
                let block = lines[at..end].join("\n");
                let parsed: Result<Vec<Value>, _> = crate::yaml::from_str_strict(&block);
                if let Ok(items) = parsed
                    && let [value @ Value::Object(map)] = items.as_slice()
                    && (is_named(name, map, names) || references && names_any(value, names))
                {
                    if lines[at + 1..end]
                        .iter()
                        .any(|l| l.trim_start().starts_with('#'))
                    {
                        return Err(bad(format!(
                            "an entry of `{name}` written over several lines has a comment inside; \
                             write it on one line first"
                        )));
                    }
                    // Keys in the order they were written (top-level keys of a block mapping), else as parsed.
                    let key_indent = indent + 2;
                    let written: Vec<&str> = lines[at..end]
                        .iter()
                        .enumerate()
                        .filter_map(|(n, l)| {
                            let t = if n == 0 {
                                l.trim_start().strip_prefix("- ")?
                            } else {
                                l
                            };
                            if n > 0 && indent_of(l) != key_indent {
                                return None;
                            }
                            let k = t.trim_start().split_once(':')?.0;
                            map.contains_key(k).then_some(k)
                        })
                        .collect();
                    let mut ordered: Vec<(&String, &Value)> = Vec::new();
                    for k in &written {
                        if let Some((key, v)) = map.get_key_value(*k) {
                            ordered.push((key, v));
                        }
                    }
                    for (k, v) in map {
                        if !written.contains(&k.as_str()) {
                            ordered.push((k, v));
                        }
                    }
                    let body: Vec<String> = ordered
                        .into_iter()
                        .map(|(k, v)| format!("{k}: {}", flow(v)))
                        .collect();
                    let new = format!("{}- {{{}}}", " ".repeat(indent), body.join(", "));
                    lines.splice(at..end, [new]);
                    end = at + 1;
                }
            }
            at = end;
        }
    }
    Ok(())
}

/// Put the entry `id` just before the entry `before` of the same section.
fn order(lines: &mut Vec<String>, id: &str, before: &str) -> Result<(), RenderError> {
    let (name, i) = find_entry(lines, id).ok_or_else(|| bad(format!("`{id}` not found")))?;
    let (other, j) =
        find_entry(lines, before).ok_or_else(|| bad(format!("`{before}` not found")))?;
    if name != other {
        return Err(bad(format!(
            "`{id}` and `{before}` are in different sections"
        )));
    }
    if i != j {
        let line = lines.remove(i);
        lines.insert(if i < j { j - 1 } else { j }, line);
    }
    Ok(())
}

/// Add, replace or remove one glossary entry line.
fn glossary_op(lines: &mut Vec<String>, op: &Op) -> Result<(), RenderError> {
    match op {
        Op::GlossaryAdd { term, full, detail } => {
            if find_term(lines, term).is_some() {
                return Err(bad(format!("`{term}` is already in the glossary")));
            }
            append(lines, "glossary", glossary_line(term, full, detail)?);
        }
        Op::GlossarySet {
            term,
            new_term,
            full,
            detail,
        } => {
            let i = find_term(lines, term)
                .ok_or_else(|| bad(format!("`{term}` is not in the glossary")))?;
            if new_term != term && find_term(lines, new_term).is_some() {
                return Err(bad(format!("`{new_term}` is already in the glossary")));
            }
            let entry = glossary_line(new_term, full, detail)?;
            lines[i] = format!("{}{}", " ".repeat(indent_of(&lines[i])), entry.trim_start());
        }
        Op::GlossaryDelete { term } => {
            let i = find_term(lines, term)
                .ok_or_else(|| bad(format!("`{term}` is not in the glossary")))?;
            lines.remove(i);
        }
        _ => {}
    }
    Ok(())
}

/// Index of the glossary line of a term.
fn find_term(lines: &[String], term: &str) -> Option<usize> {
    section(lines, "glossary")?
        .entries
        .into_iter()
        .find(|&i| get(&lines[i], "term").as_deref() == Some(term))
}

/// One glossary entry line; a term and its meaning are required.
fn glossary_line(term: &str, full: &str, detail: &str) -> Result<String, RenderError> {
    if term.trim().is_empty() || full.trim().is_empty() {
        return Err(bad("a glossary entry needs a term and what it stands for"));
    }
    let tail = if detail.is_empty() {
        String::new()
    } else {
        format!(", detail: {}", quote(detail))
    };
    Ok(format!(
        "  - {{term: {}, full: {}{tail}}}",
        quote(term),
        quote(full)
    ))
}

/// Change an id and every reference to it.
fn rename_all(lines: &mut [String], id: &str, to: &str) -> Result<(), RenderError> {
    if to.is_empty() || !to.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(bad("the new id must be letters, digits and underscores"));
    }
    find_entry(lines, id).ok_or_else(|| bad(format!("`{id}` not found")))?;
    if find_entry(lines, to).is_some() {
        return Err(bad(format!("`{to}` already exists")));
    }
    for name in ["groups", "nodes", "edges"] {
        let Some(sec) = section(lines, name) else {
            continue;
        };
        for i in sec.entries {
            lines[i] = rename_in(&lines[i], id, to)?;
        }
    }
    Ok(())
}

/// Plain-key and part edits of one entry line.
fn part_op(lines: &mut Vec<String>, op: &Op) -> Result<(), RenderError> {
    match op {
        Op::Many { ops } => {
            let mut text = lines.join("\n");
            text.push('\n');
            for o in ops {
                text = apply(&text, o)?;
            }
            *lines = text.lines().map(str::to_owned).collect();
        }
        Op::Set { id, key, value } => {
            let (bucket, i) =
                find_entry(lines, id).ok_or_else(|| bad(format!("`{id}` not found")))?;
            if key == "pos" {
                if bucket == "groups" {
                    return Err(bad(format!("container `{id}` cannot be moved by hand")));
                }
                let text = value.as_ref().map(pos_text).transpose()?.flatten();
                lines[i] = set_key(&lines[i], key, text.as_deref())?;
                return Ok(());
            }
            allowed(&SET_KEYS, key)?;
            // An `example_file` would win over the new text at load: the edit turns the file text into an inline one.
            let base = if key == "example" {
                set_value(&lines[i], "example_file", None)?
            } else {
                lines[i].clone()
            };
            lines[i] = set_value(&base, key, value.as_ref())?;
        }
        Op::PartSet {
            id,
            index,
            key,
            value,
        } => {
            allowed(&PART_KEYS, key)?;
            let (_, i) = find_entry(lines, id).ok_or_else(|| bad(format!("`{id}` not found")))?;
            let (_, _, mut items) = part_items(&lines[i])
                .ok_or_else(|| bad("the box has no one-line `parts: [...]`"))?;
            let item = items
                .get(*index)
                .ok_or_else(|| bad(format!("no part {index}")))?;
            let base = if key == "example" {
                set_value(item, "example_file", None)?
            } else {
                item.clone()
            };
            items[*index] = set_value(&base, key, value.as_ref())?;
            lines[i] = with_parts(&lines[i], &items)?;
        }
        Op::PartAdd { id, fields } => {
            let (_, i) = find_entry(lines, id).ok_or_else(|| bad(format!("`{id}` not found")))?;
            let mut pairs = Vec::new();
            if let Some(k) = fields.keys().find(|k| !PART_KEYS.contains(&k.as_str())) {
                return Err(bad(format!("`{k}` cannot be edited here")));
            }
            for k in PART_KEYS {
                if let Some(v) = fields.get(k) {
                    pairs.push(format!("{k}: {}", value_text(v)?));
                }
            }
            let mut items = part_items(&lines[i]).map_or_else(Vec::new, |p| p.2);
            items.push(format!("{{{}}}", pairs.join(", ")));
            lines[i] = with_parts(&lines[i], &items)?;
        }
        Op::PartDelete { id, index } => {
            let (_, i) = find_entry(lines, id).ok_or_else(|| bad(format!("`{id}` not found")))?;
            let (_, _, mut items) = part_items(&lines[i])
                .ok_or_else(|| bad("the box has no one-line `parts: [...]`"))?;
            if *index >= items.len() {
                return Err(bad(format!("no part {index}")));
            }
            items.remove(*index);
            lines[i] = with_parts(&lines[i], &items)?;
        }
        _ => misc_op(lines, op)?,
    }
    Ok(())
}

/// Edge, title and attachment edits.
fn misc_op(lines: &mut Vec<String>, op: &Op) -> Result<(), RenderError> {
    match op {
        Op::EdgeSet {
            from,
            to,
            key,
            value,
        } => {
            allowed(&EDGE_KEYS, key)?;
            let s = section(lines, "edges").ok_or_else(|| bad("no edges"))?;
            let i = s
                .entries
                .into_iter()
                .find(|&e| {
                    get(&lines[e], "from").as_deref() == Some(from)
                        && get(&lines[e], "to").as_deref() == Some(to)
                })
                .ok_or_else(|| bad(format!("no edge {from} → {to}")))?;
            lines[i] = set_value(&lines[i], key, value.as_ref())?;
        }
        Op::KindSet { kind, key, value } => kind_set(lines, kind, key, value.as_ref())?,
        Op::LangSet { value } => lang_set(lines, value.as_deref())?,
        Op::Title { value } => {
            let line = format!("title: {}", quote(value));
            match lines.iter().position(|l| l.starts_with("title:")) {
                Some(i) => lines[i] = line,
                None => lines.insert(0, line),
            }
        }
        Op::AttachAdd { id, part, fields } => {
            if let Some(k) = fields.keys().find(|k| !ATTACH_KEYS.contains(&k.as_str())) {
                return Err(bad(format!("`{k}` cannot be edited here")));
            }
            let mut pairs = Vec::new();
            for k in ATTACH_KEYS {
                if let Some(v) = fields.get(k) {
                    pairs.push(format!("{k}: {}", value_text(v)?));
                }
            }
            let item = format!("{{{}}}", pairs.join(", "));
            edit_attachments(lines, id.as_deref(), *part, |items| items.push(item))?;
        }
        Op::AttachDelete { id, part, name } => {
            edit_attachments(lines, id.as_deref(), *part, |items| {
                items.retain(|x| get(x, "name").as_deref() != Some(name));
            })?;
        }
        _ => {}
    }
    Ok(())
}

/// Set or clear the top-level `lang:` line; a new one goes right after `title:` (or first).
fn lang_set(lines: &mut Vec<String>, value: Option<&str>) -> Result<(), RenderError> {
    if let Some(v) = value
        && !["uk", "en"].contains(&v)
    {
        return Err(bad(format!("`lang` must be `uk` or `en`, not `{v}`")));
    }
    let at = lines.iter().position(|l| l.starts_with("lang:"));
    match (at, value) {
        (Some(i), Some(v)) => lines[i] = format!("lang: {v}"),
        (Some(i), None) => {
            lines.remove(i);
        }
        (None, Some(v)) => {
            let after = lines
                .iter()
                .position(|l| l.starts_with("title:"))
                .map_or(0, |i| i + 1);
            lines.insert(after, format!("lang: {v}"));
        }
        (None, None) => {}
    }
    Ok(())
}

/// Set or clear one key of `kinds: <kind>: {...}`; a new kind gets its own line, an emptied one goes away.
fn kind_set(
    lines: &mut Vec<String>,
    kind: &str,
    key: &str,
    value: Option<&Value>,
) -> Result<(), RenderError> {
    allowed(&KIND_KEYS, key)?;
    if !["source", "document", "datum", "program", "operation"].contains(&kind) {
        return Err(bad(format!("`{kind}` is not a node kind")));
    }
    let value = value.filter(|v| !v.is_null());
    let header = lines.iter().position(|l| l.trim_end() == "kinds:");
    let prefix = format!("{kind}:");
    let at = header.and_then(|h| {
        let end = lines
            .iter()
            .enumerate()
            .skip(h + 1)
            .find(|(_, l)| l.starts_with(|c: char| !c.is_whitespace() && c != '#'))
            .map_or(lines.len(), |(i, _)| i);
        (h + 1..end).find(|&i| lines[i].trim_start().starts_with(&prefix))
    });
    match (at, header, value) {
        (Some(i), _, v) => {
            if !lines[i].contains('{') {
                return Err(bad(format!(
                    "`kinds.{kind}` is not a one-line `{{...}}` mapping"
                )));
            }
            let new = set_value(&lines[i], key, v)?;
            if keys(&new).is_some_and(|k| k.is_empty()) {
                lines.remove(i);
                let h = header.unwrap_or(0);
                let empty = lines
                    .get(h + 1)
                    .is_none_or(|l| l.starts_with(|c: char| !c.is_whitespace() && c != '#'));
                if empty {
                    lines.remove(h);
                }
            } else {
                lines[i] = new;
            }
        }
        (None, Some(h), Some(v)) => {
            lines.insert(h + 1, format!("  {kind}: {{{key}: {}}}", value_text(v)?));
        }
        (None, None, Some(v)) => {
            lines.push("kinds:".to_owned());
            lines.push(format!("  {kind}: {{{key}: {}}}", value_text(v)?));
        }
        (None, _, None) => {}
    }
    Ok(())
}

/// Change the `attachments: [...]` list of a box, of one of its parts, or of the model (`id` none).
fn edit_attachments(
    lines: &mut Vec<String>,
    id: Option<&str>,
    part: Option<usize>,
    change: impl FnOnce(&mut Vec<String>),
) -> Result<(), RenderError> {
    let with =
        |line: &str, change: &mut dyn FnMut(&mut Vec<String>)| -> Result<String, RenderError> {
            let mut items = list_items(line, "attachments").map_or_else(Vec::new, |p| p.2);
            change(&mut items);
            if items.is_empty() {
                set_key(line, "attachments", None)
            } else {
                set_key(
                    line,
                    "attachments",
                    Some(&format!("[{}]", items.join(", "))),
                )
            }
        };
    let mut change = Some(change);
    let mut run = |items: &mut Vec<String>| {
        if let Some(c) = change.take() {
            c(items);
        }
    };
    let Some(id) = id else {
        // The model's own list: a top-level one-line `attachments: [...]`, wrapped in braces to reuse the entry code.
        let at = lines.iter().position(|l| l.starts_with("attachments:"));
        let line = at.map_or_else(|| "{}".to_owned(), |i| format!("{{{}}}", lines[i]));
        if at.is_some() && list_items(&line, "attachments").is_none() {
            return Err(bad("the model's `attachments:` is not a one-line list"));
        }
        let new = with(&line, &mut run)?;
        let inner = new
            .strip_prefix('{')
            .and_then(|x| x.strip_suffix('}'))
            .ok_or_else(|| bad("the model's `attachments:` is not a one-line list"))?
            .trim()
            .to_owned();
        match (at, inner.is_empty()) {
            (Some(i), true) => {
                lines.remove(i);
            }
            (Some(i), false) => lines[i] = inner,
            (None, false) => lines.push(inner),
            (None, true) => {}
        }
        return Ok(());
    };
    let (_, i) = find_entry(lines, id).ok_or_else(|| bad(format!("`{id}` not found")))?;
    match part {
        None => lines[i] = with(&lines[i], &mut run)?,
        Some(n) => {
            let (_, _, mut items) = part_items(&lines[i])
                .ok_or_else(|| bad("the box has no one-line `parts: [...]`"))?;
            let item = items.get(n).ok_or_else(|| bad(format!("no part {n}")))?;
            items[n] = with(item, &mut run)?;
            lines[i] = with_parts(&lines[i], &items)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Lang;

    const Y: &str = concat!(
        "# keep me\ntitle: \"T\"\n",
        "groups:\n  - {id: g, label: \"G\"}\n",
        "nodes:\n  # comment\n",
        "  - {id: a, kind: source, label: \"A, b\", color: \"#112233\"}\n",
        "  - {id: n1, kind: document, role: collector, label: \"One: 1\", sources: [a], group: g}\n",
        "  - {id: n2, kind: program, role: output, label: \"Two\"}\n",
        "edges:\n  - {from: n1, to: n2, label: \"x\"}\n",
    );

    #[test]
    fn add_goes_after_a_multi_line_last_entry() {
        let y = "title: \"T\"\nnodes:\n  - id: n1\n    kind: program\n    label: Two\n# tail\nedges: []\n";
        let add = op(
            r#"{"op":"add","section":"nodes","fields":{"id":"n2","kind":"program","label":"N"}}"#,
        );
        let out = apply(y, &add).unwrap();
        assert!(
            out.contains("    label: Two\n  - {id: \"n2\"")
                || out.contains("    label: Two\n  - {id: n2"),
            "{out}"
        );
        assert!(out.contains("\n# tail\nedges: []"), "{out}");
    }

    #[test]
    fn append_fills_an_inline_empty_section() {
        let mut lines = vec!["edges: []  # none yet".to_owned(), "title: x".to_owned()];
        append(&mut lines, "edges", "  - {from: a, to: b}".to_owned());
        assert_eq!(lines, ["edges:", "  - {from: a, to: b}", "title: x"]);
    }

    #[test]
    fn a_block_list_of_model_attachments_is_refused_not_overwritten() {
        let y = "title: \"T\"\nattachments:\n  - name: f\n    url: https://x.test\n";
        for j in [
            r#"{"op":"attach_add","fields":{"name":"g","url":"https://y.test"}}"#,
            r#"{"op":"attach_delete","name":"f"}"#,
        ] {
            let err = apply(y, &op(j)).unwrap_err().to_string();
            assert!(err.contains("not a one-line list"), "{err}");
        }
    }

    #[test]
    fn kind_set_sets_changes_and_clears_keys_and_tidies_up() {
        let parse = |t: &str| crate::model::Model::parse(t).unwrap();
        let set = |t: &str, j: &str| apply(t, &op(j)).unwrap();
        let one = set(
            Y,
            r#"{"op":"kind_set","kind":"document","key":"shape","value":"note"}"#,
        );
        assert!(
            one.ends_with("kinds:\n  document: {shape: \"note\"}\n"),
            "{one}"
        );
        let two = set(
            &one,
            r#"{"op":"kind_set","kind":"document","key":"stereotype","value":true}"#,
        );
        let three = set(
            &two,
            r#"{"op":"kind_set","kind":"document","key":"shape","value":"database"}"#,
        );
        assert!(
            parse(&three).kinds.len() == 1 && three.contains("shape: \"database\""),
            "{three}"
        );
        let four = set(
            &three,
            r#"{"op":"kind_set","kind":"datum","key":"line_width","value":3}"#,
        );
        assert_eq!(parse(&four).kinds.len(), 2, "{four}");
        let five = set(
            &four,
            r#"{"op":"kind_set","kind":"datum","key":"line_width"}"#,
        );
        assert!(!five.contains("datum:"), "{five}");
        let last = set(
            &five,
            r#"{"op":"kind_set","kind":"document","key":"shape"}"#,
        );
        let last = set(
            &last,
            r#"{"op":"kind_set","kind":"document","key":"stereotype"}"#,
        );
        assert_eq!(last, Y, "an emptied kinds: block goes away");
        let bad_key = op(r#"{"op":"kind_set","kind":"document","key":"color","value":"x"}"#);
        apply(Y, &bad_key).unwrap_err();
        let bad_kind = op(r#"{"op":"kind_set","kind":"thing","key":"shape","value":"note"}"#);
        apply(Y, &bad_kind).unwrap_err();
    }

    #[test]
    fn lang_set_round_trips_and_clears_byte_identical() {
        let en = apply(Y, &op(r#"{"op":"lang_set","value":"en"}"#)).unwrap();
        assert!(
            en.starts_with("# keep me\ntitle: \"T\"\nlang: en\n"),
            "{en}"
        );
        assert_eq!(crate::model::Model::parse(&en).unwrap().lang, Lang::En);
        let uk = apply(&en, &op(r#"{"op":"lang_set","value":"uk"}"#)).unwrap();
        assert!(uk.contains("lang: uk\n"), "{uk}");
        let cleared = apply(&uk, &op(r#"{"op":"lang_set"}"#)).unwrap();
        assert_eq!(cleared, Y);
        apply(Y, &op(r#"{"op":"lang_set","value":"de"}"#)).unwrap_err();
        let first = apply("nodes: []\n", &op(r#"{"op":"lang_set","value":"en"}"#)).unwrap();
        assert!(first.starts_with("lang: en\nnodes"), "{first}");
    }

    #[test]
    fn page_edits_for_kinds_and_lang_become_patches_and_clear_again() {
        let edits = crate::edits::Edits::parse(
            r#"{"lang":"uk","kinds":{"document":{"shape":"note","stereotype":true},"datum":{"line_width":3}}}"#,
        )
        .unwrap();
        let mut written = Vec::new();
        let ops =
            crate::merge::ops_for(&edits, std::path::Path::new("m.yaml"), &mut written).unwrap();
        let mut text = Y.to_owned();
        for o in &ops {
            text = apply(&text, o).unwrap();
        }
        let m = crate::model::Model::parse(&text).unwrap();
        assert_eq!(m.lang, Lang::Uk);
        assert_eq!(m.kinds.len(), 2, "{text}");
        let undo = crate::edits::Edits::parse(
            r#"{"lang":"","kinds":{"document":{"shape":null,"stereotype":null},"datum":{"line_width":null}}}"#,
        )
        .unwrap();
        for o in crate::merge::ops_for(&undo, std::path::Path::new("m.yaml"), &mut written).unwrap()
        {
            text = apply(&text, &o).unwrap();
        }
        assert_eq!(text, Y);
        assert_eq!(
            crate::model::Model::parse(&text).unwrap().lang,
            Lang::En,
            "no `lang` is English"
        );
        let mut model = crate::model::Model::parse(Y).unwrap();
        edits.apply(&mut model).unwrap();
        assert_eq!(model.lang, Lang::Uk);
        assert_eq!(model.kinds.len(), 2);
        crate::model::Model::parse("lang: de\nnodes: []\n").unwrap_err();
    }

    #[test]
    fn edge_set_arrow_round_trips() {
        let out = apply(
            Y,
            &op(r#"{"op":"edge_set","from":"n1","to":"n2","key":"arrow","value":"open"}"#),
        )
        .unwrap();
        let m = crate::model::Model::parse(&out).unwrap();
        assert_eq!(m.edges[0].arrow, Some(crate::model::ArrowStyle::Open));
        let clear = op(r#"{"op":"edge_set","from":"n1","to":"n2","key":"arrow"}"#);
        assert_eq!(apply(&out, &clear).unwrap(), Y);
    }

    #[test]
    fn a_long_multi_line_text_attachment_stays_on_one_yaml_line_and_parses() {
        let out = apply(
            Y,
            &op(r#"{"op":"attach_add","id":"n2","fields":{"name":"note","text":"one\ntwo: \"q\""}}"#),
        )
        .unwrap();
        let m = crate::model::Model::parse(&out).unwrap();
        let n = m.nodes.iter().find(|n| n.id == "n2").unwrap();
        assert_eq!(n.attachments[0].text, "one\ntwo: \"q\"");
    }

    #[test]
    fn editing_an_example_drops_the_example_file_that_would_win() {
        let y = "nodes:\n  - {id: d, kind: document, role: output, label: \"D\", parts: [{name: \"W\", format: word, example_file: \"e.txt\"}], example_file: \"n.txt\"}\n";
        let out = apply(
            y,
            &op(r#"{"op":"part_set","id":"d","index":0,"key":"example","value":"hi"}"#),
        )
        .unwrap();
        assert!(
            out.contains("example: \"hi\"") && !out.contains("e.txt"),
            "{out}"
        );
        let out = apply(
            y,
            &op(r#"{"op":"set","id":"d","key":"example","value":"yo"}"#),
        )
        .unwrap();
        assert!(!out.contains("n.txt") && out.contains("e.txt"), "{out}");
    }

    #[test]
    fn parts_and_plain_keys_are_edited_in_place() {
        let y = "nodes:\n  - {id: d, kind: document, role: collector, label: \"D\", unknown: true, parts: [{name: \"A, b\", format: word}, {name: \"C\", format: pdf, detail: \"x]\"}]}\n";
        let out = apply(
            y,
            &op(r#"{"op":"part_set","id":"d","index":0,"key":"format","value":"excel"}"#),
        )
        .unwrap();
        assert!(
            out.contains("{name: \"A, b\", format: \"excel\"}, {name: \"C\""),
            "{out}"
        );
        let out = apply(&out, &op(r#"{"op":"part_delete","id":"d","index":0}"#)).unwrap();
        assert!(out.contains("parts: [{name: \"C\""), "{out}");
        let out = apply(
            &out,
            &op(r#"{"op":"part_add","id":"d","fields":{"name":"N","format":"image"}}"#),
        )
        .unwrap();
        assert!(
            out.contains("detail: \"x]\"}, {name: \"N\", format: \"image\"}]"),
            "{out}"
        );
        let out = apply(
            &out,
            &op(r#"{"op":"set","id":"d","key":"kind","value":"datum"}"#),
        )
        .unwrap();
        assert!(out.contains("kind: \"datum\""), "{out}");
        apply(&out, &op(r#"{"op":"set","id":"d","key":"id","value":"z"}"#)).unwrap_err();
        let both = apply(y, &op(r#"{"op":"many","ops":[{"op":"set","id":"d","key":"when","value":"щодня"},{"op":"part_delete","id":"d","index":1}]}"#)).unwrap();
        assert!(
            both.contains("when: \"щодня\"") && !both.contains("pdf"),
            "{both}"
        );
    }

    #[test]
    fn edge_title_and_attachment_ops_change_one_line() {
        let out = apply(
            Y,
            &op(r#"{"op":"edge_set","from":"n1","to":"n2","key":"covered","value":false}"#),
        )
        .unwrap();
        assert!(out.contains("label: \"x\", covered: false}"), "{out}");
        let out = apply(
            &out,
            &op(r#"{"op":"edge_set","from":"n1","to":"n2","key":"covered"}"#),
        )
        .unwrap();
        assert_eq!(out, Y);
        let out = apply(Y, &op(r#"{"op":"title","value":"Нова"}"#)).unwrap();
        assert!(out.contains("title: \"Нова\"\n") && out.starts_with("# keep me\n"));
        let out = apply(
            Y,
            &op(r#"{"op":"attach_add","id":"n2","fields":{"name":"f","file":"m-files/f.txt"}}"#),
        )
        .unwrap();
        assert!(
            out.contains("attachments: [{name: \"f\", file: \"m-files/f.txt\"}]}"),
            "{out}"
        );
        let both = apply(
            &out,
            &op(r#"{"op":"attach_add","id":"n2","fields":{"name":"g","url":"https://x.test"}}"#),
        )
        .unwrap();
        let back = apply(&both, &op(r#"{"op":"attach_delete","id":"n2","name":"g"}"#)).unwrap();
        assert_eq!(back, out);
        let none = apply(&back, &op(r#"{"op":"attach_delete","id":"n2","name":"f"}"#)).unwrap();
        assert_eq!(none, Y);
        // The model's own list is a top-level one-line key.
        let m = apply(
            Y,
            &op(r#"{"op":"attach_add","fields":{"name":"p","url":"https://x.test"}}"#),
        )
        .unwrap();
        assert!(
            m.ends_with("attachments: [{name: \"p\", url: \"https://x.test\"}]\n"),
            "{m}"
        );
        let m = apply(&m, &op(r#"{"op":"attach_delete","name":"p"}"#)).unwrap();
        assert_eq!(m, Y);
        // A part's list.
        let y = "nodes:\n  - {id: d, kind: document, role: collector, label: \"D\", unknown: true, parts: [{name: \"A\", format: word}]}\n";
        let p = apply(
            y,
            &op(r#"{"op":"attach_add","id":"d","part":0,"fields":{"name":"f","file":"m-files/f.txt"}}"#),
        )
        .unwrap();
        assert!(
            p.contains("parts: [{name: \"A\", format: word, attachments: [{name: \"f\""),
            "{p}"
        );
    }

    fn op(json: &str) -> Op {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_manual_offset_is_set_replaced_and_cleared_as_a_flow_map() {
        let set = apply(
            Y,
            &op(r#"{"op":"set","id":"n2","key":"pos","value":{"dx":48,"dy":-24}}"#),
        )
        .unwrap();
        assert!(
            set.contains("label: \"Two\", pos: {dx: 48, dy: -24}}\n"),
            "{set}"
        );
        crate::model::Model::parse(&set).unwrap();
        let moved = apply(
            &set,
            &op(r#"{"op":"set","id":"n2","key":"pos","value":{"dx":0,"dy":96}}"#),
        )
        .unwrap();
        assert!(moved.contains("pos: {dx: 0, dy: 96}}"), "{moved}");
        let on_source = apply(
            Y,
            &op(r#"{"op":"set","id":"a","key":"pos","value":{"dy":24}}"#),
        )
        .unwrap();
        assert!(on_source.contains("pos: {dx: 0, dy: 24}}"), "{on_source}");
        crate::model::Model::parse(&on_source).unwrap();
        for back in [r#"{"dx":0,"dy":0}"#, "null"] {
            let cleared = apply(
                &moved,
                &op(&format!(
                    r#"{{"op":"set","id":"n2","key":"pos","value":{back}}}"#
                )),
            )
            .unwrap();
            assert_eq!(cleared, Y);
        }
        for bad in [
            r#"{"dx":30,"dy":0}"#,
            r#"{"dx":0,"dy":504}"#,
            r#"{"dx":"a"}"#,
            r#"{"x":24}"#,
            "24",
        ] {
            let refused = apply(
                Y,
                &op(&format!(
                    r#"{{"op":"set","id":"n2","key":"pos","value":{bad}}}"#
                )),
            );
            assert!(refused.is_err(), "{bad} is refused");
        }
        let group = apply(
            Y,
            &op(r#"{"op":"set","id":"g","key":"pos","value":{"dx":24}}"#),
        );
        assert!(group.is_err(), "containers are not moved by hand");
    }

    #[test]
    fn glossary_entries_are_added_edited_and_removed_line_by_line() {
        let added = apply(
            Y,
            &op(r#"{"op":"glossary_add","term":"КПБ","full":"Командний пункт","detail":"Рядок 1\nРядок 2"}"#),
        )
        .unwrap();
        assert!(added.ends_with("glossary:\n  - {term: \"КПБ\", full: \"Командний пункт\", detail: \"Рядок 1\\nРядок 2\"}\n"), "{added}");
        crate::model::Model::parse(&added).unwrap();
        let again = apply(
            &added,
            &op(r#"{"op":"glossary_add","term":"КПБ","full":"x"}"#),
        );
        assert!(again.is_err(), "a duplicate term is refused");
        let set = apply(
            &added,
            &op(r#"{"op":"glossary_set","term":"КПБ","new_term":"КБ","full":"Пункт"}"#),
        )
        .unwrap();
        assert!(set.contains("{term: \"КБ\", full: \"Пункт\"}"), "{set}");
        assert!(set.starts_with("# keep me\n"));
        let gone = apply(&set, &op(r#"{"op":"glossary_delete","term":"КБ"}"#)).unwrap();
        assert_eq!(gone, format!("{Y}glossary:\n"));
        assert!(
            crate::model::Model::parse(&gone).is_ok(),
            "an empty glossary header parses"
        );
        apply(Y, &op(r#"{"op":"glossary_delete","term":"nope"}"#)).unwrap_err();
        apply(Y, &op(r#"{"op":"glossary_add","term":" ","full":"x"}"#)).unwrap_err();
    }

    #[test]
    fn add_node_goes_after_last_node_and_keeps_the_rest() {
        let out = apply(
            Y,
            &op(r#"{"op":"add","section":"nodes","fields":{"id":"n3","kind":"document","role":"collector","label":"Три","unknown":true}}"#),
        )
        .unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "# keep me");
        assert_eq!(
            lines[9],
            "  - {id: \"n3\", kind: \"document\", label: \"Три\", role: \"collector\", unknown: true}"
        );
        assert_eq!(lines[10], "edges:");
    }

    #[test]
    fn add_to_a_missing_section_creates_it_and_rejects_a_duplicate() {
        let out = apply(
            "title: \"T\"\n",
            &op(r#"{"op":"add","section":"groups","fields":{"id":"g","label":"G"}}"#),
        )
        .unwrap();
        assert_eq!(
            out,
            "title: \"T\"\ngroups:\n  - {id: \"g\", label: \"G\"}\n"
        );
        apply(
            Y,
            &op(r#"{"op":"add","section":"groups","fields":{"id":"n1"}}"#),
        )
        .unwrap_err();
    }

    #[test]
    fn deleting_a_container_or_source_tidies_what_pointed_at_it() {
        let g = apply(Y, &op(r#"{"op":"delete","id":"g"}"#)).unwrap();
        assert!(!g.contains("group: g"), "{g}");
        assert!(g.contains("id: n1"));
        let a = apply(Y, &op(r#"{"op":"delete","id":"a"}"#)).unwrap();
        assert!(
            a.contains("sources: []") && a.contains("unknown: true"),
            "{a}"
        );
    }

    #[test]
    fn deleting_the_only_source_marks_every_collector_unknown() {
        // The default role, a quoted role as `add` writes it, and an explicit `unknown: false`.
        let y = concat!(
            "title: T\n",
            "nodes:\n",
            "  - {id: a, kind: source, label: \"A\", color: \"#112233\"}\n",
            "  - {id: d, kind: document, label: \"D\", sources: [a]}\n",
            "  - {id: e, kind: datum, role: \"collector\", label: \"E\", sources: [a]}\n",
            "  - {id: f, kind: datum, role: collector, label: \"F\", sources: [a], unknown: false}\n",
        );
        let out = apply(y, &op(r#"{"op":"delete","id":"a"}"#)).unwrap();
        assert_eq!(out.matches("unknown: true").count(), 3, "{out}");
        let model = crate::model::Model::parse(&out).unwrap();
        assert_eq!(crate::validate::validate(&model), vec![], "{out}");
    }

    #[test]
    fn delete_removes_the_box_and_its_edges_only() {
        let out = apply(Y, &op(r#"{"op":"delete","id":"n1"}"#)).unwrap();
        assert!(!out.contains("n1"));
        assert!(out.contains("# comment") && out.contains("id: n2"));
        apply(Y, &op(r#"{"op":"delete","id":"zz"}"#)).unwrap_err();
    }

    #[test]
    fn connect_and_disconnect() {
        let out = apply(
            Y,
            &op(r#"{"op":"connect","from":"n2","to":"n1","label":"y"}"#),
        )
        .unwrap();
        assert!(out.ends_with("  - {from: \"n2\", to: \"n1\", label: \"y\"}\n"));
        let back = apply(&out, &op(r#"{"op":"disconnect","from":"n2","to":"n1"}"#)).unwrap();
        assert_eq!(back, Y);
    }

    #[test]
    fn move_changes_inserts_and_removes_the_group_key() {
        let out = apply(Y, &op(r#"{"op":"move","id":"n1","group":"h"}"#)).unwrap();
        assert!(out.contains("sources: [a], group: \"h\"}"));
        let out = apply(Y, &op(r#"{"op":"move","id":"n2","group":"g"}"#)).unwrap();
        assert!(out.contains("label: \"Two\", group: \"g\"}"));
        let out = apply(Y, &op(r#"{"op":"move","id":"n1","group":null}"#)).unwrap();
        assert!(out.contains("sources: [a]}"));
        let out = apply(Y, &op(r#"{"op":"move","id":"g","group":"x"}"#)).unwrap();
        assert!(out.contains("{id: g, label: \"G\", parent: \"x\"}"));
    }

    #[test]
    fn order_puts_an_entry_before_another_of_the_same_section() {
        let out = apply(Y, &op(r#"{"op":"order","id":"n2","before":"n1"}"#)).unwrap();
        assert!(
            out.find("id: n2").unwrap()
                < out
                    .find("id: \"n1\"")
                    .unwrap_or_else(|| out.find("id: n1").unwrap())
        );
        let back = apply(&out, &op(r#"{"op":"order","id":"n2","before":"n1"}"#)).unwrap();
        assert_eq!(back, out);
        apply(Y, &op(r#"{"op":"order","id":"n1","before":"g"}"#)).unwrap_err();
    }

    #[test]
    fn rename_updates_every_reference() {
        let out = apply(Y, &op(r#"{"op":"rename","id":"n1","to":"x1"}"#)).unwrap();
        assert!(
            out.contains("{id: \"x1\", kind: document") && out.contains("from: \"x1\", to: n2")
        );
        assert!(!out.contains("n1"));
        let out = apply(Y, &op(r#"{"op":"rename","id":"a","to":"b"}"#)).unwrap();
        assert!(
            out.contains("sources: [\"b\"]") && out.contains("{id: \"b\", kind: source, label")
        );
        let out = apply(Y, &op(r#"{"op":"rename","id":"g","to":"h"}"#)).unwrap();
        assert!(out.contains("group: \"h\"") && out.contains("id: \"h\""));
        apply(Y, &op(r#"{"op":"rename","id":"n1","to":"n2"}"#)).unwrap_err();
    }

    #[test]
    fn commas_and_colons_inside_quotes_do_not_split_keys() {
        assert_eq!(
            get("  - {id: a, label: \"A, b: c\", color: \"#1\"}", "color").as_deref(),
            Some("#1")
        );
    }

    const ML: &str = concat!(
        "title: \"T\"\n",
        "nodes:\n",
        "  - {id: a, kind: source, label: \"A\", color: \"#112233\"}\n",
        "  - id: n1\n",
        "    kind: document\n",
        "    role: collector\n",
        "    label: \"One\"\n",
        "    sources: [a]\n",
        "    detail: |\n",
        "      first line\n",
        "      second: line\n",
        "  - id: n2\n",
        "    kind: program\n",
        "    role: output\n",
        "    label: Two\n",
        "    detail: >\n",
        "      folded\n",
        "      text\n",
        "edges:\n",
        "  - from: n1\n",
        "    to: n2\n",
        "    label: \"x\"\n",
        "  - {from: a, to: n1}\n",
    );

    #[test]
    fn a_block_mapping_entry_is_found_and_edited_by_id_and_the_rest_stays() {
        let out = apply(
            ML,
            &op(r#"{"op":"set","id":"n1","key":"label","value":"Uno"}"#),
        )
        .unwrap();
        let m = crate::model::Model::parse(&out).unwrap();
        let n = m.nodes.iter().find(|n| n.id == "n1").unwrap();
        assert_eq!(n.label, "Uno");
        assert_eq!(n.detail, "first line\nsecond: line\n");
        assert!(out.contains("  - id: n2\n    kind: program"), "{out}");
        assert!(out.contains("  - {id: \"n1\", kind: \"document\""), "{out}");
    }

    #[test]
    fn block_scalar_text_is_replaced_and_folded_text_is_read() {
        let out = apply(
            ML,
            &op(r#"{"op":"set","id":"n2","key":"detail","value":"new\ntext"}"#),
        )
        .unwrap();
        let m = crate::model::Model::parse(&out).unwrap();
        let n = m.nodes.iter().find(|n| n.id == "n2").unwrap();
        assert_eq!(n.detail, "new\ntext");
        let out = apply(
            ML,
            &op(r#"{"op":"set","id":"n2","key":"label","value":"Z"}"#),
        )
        .unwrap();
        let m = crate::model::Model::parse(&out).unwrap();
        let n = m.nodes.iter().find(|n| n.id == "n2").unwrap();
        assert_eq!(n.detail, "folded text\n");
    }

    #[test]
    fn a_multi_line_edge_is_found_changed_and_removed() {
        let out = apply(
            ML,
            &op(r#"{"op":"edge_set","from":"n1","to":"n2","key":"label","value":"y"}"#),
        )
        .unwrap();
        assert!(
            out.contains("{from: \"n1\", to: \"n2\", label: \"y\"}"),
            "{out}"
        );
        assert!(out.contains("  - id: n1\n    kind: document"), "{out}");
        let out = apply(ML, &op(r#"{"op":"disconnect","from":"n1","to":"n2"}"#)).unwrap();
        assert!(!out.contains("\"n2\", label"), "{out}");
        crate::model::Model::parse(&out).unwrap();
    }

    #[test]
    fn deleting_and_renaming_reach_multi_line_entries() {
        let out = apply(ML, &op(r#"{"op":"rename","id":"a","to":"src"}"#)).unwrap();
        let m = crate::model::Model::parse(&out).unwrap();
        assert!(m.divisions.iter().any(|d| d.id == "src"));
        assert_eq!(
            m.nodes.iter().find(|n| n.id == "n1").unwrap().sources,
            ["src"]
        );
        let out = apply(ML, &op(r#"{"op":"delete","id":"n2"}"#)).unwrap();
        let m = crate::model::Model::parse(&out).unwrap();
        assert!(m.nodes.iter().all(|n| n.id != "n2"));
        assert_eq!(m.edges.len(), 1);
    }

    /// Rewriting a multi-line node quotes its nested keys; later ops must still find them.
    #[test]
    fn nested_keys_of_a_multi_line_node_are_found_after_the_rewrite() {
        let y = "title: T\nnodes:\n  - id: d\n    kind: document\n    role: collector\n    label: D\n    unknown: true\n    parts:\n      - name: W\n        format: word\n    attachments:\n      - name: f\n        url: https://x.test\n";
        let out = apply(y, &op(r#"{"op":"attach_delete","id":"d","name":"f"}"#)).unwrap();
        let m = crate::model::Model::parse(&out).unwrap();
        assert!(m.nodes.iter().all(|n| n.attachments.is_empty()), "{out}");
        let out = apply(
            y,
            &op(r#"{"op":"part_set","id":"d","index":0,"key":"format","value":"excel"}"#),
        )
        .unwrap();
        crate::model::Model::parse(&out).unwrap();
        assert!(
            out.contains("excel") && !out.contains("word"),
            "the format is replaced, not appended: {out}"
        );
    }

    #[test]
    fn a_multi_line_entry_with_a_comment_inside_is_refused_clearly() {
        let y = "nodes:\n  - id: n1\n    # why\n    kind: source\n    label: A\n";
        let err = apply(
            y,
            &op(r#"{"op":"set","id":"n1","key":"label","value":"B"}"#),
        )
        .unwrap_err();
        assert!(err.to_string().contains("comment"), "{err}");
    }
}
