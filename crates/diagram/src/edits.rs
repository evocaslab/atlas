//! Edits made in the page's edit mode: a JSON file kept next to the model (`<model>.edits.json`) and applied on top of
//! it at render time, so the YAML keeps its comments and a re-render shows the edited text.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::RenderError;
use crate::model::{
    Attachment, Kind, KindStyle, Lang, MAX_ATTACHMENT, Model, Pos, attachment_type,
};

/// Changes to one box, source or container; a missing field leaves the model's value.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ItemEdit {
    /// New label.
    pub label: Option<String>,
    /// New icon.
    pub icon: Option<String>,
    /// New "when" (nodes only).
    pub when: Option<String>,
    /// New description.
    pub detail: Option<String>,
    /// New example text (nodes only).
    pub example: Option<String>,
    /// New colour `#RRGGBB` (sources only).
    pub color: Option<String>,
    /// New `--documents marked` flag (nodes only).
    pub export: Option<bool>,
    /// New manual offset from the automatic place (boxes and sources); `{dx: 0, dy: 0}` clears it.
    pub pos: Option<Pos>,
    /// Files and links added in the page.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub add_attachments: Vec<AddedAttachment>,
    /// Names of attachments removed in the page.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub drop_attachments: Vec<String>,
}

/// An attachment added in the page: a link, or a file as base64.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AddedAttachment {
    /// Link text and download name.
    pub name: String,
    /// Address to link to.
    pub url: Option<String>,
    /// Media type of an embedded file.
    pub media: Option<String>,
    /// The file, base64.
    pub data: Option<String>,
    /// What it is.
    pub detail: String,
    /// A long text, alone or beside an image or a file.
    pub text: String,
}

/// Changes to one line, keyed `from>to`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct EdgeEdit {
    /// New label.
    pub label: Option<String>,
    /// New "covered by the bot" flag.
    pub covered: Option<bool>,
    /// New line style: `solid`, `dashed`, `dotted`, or empty for the default.
    pub style: Option<String>,
    /// New line width (1 to 8), 0 for the default.
    pub width: Option<u8>,
    /// New line end: `none`, `open`, `filled`, `diamond`, or empty for the default.
    pub arrow: Option<String>,
}

/// The whole edits file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Edits {
    /// New diagram title.
    pub title: Option<String>,
    /// New top-level language: `uk`, `en`, or empty for the default.
    pub lang: Option<String>,
    /// Per node kind drawing keys (`shape`, `stereotype`, `line_style`, `line_width`) by kind name; `null` clears a key.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub kinds: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    /// Boxes by id.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub nodes: BTreeMap<String, ItemEdit>,
    /// Sources by id.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub divisions: BTreeMap<String, ItemEdit>,
    /// Containers by id.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub groups: BTreeMap<String, ItemEdit>,
    /// Lines by `from>to`.
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    pub edges: BTreeMap<String, EdgeEdit>,
}

fn bad(msg: String) -> RenderError {
    RenderError::Edits(msg)
}

/// Decode standard base64 (padding optional); `None` on a bad character.
#[must_use]
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0_u32, 0_u32);
    for c in text
        .bytes()
        .filter(|c| *c != b'=' && !c.is_ascii_whitespace())
    {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xFF).ok()?);
        }
    }
    Some(out)
}

fn attachment(a: &AddedAttachment, at: &str) -> Result<Attachment, RenderError> {
    let data = match &a.data {
        Some(text) => {
            let bytes = base64_decode(text)
                .ok_or_else(|| bad(format!("{at}: file `{}` is not valid base64", a.name)))?;
            if bytes.len() > MAX_ATTACHMENT * 2 {
                return Err(bad(format!("{at}: file `{}` is larger than 4 MB", a.name)));
            }
            let media = a
                .media
                .clone()
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| attachment_type(&a.name).to_owned());
            Some((media, bytes))
        }
        None => None,
    };
    Ok(Attachment {
        name: a.name.clone(),
        file: data.as_ref().map(|_| a.name.clone()),
        url: a.url.clone(),
        detail: a.detail.clone(),
        text: a.text.clone(),
        export: true,
        data,
    })
}

