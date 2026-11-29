//! The JSON Schema of the model file, generated from the serde types of [`crate::model`].
//!
//! It is for editors (completion and errors through `# yaml-language-server: $schema=...`) and other tools;
//! [`crate::validate::validate`] stays the authority (it checks the source rule and references, which a schema
//! cannot say). The committed copy is `schemas/diagram.schema.json`; a test fails when it is stale.

use schemars::schema_for;

use crate::model::Model;

/// The schema as pretty JSON with a final newline. Deterministic: same types, same bytes.
#[must_use]
pub fn json() -> String {
    let mut text = serde_json::to_string_pretty(&schema_for!(Model)).unwrap_or_default();
    text.push('\n');
    text
}

/// The schema of a behaviour file (flowchart, state, sequence; `schemas/behavior.schema.json`).
#[must_use]
pub fn behavior_json() -> String {
    let mut text =
        serde_json::to_string_pretty(&schema_for!(crate::behavior::Behavior)).unwrap_or_default();
    text.push('\n');
    text
}
