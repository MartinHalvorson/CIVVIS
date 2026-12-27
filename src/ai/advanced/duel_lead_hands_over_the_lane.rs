//! `duel-lead-hands-over-the-lane`: in a two-civilization world, a
//! Domination seat holding the opening band's cities hands the plan from
//! Expansion to its lane (Conquest) once our army leads the one rival by
//! [`DUEL_LEAD_POWER_RATIO`], not only past `domination-lane-hands-over`'s
//! six-player bar of 1.8 times the weakest rival plus 20.
//!
//! ## Why
//!
//! The bench reviewer named `duel-rival-expansion-left-unchecked` in 9 of 40
//! reviewed games: in 2P Deity duels the rival settled and grew freely to
//! t100 (cities 7-11, production 2-4x ours) and we had taken none of its
//! cities. Pooled over the ladder's 128 Deity 2P Pangaea duels we win 2/8
//! when the rival holds 5 cities or fewer at t100, 6/46 at 6-7 and 1/61 at
//! 8 or more.
//!
//! The grand strategy read "Expansion | the first half is reserved for
//! expansion and defense" through every window in which our army led:
//!
//! - civvis-t11-20261205T052529Z (Lv 8): 249 power against Poland's 153 at
//!   t75 (1.63x), 258/202 at t78, 7 cities of 10 wanted, still Expansion.
//!   Poland went 7 -> 9 -> 12 cities (t75/t100/t125) and its production
//!   163 -> 272 -> 558 while ours went 57 -> 111 -> 115; lost on conquest.
//! - civvis-t11-20261205T004609Z (Lv 8): 298/129 at t66 (2.3x) after
//!   Byzantium's failed attack; one Conquest reading at t71 (past 1.8x+20),
//!   then back to Expansion at t76 on 339/251 and peace by t81. Byzantium
//!   re-armed (285 production against our 106 at t100) and took the capital
//!   at t167.
//! - civvis-t11-20261205T015420Z: 1.3-1.6x from t52 to t113 (242/167 ...
//!   543/336), 5-8 cities, Expansion on every reading.
//!
//! Over the 15 Deity duels on disk, 27 Expansion readings after t40 stood at
//! 1.25x the rival or more with 4+ cities, in 4 games (3 lost). In a duel
//! the one rival is the whole opposition, and Deity production outgrows a
//! lead: the lead is the window to take its young cities, and the 1.8x bar
//! (a six-player measurement, where the weakest rival is one of five that
//! can join) waits it out. `duel-lead-keeps-the-offensive` already reads a
//! quarter's lead as a lead for Recovery; this is the same reading for the
//! hand-over.
//!
//! ## What the gene does
//!
//! Only in a world whose roster holds exactly two majors, on an assigned
//! Domination lane with at least `DOMINATION_HANDOVER_CITIES` cities: when
//! our power is at least [`DUEL_LEAD_POWER_RATIO`] times the rival's (the
//! same `weakest_rival` reading the shipped bar uses, so a rival out of
//! campaign reach or unmet still never qualifies), the Expansion branch
//! yields and the plan follows the lane. The campaign's own declaration
//! gates (edge, breaker, coalition) are untouched. Below the ratio, without
//! a met rival, or in any world with a third major, nothing changes.
//! Journal: "duel-lead-hands-over-the-lane:".

use super::duel_lead_holds_the_handed_lane::DUEL_HANDED_LANE_RELEASE_RATIO;
use super::duel_lead_keeps_the_offensive::{two_major_world, DUEL_LEAD_POWER_RATIO};
use super::*;

impl AdvancedAi {
    /// `duel-lead-hands-over-the-lane`: whether a Domination seat in a
    /// two-civilization world leaves Expansion for its lane, our army at
    /// `my_power` against the rival's `rival_power`. A rival reading of zero
    /// (unmet) or infinity (out of reach) never qualifies. `false` with the
    /// gene off.
    pub(super) fn duel_lead_hands_over_at(
        &self,
        g: &Game,
        pid: usize,
        my_power: f64,
        rival_power: f64,
    ) -> bool {
        // `duel-lead-holds-the-handed-lane` carries this hand-over and, once
        // it is latched, holds it down to a lower bar. See
        // `advanced/duel_lead_holds_the_handed_lane.rs`.
        (self.duel_lead_hands_over_the_lane || self.duel_lead_holds_the_handed_lane)
            && two_major_world(g, pid)
            && rival_power.is_finite()
            && rival_power > 0.0
            && my_power >= self.duel_hand_over_bar() * rival_power
    }

    /// [`Self::duel_lead_hands_over_at`], journalled when it fires.
    pub(super) fn duel_lead_hands_over_logged(
        &self,
        g: &Game,
        pid: usize,
        my_power: f64,
        rival_power: f64,
    ) -> bool {
        let held = self.duel_lane_handed.get();
        let fires = self.duel_lead_hands_over_at(g, pid, my_power, rival_power);
        self.note_duel_hand_over(fires);
        if fires && held && my_power < DUEL_LEAD_POWER_RATIO() * rival_power {
            think!(self.journal(), Strategy, Detail,
                   "duel-lead-holds-the-handed-lane: the handed lane keeps the plan";
                   "the lane was handed over on a quarter's lead; our power {my_power:.0} \
                    still leads the rival's {rival_power:.0} by {:.2}x or more, so a \
                    staged campaign is not dropped for Expansion",
                   DUEL_HANDED_LANE_RELEASE_RATIO());
        } else if fires {
            think!(self.journal(), Strategy, Detail,
                   "duel-lead-hands-over-the-lane: the lane takes the plan from Expansion";
                   "two majors on the board, our power {my_power:.0} is at least {:.2}x the \
                    rival's {rival_power:.0}; its young cities are taken while the lead lasts",
                   DUEL_LEAD_POWER_RATIO());
        }
        fires
    }
}

#[cfg(test)]
mod tests;
