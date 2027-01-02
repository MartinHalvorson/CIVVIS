//! `deity-culture-lane-takes-science`: at Deity a Culture-target seat with
//! Science enabled takes the Science lane on its first turn, wherever its
//! neighbours stand.
//!
//! **Why.** Every live vanilla Deity game on a Small map in the ledger (T11,
//! 2026-12-05..16, 223 games): the Culture lane won 0 of 53 and was
//! eliminated in 13, every day the lane was drawn. The Science lane won 26 of
//! 131 (19 Diplomatic victories in 41 games with Diplomacy on, 7 Science
//! victories in 90 with it off) and was eliminated in 11.
//!
//! The Deity retarget is permanent, as `religion-lane-hands-over`'s is.
//!
//! **At a large table whose rivals hold a bonus it goes too, with no gene**
//! (2026-12-29, [`AdvancedAi::culture_is_hopeless_at_a_large_table`]). A Culture
//! victory needs more visitors than the most cultured player keeps at home, and
//! eight or more players with a bonus raise that bar faster than one seat can
//! climb. `docs/eval/2026-12-29-large-table-lanes.md` has the games.
//! So does a Culture seat of the Workshop mod at such a table, at every level and
//! with Barbarians, where another CIVVIS rival plays too (`docs/CIV6_WORKSHOP.md`,
//! "At a large table CultureShock plays for Science").
//!
//! **In a league game it comes back** (2027-01-01, [`AdvancedAi::culture_waits_here`]).
//! With the BBG rules and rivals who hold a bonus, a Culture seat at such a table plays
//! for Science until [`CULTURE_FROM_ONLINE_TURN`] and for Culture from then on. By that
//! turn the seat has the cities and the Campuses that pay for a late race, and hardly
//! anything that brings Tourism can be built before it.
//! `docs/eval/2027-01-01-culture-at-a-table-of-ten.md` has the games.
//!
//! **In the Arena it builds up first** ([`AdvancedAi::open_science_for_culture`]).
//! On level terms with four to six players, CultureShock can afford to wait
//! longer for its first Theater Squares. The extra production pays for the
//! Theaters and their buildings in time for the race for visitors.
//! See `docs/eval/2027-01-02-culture-opening.md`.
//!
//! A narrower rule, `culture-lane-hands-over-to-a-near-rival`, made the same
//! change at every level when a rival's city stood within ten tiles of the
//! capital in the opening. It left the code on 2026-12-24. No live list ever
//! armed it, and over the newest 203,351 self-play games it lost wins
//! (z -5.2).

use super::*;

/// How many players make a table where the Culture lane is left at once.
const LARGE_TABLE_PLAYERS: usize = 8;

/// The Online turn from which a Culture seat at a large league table plays for Culture.
const CULTURE_FROM_ONLINE_TURN: u32 = 60;

/// The first Culture turn for a dedicated seat in the Arena, at Online speed.
const ARENA_CULTURE_TURN: u32 = 80;

impl AdvancedAi {
    /// Whether a Culture victory is out of reach here from the start: a
    /// free-for-all of [`LARGE_TABLE_PLAYERS`] or more, either among several
    /// CIVVIS rivals in Civilization VI or without Barbarians at a level that
    /// gives the rivals a bonus. All of it is on the setup screen.
    fn culture_is_hopeless_at_a_large_table(&self, g: &Game, pid: usize) -> bool {
        let table_of_ours = self.table_seats.len() > 1 && self.plays_as_a_live_seat(g, pid);
        (table_of_ours || self.large_no_barbarians_planning_game(g) && !Self::on_level_terms(g))
            && Self::rivals_without_teams(g, pid)
                .is_some_and(|rivals| rivals + 1 >= LARGE_TABLE_PLAYERS)
    }

