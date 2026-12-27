//! One projection for cached and uncached boards: what is still read of a board
//! after its turn. The keys cover era, climate, the declaration ledger's
//! adjacency of turn and unit_maintenance_discount, and the rivals' positions
//! for combat previews. Cities, boosts and prizes are read once, while the
//! board is whole (`dedication_history`, `great_people_used`, `competition_prizes`).

use super::super::dedication_history::{City, Observation};
use serde_json::Value;
use std::collections::BTreeSet;

/// The receipt ledger needs identity and frame stamps. The other fields
/// below are the exact observations retained after a turn settles. Deserialize
/// just those fields, skipping e.g. the complete nested build and route menus.
/// An explicit null remains distinguishable from an absent member.
fn present<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// The members of a kept row are written as they stand here, by name.
macro_rules! projection {
    ($name:ident { $($field:ident: $ty:ty),* $(,)? } $($read:ident: $once:ty),*) => {
        #[derive(serde::Deserialize, serde::Serialize)]
        pub(super) struct $name {
            $(
                #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
                $field: Option<$ty>,
            )*
            $(
                #[serde(default, skip_serializing)]
                $read: Option<$once>,
            )*
        }
    };
}

projection!(Record {
    climate: Value, frame: Value, kind: Value, rivals: Vec<Rival>, run: Value, turn: u32,
    unit_maintenance_discount: Value, world_era: Value,
} ctx: Value, boosted_techs: BTreeSet<String>, boosted_civics: BTreeSet<String>, cities: Vec<City>);
projection!(Rival { cities: Vec<Point>, government: Value, player: Value, units: Vec<Unit> });
projection!(Unit {
    class: Value,
    combat: Value,
    embarked: Value,
    x: Value,
    y: Value
});
projection!(Point { x: Value, y: Value });

impl Record {
    /// The turn of the board, if this is one.
    pub(super) fn board(&self) -> Option<u32> {
        let kind = self.kind.as_ref()?.as_str()?;
        self.turn.filter(|_| kind == "state")
    }

    /// `ArrivalLog` reads just these keys on a state boundary.
    pub(super) fn receipt(&self) -> Value {
        let keys = [
            ("ctx", self.ctx.clone()),
            ("kind", self.kind.clone()),
            ("run", self.run.clone()),
            ("turn", self.turn.map(Value::from)),
            ("frame", self.frame.clone()),
        ];
        let said = keys
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_string(), value?)));
        Value::Object(said.collect())
    }

    /// The row that stands for the board on `line` once its turn is over. The
    /// rivals are on it only where a combat preview was `asked` for.
    pub(super) fn text(&mut self, line: &str, asked: bool) -> Option<String> {
        if !asked {
            self.rivals = None;
        }
        let mut text = serde_json::to_string(self).ok()?;
        // era_history's lexical filter distinguishes compact exports from spaced
        // relays. Do not make an old relay row newly eligible by re-encoding it.
        if let Some(era) = self.world_era.as_ref().and_then(Value::as_u64) {
            let key = "\"world_era\":";
            let literal = format!("{key}{era}");
            // It is one of the last members, and a board is long.
            if line.rfind(&literal).is_none() {
                if let Some(at) = text.rfind(&literal) {
                    text.insert(at + key.len(), ' ');
                }
            }
        }
        Some(text)
    }

    /// What `dedication_history` reads of the board, as it would read it itself.
    pub(super) fn observation(self) -> Option<Observation> {
        Some(Observation {
            kind: self.kind?.as_str()?.to_string(),
            run: match self.run {
                Some(run) => run.as_str()?.to_string(),
                None => String::new(),
            },
            turn: self.turn?,
            world_era: match self.world_era {
                None | Some(Value::Null) => None,
                Some(era) => Some(era.as_i64()?),
            },
            boosted_techs: self.boosted_techs,
            boosted_civics: self.boosted_civics,
            cities: self.cities,
        })
    }
}
