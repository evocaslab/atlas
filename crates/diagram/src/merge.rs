//! Edits go into the source YAML: an [`Edits`] value (what the page's edit mode sends, or an old
//! `<model>.edits.json`) becomes line patches ([`patch::Op`]), attached files are stored beside the model in
//! `<model>-files/`, and the result is checked and written atomically. The YAML keeps its comments and order.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::RenderError;
use crate::edits::{AddedAttachment, EdgeEdit, Edits, ItemEdit, base64_decode, refuse_attachments};
use crate::model::{MAX_ATTACHMENT, Model, Pos};
use crate::patch::{self, Op};
use crate::validate;

fn bad(msg: impl Into<String>) -> RenderError {
    RenderError::Edits(msg.into())
}

/// `<model>.edits.json` next to the model.
#[must_use]
pub fn sidecar(model: &Path) -> PathBuf {
    model.with_extension("edits.json")
}

/// `<model>.edits.json.bak`: the merged edits file, kept until the next successful render.
#[must_use]
pub fn backup(model: &Path) -> PathBuf {
    model.with_extension("edits.json.bak")
}

/// The folder for attached files: `<model stem>-files` next to the model.
#[must_use]
pub fn files_dir(model: &Path) -> PathBuf {
    let stem = model
        .file_stem()
        .map_or_else(|| "model".into(), |s| s.to_string_lossy().into_owned());
    model.with_file_name(format!("{stem}-files"))
}

/// Write `text` to `path` through a temporary file in the same folder, so a crash never leaves half a file.
///
/// # Errors
///
/// When the temporary file cannot be written or moved.
pub fn write_atomic(path: &Path, text: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Check new YAML where it will live (relative attachments resolve there): it must parse, load and validate.
///
/// # Errors
///
/// The parse, load or validation error; the probe file is always removed.
pub fn check(path: &Path, text: &str) -> Result<(), RenderError> {
    let mut probe = path.as_os_str().to_owned();
    probe.push(".check.yaml");
    let probe = PathBuf::from(probe);
    std::fs::write(&probe, text).map_err(|e| RenderError::Io(probe.display().to_string(), e))?;
    let checked = Model::load(&probe);
    std::fs::remove_file(&probe).unwrap_or_default();
    let problems = validate::validate(&checked?);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(RenderError::Invalid(problems))
    }
}

/// Check, then replace the model file atomically; on an error the file stays as it was.
///
/// # Errors
///
/// A check error, or the write error.
pub fn write_checked(path: &Path, text: &str) -> Result<(), RenderError> {
    check(path, text)?;
    write_atomic(path, text.as_bytes()).map_err(|e| RenderError::Io(path.display().to_string(), e))
}

/// A file name that is safe on disk: its last path part, letters, digits, `.`, `-`, `_` and Cyrillic kept,
/// the rest `_`, no leading dot, at most 100 characters.
fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = last
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_start_matches('.');
    let cleaned: String = cleaned.chars().take(100).collect();
    if cleaned.is_empty() {
        "file".to_owned()
    } else {
        cleaned
    }
}

/// Store `bytes` in `<model>-files/` under a safe name (`name-2.ext` on a collision); returns the path relative to
/// the model, as it goes into the YAML.
///
/// # Errors
///
/// When the folder or file cannot be written.
pub fn store_file(model: &Path, name: &str, bytes: &[u8]) -> Result<String, RenderError> {
    let dir = files_dir(model);
    std::fs::create_dir_all(&dir).map_err(|e| RenderError::Io(dir.display().to_string(), e))?;
    let safe = safe_name(name);
    let (stem, ext) = safe
        .rsplit_once('.')
        .filter(|(s, _)| !s.is_empty())
        .map_or((safe.as_str(), String::new()), |(s, e)| {
            (s, format!(".{e}"))
        });
    let mut n = 1_u32;
    loop {
        let file = if n == 1 {
            safe.clone()
        } else {
            format!("{stem}-{n}{ext}")
        };
        let path = dir.join(&file);
        if !path.exists() {
            std::fs::write(&path, bytes)
                .map_err(|e| RenderError::Io(path.display().to_string(), e))?;
            let folder = dir
                .file_name()
                .map_or_else(String::new, |f| f.to_string_lossy().into_owned());
            return Ok(format!("{folder}/{file}"));
        }
        n += 1;
    }
}

/// A `Set` for a key the edit named; an empty text removes the key when `remove_empty`.
fn field(ops: &mut Vec<Op>, id: &str, key: &str, value: Option<&String>, remove_empty: bool) {
    if let Some(v) = value {
        ops.push(Op::Set {
            id: id.to_owned(),
            key: key.to_owned(),
            value: (!(remove_empty && v.is_empty())).then_some(Value::String(v.clone())),
        });
    }
}

