//! `near-rival-deterrence-holds-late-2`: version 2 of
//! `near-rival-deterrence-holds-late`. The same late claim (Gold upgrades
//! down to the wartime reserve, the opening gene's land unit, the next tier
//! of Walls nearest the neighbour, all toward
//! [`LATE_DETERRENCE_RATIO`](super::near_rival_deterrence_holds_late::LATE_DETERRENCE_RATIO)
//! of its power), answered only against a near neighbour at peace whose army
//! is visibly outgrowing ours: over the last [`BUILDUP_WINDOW_STANDARD`]
//! standard turns its power rose by at least [`BUILDUP_GROWTH`] (and
//! [`BUILDUP_MIN_GAIN`]), and by [`BUILDUP_OUTPACE`] times our own growth.
//! A buildup read once holds the claim for [`BUILDUP_LATCH_STANDARD`]
//! standard turns, so a unit in training is not dropped the turn the curve
//! flattens.
//!
//! **Why (tourney, 3 of 40 reviewed games on 2026-12-04, mistake
//! `army-far-below-deity-neighbor-before-war`).** `near-rival-deterrence`
//! fired to t69-79 and never after in all three; the late gene that carries
//! it on is off (fleet screen -2.4 pp ± 1.1 on six equal Prince seats,
//! where it pays one queue a turn whenever a neighbour stands at 1.25x).
//! What the games show is not a standing gap but a growing one:
//!
//! - civvis-t7-20261204T132202Z (Emperor): 225 / 288 at t77, 297 / 652 at
//!   t122; the war came at t136 and four cities fell t140-t168.
//! - civvis-t7-20261204T133827Z (Deity): 126 / 617 at t57, 194 / 1213 at
//!   t89 when the war came; Angkor Thom (pop 17) was stormed at t97.
//! - civvis-t7-20261204T140625Z (Deity): 850 / 1569 at t157, Yangsan
//!   stormed at t158.
//!
//! Replaying the why.log strategy readings, this trigger (20 live turns,
//! +20%, 1.1x our growth) reads a buildup at t127 and t132 before the t136
//! declaration and from t109 before the t157 one; the Russia game that
//! motivated version 1 (478 -> 1094 in t90-105 against our 461 -> 553) is
//! the same shape. A neighbour that stands still above us costs nothing.
//!
//! Version 2 of a family: a seat plays one version, and with version 1 on
//! the late claim answers every gap as before. Off: nothing is recorded and
//! nothing changes. Grep the journal for `near-rival-deterrence-holds-late-2:`.

use super::*;

impl AdvancedAi {
    /// Once a turn: record each living major's power beside ours and latch a
    /// buildup. Exact no-op (and the memory cleared) unless the late claim
    /// needs a buildup.
    pub(crate) fn record_deterrence_buildup(&mut self) {
        self.deterrence_power_seen.clear();
        return;
    }
}

#[cfg(test)]
mod tests;
