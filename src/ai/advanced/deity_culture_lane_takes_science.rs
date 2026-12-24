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
//! The retarget is permanent, as `religion-lane-hands-over`'s is. Below Deity,
//! or with the gene off, nothing changes.
//!
//! A narrower rule, `culture-lane-hands-over-to-a-near-rival`, made the same
//! change at every level when a rival's city stood within ten tiles of our
//! capital in the opening. It left the code on 2026-12-24: no live list ever
//! armed it, and over the newest 203,351 self-play games it lost wins
//! (z -5.2).

use super::*;

impl AdvancedAi {
    /// See the module. Runs once a turn, before the turn reads its target.
    /// A no-op with the gene off, below Deity, on any other target, or
    /// without Science.
    pub(super) fn hand_over_the_deity_culture_lane(&mut self, g: &Game) {
        if !self.deity_culture_lane_takes_science
            || g.difficulty != "deity"
            || self.victory_target != Some(VictoryTarget::Culture)
            || !g
                .victory_conditions
                .is_enabled(VictoryTarget::Science.as_str())
        {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Handing the Culture lane to Science";
               "deity-culture-lane-takes-science: turn {}; at Deity the Culture lane won 0 of 53 live games",
               g.turn);
        self.retarget(VictoryTarget::Science);
    }
}

#[cfg(test)]
mod tests;
