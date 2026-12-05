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

use super::near_rival_deterrence_holds_late::LATE_DETERRENCE_RATIO;
use super::*;

/// The span, in standard turns, over which a neighbour's growth is read
/// (20 live turns at the seat's Quick speed).
pub(crate) const BUILDUP_WINDOW_STANDARD: u32 = 30;

/// The least growth of the neighbour's power over the window that reads as
/// a buildup: a fifth.
pub(crate) const BUILDUP_GROWTH: f64 = 0.2;

/// The least absolute gain in power over the window, so a few early units
/// on a tiny army do not read as a buildup.
pub(crate) const BUILDUP_MIN_GAIN: f64 = 40.0;

/// How much faster than ours, as a growth factor, the neighbour's power
/// must rise: an army keeping pace with the neighbour's is not outgrown.
pub(crate) const BUILDUP_OUTPACE: f64 = 1.1;

/// How long, in standard turns, a buildup read holds the claim (10 live
/// turns at Quick).
pub(crate) const BUILDUP_LATCH_STANDARD: u32 = 15;

impl AdvancedAi {
    /// Whether the late claim answers only a buildup: version 2 on, version 1
    /// off.
    pub(super) fn late_deterrence_needs_a_buildup(&self) -> bool {
        // `outgrown-army-holds-the-claims` asks for the same buildup. See
        // `advanced/outgrown_army_holds_the_claims.rs`.
        (self.near_rival_deterrence_holds_late_2 || self.outgrown_army_holds_the_claims)
            && !self.near_rival_deterrence_holds_late
    }

    /// Whether the buildup is recorded: the late claim needs it, or
    /// `outgrown-army-holds-the-claims` reads it for its alarm.
    fn records_deterrence_buildup(&self) -> bool {
        self.late_deterrence_needs_a_buildup() || self.outgrown_army_holds_the_claims
    }

    /// Whether a buildup by `rival` was read within the latch. Always true
    /// when the late claim does not need one.
    pub(super) fn deterrence_buildup_holds(&self, g: &Game, rival: usize) -> bool {
        if !self.late_deterrence_needs_a_buildup() {
            return true;
        }
        self.deterrence_buildup_latch
            .get(&rival)
            .is_some_and(|seen| {
                *seen <= g.turn
                    && g.turn - *seen < g.standard_duration(BUILDUP_LATCH_STANDARD).max(1)
            })
    }

    /// The buildup reading from `history` (turn, theirs, ours), newest last,
    /// at turn `now` with a window of `window` turns: (their power then,
    /// now, ours then, now) when it reads as a buildup. "Then" is the
    /// largest reading in the older half of the window, so one collapsed
    /// public reading cannot fake growth.
    pub(super) fn deterrence_buildup_reading(
        history: &[(u32, f64, f64)],
        now: u32,
        window: u32,
    ) -> Option<(f64, f64, f64, f64)> {
        let &(turn, theirs_now, ours_now) = history.last()?;
        if turn != now {
            return None;
        }
        let half = (window / 2).max(1);
        let older = history
            .iter()
            .filter(|(seen, _, _)| now.saturating_sub(*seen) >= half);
        let (mut theirs_then, mut ours_then, mut any) = (0.0_f64, 0.0_f64, false);
        for &(_, theirs, ours) in older {
            theirs_then = theirs_then.max(theirs);
            ours_then = ours_then.max(ours);
            any = true;
        }
        if !any || theirs_then <= 0.0 {
            return None;
        }
        let their_growth = theirs_now / theirs_then;
        let our_growth = ours_now / ours_then.max(1.0);
        (their_growth >= 1.0 + BUILDUP_GROWTH
            && theirs_now - theirs_then >= BUILDUP_MIN_GAIN
            && their_growth >= BUILDUP_OUTPACE * our_growth
            && ours_now < LATE_DETERRENCE_RATIO * theirs_now)
            .then_some((theirs_then, theirs_now, ours_then, ours_now))
    }

    /// Once a turn: record each living major's power beside ours and latch a
    /// buildup. Exact no-op (and the memory cleared) unless the late claim
    /// needs a buildup.
    pub(crate) fn record_deterrence_buildup(&mut self, g: &Game, pid: usize) {
        if !self.records_deterrence_buildup() {
            self.deterrence_power_seen.clear();
            self.deterrence_buildup_latch.clear();
            return;
        }
        let window = g.standard_duration(BUILDUP_WINDOW_STANDARD).max(2);
        let latch = g.standard_duration(BUILDUP_LATCH_STANDARD).max(1);
        let ours = g.military_power(pid);
        let rivals: Vec<usize> = g
            .players
            .iter()
            .filter(|p| p.id != pid && p.alive && !p.is_minor && !p.is_barbarian)
            .map(|p| p.id)
            .collect();
        self.deterrence_power_seen
            .retain(|rival, _| rivals.contains(rival));
        for rival in rivals {
            let seen = self.deterrence_power_seen.entry(rival).or_default();
            seen.retain(|(turn, _, _)| *turn < g.turn && g.turn - *turn < window);
            seen.push((g.turn, g.military_power(rival), ours));
            let Some((theirs_then, theirs_now, ours_then, ours_now)) =
                Self::deterrence_buildup_reading(seen, g.turn, window)
            else {
                continue;
            };
            let fresh = self
                .deterrence_buildup_latch
                .get(&rival)
                .is_none_or(|last| g.turn.saturating_sub(*last) >= latch);
            self.deterrence_buildup_latch.insert(rival, g.turn);
            if fresh && !g.is_at_war(pid, rival) {
                think!(self.journal(), Military, Decision,
                    "{} is outgrowing our army", g.players[rival].civ;
                    "near-rival-deterrence-holds-late-2: their power {theirs_then:.0} -> \
                     {theirs_now:.0} against our {ours_then:.0} -> {ours_now:.0} over {window} \
                     turns; the late deterrent answers a near neighbour for {latch} turns");
            }
        }
    }
}

#[cfg(test)]
mod tests;
