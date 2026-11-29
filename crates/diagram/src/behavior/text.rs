//! Translatable content: a text is a plain string or a map from language code to string.
//!
//! A plain string is written in the document's default language (`lang:`) and is the fallback for every other
//! language. A map holds the translations; it must contain the default language. Picking a language for a render
//! tries the requested code (`en-GB`, then `en`), then the default language, then the plain text.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Deref;

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One piece of content: the text now in use plus any translations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    shown: String,
    translations: BTreeMap<String, String>,
}

impl Text {
    /// The translations (empty for a plain string).
    #[must_use]
    pub fn translations(&self) -> &BTreeMap<String, String> {
        &self.translations
    }

    /// Choose the shown text: `wanted` (then its base language), then `default`, then the first translation.
    pub(crate) fn pick(&mut self, wanted: Option<&str>, default: Option<&str>) {
        if self.translations.is_empty() {
            return;
        }
        let base = wanted.and_then(|w| w.split('-').next());
        let chosen = [wanted, base, default]
            .into_iter()
            .flatten()
            .find_map(|code| self.translations.get(code))
            .or_else(|| self.translations.values().next());
        if let Some(text) = chosen {
            text.clone_into(&mut self.shown);
        }
    }
}

impl Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        &self.shown
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.shown)
    }
}

impl From<&str> for Text {
    fn from(value: &str) -> Self {
        Self {
            shown: value.to_owned(),
            translations: BTreeMap::new(),
        }
    }
}

impl Serialize for Text {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.translations.is_empty() {
            serializer.serialize_str(&self.shown)
        } else {
            self.translations.serialize(serializer)
        }
    }
}

struct TextVisitor;

impl<'de> Visitor<'de> for TextVisitor {
    type Value = Text;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a string, or a map from language code to string")
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Text, E> {
        Ok(Text::from(v))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Text, A::Error> {
        let mut translations = BTreeMap::new();
        while let Some((code, text)) = map.next_entry::<String, String>()? {
            translations.insert(code, text);
        }
        Ok(Text {
            shown: String::new(),
            translations,
        })
    }
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(TextVisitor)
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for Text {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Text".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A string in the document's default language, or a map from language code (`uk`, `en`, `en-GB`) to string. A map must contain the default language (`lang`).",
            "anyOf": [
                {"type": "string"},
                {"type": "object", "additionalProperties": {"type": "string"}, "minProperties": 1}
            ]
        })
    }
}
