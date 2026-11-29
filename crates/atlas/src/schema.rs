//! The JSON Schemas of the `atlas/0` files, generated from the serde types of [`crate::model`].
//!
//! They are for editors (completion and errors through `# yaml-language-server: $schema=...` or a file pattern
//! mapping) and other tools; `atlas validate` stays the authority (ids, references, views and imports are checked
//! across files, which a schema cannot say). One schema per file kind, committed under `schemas/`; a test fails when a
//! copy is stale.

use schemars::schema_for;

use crate::model::{Element, Layout, Manifest, Relation, View};

/// The kinds of file in a workspace, one schema each.
pub const KINDS: [&str; 5] = ["manifest", "element", "relation", "view", "layout"];

/// The committed file name of a kind, relative to the crate (`schemas/atlas-<kind>.schema.json`).
#[must_use]
pub fn file_name(kind: &str) -> String {
    format!("schemas/atlas-{kind}.schema.json")
}

/// The schema of one kind as pretty JSON with a final newline; `None` for an unknown kind.
/// Deterministic: same types, same bytes.
#[must_use]
pub fn json(kind: &str) -> Option<String> {
    let schema = match kind {
        "manifest" => schema_for!(Manifest),
        "element" => schema_for!(Element),
        "relation" => schema_for!(Relation),
        "view" => schema_for!(View),
        "layout" => schema_for!(Layout),
        _ => return None,
    };
    let mut text = serde_json::to_string_pretty(&schema).unwrap_or_default();
    text.push('\n');
    Some(text)
}