fn apply_attachments(
    list: &mut Vec<Attachment>,
    e: &ItemEdit,
    at: &str,
) -> Result<(), RenderError> {
    list.retain(|a| !e.drop_attachments.contains(&a.name));
    for a in &e.add_attachments {
        list.push(attachment(a, at)?);
    }
    Ok(())
}

/// Only a box holds attachments: an edit that sends some for a source or a container is refused, never dropped.
pub(crate) fn refuse_attachments(e: &ItemEdit, at: &str) -> Result<(), RenderError> {
    if e.add_attachments.is_empty() && e.drop_attachments.is_empty() {
        return Ok(());
    }
    Err(bad(format!(
        "{at} cannot have attachments, only a box can; remove `add_attachments` and `drop_attachments` from its edit"
    )))
}

impl Edits {
    /// Apply the top-level `lang` and the `kinds` edits: each key is set, or cleared with `null`.
    fn apply_top_level(&self, model: &mut Model) -> Result<(), RenderError> {
        if let Some(l) = &self.lang {
            model.lang = match l.as_str() {
                "uk" => Lang::Uk,
                "" | "en" => Lang::En,
                other => return Err(bad(format!("`lang` must be `uk` or `en`, not `{other}`"))),
            };
        }
        for (name, keys) in &self.kinds {
            let kind: Kind = serde_json::from_value(serde_json::Value::String(name.clone()))
                .map_err(|_| bad(format!("`{name}` is not a node kind")))?;
            let mut obj = match model.kinds.get(&kind) {
                Some(style) => serde_json::to_value(style).map_err(|e| bad(e.to_string()))?,
                None => serde_json::json!({}),
            };
            let map = obj
                .as_object_mut()
                .ok_or_else(|| bad("kind style is not a mapping".to_owned()))?;
            for (key, value) in keys {
                if value.is_null() {
                    map.remove(key);
                } else {
                    map.insert(key.clone(), value.clone());
                }
            }
            let style: KindStyle = serde_json::from_value(obj).map_err(|e| bad(e.to_string()))?;
            model.kinds.insert(kind, style);
        }
        Ok(())
    }

    /// Parse the JSON text of an edits file.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError::Edits`] when the text is not valid edits.
    pub fn parse(text: &str) -> Result<Self, RenderError> {
        serde_json::from_str(text).map_err(|e| bad(e.to_string()))
    }

