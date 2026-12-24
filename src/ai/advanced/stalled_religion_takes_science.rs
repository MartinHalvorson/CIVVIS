//! `stalled-religion-takes-science`: a Religion-target seat that owns a
//! religion but holds no rival major's majority by
//! [`STALLED_RELIGION_STANDARD`] plays Science.
//!
//! A Religious Victory needs the majority of every living major.
//! `religion-lane-hands-over` retargets a seat that lost the Prophet race;
//! a seat that founded keeps the Religion lane for the rest of the game,
//! however far its faith has spread. `religion-seat-spares-the-launcher` then
//! keeps the peace with the space-race leader while its majority is still
//! needed, which for a stalled lane is every turn to the launch.
//!
//! **Why (live, this host, T12 Immortal, 12-11/12).** Ten Religion seats
//! founded a religion and finished:
//! - the five wins (195209Z, 211734Z, 224715Z, 010622Z, 031311Z) held the
//!   majority of 4, 1, 4, 3 and 3 rival majors at turn 165 (224715Z had
//!   already won at 148) and won at turns 148-197;
//! - the five losses (181948Z, 230945Z, 004156Z, 034614Z, 060135Z) held 0,
//!   1, 0, 0 and 0, and every one lost to a rival's Technology victory at
//!   turns 198-217, journalling "Religion keeps the peace with" the launcher
//!   to the last turn. 004156Z ran the lane on 12-18 Faith a turn against
//!   Russia's Orthodoxy in 31 cities, and never held a rival majority.
//!
//! With the gene on, once the standard clock passes
//! [`STALLED_RELIGION_STANDARD`] (live turn 165 at Online speed) and the seat
//! owns a religion that no living rival major follows, the seat retargets
//! to Science (else Culture), as `stalled-conquest-takes-science` does for a
//! capital-less conquest. The retarget is permanent. Off, nothing changes.

use super::*;

/// Standard turns after which a Religion lane with no rival majority hands
/// over: live turn 165 at the seat's Online speed.
pub(crate) const STALLED_RELIGION_STANDARD: u32 = 248;

impl AdvancedAi {
    /// The living rival majors that follow our religion, as the Religion
    /// lane's tally reads them (the host's World Rankings count on a mirrored
    /// board), less our own majority. `None` without a religion of ours.
    pub(super) fn rival_majorities_of_our_religion(&self, g: &Game, pid: usize) -> Option<usize> {
        let religion = g.players[pid].religion.as_deref()?;
        let (converted, _) = self.religious_conversion_tally(g, pid);
        Some(converted.saturating_sub(usize::from(g.civ_follows_religion(pid, religion))))
    }

    /// The lane a stalled religion takes: Science, else Culture.
    fn stalled_religion_lane(g: &Game) -> Option<VictoryTarget> {
        [VictoryTarget::Science, VictoryTarget::Culture]
            .into_iter()
            .find(|lane| g.victory_conditions.is_enabled(lane.as_str()))
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    /// A no-op with the gene off, on any other target, before the standard
    /// turn, without a religion of ours, or while a rival follows it.
    pub(super) fn hand_over_a_stalled_religion(&mut self, g: &Game, pid: usize) {
        if !self.stalled_religion_takes_science
            || self.victory_target != Some(VictoryTarget::Religion)
            || g.turn < g.standard_duration(STALLED_RELIGION_STANDARD)
            || self.rival_majorities_of_our_religion(g, pid) != Some(0)
        {
            return;
        }
        let Some(lane) = Self::stalled_religion_lane(g) else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
               "Handing the Religion lane to {}", lane.as_str();
               "stalled-religion-takes-science: turn {} and no rival major follows our religion; \
                a Religious Victory needs every one",
               g.turn);
        self.retarget(lane);
    }
}

#[cfg(test)]
mod tests;
