//! A seat assigned Science that trails in a duel plays another victory instead
//! (2026-12-25). With three players or more it stays on Science.
//! MoonshotFactory and RunUpTheScore are the strategies this is for.
//!
//! It leaves for the victory a stalled conquest takes there
//! ([`AdvancedAi::stalled_duel_lane`]):
//!
//! - **Diplomacy**, where that decides a duel, from [`FROM_PERCENT`] to
//!   [`UNTIL_PERCENT`] of the clock, turns 75 to 125, on the first turn the rival
//!   makes as much science a turn (67 of 139 won against 37 of 137 that stayed).
//!   The technologies in `leads_outright` do not count here: a native seat's view
//!   holds none of a rival's.
//! - **Culture** with Religion closed, whatever the standing (2026-12-26), at every
//!   difficulty: on the same maps that won 175 of 300 duels at Prince against 106 for
//!   a seat that stayed while it led, and 81 of 200 at Emperor against 54.
//!
//! With only Diplomacy closed it stays.
//!
//! **With three players or more it stays** (2026-12-31). On level terms it used to
//! leave for Culture, and from 2026-12-27 for Diplomacy with every victory open and
//! three to six players. Both had won more when they were measured. Then tables began
//! to vote against whoever is about to win the World Congress (#13038), and Culture
//! came to decide few games. On the same maps, both ways at every table, staying won
//! 20 to 37 more of 100 in every lobby played. `docs/VICTORY_GENES.md`, section 12,
//! has the tables.

use super::*;

/// The shares of the clock between which a trailing seat may leave.
pub(super) const FROM_PERCENT: u32 = 30;
pub(super) const UNTIL_PERCENT: u32 = 50;

impl AdvancedAi {
    pub(super) fn leave_a_trailing_science_race(&mut self, g: &Game, pid: usize) {
        // EXPERIMENT, never merged: at a big table every other Science seat turns to
        // the industrial plan at turn 75, as the league player does
        // (`src/ffa/player/races.rs`, `stay_with_industry`).
        if g.turn == 75
            && g.seed == u64::MAX // off in this version
            && pid % 2 == 0
            && self.victory_target == Some(VictoryTarget::Science)
            && Self::the_space_race_decides(g, pid)
            && !g.at_war_with_a_major(pid)
        {
            let us = g.empire_reading(pid);
            let theaters = g
                .player_city_ids(pid)
                .iter()
                .filter(|id| {
                    g.city_has_district_family(&g.cities[id], crate::name!("theater_square"))
                })
                .count();
            if us.culture < 1.2 * us.science && theaters < 2 {
                self.play_industry_first();
            }
        }
        if self.victory_target != Some(VictoryTarget::Science)
            || self.chose_its_lane
            || self.keeps_its_assignment
            // ProdMaxxer names its victory at turn 120 and keeps it.
            || self.plays_industry_first
            || super::battle_planner::mirrored_board(g, pid)
        {
            return;
        }
        let Some(lane) = self.stalled_duel_lane(g, pid) else {
            return;
        };
        let clock = g.game_speed.turn_limit();
        if !(FROM_PERCENT * clock..=UNTIL_PERCENT * clock).contains(&(100 * g.turn)) {
            return;
        }
        let standing = Self::science_standing(g, pid);
        // Culture wins a duel without Religion before a lead in science does.
        if standing.leads_outright() && lane != VictoryTarget::Culture {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Leaving the Science race for {}", lane.as_str();
               "turn {}: {:.0} science a turn against the field's {:.0}, {} techs against {}",
               g.turn, standing.own_science, standing.best_rival_science,
               standing.own_techs, standing.best_rival_techs);
        self.retarget(lane);
    }
}

#[cfg(test)]
mod tests;
