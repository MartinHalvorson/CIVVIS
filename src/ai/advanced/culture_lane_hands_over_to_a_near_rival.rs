//! `culture-lane-hands-over-to-a-near-rival`: a Culture-target seat with a
//! major rival's city within [`CULTURE_NEAR_RIVAL_TILES`] of its capital in
//! the opening takes the Science lane.
//!
//! **Why (live 6-player Continents Deity against the vanilla Firaxis AI, the
//! T11 ladder of 2026-12-08..12, 97 games).** The Culture lane won 0 of 34
//! and was eliminated in 11. The Science lane won 7 of 53 and was eliminated
//! in 2. The difference is the neighbour. Reading each game's export at turn
//! 40 (a major rival's city within ten tiles of our capital, or not):
//!
//! | Lane | Rival city within 10 | Eliminated | Won |
//! |---|---|---|---|
//! | Culture | yes (10) | 7 | 0 |
//! | Culture | no (7) | 1 | 0 |
//! | Science | yes (15) | 2 | 4 |
//! | Science | no (33) | 0 | 3 |
//!
//! The Culture seat's army falls behind from turn 75: a median 0.40 of the
//! strongest met rival's power at turn 75 and 0.33 at turn 100, against 0.42
//! and 0.57 for the Science seat, with one city fewer. The live AI declares
//! on a weak neighbour: at peace with a major holding a city within ten tiles
//! of ours, 1.46 declarations per 100 rival-turns below 0.45 of its power and
//! 0.14 at 0.7 or more (`advanced/culture_past_the_deterrent.rs`, 11-10). And
//! the Culture lane has no win to protect at this level.
//!
//! **What it does.** Once a turn, before the turn reads its target: a seat
//! whose target is Culture, with Science enabled, through standard turn
//! [`CULTURE_HANDOVER_LAST_STANDARD`] (live turn 60 at Online), retargets to
//! Science when a met major rival, alive and not a free city, holds a city
//! within [`CULTURE_NEAR_RIVAL_TILES`] tiles of our capital. The retarget is
//! permanent, as `religion-lane-hands-over`'s is. Far from every rival, or
//! later, nothing changes. Off, nothing changes.
//!
//! **`deity-culture-lane-takes-science`** (the wider rule). At Deity a
//! Culture-target seat with Science enabled takes Science on its first turn,
//! wherever its neighbours stand. Every live vanilla Deity game on a Small
//! map in the ledger (T11, 2026-12-05..16, 223 games): the Culture lane won
//! 0 of 53 and was eliminated in 13, every day the lane was drawn. The Science
//! lane won 26 of 131 (19 Diplomatic victories in 41 games with Diplomacy on,
//! 7 Science victories in 90 with it off) and was eliminated in 11. Below
//! Deity nothing changes.

use super::*;

/// The distance, in tiles, from our capital at which a rival city makes the
/// neighbour: the measure the live census above read at turn 40.
pub(crate) const CULTURE_NEAR_RIVAL_TILES: i32 = 10;

/// The last standard turn the hand-over reads: live turn 60 at Online speed,
/// after the census's turn-40 reading and before the Culture seat's army falls
/// behind (turn 75).
pub(crate) const CULTURE_HANDOVER_LAST_STANDARD: u32 = 120;

impl AdvancedAi {
    /// The met major rival with a city nearest our capital, within
    /// [`CULTURE_NEAR_RIVAL_TILES`], and that city's distance. `None` with no
    /// capital or no such city.
    pub(super) fn culture_near_rival(g: &Game, pid: usize) -> Option<(usize, i32)> {
        let capital = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| &g.cities[&cid])
            .find(|city| city.is_capital && city.original_owner == pid)?
            .pos;
        g.cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && g.players.get(city.owner).is_some_and(|owner| {
                        owner.alive
                            && !owner.is_minor
                            && !owner.is_barbarian
                            && !owner.is_free_city
                            && g.has_met(pid, owner.id)
                    })
            })
            .map(|city| (city.owner, g.wdist(capital, city.pos)))
            .filter(|(_, tiles)| *tiles <= CULTURE_NEAR_RIVAL_TILES)
            .min_by_key(|(owner, tiles)| (*tiles, *owner))
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    /// A no-op with both genes off, on any other target, or without Science;
    /// under `culture-lane-hands-over-to-a-near-rival` alone, also past the
    /// window or with no near rival.
    pub(super) fn hand_over_a_threatened_culture_lane(&mut self, g: &Game, pid: usize) {
        if !(self.culture_lane_hands_over_to_a_near_rival || self.deity_culture_lane_takes_science)
            || self.victory_target != Some(VictoryTarget::Culture)
            || !g
                .victory_conditions
                .is_enabled(VictoryTarget::Science.as_str())
        {
            return;
        }
        if self.deity_culture_lane_takes_science && g.difficulty == "deity" {
            think!(self.journal(), Strategy, Strategy,
                   "Handing the Culture lane to Science";
                   "deity-culture-lane-takes-science: turn {}; at Deity the Culture lane won 0 of 53 live games",
                   g.turn);
            self.retarget(VictoryTarget::Science);
            return;
        }
        if !self.culture_lane_hands_over_to_a_near_rival
            || g.turn > g.standard_duration(CULTURE_HANDOVER_LAST_STANDARD)
        {
            return;
        }
        let Some((rival, tiles)) = Self::culture_near_rival(g, pid) else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
               "Handing the Culture lane to Science";
               "culture-lane-hands-over-to-a-near-rival: turn {}, a city of player {} stands {} tiles from our capital",
               g.turn, rival, tiles);
        self.retarget(VictoryTarget::Science);
    }
}

#[cfg(test)]
mod tests;
