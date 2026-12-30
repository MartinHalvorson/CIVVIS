//! Browser request envelope, also compiled on native hosts for protocol tests.

use std::borrow::Cow;

#[derive(Default, serde::Deserialize)]
pub(super) struct WasmRequestEnvelope<'a> {
    #[serde(borrow, default, deserialize_with = "optional_text")]
    pub(super) method: Option<Cow<'a, str>>,
    #[serde(borrow, default, deserialize_with = "optional_text")]
    pub(super) path: Option<Cow<'a, str>>,
    #[serde(borrow, default, deserialize_with = "optional_text")]
    pub(super) body: Option<Cow<'a, str>>,
    #[serde(default)]
    pub(super) seed: Option<u64>,
}

// Serde's borrow helper applies to a direct Cow field. On Option<Cow>
// it only constrains the lifetime, and even an unescaped string is copied.
fn optional_text<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Cow<'de, str>>, D::Error> {
    #[derive(serde::Deserialize)]
    struct Text<'a>(#[serde(borrow)] Cow<'a, str>);

    <Option<Text> as serde::Deserialize>::deserialize(deserializer).map(|v| v.map(|s| s.0))
}

#[cfg(test)]
mod tests;
