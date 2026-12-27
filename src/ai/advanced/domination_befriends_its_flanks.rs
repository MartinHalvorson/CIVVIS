//! `domination-befriends-its-flanks`: in a three-or-more-major game, a
//! Domination seat secures its non-target flanks with declared friendships and
//! renewals instead of refusing every diplomatic pact on the board.
//!
//! **Why (300-game live baseline, `rhai-5-live-whole`).** Across all 8 lanes on
//! the 630-gene live baseline, `domination` has the lowest win rate (28.2%,
//! 11/39 — roughly 20 pp below the rest of the field), 48.7% elimination, 3.13
//! cities lost, and only 55.0% wins when alive (vs 79%–91% for Diplomatic,
//! Science, Production, and Religious). `score-seat-keeps-friends` and
//! `friendship-keeps-the-peace` both hard-exclude `VictoryTarget::Domination`,
//! so even in a 6-player FFA where a Domination seat fights at most one target
//! at a time, it refuses incoming friendships, lets flank friendships lapse
//! unrenewed, and invites multi-front declarations while forfeiting Alliances
//! and Diplomatic Favor.
//!
//! **What it does.** When enabled on a planning seat playing
//! `VictoryTarget::Domination` in a game with at least three living majors
//! (never in a two-player duel):
//! 1. Opens `score_keeps_friends_on` and `friendship_keeps_the_peace_on` so
//!    non-target neighbours are offered friendships, accepted via the live
//!    `SCORE_SEAT_KEEPS_FRIENDS` lease, and renewed when they lapse, while
//!    spurious non-target denouncements are held back.
//! 2. Keeps every conquest corridor open by sparing:
//!    - the current strategic campaign target (`plan.target_player`),
//!    - the active war-plan target (`war_plan.target_player`),
//!    - the active Domination finish front (`domination_finish_front`),
//!    - opening rush targets (`first-capital-before-the-walls`,
//!      `edge-unit-rushes-from-the-capital`),
//!    - weak conquest prey (`< FRIENDSHIP_PREY_RATIO` of our military power),
//!    - and, when no campaign target is named yet, the single weakest living
//!      rival so a Domination seat never locks itself out of every war at once.
//!
//! Off by default; `AdvancedAi::legacy()` and frozen rival chairs are
//! unchanged.

use super::*;

/// Minimum living major civilizations before a Domination seat has flanks to
/// befriend (never fires in a two-player duel).
const DOMINATION_FLANK_MIN_MAJORS: usize = 3;

impl AdvancedAi {
    /// Whether `domination-befriends-its-flanks` is active on this board:
    /// gene enabled on a planning seat targeting Domination with at least two
    /// living rival majors.
    pub(super) fn domination_flank_friends_active(&self, g: &Game) -> bool {
        if !self.domination_befriends_its_flanks
            || !self.plays_planning_rules()
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
        {
            return false;
        }
        let living_majors = g
            .players
            .iter()
            .filter(|p| p.alive && !p.is_minor && !p.is_barbarian && !p.is_free_city)
            .count();
        living_majors >= DOMINATION_FLANK_MIN_MAJORS
    }

    /// Whether `other` is an active conquest target that may still be
    /// denounced when `domination-befriends-its-flanks` holds non-target
    /// denouncements.
    pub(super) fn domination_flank_spares_denouncement(&self, g: &Game, other: usize) -> bool {
        if !self.domination_flank_friends_active(g) {
            return false;
        }
        self.plan.as_ref().and_then(|plan| plan.target_player) == Some(other)
            || self
                .war_plan
                .as_ref()
                .is_some_and(|war| war.target_player == other)
    }

    /// Whether `domination-befriends-its-flanks` leaves `other` out of
    /// friendships so the Domination campaign stays free to attack them.
    pub(super) fn domination_flank_spares(&self, g: &Game, pid: usize, other: usize) -> bool {
        if !self.domination_flank_friends_active(g) {
            return false;
        }
        if self.domination_flank_spares_denouncement(g, other)
            || self
                .domination_finish_front(g, pid)
                .is_some_and(|(target, _)| target == other)
            || self.first_capital_spares_friendship(g, pid, other)
            || self.edge_rush_spares_friendship(g, other)
        {
            return true;
        }
        let my_power = g.military_power(pid);
        if self.friendship_spares_the_prey
            && my_power > 0.0
            && g.military_power(other)
                < super::protective_friendship::FRIENDSHIP_PREY_RATIO * my_power
        {
            return true;
        }
        // When no campaign or war target is named yet, always keep the weakest
        // living non-allied rival un-befriended so the Domination seat never
        // locks itself out of every conquest corridor for thirty turns.
        let has_named_target = self
            .plan
            .as_ref()
            .and_then(|plan| plan.target_player)
            .is_some()
            || self.war_plan.is_some();
        if !has_named_target {
            let reserve = g
                .players
                .iter()
                .filter(|rival| {
                    rival.id != pid
                        && rival.alive
                        && !rival.is_minor
                        && !rival.is_barbarian
                        && !rival.is_free_city
                        && !g.same_team(pid, rival.id)
                        && !g.are_friends(pid, rival.id)
                })
                .min_by(|a, b| {
                    g.military_power(a.id)
                        .total_cmp(&g.military_power(b.id))
                        .then_with(|| {
                            Self::score_friend_distance(g, pid, a.id)
                                .cmp(&Self::score_friend_distance(g, pid, b.id))
                        })
                        .then_with(|| a.id.cmp(&b.id))
                })
                .map(|rival| rival.id);
            if reserve == Some(other) {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
