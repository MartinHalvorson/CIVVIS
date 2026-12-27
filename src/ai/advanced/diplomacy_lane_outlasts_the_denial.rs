//! `diplomacy-lane-outlasts-the-denial`: an assigned Diplomacy lane that
//! leads the Diplomatic Victory Points is not displaced by a Science counter,
//! nor by a Conquest counter its army lacks the edge to declare.
//!
//! With `denial-outranks-expansion` armed, `assess` answers a rival close to
//! winning ahead of the lane ("countering a rival close to winning, ahead of
//! the lane"), and the whole empire's plan turns to the counter. For a seat
//! that is itself ahead on the World Congress that answer does not deny
//! anything:
//!
//! - a Science counter races the launcher with a space program of our own;
//!   it does not stop the rival's launches (the launcher war, the spies and
//!   `seen-pad-starts-the-denial` do, and they run without the plan);
//! - a Conquest counter below [`one_war::DECLARATION_EDGE_RATIO`] times the
//!   rival's steady power is held at the declaration by
//!   `urgent-denial-needs-the-edge` ("Holding the urgent denial on X"). The
//!   war never opens, but Production goes to the army and the Congress
//!   wonders, Favor and competitions wait.
//!
//! The Indefinite Benchmarking Tourney's reviewer named it in 3 of 40 games
//! on 2026-12-06/07 (`grand-strategy-flips-off-leading-diplomatic-lane`),
//! each logging "best lane diplomacy at 100% progress" throughout:
//! - `civvis-t11-20261206T095328Z` (Lv 8) t159-t175: Science counters to
//!   Hungary's launches ("its science race reads 84%") and at t168 a Conquest
//!   counter, 1352 against 2394, "Holding the urgent denial on Hungary". Our
//!   points went 17 to 18 in twenty turns while player 5 went 6 to 13.
//! - `civvis-t11-20261206T232904Z` (Lv 6) t169: Conquest at 1124 against
//!   1938 with our points 17 v 9; t178 Science at 64 techs v 77, the
//!   Spaceport ordered at t176 never finished.
//! - `civvis-t11-20261207T023212Z` (Lv 8) t153: Conquest at 336 against
//!   1985 with our points 15 v 11 (Norway's culture at 83%), "Holding the
//!   urgent denial on Norway | our 336 against their 2027 steady"; Recovery
//!   from t157, two cities lost by t162, Science at t165 with 27 techs v 75.
//!
//! **What the gene does.** For an assigned Diplomacy lane whose points lead
//! every living rival major's by at least [`DIPLOMATIC_LEAD_FLOOR`]
//! (`diplomatic_points_lead`), a Science counter is passed over, and so is a
//! Conquest counter while our military power is short of the declaration
//! edge over the rival's steady power. The plan follows the lane. A Conquest
//! counter the army can declare, any other counter, and every lane without
//! the points lead read as before. Off, nothing moves.
//!
//! [`DIPLOMATIC_LEAD_FLOOR`]: super::diplomatic_lead_takes_the_lane::DIPLOMATIC_LEAD_FLOOR

use super::*;

impl AdvancedAi {
    /// See the module: whether an assigned Diplomacy lane holding the points
    /// lead passes over this counter. False with the gene off, for any other
    /// lane or counter, without the lead, and for a Conquest counter at or
    /// above the declaration edge.
    pub(super) fn diplomacy_lane_outlasts_the_denial_for(
        &self,
        g: &Game,
        pid: usize,
        target: Option<VictoryTarget>,
        rival: usize,
        counter: GrandStrategy,
    ) -> bool {
        if !self.diplomacy_lane_outlasts_the_denial
            || target != Some(VictoryTarget::Diplomacy)
            || !matches!(counter, GrandStrategy::Science | GrandStrategy::Conquest)
        {
            return false;
        }
        let Some((points, best_rival)) = Self::diplomatic_points_lead(g, pid) else {
            return false;
        };
        let ours = g.military_power(pid);
        let theirs = self.steady_rival_power(g, rival).max(1.0);
        if counter == GrandStrategy::Conquest && ours >= one_war::DECLARATION_EDGE_RATIO() * theirs {
            return false;
        }
        think!(self.journal(), Strategy, Detail,
            "Diplomacy lane keeps the plan against a {} counter", counter.as_str();
            "diplomacy-lane-outlasts-the-denial: {points} Diplomatic Victory Points against the \
             next rival's {best_rival}; countering {} does not deny it (our {ours:.0} against \
             their {theirs:.0} steady, {:.1}x declares)",
            g.players[rival].civ, one_war::DECLARATION_EDGE_RATIO());
        true
    }
}

#[cfg(test)]
mod tests;
