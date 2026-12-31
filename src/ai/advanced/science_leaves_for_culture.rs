//! A seat assigned Science that trails in the race plays Culture instead
//! (2026-12-25). MoonshotMaxxer is the strategy this is for.
//!
//! On level terms a Culture victory lands about 20 turns before a Science one
//! (around turn 156 against turn 175 Online), so a Science seat that is not
//! even ahead in science has no race to win. From [`FROM_PERCENT`] to
//! [`UNTIL_PERCENT`] of the clock, turns 75 to 125, it leaves on the first turn
//! a rival it has met makes as much science a turn. One that keeps its lead plays
//! Science to the end. The technologies in `leads_outright` do not count here: a
//! native seat's view holds none of a rival's. Counting the number the game shows
//! for each met rival sent 95% of the seats to Culture instead of 79% and won 58
//! of 343 against 41 of 346, within chance (z +1.9).
//!
//! Leaving at turn 75 whatever the standing won more still, and would have made
//! the strategy another Culture one. Waiting for turn 100 gained nothing.
//! `docs/VICTORY_GENES.md`, section 12, has the tables.
//!
//! In a duel it leaves for the victory a stalled conquest takes there
//! ([`AdvancedAi::stalled_duel_lane`]). On the same reading for Diplomacy, where
//! that decides a duel (67 of 139 won against 37 of 137 that stayed). For Culture
//! with Religion closed, **whatever the standing** (2026-12-26), at every
//! difficulty: on the same maps that won 175 of 300 duels at Prince against 106 for
//! a seat that stayed while it led, and 81 of 200 at Emperor against 54. With only
//! Diplomacy closed it stays.
//!
//! Larger tables only at Prince and below: above it Science holds its own there.
//! With three civilizations it won 85 of 335 against 43 of 368 that stayed. In
//! teams and on a live board nothing changes.
//!
//! **With every victory open and three to six players it stays** (2026-12-31).
//! From 2026-12-27 it left for Diplomacy there. Since then tables vote against
//! whoever is about to win the World Congress (#13038), and of 640 six-player games
//! 58 ended by Diplomacy where 361 of 640 had. On the same maps, both at every
//! table, RunUpTheScore won 36 of 100 six-player games staying and 10 leaving (640).
//! It and MoonshotMaxxer together won 21 to 29 more of 100 with three, four and five
//! players (400 maps each).
//!
//! **With six civilizations and Diplomacy closed it stays** (2026-12-27). A Rock
//! Band's concert pays less since #11413, and Culture decides fewer games: on the
//! same 300 maps a seat that stayed won 56 and one that left for Culture 46.
//!
//! **Among ten or more it stays too** (2026-12-30,
//! [`AdvancedAi::the_space_race_decides`]). Nearly nine in ten left there, and few
//! of those won.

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
        let lane = match Self::rivals_without_teams(g, pid) {
            Some(1) => self.stalled_duel_lane(g, pid),
            // Where a stalled conquest goes to Diplomacy, this seat stays.
            Some(2..) if self.a_race_given_up_goes_to_diplomacy(g, pid) => None,
            Some(5) if !g.victory_conditions.diplomatic => None,
            _ if Self::the_space_race_decides(g, pid) => None,
            Some(2..) if Self::on_level_terms(g) && g.victory_conditions.culture => {
                Some(VictoryTarget::Culture)
            }
            _ => None,
        };
        let Some(lane) = lane else {
            return;
        };
        let clock = g.game_speed.turn_limit();
        if !(FROM_PERCENT * clock..=UNTIL_PERCENT * clock).contains(&(100 * g.turn)) {
            return;
        }
        let standing = Self::science_standing(g, pid);
        // Culture wins a duel without Religion before a lead in science does.
        let duel_for_culture =
            lane == VictoryTarget::Culture && Self::rivals_without_teams(g, pid) == Some(1);
        if standing.leads_outright() && !duel_for_culture {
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
