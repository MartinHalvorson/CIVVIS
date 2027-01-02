//! Whole-empire figures and rival names for a Civ VI playtest window. These live on the
//! server's mirror table, outside both the decision snapshot and the Game.

use crate::game::Game;
use crate::game_elo::{self, civ6, Forecast};
use crate::mirror::{
    civvis_civ_name, host_major_seat_map, latest_state_range, read_events, StateSnapshot,
};
use crate::obs::round1;
use crate::strategies::{self, Chassis, LiveLane};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// What `tools/civ6_control/rival_mods.py` calls our own Workshop item.
const AI_FIX: &str = "CIVVIS AI fix";

/// Indexed by model seat after the local host player has been rotated to zero.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Standings {
    turn: u32,
    rows: BTreeMap<usize, Value>,
    /// What Game Elo reads of us and of each rival we have met.
    #[serde(default)]
    figures: BTreeMap<usize, civ6::Figures>,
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
        table.figures = figures(state, &seats);
        let Some(((start, _), stamp)) = latest_state_range(&raw, None) else {
            return table;
        };
        if stamp != (state.turn, state.frame) {
            return table;
        }
        // Our own production is known to a build that did not export it too.
        if let Some(own) = table.figures.get_mut(&0) {
            let told =
                || restart_production(&raw, state)[state.seat.local_player.to_string()].as_f64();
            own.production = own.production.or_else(told);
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
            .filter(|_| mod_label == Some(AI_FIX))
            .and_then(|r| r["civvis_opening"].as_str())
            .and_then(|id| {
                strategies::ROSTER
                    .iter()
                    .find(|agent| agent.id == id && agent.chassis == Chassis::Deployment)
            })
            .map(|agent| strategies::civvis_name(agent.handle, None));
        strategies::civ6_ai_seat_json(&game.difficulty, name.as_deref().or(mod_label))
    }

    /// Whether our agent plays this rival: every one under our own Workshop item, and at
    /// a Hot Seat table each seat a worker of ours was launched for.
    fn ours(&self, seat: usize, mod_label: Option<&str>) -> bool {
        let worker = |row: &Value| row["hotseat_lane"].is_string();
        seat != 0 && (mod_label == Some(AI_FIX) || self.rows.get(&seat).is_some_and(worker))
    }

    /// The forecast of Game Elo for every major, keyed by model seat. `None` for a board
    /// the model was not fitted to: a later start, a team game, or a recording that says
    /// too little.
    pub(super) fn forecast(
        &self,
        game: &Game,
        mod_label: Option<&str>,
    ) -> Option<BTreeMap<usize, Forecast>> {
        if self.turn != game.turn || game.start_era != 0 || !self.figures.contains_key(&0) {
            return None;
        }
        let majors: Vec<_> = game.players.iter().filter(|seat| seat.is_major()).collect();
        if majors.iter().any(|seat| seat.team.is_some()) {
            return None;
        }
        let winners = game.winning_players();
        let stretch = game_elo::stretch(game);
        let seats: Option<Vec<civ6::Seat>> = majors
            .iter()
            .map(|seat| {
                let row = self.rows.get(&seat.id);
                let level = strategies::seat_level(game, seat.id);
                Some(civ6::Seat {
                    figures: self.figures.get(&seat.id).map(|told| civ6::Figures {
                        arrives: told.arrives.map(|turns| turns / stretch),
                        ..*told
                    }),
                    alive: row
                        .and_then(|row| row["alive"].as_bool())
                        .unwrap_or(seat.alive),
                    level: if seat.id == 0 { None } else { Some(level?) },
                    ours: self.ours(seat.id, mod_label),
                    won: winners.contains(&seat.id),
                })
            })
            .collect();
        let table = civ6::table_with_victories(
            f64::from(game.turn) / stretch,
            &seats?,
            game.victory_conditions,
        )?;
        Some(majors.iter().map(|seat| seat.id).zip(table).collect())
    }

    /// The chance of winning every major sat down with, keyed by model seat. `None` where
    /// nothing was measured: a later start or a team game.
    pub(super) fn start(
        &self,
        game: &Game,
        mod_label: Option<&str>,
    ) -> Option<BTreeMap<usize, f64>> {
        let majors: Vec<_> = game.players.iter().filter(|seat| seat.is_major()).collect();
        if game.start_era != 0 || majors.iter().any(|seat| seat.team.is_some()) {
            return None;
        }
        let levels: Option<Vec<(Option<usize>, bool)>> = majors
            .iter()
            .map(|seat| match seat.id {
                0 => Some((None, false)),
                rival => Some((
                    Some(strategies::seat_level(game, rival)?),
                    self.ours(rival, mod_label),
                )),
            })
            .collect();
        let chances = civ6::start(&levels?)?;
        Some(majors.iter().map(|seat| seat.id).zip(chances).collect())
    }

    /// Whether the board has the figures of anybody but our own seat.
    pub(super) fn shows_a_rival(&self) -> bool {
        self.figures.keys().any(|seat| *seat != 0)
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

/// The figures the fit was made of (`tools/game_elo/civ6.py`, `seat_of`). What a
/// recording does not say is not a number or below nought, and counts as nothing.
fn figures(
    state: &StateSnapshot,
    seats: &BTreeMap<usize, usize>,
) -> BTreeMap<usize, civ6::Figures> {
    let told = |value: f64| if value > 0.0 { value } else { 0.0 };
    let space = |launched: &Option<Vec<String>>, points: f64, needed: f64| {
        launched.as_ref().map_or(0, Vec::len) as f64 / 4.0 + told(points) / told(needed).max(1.0)
    };
    let arrives = |points: f64, needed: f64, speed: f64| {
        (needed > 0.0 && speed > 0.0).then(|| (told(needed - told(points)) / speed).ceil())
    };
    let tourists =
        |visitors: f64, needed: Option<i64>| told(visitors) / needed.unwrap_or(0).max(1) as f64;
    let us = &state.public_stats;
    let mut out = BTreeMap::from([(
        0,
        civ6::Figures {
            score: state.score as f64,
            military: told(state.military),
            cities: us
                .city_count
                .map_or(state.cities.len() as f64, |held| held as f64),
            techs: state.techs.len() as f64,
            production: us.production,
            gold: state.gold_per_turn.unwrap_or(0.0),
            science: state.science.unwrap_or(0.0),
            culture: state.culture.unwrap_or(0.0),
            diplomacy: state.dvp.unwrap_or(0) as f64,
            tourists: tourists(state.foreign_tourists, state.culture_tourists_required),
            space: space(
                &state.science_projects,
                state.science_victory_points,
                state.science_victory_points_needed,
            ),
            arrives: arrives(
                state.science_victory_points,
                state.science_victory_points_needed,
                state.science_victory_points_per_turn,
            ),
        },
    )]);
    for rival in &state.rivals {
        let (Some(&seat), Some(cities)) = (seats.get(&rival.player), rival.public_stats.city_count)
        else {
            continue;
        };
        out.insert(
            seat,
            civ6::Figures {
                score: rival.score as f64,
                military: told(rival.military),
                cities: cities as f64,
                techs: told(rival.techs),
                production: rival.public_stats.production,
                gold: told(rival.gold_per_turn),
                science: told(rival.science),
                culture: told(rival.culture),
                diplomacy: rival.dvp.unwrap_or(0) as f64,
                tourists: tourists(rival.foreign_tourists, rival.culture_tourists_required),
                space: space(
                    &rival.science_projects,
                    rival.science_victory_points,
                    rival.science_victory_points_needed,
                ),
                arrives: arrives(
                    rival.science_victory_points,
                    rival.science_victory_points_needed,
                    rival.science_victory_points_per_turn,
                ),
            },
        );
    }
    out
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
