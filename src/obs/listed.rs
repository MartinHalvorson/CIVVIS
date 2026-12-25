//! The long lists of an observation, built as a tree or written out as text.
//!
//! ★★★ A TURN'S UNITS AND CITIES WERE A TREE OF TEN THOUSAND ALLOCATED KEYS,
//! made to be written out once and dropped. Most readers add to the document,
//! or look into it, and are handed that tree. The browser's page reads text,
//! and gets it from the units and the cities themselves. Each entry's fields
//! are named in one place for both.

use serde::Serialize;
use serde_json::{Map, Value};

/// A list whose entries hold named fields.
pub(super) enum Listed {
    Tree(Vec<Value>),
    Text(Vec<u8>),
}

/// The fields of one entry.
pub(super) enum Fields {
    Tree(Map<String, Value>),
    Text(Vec<u8>),
}

impl Listed {
    pub(super) fn with_capacity(as_text: bool, items: usize, bytes_per_item: usize) -> Self {
        if as_text {
            let mut text =
                Vec::with_capacity(items.saturating_mul(bytes_per_item).saturating_add(2));
            text.push(b'[');
            Self::Text(text)
        } else {
            Self::Tree(Vec::with_capacity(items))
        }
    }

    /// Add an entry with the fields `fill` puts in it.
    pub(super) fn push<T>(&mut self, fill: impl FnOnce(&mut Fields) -> T) -> T {
        match self {
            Self::Tree(list) => {
                let mut fields = Fields::Tree(Map::new());
                let answer = fill(&mut fields);
                list.push(fields.into_value());
                answer
            }
            Self::Text(list) => {
                let mut text = std::mem::take(list);
                if text.len() > 1 {
                    text.push(b',');
                }
                text.push(b'{');
                let mut fields = Fields::Text(text);
                let answer = fill(&mut fields);
                let Fields::Text(mut text) = fields else {
                    unreachable!("text stays text");
                };
                text.push(b'}');
                *list = text;
                answer
            }
        }
    }

    /// Add an entry with the fields of `base` and those `fill` puts in it.
    pub(super) fn push_onto<T>(
        &mut self,
        base: &impl Serialize,
        fill: impl FnOnce(&mut Fields) -> T,
    ) -> T {
        match self {
            Self::Tree(list) => {
                let Ok(Value::Object(base)) = serde_json::to_value(base) else {
                    unreachable!("an entry of a list holds named fields");
                };
                let mut fields = Fields::Tree(base);
                let answer = fill(&mut fields);
                list.push(fields.into_value());
                answer
            }
            Self::Text(list) => {
                let mut text = std::mem::take(list);
                if text.len() > 1 {
                    text.push(b',');
                }
                write_value(&mut text, base);
                // Its closing brace, which goes after what `fill` adds.
                text.pop();
                let mut fields = Fields::Text(text);
                let answer = fill(&mut fields);
                let Fields::Text(mut text) = fields else {
                    unreachable!("text stays text");
                };
                text.push(b'}');
                *list = text;
                answer
            }
        }
    }

    /// What the document holds under `key`: the list, or nothing when its text
    /// goes there afterwards ([`super::write_document`]).
    pub(super) fn answer(self, key: &'static str) -> Value {
        match self {
            Self::Tree(list) => Value::Array(list),
            Self::Text(mut text) => {
                text.push(b']');
                super::hand_over(key, text);
                Value::Null
            }
        }
    }
}

impl Fields {
    pub(super) fn put(&mut self, name: &str, value: impl Serialize) {
        match self {
            Self::Tree(fields) => {
                let value = serde_json::to_value(value).unwrap_or(Value::Null);
                fields.insert(name.to_string(), value);
            }
            Self::Text(text) => {
                write_name(text, name);
                write_value(text, &value);
            }
        }
    }

    /// Put a field that holds the fields `fill` puts in it.
    pub(super) fn group(&mut self, name: &str, fill: impl FnOnce(&mut Fields)) {
        match self {
            Self::Tree(fields) => {
                let mut inner = Fields::Tree(Map::new());
                fill(&mut inner);
                fields.insert(name.to_string(), inner.into_value());
            }
            Self::Text(text) => {
                write_name(text, name);
                text.push(b'{');
                fill(self);
                if let Self::Text(text) = self {
                    text.push(b'}');
                }
            }
        }
    }

    pub(super) fn into_value(self) -> Value {
        match self {
            Self::Tree(fields) => Value::Object(fields),
            Self::Text(_) => Value::Null,
        }
    }
}

/// `name` is one of this crate's own words, which need no escaping.
fn write_name(text: &mut Vec<u8>, name: &str) {
    if text.last() != Some(&b'{') {
        text.push(b',');
    }
    text.push(b'"');
    text.extend_from_slice(name.as_bytes());
    text.extend_from_slice(b"\":");
}

/// Writing to memory fails only for a value JSON has no form for.
pub(super) fn write_value(text: &mut Vec<u8>, value: &impl Serialize) {
    let start = text.len();
    if serde_json::to_writer(&mut *text, value).is_err() {
        text.truncate(start);
        text.extend_from_slice(b"null");
    }
}