fn attach_ops(
    id: &str,
    e: &ItemEdit,
    model: &Path,
    written: &mut Vec<PathBuf>,
) -> Result<Vec<Op>, RenderError> {
    let mut ops = Vec::new();
    for name in &e.drop_attachments {
        ops.push(Op::AttachDelete {
            id: Some(id.to_owned()),
            part: None,
            name: name.clone(),
        });
    }
    for a in &e.add_attachments {
        let mut fields = Map::new();
        fields.insert("name".to_owned(), json!(a.name));
        match (&a.url, &a.data) {
            (Some(url), _) => {
                fields.insert("url".to_owned(), json!(url));
            }
            (None, Some(text)) => {
                let file = add_file(a, text, model, written)?;
                fields.insert("file".to_owned(), json!(file));
            }
            (None, None) if !a.text.trim().is_empty() => {}
            (None, None) => {
                return Err(bad(format!("`{}` has no text, file or link", a.name)));
            }
        }
        if !a.detail.is_empty() {
            fields.insert("detail".to_owned(), json!(a.detail));
        }
        if !a.text.is_empty() {
            fields.insert("text".to_owned(), json!(a.text));
        }
        ops.push(Op::AttachAdd {
            id: Some(id.to_owned()),
            part: None,
            fields,
        });
    }
    Ok(ops)
}

fn add_file(
    a: &AddedAttachment,
    text: &str,
    model: &Path,
    written: &mut Vec<PathBuf>,
) -> Result<String, RenderError> {
    let bytes =
        base64_decode(text).ok_or_else(|| bad(format!("file `{}` is not valid base64", a.name)))?;
    if bytes.len() > MAX_ATTACHMENT * 100 {
        return Err(bad(format!("file `{}` is larger than 4 MB", a.name)));
    }
    let rel = store_file(model, &a.name, &bytes)?;
    written.push(model.with_file_name(&rel));
    Ok(rel)
}

fn edge_ops(key: &str, e: &EdgeEdit) -> Result<Vec<Op>, RenderError> {
    let (from, to) = key
        .split_once('>')
        .ok_or_else(|| bad(format!("line `{key}` must be `from>to`")))?;
    let mut ops = Vec::new();
    if let Some(l) = &e.label {
        ops.push(Op::EdgeSet {
            from: from.to_owned(),
            to: to.to_owned(),
            key: "label".to_owned(),
            value: (!l.is_empty()).then_some(Value::String(l.clone())),
        });
    }
    if let Some(c) = e.covered {
        ops.push(Op::EdgeSet {
            from: from.to_owned(),
            to: to.to_owned(),
            key: "covered".to_owned(),
            value: (!c).then_some(Value::Bool(c)),
        });
    }
    if let Some(st) = &e.style {
        ops.push(Op::EdgeSet {
            from: from.to_owned(),
            to: to.to_owned(),
            key: "style".to_owned(),
            value: (!st.is_empty()).then_some(Value::String(st.clone())),
        });
    }
    if let Some(w) = e.width {
        ops.push(Op::EdgeSet {
            from: from.to_owned(),
            to: to.to_owned(),
            key: "width".to_owned(),
            value: (w != 0).then_some(Value::from(w.clamp(1, 8))),
        });
    }
    if let Some(a) = &e.arrow {
        ops.push(Op::EdgeSet {
            from: from.to_owned(),
            to: to.to_owned(),
            key: "arrow".to_owned(),
            value: (!a.is_empty()).then_some(Value::String(a.clone())),
        });
    }
    Ok(ops)
}

/// A moved box: `pos: {dx, dy}` on its entry, removed again when the offset is back to zero.
fn pos_op(ops: &mut Vec<Op>, id: &str, pos: Option<Pos>) {
    if let Some(p) = pos {
        ops.push(Op::Set {
            id: id.to_owned(),
            key: "pos".to_owned(),
            value: (p != Pos::default()).then(|| json!({"dx": p.dx, "dy": p.dy})),
        });
    }
}

