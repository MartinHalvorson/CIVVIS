//! `religion-lane-hands-over`: a Religion-target seat that has lost the
//! Prophet race takes another enabled victory.
//!
//! The Religion target maps to `GrandStrategy::Religion` while the seat has
//! no religion ("the religion lane still needs a religion"). If the last
//! religion slot goes to a rival, that branch still reads true, so the seat
//! plays a Religion plan, with no religion, for the rest of the game. The
//! homeland religious defence is also skipped for a Religion plan off
//! Domination.
//!
//! Live 10-30/31: in the 6p Immortal config the fourth religion closed the
//! race at a median t47.5 (t34-72), and our seat founded in only 5 of 17.
//! Native, 1 of 6 Religion-target seats missed (Phoenicia, 2 cities and 0-1
//! Faith a turn to t50) and ended with 9 of 10 cities on a foreign faith.
//!
//! With the gene on, once no religion is ours, no Prophet of ours is pending,
//! and every slot is claimed (founded religions plus pending Prophets), the
//! seat retargets to Science, the lane that came nearest at Immortal (census
//! of 965 seats, 10-31). If Science is off it takes Culture, then
//! Domination. A table offering only Religion and Score can still win
//! at the turn limit. The retarget is permanent. Off, nothing changes.
//!
//! The native host can report the Prophet class exhausted before every
//! rival founds. In `civvis-20261102T203602Z` that public signal arrived at
//! t39, while the fourth religion appeared at t57. Count that same terminal
//! signal used by `prophet_class_exhausted`, with the existing exception for
//! a Prophet already pending for our seat. Missing telemetry stays unknown.
//!
//! The reading must still hold on a later turn. The host can report the class
//! exhausted for one frame as our own Prophet arrives, before it marks that
//! Prophet pending. `civvis-20261110T081626Z` handed over at t19 with 0 of 4
//! religions founded, had its Prophet pending at t20 and founded that turn. The
//! seat then played Science: it founded on Tithe, never ordered a Shrine, held
//! 722 Faith at t68 and lost its religion. All four Russia games founded on
//! Tithe that day went the same way.
//!
//! A civilization that may never have a Great Prophet has lost the race before
//! it starts, and hands over on its first turn. The filmed free-for-all of
//! 2026-12-29 (`rhai5-ffa-20261229T191612Z`) dealt the Religion seat Mvemba of
//! Kongo, who builds no Holy Site either. The host says nothing of it, so the
//! seat opened on Astrology and Religion's cards, to wait for five rivals to
//! found.

use super::*;

impl AdvancedAi {
    /// Whether no religion of ours can still be founded: none held, no
    /// Prophet of ours pending, and the founded religions plus the Prophets
    /// other majors hold fill every slot, or the host reports none left, or
    /// our leader may never have one.
    pub(super) fn religion_race_lost(g: &Game, pid: usize) -> bool {
        let player = &g.players[pid];
        if player.religion.is_some() || player.prophet_pending {
            return false;
        }
        if g.leader_never_attracts(pid, "prophet") {
            return true;
        }
        let claimed = g.religions_founded()
            + g.players
                .iter()
                .filter(|candidate| candidate.prophet_pending)
                .count();
        claimed >= g.max_religions() || Self::prophet_class_exhausted(g, pid)
    }

    /// The opening planner also asks this before entering the Prophet race.
    /// When only Religion and Score are enabled, a plan for the turn limit
    /// lets the seat compete for the Prophet without getting stuck there.
    pub(super) fn religion_handover_lane(g: &Game) -> Option<VictoryTarget> {
        [
            VictoryTarget::Science,
            VictoryTarget::Culture,
            VictoryTarget::Domination,
        ]
        .into_iter()
        .find(|lane| g.victory_conditions.is_enabled(lane.as_str()))
        .or_else(|| {
            let rules = &g.victory_conditions;
            (rules.religious
                && rules.score
                && !rules.diplomatic
                && g.turn_limit().is_some_and(|end| end > g.turn))
            .then_some(VictoryTarget::Score)
        })
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    /// A no-op with the gene off, on any other target, or while the race is
    /// open.
    pub(super) fn hand_over_a_lost_religion_lane(&mut self, g: &Game, pid: usize) {
        if !(self.religion_lane_hands_over || self.large_no_barbarians_planning_game(g))
            || self.victory_target != Some(VictoryTarget::Religion)
        {
            return;
        }
        let lost = Self::religion_race_lost(g, pid);
        let extinct = !lost && self.plays_planning_rules() && self.founder_religion_extinct(g, pid);
        if !lost && !extinct {
            self.religion_race_lost_since = None;
            return;
        }
        // The retarget is permanent, so one frame's reading cannot make it. Who
        // leads us is no reading: it never changes.
        let barred = g.leader_never_attracts(pid, "prophet");
        let first_read = *self.religion_race_lost_since.get_or_insert(g.turn);
        if g.turn <= first_read && !barred {
            return;
        }
        let Some(lane) = Self::religion_handover_lane(g) else {
            return;
        };
        if extinct {
            think!(self.journal(), Strategy, Strategy,
                   "Handing the extinct Religion lane to {}", lane.as_str();
                   "religion-lane-hands-over: our founded religion holds 0 of our {} cities and we hold 0 charged spreaders of it",
                   g.player_city_ids(pid).len());
        } else if barred {
            think!(self.journal(), Strategy, Strategy,
                   "Handing the Religion lane to {}", lane.as_str();
                   "religion-lane-hands-over: our leader may never have a Great Prophet");
        } else {
            think!(self.journal(), Strategy, Strategy,
                   "Handing the Religion lane to {}", lane.as_str();
                   "religion-lane-hands-over: {} of {} religions founded, host Prophet class exhausted={}; none is ours and no Prophet is pending",
                   g.religions_founded(), g.max_religions(), Self::prophet_class_exhausted(g, pid));
        }
        self.retarget(lane);
    }
}

#[cfg(test)]
mod tests;