    /// Whether this is a table where a Culture seat plays for Science first and for
    /// Culture later: a large one without Barbarians, under the BBG rules, whose rivals
    /// hold a bonus.
    pub(super) fn culture_waits_here(&self, g: &Game, pid: usize) -> bool {
        g.base_ruleset.uses_bbg()
            && self.large_no_barbarians_planning_game(g)
            && !Self::on_level_terms(g)
            && self.culture_is_hopeless_at_a_large_table(g, pid)
    }

    /// Round a fractional turn up so the opening gets its full time.
    fn culture_turn_has_come(g: &Game, online_turn: u32) -> bool {
        g.turn
            >= (online_turn * g.game_speed.cost_percent())
                .div_ceil(crate::setup::GameSpeed::Online.cost_percent())
    }

    /// Run before the adaptive choice. Only a seat assigned Culture at the
    /// start opens this way. A free seat can still choose Culture for itself.
    pub(super) fn open_science_for_culture(&mut self, g: &Game, pid: usize) {
        if self.culture_waits {
            // The league has its own return in hand_over_the_deity_culture_lane.
            if g.base_ruleset.uses_bbg() {
                return;
            }
            if self.victory_target != Some(VictoryTarget::Science)
                || self.forced_target_player.is_some()
                || !self.plays_culture_free_for_all(g, pid)
            {
                self.culture_waits = false;
            } else if Self::culture_turn_has_come(g, ARENA_CULTURE_TURN) {
                self.culture_waits = false;
                think!(self.journal(), Strategy, Strategy,
                       "Back to Culture on turn {}", g.turn;
                       "the cities built for Science can now fill their Theaters");
                self.retarget(VictoryTarget::Culture);
            }
            return;
        }

        if g.turn != 1
            || self.chose_its_lane
            || self.forced_target_player.is_some()
            || !self.racing_for_visitors(g, pid)
            || !g.victory_conditions.science
            || g.start_era != 0
            || !Self::on_level_terms(g)
            || !matches!(Self::rivals_without_teams(g, pid), Some(3..=5))
            || g.max_turns < 4 * g.game_speed.turn_limit() / 5
        {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Opening on Science for a Culture victory";
               "build cities and Campuses first, then race for visitors from Online turn {ARENA_CULTURE_TURN}");
        self.retarget(VictoryTarget::Science);
        self.culture_waits = true;
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    /// A no-op on any other target or without Science, and below Deity or with
    /// the gene off unless the table is large.
    pub(super) fn hand_over_the_deity_culture_lane(&mut self, g: &Game, pid: usize) {
        let at_deity = self.deity_culture_lane_takes_science && g.difficulty == "deity";
        let waits_here = !at_deity && self.culture_waits_here(g, pid);
        if waits_here && Self::culture_turn_has_come(g, CULTURE_FROM_ONLINE_TURN) {
            if std::mem::take(&mut self.culture_waits)
                && self.victory_target == Some(VictoryTarget::Science)
                && g.victory_conditions.culture
            {
                think!(self.journal(), Strategy, Strategy,
                       "Back to the Culture lane";
                       "a large league table: Science first, Culture from Online turn \
                        {CULTURE_FROM_ONLINE_TURN}; turn {}",
                       g.turn);
                self.retarget(VictoryTarget::Culture);
            }
            return;
        }
        if self.victory_target != Some(VictoryTarget::Culture)
            || !(at_deity || self.culture_is_hopeless_at_a_large_table(g, pid))
            || !g
                .victory_conditions
                .is_enabled(VictoryTarget::Science.as_str())
            || (!self.culture_is_hopeless_at_a_large_table(g, pid)
                && self.culture_clock_holds_deity_lane(g, pid))
        {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Handing the Culture lane to Science";
               "{}: turn {}",
               if at_deity {
                   "deity-culture-lane-takes-science: at Deity the Culture lane won 0 of 53 live games"
               } else {
                   "a large table: the Culture lane wins almost none of its games"
               },
               g.turn);
        self.retarget(VictoryTarget::Science);
        self.culture_waits = waits_here;
    }
}

#[cfg(test)]
mod tests;