/// The patches that make `edits` part of the YAML. Files added in the page are stored beside the model now and
/// their paths are pushed to `written`, so the caller can remove them if the result is refused.
///
/// # Errors
///
/// When a file is not valid base64 or too large, or cannot be stored.
pub fn ops_for(
    edits: &Edits,
    model: &Path,
    written: &mut Vec<PathBuf>,
) -> Result<Vec<Op>, RenderError> {
    let mut ops = Vec::new();
    if let Some(t) = &edits.title {
        ops.push(Op::Title { value: t.clone() });
    }
    if let Some(l) = &edits.lang {
        ops.push(Op::LangSet {
            value: Some(l.clone()).filter(|l| !l.is_empty()),
        });
    }
    for (kind, keys) in &edits.kinds {
        for (key, value) in keys {
            ops.push(Op::KindSet {
                kind: kind.clone(),
                key: key.clone(),
                value: Some(value.clone()).filter(|v| !v.is_null()),
            });
        }
    }
    for (id, e) in &edits.nodes {
        field(&mut ops, id, "label", e.label.as_ref(), false);
        field(&mut ops, id, "icon", e.icon.as_ref(), true);
        field(&mut ops, id, "when", e.when.as_ref(), true);
        field(&mut ops, id, "detail", e.detail.as_ref(), false);
        if e.example.is_some() {
            field(&mut ops, id, "example", e.example.as_ref(), false);
            ops.push(Op::Set {
                id: id.clone(),
                key: "example_file".to_owned(),
                value: None,
            });
        }
        if let Some(x) = e.export {
            ops.push(Op::Set {
                id: id.clone(),
                key: "export".to_owned(),
                value: (!x).then_some(Value::Bool(x)),
            });
        }
        pos_op(&mut ops, id, e.pos);
        ops.extend(attach_ops(id, e, model, written)?);
    }
    for (id, e) in &edits.divisions {
        refuse_attachments(e, &format!("source `{id}`"))?;
        field(&mut ops, id, "label", e.label.as_ref(), false);
        field(&mut ops, id, "icon", e.icon.as_ref(), true);
        field(&mut ops, id, "detail", e.detail.as_ref(), false);
        field(&mut ops, id, "color", e.color.as_ref(), false);
        pos_op(&mut ops, id, e.pos);
    }
    for (id, e) in &edits.groups {
        refuse_attachments(e, &format!("container `{id}`"))?;
        field(&mut ops, id, "label", e.label.as_ref(), false);
        field(&mut ops, id, "icon", e.icon.as_ref(), true);
        field(&mut ops, id, "detail", e.detail.as_ref(), false);
    }
    for (key, e) in &edits.edges {
        ops.extend(edge_ops(key, e)?);
    }
    Ok(ops)
}

/// Put `edits` into the model's YAML: patch the text, check it where it lives, write it atomically. Files added in
/// the page are stored first and removed again when the result is refused; files the YAML no longer names after
/// a removed attachment are deleted.
///
/// # Errors
///
/// A bad edit (an id the model no longer has), a refused result (the file stays unchanged), or an I/O error.
pub fn apply_edits(model: &Path, edits: &Edits) -> Result<(), RenderError> {
    let old = std::fs::read_to_string(model)
        .map_err(|e| RenderError::Io(model.display().to_string(), e))?;
    let mut written = Vec::new();
    let result = ops_for(edits, model, &mut written).and_then(|ops| {
        let new = patch::apply(&old, &Op::Many { ops })?;
        write_checked(model, &new)?;
        Ok(new)
    });
    match result {
        Ok(new) => {
            remove_unused_files(model, &old, &new);
            Ok(())
        }
        Err(e) => {
            for f in written {
                std::fs::remove_file(f).unwrap_or_default();
            }
            Err(e)
        }
    }
}

/// The `<model>-files/...` paths a YAML text names.
fn named_files(model: &Path, text: &str) -> Vec<String> {
    let folder = files_dir(model)
        .file_name()
        .map_or_else(String::new, |f| format!("{}/", f.to_string_lossy()));
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(&folder) {
        let tail = rest.get(i..).unwrap_or("");
        let end = tail
            .find(|c: char| matches!(c, '"' | '\'' | ',' | '}' | ']') || c.is_whitespace())
            .unwrap_or(tail.len());
        out.push(tail.get(..end).unwrap_or("").to_owned());
        rest = tail.get(folder.len()..).unwrap_or("");
    }
    out
}

/// The stored files `text` names that are there now.
pub(crate) fn existing_files(model: &Path, text: &str) -> Vec<PathBuf> {
    named_files(model, text)
        .iter()
        .map(|f| model.with_file_name(f))
        .filter(|f| f.is_file())
        .collect()
}

/// Delete the stored files that the old text named and the new one does not.
fn remove_unused_files(model: &Path, old: &str, new: &str) {
    let still = named_files(model, new);
    for f in named_files(model, old) {
        if !still.contains(&f) && !f.contains("..") {
            std::fs::remove_file(model.with_file_name(&f)).unwrap_or_default();
        }
    }
}

/// Merge a legacy `<model>.edits.json` into the YAML: patch, validate, write atomically, then move the JSON to
/// `<model>.edits.json.bak` (kept until the next successful render; see [`clear_backup`]). Returns whether there
/// was an edits file.
///
/// # Errors
///
/// A bad edits file or a refused result; the YAML and the JSON then stay as they were.
pub fn merge_legacy(model: &Path) -> Result<bool, RenderError> {
    let file = sidecar(model);
    if !file.is_file() {
        return Ok(false);
    }
    let text = std::fs::read_to_string(&file)
        .map_err(|e| RenderError::Io(file.display().to_string(), e))?;
    apply_edits(model, &Edits::parse(&text)?)?;
    let bak = backup(model);
    std::fs::rename(&file, &bak).map_err(|e| RenderError::Io(bak.display().to_string(), e))?;
    Ok(true)
}

/// Delete the `.edits.json.bak` left by [`merge_legacy`] once a render has worked.
pub fn clear_backup(model: &Path) {
    std::fs::remove_file(backup(model)).unwrap_or_default();
}