    /// Apply the edits to a model.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError::Edits`] when an edit names an id the model no longer has, or a file is bad.
    pub fn apply(&self, model: &mut Model) -> Result<(), RenderError> {
        if let Some(t) = &self.title {
            model.title.clone_from(t);
        }
        self.apply_top_level(model)?;
        for (id, e) in &self.nodes {
            let n = model
                .nodes
                .iter_mut()
                .find(|n| &n.id == id)
                .ok_or_else(|| bad(format!("node `{id}` is not in the model; remove its edit")))?;
            set(&mut n.label, e.label.as_ref());
            set(&mut n.detail, e.detail.as_ref());
            set(&mut n.example, e.example.as_ref());
            if e.example.is_some() {
                n.example_file = None;
            }
            if let Some(v) = &e.icon {
                n.icon = Some(v.clone()).filter(|v| !v.is_empty());
            }
            if let Some(v) = &e.when {
                n.when = Some(v.clone()).filter(|v| !v.is_empty());
            }
            if let Some(v) = e.export {
                n.export = v;
            }
            if let Some(p) = e.pos {
                n.pos = Some(p).filter(|p| *p != Pos::default());
            }
            apply_attachments(&mut n.attachments, e, &format!("node `{id}`"))?;
        }
        for (id, e) in &self.divisions {
            let d = model
                .divisions
                .iter_mut()
                .find(|d| &d.id == id)
                .ok_or_else(|| {
                    bad(format!(
                        "source `{id}` is not in the model; remove its edit"
                    ))
                })?;
            refuse_attachments(e, &format!("source `{id}`"))?;
            set(&mut d.label, e.label.as_ref());
            set(&mut d.detail, e.detail.as_ref());
            set(&mut d.color, e.color.as_ref());
            if let Some(v) = &e.icon {
                d.icon = Some(v.clone()).filter(|v| !v.is_empty());
            }
            if let Some(p) = e.pos {
                d.pos = Some(p).filter(|p| *p != Pos::default());
            }
        }
        for (id, e) in &self.groups {
            let g = model
                .groups
                .iter_mut()
                .find(|g| &g.id == id)
                .ok_or_else(|| {
                    bad(format!(
                        "container `{id}` is not in the model; remove its edit"
                    ))
                })?;
            refuse_attachments(e, &format!("container `{id}`"))?;
            set(&mut g.label, e.label.as_ref());
            set(&mut g.detail, e.detail.as_ref());
            if let Some(v) = &e.icon {
                g.icon = Some(v.clone()).filter(|v| !v.is_empty());
            }
        }
        self.apply_edges(model)
    }

    /// The line edits, keyed `from>to`.
    fn apply_edges(&self, model: &mut Model) -> Result<(), RenderError> {
        for (key, e) in &self.edges {
            let edge = model
                .edges
                .iter_mut()
                .find(|x| format!("{}>{}", x.from, x.to) == *key)
                .ok_or_else(|| bad(format!("line `{key}` is not in the model; remove its edit")))?;
            set(&mut edge.label, e.label.as_ref());
            if let Some(v) = e.covered {
                edge.covered = v;
            }
            if let Some(v) = &e.style {
                edge.style = match v.as_str() {
                    "" => None,
                    "solid" => Some(crate::model::LineStyle::Solid),
                    "dashed" => Some(crate::model::LineStyle::Dashed),
                    "dotted" => Some(crate::model::LineStyle::Dotted),
                    other => return Err(bad(format!("line `{key}`: unknown style `{other}`"))),
                };
            }
            if let Some(v) = e.width {
                edge.width = (v != 0).then_some(v.clamp(1, 8));
            }
            if let Some(v) = &e.arrow {
                edge.arrow = match v.as_str() {
                    "" => None,
                    "none" => Some(crate::model::ArrowStyle::None),
                    "open" => Some(crate::model::ArrowStyle::Open),
                    "filled" => Some(crate::model::ArrowStyle::Filled),
                    "diamond" => Some(crate::model::ArrowStyle::Diamond),
                    other => return Err(bad(format!("line `{key}`: unknown arrow `{other}`"))),
                };
            }
        }
        Ok(())
    }
}

fn set(target: &mut String, value: Option<&String>) {
    if let Some(v) = value {
        target.clone_from(v);
    }
}

/// Load a model and apply its edits file (the given one, or `<stem>.edits.json` next to the model).
///
/// # Errors
///
/// A parse, read or edits error.
pub fn load_model(path: &Path, edits: Option<&PathBuf>, none: bool) -> Result<Model, RenderError> {
    let mut model = Model::load(path)?;
    if none {
        return Ok(model);
    }
    let sidecar = path.with_extension("edits.json");
    let file = match edits {
        Some(f) => Some(f.clone()),
        None if sidecar.is_file() => Some(sidecar),
        None => None,
    };
    if let Some(f) = file {
        let text =
            std::fs::read_to_string(&f).map_err(|e| RenderError::Io(f.display().to_string(), e))?;
        Edits::parse(&text)?.apply(&mut model)?;
        model.edits_json = text;
    }
    Ok(model)
}
