//! `science-lane-outlasts-the-futile-counter`: an assigned Science lane is not
//! turned to a Conquest counter that its army lacks the edge to declare.
//!
//! With `denial-outranks-expansion` and `counter-culture-by-conquest` armed,
//! `assess` answers a rival's culture race "ahead of the lane" by turning
//! the whole empire's plan to Conquest. The declaration itself is still
//! gated: `urgent-denial-needs-the-edge` holds an urgent war short of
//! [`one_war::DECLARATION_EDGE_RATIO`] times the rival's steady power
//! ("Holding the urgent denial on X"). Below that edge the war never opens,
//! but the plan has already changed: Production goes to the army, the
//! campaign marches its units onto the rival's staging ring, and the space
//! race stalls.
//!
//! The Indefinite Benchmarking Tourney's reviewer named it in 3 of 40 games
//! on 2026-12-06 (`futile-conquest-pivot-during-space-race`), all Science
//! seats and all lost to a rival victory:
//! - 102327Z (Lv 7) t163: "Grand strategy: conquest | countering a rival
//!   close to winning, ahead of the lane", power 1161 against 1556, Khmer's
//!   culture race at 63% "about 45 turns to its finish"; "Holding the urgent
//!   denial on Khmer | our 1161 against their 1556 steady (< 1.5x)". The
//!   Spaceport came at t192; the game was lost at t203.
//! - 015426Z (Lv 8) t164: the same line at 984 against the strongest
//!   rival's 2246, Norway's culture at 67% and 40 turns out. The Spaceport
//!   was still unbuilt and stood only at t172.
//! - 120534Z (Lv 8) t154: 1317 against the strongest rival's 2718,
//!   Hungary's culture at 71% and 35 turns out. "Holding the urgent denial
//!   on Hungary | our 1317 against their 1068 steady (< 1.5x)" while the
//!   campaign marched its cannon, bombards and tank to Gyor's staging ring.
//!   Hungary declared at t157, the plan was Recovery from t160 to t181, 31
//!   military units were lost and Canada won.
//!
//! **What the gene does.** For an assigned Science lane, a Conquest counter
//! aimed at a rival whose leading race is not Science, and which the
//! launcher war (`launcher_lane_counter`) does not name, is passed over while our
//! military power is below the declaration edge over the rival's steady
//! power. The plan follows the lane. The launcher war, the spies and the
//! Board's Defend rows run as before, and so does a counter the army can
//! declare. Off, nothing moves.

use super::*;

impl AdvancedAi {
    /// See the module: whether an assigned Science lane passes over this
    /// Conquest counter because the army cannot declare it. False with the
    /// gene off, for any other lane or counter, against a space racer, and at
    /// or above the declaration edge.
    pub(super) fn science_lane_outlasts_the_futile_counter_for(
        &self,
        g: &Game,
        pid: usize,
        target: Option<VictoryTarget>,
        rival: usize,
        counter: GrandStrategy,
        culture_pressures: &BTreeMap<usize, i32>,
    ) -> bool {
        if !self.science_lane_outlasts_the_futile_counter
            || target != Some(VictoryTarget::Science)
            || counter != GrandStrategy::Conquest
        {
            return false;
        }
        // A launch is fought on the launcher war's own terms
        // (`launcher-war-serves-every-lane`, `launcher-war-ignores-the-edge`):
        // a rival whose leading race is Science, or the racer that war names,
        // keeps its counter.
        let pressure = self.rival_victory_pressure_with_culture(
            g,
            rival,
            culture_pressures.get(&rival).copied(),
        );
        if pressure.strategy == GrandStrategy::Science
            || self
                .launcher_lane_counter(g, pid)
                .is_some_and(|(launcher, _)| launcher == rival)
        {
            return false;
        }
        let ours = g.military_power(pid);
        let theirs = self.steady_rival_power(g, rival).max(1.0);
        let short = ours < one_war::DECLARATION_EDGE_RATIO() * theirs;
        if short {
            think!(self.journal(), Strategy, Detail,
                "Science lane keeps the plan against a counter it cannot declare";
                "science-lane-outlasts-the-futile-counter: {} races {} at {}%; our {ours:.0} \
                 against their {theirs:.0} steady is short of the {:.1}x a declaration needs",
                g.players[rival].civ, pressure.strategy.as_str(), pressure.progress,
                one_war::DECLARATION_EDGE_RATIO());
        }
        short
    }
}

#[cfg(test)]
mod tests;
