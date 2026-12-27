//! `stalled-surge-takes-the-peace`: the bomber wing's war gives up its
//! peace exemption once it has stalled.
//!
//! Under `air-surge-2` the wing's own front (`air_surge_holds_front`) is
//! exempt from the peace desk's fatigue clause and from the war board's
//! handoffs, and
//! an incoming peace offer from its target is refused as one that pins the
//! objective. A surge stands itself down only when its objective changes
//! hands, its target dies, or peace closes the war, so a declared surge
//! that cannot take its city keeps the war until the war board reads us
//! outmatched.
//!
//! **Why (live Immortal Phoenicia, two-player duel against Canada, Online,
//! `civvis-t12-20261212T043304Z`).** The surge opened on Stratford at t157
//! with 3 bombers, at 1,065 power against Canada's 2,323. The wing never
//! handed off to a siege ("no healthy land finisher beyond home defense has
//! a short route to the city ring"), and the board read the land siege
//! hopeless seven times. The war ran to t219 with no city taken by either
//! side. War weariness took up to 8 Amenities from every city, Tyre's
//! yield multiplier fell to -40%, and empire Production fell from 208
//! (t165) to 111 (t220) while the cities queued bombers, tanks and anti-air.
//! The first peace offer, at t219, was accepted the same turn. Every air
//! surge of the 32 runs on this host since 12-11 18:00Z declared and took
//! no city: 043304Z (62 turns of war), 032623Z (France, 33 turns, 32 of
//! them with half the empire at -20% yields or worse to war weariness) and
//! 225645Z (Russia, 94 turns).
//!
//! **The reading** (`stalled_surge_front`): the wing holds the front
//! against this rival, the surge declared the war and that declaration is
//! [`SURGE_STALL_WAR_TURNS`] old (a war the rival opened is left as it
//! was), the campaign has made no progress (`last_campaign_progress`: a
//! city gained, or a siege arriving or landing damage) for
//! [`SURGE_STALL_PROGRESS_TURNS`], and no Domination siege against this
//! rival is progressing, mobilizing, in its grace, or crushing the front.
//! These are the fatigue clause's clocks and exemptions, in raw turns as
//! it reads them.
//!
//! **What changes**, gene on: a stalled front no longer counts as the
//! wing's front, so the peace desk's ordinary clauses read it and an
//! incoming peace offer is no longer refused for it; and the stall itself
//! is a peace clause, journalled with the war's age. Every veto after the
//! clause list (a launcher's war, an open city in reach, prey kept, the
//! host's minimum) still stands. Off, nothing changes.

use super::*;

/// Turns of war, from the surge's declaration, before a surge front can
/// read stalled: the fatigue clause's 24.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn SURGE_STALL_WAR_TURNS() -> u32 { crate::ai::knobs::u(1710, 24) }

/// Turns since the campaign's last progress before a surge front reads
/// stalled: the fatigue clause's 12.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn SURGE_STALL_PROGRESS_TURNS() -> u32 { crate::ai::knobs::u(1709, 12) }

impl AdvancedAi {
    /// `stalled-surge-takes-the-peace`: the age of the wing's war against
    /// `other` when that front has stalled, see the module. `None` with the
    /// gene off, when the wing does not hold the front, and while the war
    /// is young or still progressing.
    pub(crate) fn stalled_surge_front(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
        plan: &StrategicPlan,
    ) -> Option<u32> {
        if !self.stalled_surge_takes_the_peace || !self.air_surge_holds_front(g, pid, other) {
            return None;
        }
        // Only a war the surge declared: a war the rival opened was not the
        // wing's choice, and the front-hold exemption exists for a war the
        // wing was about to win (see `air_surge_holds_front`).
        let started = self.air_surge_plan.as_ref()?.declared_turn?;
        let age = g.turn.saturating_sub(started);
        if age < SURGE_STALL_WAR_TURNS()
            || g.turn.saturating_sub(self.last_campaign_progress) < SURGE_STALL_PROGRESS_TURNS()
            || self.domination_siege_is_progressing(g, pid, other, plan)
            || self.domination_siege_train_mobilizing(g, pid, other, plan)
            || self.domination_siege_has_grace(g, pid, other)
            || self.domination_front_crushed(g, pid, other)
        {
            return None;
        }
        Some(age)
    }
}

#[cfg(test)]
#[path = "stalled_surge_takes_the_peace/tests.rs"]
mod tests;
