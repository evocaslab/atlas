//! The one module that sees the YAML crate (`serde-saphyr`), so it can be swapped without touching the domain code.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};

/// For a list or map field: a key with no value (`glossary:`) reads as empty, as a person writing the file means it.
///
/// `serde-saphyr` 3 refuses that by default, and its `null_as_string` option would also turn an empty string field
/// into `""` without an error, so the leniency is set per field.
///
/// # Errors
///
/// Returns the deserializer's error when the value is neither empty nor a `T`.
pub fn or_empty<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// A YAML parse error, with the crate's message and no crate types in the signature.
#[derive(Debug, thiserror::Error)]
#[error("yaml: {0}")]
pub struct YamlError(String);

/// Parse a YAML document into `T`.
///
/// # Errors
///
/// Returns the parser's message when the text is not valid YAML or does not fit `T`.
pub fn from_str<T: DeserializeOwned>(text: &str) -> Result<T, YamlError> {
    serde_saphyr::from_str(text).map_err(|e| YamlError(e.to_string()))
}

/// Parse a hand-written model file into `T` with the strictest settings.
///
/// Only the literals `true` and `false` are booleans (`yes`, `no`, `on`, `off` are not inferred), an unquoted value
/// that reads as a boolean or number is refused where a string is expected, duplicate keys and merge keys (`<<`) are
/// errors, anchors and aliases are refused, and the text must hold one document. Use it for files people write and
/// agents read, where a silently re-typed value is worse than an error.
///
/// # Errors
///
/// Returns the parser's message when the text breaks one of these rules or does not fit `T`.
pub fn from_str_strict<T: DeserializeOwned>(text: &str) -> Result<T, YamlError> {
    let options = serde_saphyr::options! {
        strict_booleans: true,
        no_schema: true,
        merge_keys: serde_saphyr::MergeKeyPolicy::Error,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
        budget: serde_saphyr::budget! {
            max_aliases: 0,
            max_anchors: 0,
            max_documents: 1,
        },
    };
    serde_saphyr::from_str_with_options(text, options).map_err(|e| YamlError(e.to_string()))
}
