//! `surge-arm-yields-to-the-capture`: while the air surge arms its wing, a
//! Domination seat's ground war on the surge's target is not held for the
//! wing once the ground corps forecasts a capture
//! (`declaration-needs-a-capture` reads Go). `air_surge_opening` hands the
//! turn's declaration to the ordinary desk, which still checks the staged
//! army, the treasury, the production parity and the peace deadline; the
//! wing keeps its production and joins the war through
//! `air_surge_join_declared_war`.
//!
//! **Why.** In the Arm phase the surge spends the turn's one war-opening
//! decision on nothing until its bombers are built, unless the ground army
//! already stands at three times the target's power. The Beeline phase was
//! released for the same reason (a wing many turns away), but arming can be
//! as long: the first Bomber of live Emperor duel
//! `civvis-t12-20261212T145918Z` was 18 turns out in the fastest city.
//!
//! - **145918Z** (Emperor, Domination, against the Netherlands). The capture
//!   read Go at turn 165 (Batavia 60% within 10 turns, a corps of 12 of 15),
//!   our power drew level by turn 175 (1,717 to 1,695), and no war was
//!   declared that turn or any other: the surge held 24 such turns of Go
//!   between turns 165 and 200 while it built aerodromes for bombers it
//!   never held. The Netherlands stood at twice our power by turn 200 and
//!   four times by 225; we lost on score at 251, 1,054 to 2,130.
//! - **`civvis-t12-20261211T225645Z`** (King, Domination, against Russia).
//!   Kazan read 82% within 10 turns at turn 139; the surge opened the war at
//!   156, 17 turns later, when two bombers were in range. Lost on score at
//!   251.
//!
//! Across the December live runs, the capture read Go on 42 turns while a
//! surge stood appointed and no declaration followed; 38 of them were these
//! two games. Off, nothing changes.

use super::air_surge::AirSurgePhase;
use super::*;

impl AdvancedAi {
    /// Whether the arming surge yields this turn's war on `target` to the
    /// ordinary declaration. `false` with the gene off.
    pub(super) fn surge_arm_yields_to_the_capture(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        phase: AirSurgePhase,
    ) -> bool {
        let yields = self.surge_arm_yield_reads(g, pid, phase, || {
            self.declaration_needs_a_capture && !self.declaration_lacks_a_capture(g, pid, target)
        });
        if yields {
            think!(self.journal(), Military, Decision,
                   "The arming air surge yields the war on {}", g.players[target].civ;
                   "surge-arm-yields-to-the-capture: the ground corps forecasts a capture, so the declaration does not wait for the wing; the wing keeps building and joins the war");
        }
        yields
    }

    /// The gene's reading with the capture forecast as an argument, read
    /// last and only when every other condition holds. Auto-armed on large
    /// No-Barbarians planning boards.
    pub(super) fn surge_arm_yield_reads(
        &self,
        g: &Game,
        pid: usize,
        phase: AirSurgePhase,
        capture_goes: impl FnOnce() -> bool,
    ) -> bool {
        (self.surge_arm_yields_to_the_capture || self.large_no_barbarians_planning_game(g))
            && phase == AirSurgePhase::Arm
            && self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && self.threatened_city(g, pid).is_none()
            && capture_goes()
    }
}

#[cfg(test)]
mod tests;
