//! `racer-friend-lapses-at-the-edge`: `score-seat-keeps-friends` no longer
//! keeps a rival racing to win as a friend once our army clears the denial
//! war's edge against it. `friendship-ends-at-the-race` then lets the
//! friendship lapse, and the dialogue lease refuses the racer's own offer.
//!
//! ## Why
//!
//! `score-seat-keeps-friends` (2026-11-13) exempts every seat but a
//! Domination one from `friendship-ends-at-the-race`, on a Score-seat finding:
//! its denial wars took no city in 32 tries, so the friendship was worth more.
//! It renews a lapsed friendship on the turn the host allows, and a
//! friendship runs about twenty turns: as long as a space race from its first
//! project. One renewal at the first project leaves the racer a declared
//! friend for the whole endgame, and `launcher-war-serves-every-lane` ("no
//! legal target: a friend, an ally, or a road cut") and
//! `denial-war-needs-the-lane-edge` ("they are a declared friend") both stand
//! down, however strong the seat is.
//!
//! - T11 civvis-t11-20261205T005236Z (Lv 7 Immortal, 6P Continents,
//!   Diplomatic and Religious off, China on the Culture lane): Babylon had
//!   three space projects landed by t170. We renewed its friendship at t153,
//!   t174 (power 1,082 against 808) and t195 (1,030 against 503-742), and
//!   journalled "Culture keeps the peace with Babylon | they are a declared
//!   friend" from t184 to t204, when Babylon won Science. Ours was the
//!   largest army in the world from t170 to t188.
//! - T7 civvis-t7-20261204T105503Z (Deity, Religious lane): at t161 the
//!   campaign was aimed at Babylon (two projects landed) and the friendship
//!   was renewed the same turn; the launcher war then read "a friend" until
//!   Babylon won at t191, with our army a median 2.7 times its own.
//! - Over the 35 live T7/T11 Science losses from 2026-12-04 on, the winner
//!   was renewed as a friend or spared as one after its first project in 14;
//!   in 31 of the 35 our army stood under the winner's, where the friendship
//!   is kept as before.
//!
//! ## What the gene does
//!
//! On a seat `score-seat-keeps-friends` acts for, with
//! `friendship-ends-at-the-race` on: a rival racing to win
//! (`friend_is_racing`, the same reading that gene uses) while our military
//! power is at least the lane's launcher edge (`lane_launcher_edge`, the
//! bar `denial-war-needs-the-lane-edge` and the launcher war read) times its
//! steady power is neither offered nor renewed a friendship, and is added to
//! the dialogue lease's refusals. Under the edge, or against a rival that is
//! not racing, nothing changes, and `friendship-outlasts-the-gated-race`
//! keeps reading the same edge from below. Journal: "No friendship to offer"
//! with "racer-friend-lapses-at-the-edge:".

use super::*;

impl AdvancedAi {
    /// `racer-friend-lapses-at-the-edge`: whether `score-seat-keeps-friends`
    /// leaves `other` to `friendship-ends-at-the-race`. `false` with either
    /// gene off, off the seats that gene acts for, for a rival not racing to
    /// win, and while our army is under the lane's launcher edge.
    pub(super) fn racer_friend_lapses_at_the_edge_at(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
    ) -> bool {
        self.racer_friend_lapses_at_the_edge
            && self.friendship_ends_at_the_race
            && self.score_keeps_friends_on(g)
            && self.friend_is_racing(g, other)
            && g.military_power(pid)
                >= self.lane_launcher_edge(g) * self.steady_rival_power(g, other).max(1.0)
    }
}

#[cfg(test)]
mod tests;
