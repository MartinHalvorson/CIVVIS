//! `air-surge-needs-the-edge`: the air surge declares its war only at the
//! edge a staged war needs: the version-2 reading of
//! `declaration-needs-the-edge-2` (twice the target's 30-turn peak power, or
//! 1.5 times its steady power against a rival we out-produce). Short of it,
//! the surge spends the turn's war-opening decision holding, as it does
//! before its wing is ready, so no other path declares in its place that
//! turn.
//!
//! **Why (live Civ 6, 2026-12-11/12).** The surge's Strike phase declares
//! through `preferred_war_opening_ungated`, asking only that a capture be
//! forecast (`declaration_lacks_a_capture`, or the wing's own proof). The
//! ordinary declaration's edge and Production-parity gates never see it. All
//! seven surge declarations in the period's live Domination duels came in
//! lost games, at 0.18 to 1.04 times the rival's military and 0.16 to 0.89
//! times its Production, and none of the seven seats held more cities 30
//! turns later than one or two it may have settled. The ordinary path held
//! the same wars: civvis-t12-20261212T213548Z's journal read "0.44 times
//! their 30-turn peak (3396) ... at 296 Production against their 920: a
//! staged war needs 2.0 times the peak" at t197, and at t199 the surge
//! declared a surprise war on Persia through the metal grab ("0 bombers in
//! range and 6 modern armors ready") ten turns after the last peace. Persia
//! built nuclear devices from t205 and struck from t208 (13 of our units
//! lost that turn, population 160 to 116 by t219), and refused our peace
//! nine times to t248. The game ended 899 to 2,381 on score. The two surge
//! declarations of the won six-player game (civvis-t12-20261212T071536Z)
//! came at 3.0 times the target's military and 1.7 times its Production:
//! the edge passes both.
//!
//! **The gene.** After the capture check, a declaring opening also asks
//! `declaration_has_the_edge` (the version-2 reading, with its own
//! crushing-steady and gutted-rival waivers, when either edge gene is on;
//! the plain version-2 reading otherwise). A non-declaring opening (a
//! denouncement) and a war already open are not touched. Off (the default)
//! nothing changes.
//!
//! **Not in a duel.** With two civilizations the wing is what wins, and waiting
//! for twice the rival's peak gives that away: the simulated King and Emperor
//! duels against RHAI v5 had two Bombers ready by about turn 155 and then stood
//! at peace. A duel whose first Bomber struck a city by turn 160 was won 14 times
//! of 14, one that never struck 6 of 20. The capture forecast still decides.

use super::duel_lead_keeps_the_offensive::two_major_world;
use super::*;

impl AdvancedAi {
    /// Whether the air surge's declaration on `target` falls short of the
    /// edge and holds this turn. Says so when it holds. Always false with the
    /// gene off, and in a duel.
    pub(super) fn air_surge_lacks_the_edge(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        bombers: usize,
    ) -> bool {
        if !self.air_surge_needs_the_edge || two_major_world(g, pid) {
            return false;
        }
        let reading = self.declaration_edge_2(g, pid, target);
        let edge = reading.passes();
        if edge {
            return false;
        }
        think!(self.journal(), Military, Detail,
               "Holding the air surge's declaration on {}", g.players[target].civ;
               "air-surge-needs-the-edge: {bombers} bombers in range; {:.2} times their 30-turn \
                peak ({:.0}) and {:.2} times their steady power ({:.0}), at {:.0} Production \
                against their {:.0}: the war needs {:.1} times the peak, or {:.1} times the \
                steady power against a rival we out-produce",
               reading.peak_ratio(), reading.peak, reading.steady_ratio(), reading.steady,
               reading.our_production, reading.their_production,
               one_war::DECLARATION_PEAK_EDGE_RATIO(), one_war::DECLARATION_EDGE_RATIO());
        true
    }
}

#[cfg(test)]
mod tests;
