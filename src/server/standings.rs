//! Whole-empire figures and rival names for a Civ VI playtest window. These live on the
//! server's mirror table, outside both the decision snapshot and the Game.

use crate::mirror::{
    civvis_civ_name, host_major_seat_map, latest_state_range, read_events, StateSnapshot,
};
use crate::obs::round1;
use crate::strategies::{self, Chassis, LiveLane};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// Indexed by model seat after the local host player has been rotated to zero.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Standings {
    turn: u32,
    rows: BTreeMap<usize, Value>,
}

impl Standings {
    /// Only the display executable calls this. Pair the companion with its
    /// exact state, including replans and a final snapshot on the same turn.
    pub fn from_events(path: &Path, state: &StateSnapshot, majors: usize) -> Self {
        let Ok(raw) = read_events(path) else {
            return Self::default();
        };
        let seats = host_major_seat_map(state, majors);
        let mut table = Self {
            turn: state.turn.max(1),
            ..Self::default()
        };
        let Some(((start, _), stamp)) = latest_state_range(&raw, None) else {
            return table;
        };
        if stamp != (state.turn, state.frame) {
            return table;
        }
        if let Some(event) = raw[..start]
            .lines()
            .rev()
            // Accessor failures can log a diagnostic while the state table
            // is being assembled. Never reach through a previous board.
            .take_while(|line| !line.contains("\"state\""))
            .find(|line| line.contains("\"mirror_standings\""))
            .and_then(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|e| {
                e["kind"] == "mirror_standings"
                    && e["turn"] == state.turn
                    && e["frame"] == state.frame
                    && e["local_player"] == state.seat.local_player
            })
        {
            for row in event["rows"].as_array().into_iter().flatten() {
                let Some(host) = row["player"].as_u64() else {
                    continue;
                };
                if let Some(&seat) = seats.get(&(host as usize)) {
                    table.rows.insert(seat, row.clone());
                }
            }
        }
        // Older control builds omitted rival Production and Food. The
        // harness's turn record can still supply whole-empire Production
        // (integer build-queue yields). Never use it over exact city yields.
        let mut restart = None;
        for rival in &state.rivals {
            let Some(&seat) = seats.get(&rival.player) else {
                continue;
            };
            let stats = &rival.public_stats;
            if table.rows.contains_key(&seat) || stats.city_count.is_none() {
                continue;
            }
            let production = stats.production.filter(|p| *p >= 0.0).or_else(|| {
                let totals = restart.get_or_insert_with(|| restart_production(&raw, state));
                totals[rival.player.to_string()].as_f64()
            });
            let food = stats.food.filter(|f| *f >= 0.0);
            let surplus = food
                .zip(stats.population)
                .zip(stats.city_count)
                .filter(|&((_, pop), count)| count > 0 && pop >= 0)
                .map(|((food, pop), count)| (food - 2.0 * pop as f64) / count as f64);
            table.rows.insert(
                seat,
                json!({
                    "production": production, "food": food, "avg_food_surplus": surplus,
                    "military": rival.military, "score": rival.score,
                }),
            );
        }
        table
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Resolve only assignments the observer recorded for this board. A
    /// Workshop opening is a roster key. A Dev Hot Seat worker was launched
    /// with a victory lane. Neither borrows a site rating or build date.
    pub(super) fn rival_seat(
        &self,
        game: &crate::game::Game,
        seat: usize,
        mod_label: Option<&str>,
    ) -> Value {
        let row = self.rows.get(&seat).filter(|_| self.turn == game.turn);
        if let Some(lane) = row
            .filter(|_| mod_label.is_none())
            .and_then(|r| r["hotseat_lane"].as_str())
            .and_then(LiveLane::from_id)
        {
            return strategies::live_seat_json(
                Some(lane),
                strategies::seat_level(game, seat),
                None,
            );
        }
        let name = row
            .filter(|_| mod_label == Some("CIVVIS AI fix"))
            .and_then(|r| r["civvis_opening"].as_str())
            .and_then(|id| {
                strategies::ROSTER
                    .iter()
                    .find(|agent| agent.id == id && agent.chassis == Chassis::Deployment)
            })
            .map(|agent| strategies::civvis_name(agent.handle, None));
        strategies::civ6_ai_seat_json(&game.difficulty, name.as_deref().or(mod_label))
    }

    /// Patch only the fields the standings display. In particular, contact,
    /// vision, the map, individual rosters and AI observations never change.
    pub(crate) fn apply(&self, turn: u32, player: &mut Value) {
        if self.turn != turn || player["is_minor"] == true || player["is_barbarian"] == true {
            return;
        }
        let Some(row) = player["id"]
            .as_u64()
            .and_then(|id| self.rows.get(&(id as usize)))
        else {
            return;
        };
        if let Some(civ) = row["civ"].as_str().and_then(civvis_civ_name) {
            player["civ"] = json!(civ);
        }
        if let Some(alive) = row["alive"].as_bool() {
            player["alive"] = json!(alive);
            player["mirror_standing"] = json!(true);
        }
        if let Some(age @ ("heroic" | "golden" | "normal" | "dark")) = row["age"].as_str() {
            player["age"] = json!(age);
        }
        if let Some(founded) = row["founded_religion_exists"].as_bool() {
            player["founded_religion_exists"] = json!(founded);
        }
        for key in [
            "cities",
            "population",
            "score",
            "military",
            "unit_count",
            "military_unit_count",
            "nuclear_devices",
            "thermonuclear_devices",
            "suzerain_count",
            "wonder_count",
            "domestic_tourists",
            "foreign_tourists",
        ] {
            if let Some(value) = row[key].as_f64().filter(|v| *v >= 0.0) {
                player[key] = json!(value.round() as i64);
            }
        }
        for key in [
            "gold",
            "gold_per_turn",
            "faith",
            "tourism_per_turn",
            "avg_loyalty_per_turn",
            "avg_housing_surplus",
            "avg_amenity_surplus",
            "p10_amenity_surplus",
        ] {
            if let Some(value) = row[key].as_f64() {
                player[key] = json!(round1(value));
            }
        }
        for (source, key) in [
            ("science", "science"),
            ("culture", "culture"),
            ("faith_per_turn", "faith"),
        ] {
            if let Some(value) = row[source].as_f64().filter(|v| *v >= 0.0) {
                player["yields"][key] = json!(round1(value));
            }
        }
        // The map may have only some of the cities. A missing reading is
        // distinct from zero. Gross Gold is separate from the net GPT above.
        for (source, key) in [
            ("production", "production"),
            ("food", "food"),
            ("gold_yield", "gold"),
        ] {
            player["yields"][key] = json!(row[source].as_f64().filter(|v| *v >= 0.0).map(round1));
        }
        player["avg_food_surplus"] = json!(row["avg_food_surplus"].as_f64().map(round1));
    }
}

fn restart_production(raw: &str, state: &StateSnapshot) -> Value {
    raw.lines()
        .rev()
        .filter(|line| line.contains("\"major_production\""))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|e| {
            e["kind"] == "turn"
                && e["turn"] == state.turn
                && e["local_player"] == state.seat.local_player
        })
        .map(|mut e| e["major_production"].take())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
