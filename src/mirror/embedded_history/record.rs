//! One projection for cached and uncached boards. The keys cover era, climate,
//! dedications, Great Person ownership, rival positions for combat previews and
//! the declaration ledger's adjacency of turn and unit_maintenance_discount.

use serde_json::Value;
/// The receipt ledger needs identity and frame stamps. The other fields
/// below are the exact observations retained after a turn settles. Deserialize
/// just those fields, skipping e.g. the complete nested build and route menus.
/// An explicit null remains distinguishable from an absent member.
fn present<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

macro_rules! projection {
    ($name:ident { $($field:ident: $ty:ty),* $(,)? }) => {
        #[derive(serde::Deserialize, serde::Serialize)]
        pub(super) struct $name {
            $(
                #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
                $field: Option<$ty>,
            )*
        }
    };
}

projection!(Record {
    ctx: Value, kind: Value, run: Value, turn: u32, frame: Value,
    unit_maintenance_discount: Value, world_era: Value, climate: Value,
    boosted_techs: Value, boosted_civics: Value,
    cities: Vec<City>, rivals: Vec<Rival>,
});
projection!(City {
    id: Value, name: Value, original_owner: Value, buildings: Value, districts: Vec<District>,
});
projection!(District {
    r#type: Value,
    x: Value,
    y: Value,
    complete: Value
});
projection!(Rival { player: Value, government: Value, units: Vec<Unit>, cities: Vec<Point> });
projection!(Unit {
    x: Value,
    y: Value,
    class: Value,
    combat: Value,
    embarked: Value
});
projection!(Point { x: Value, y: Value });

impl Record {
    pub(super) fn evidence(self, line: &str, turn: u32) -> Option<(Value, String)> {
        if self.kind.as_ref()?.as_str() != Some("state") || self.turn != Some(turn) {
            return None;
        }
        let mut value = serde_json::to_value(self).ok()?;
        // ArrivalLog reads just these keys on a state boundary.
        let receipt = Value::Object(
            ["ctx", "kind", "run", "turn", "frame"]
                .into_iter()
                .filter_map(|k| value.get(k).map(|v| (k.to_string(), v.clone())))
                .collect(),
        );
        value.as_object_mut()?.remove("ctx");
        let mut text = value.to_string();
        // era_history's lexical filter distinguishes compact exports from spaced
        // relays. Do not make an old relay row newly eligible by re-encoding it.
        if let Some(era) = value["world_era"].as_u64() {
            let key = "\"world_era\":";
            let literal = format!("{key}{era}");
            if !line.contains(&literal) {
                if let Some(at) = text.rfind(&literal) {
                    text.insert(at + key.len(), ' ');
                }
            }
        }
        Some((receipt, text))
    }
}
