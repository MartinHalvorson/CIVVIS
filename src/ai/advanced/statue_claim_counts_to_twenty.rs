//! `statue-claim-counts-to-twenty`: the Statue of Liberty is claimed past the
//! claim's 30-turn bar when its four points, with the points the Congress
//! will add before it lands, make twenty.
//!
//! **Why (live, 2026-12-11..13, 6-player Small, Diplomatic Victory on).**
//! The Emperor-and-above Science seats won 15 of 19. All four losses, each
//! to a rival's Science victory, ended on 16 to 19 points without the
//! Statue; its four points were the game. (Games dealt with Diplomatic
//! Victory off are not counted: the host's `victories` export reads
//! `diplomatic: false` there, and points win nothing.) The wins take +4 or +5 at a time (the Statue, scored
//! competitions); those losses rose by the Congress's two a session and
//! stopped short. Norway (`civvis-t12-20261213T072004Z`, Immortal, Science
//! seat) is the plainest:
//!
//! - the Statue was legal from t142 in Stavanger, the one city beside a
//!   Harbor (11 Production, 57 turns), and later in Kristiansand;
//! - `diplo-seat-wonder-claim` (armed) takes nothing slower than
//!   [`DIPLO_WONDER_MAX_TURNS`](super::diplo_wonder_claim::DIPLO_WONDER_MAX_TURNS),
//!   so it was never started; Stavanger's Production rose to 23 and the
//!   bar was met only at t189;
//! - the seat held 13 points at t142, 18 at t158 and 19 at t177, and lost
//!   to Science at t193. Started at t142 it lands near t185 at the city's
//!   rising Production.
//!
//! The Statue's site needs a Harbor beside its coast tile, and the Harbor
//! claim already moves it to a stronger coastal city where one has a site
//! (`statue_harbor_item`, three quarters of the best city's Production). In
//! Norway's game no such city existed: Stavanger made 11 Production and the
//! Statue was on offer there at 57 turns.
//!
//! `diplo-seat-statue-is-the-finisher` already starts a four-point wonder
//! past the bar, but only for a racing seat (`diplo_finisher_on`: the
//! Diplomatic lane, or a Science seat under the live-only
//! `science-seat-races-the-congress`), and holds it at its last turn. This
//! gene is the start alone, for every seat the claim serves, and only when
//! the four points decide the game.
//!
//! **What it does.** With the gene on, the wonder claim
//! (`diplo_wonder_item`) also takes a wonder past the bar when:
//!
//! - it pays [`DIPLO_FINISHER_POINTS`] (the Statue's four) or more;
//! - it lands before the turn limit;
//! - our points now, plus its own, plus [`STATUE_SESSION_POINTS`] for each
//!   Congress session before it lands, reach twenty
//!   ([`AdvancedAi::statue_points_at_landing`]). A session falls every
//!   [`STATUE_SESSION_STANDARD_TURNS`] standard turns, 20 on Online.
//!
//! Past the bar the claim already starts it only in the city that finishes
//! it soonest, or within a quarter of that (`diplo_finisher_starts_here`).
//! Nothing is held: once in a queue the claim keeps it as it keeps any claim
//! (`diplo_wonder_holds`). With the gene off nothing changes.

use super::diplo_wonder_claim::DIPLO_FINISHER_POINTS;
use super::*;

/// The points a Congress session adds to ours on the way to the Statue.
/// Live 2026-12-11..13: the Emperor-and-above losses gained exactly two a
/// session from t50 to the end; the wins two or more.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn STATUE_SESSION_POINTS() -> f64 { crate::ai::knobs::f(1674, 2.0) }

/// Standard turns between Congress sessions (20 on Online, as live, where
/// they fell at t59, 79, 99, ...). The same span `capital_moves_on` reads.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn STATUE_SESSION_STANDARD_TURNS() -> u32 { crate::ai::knobs::u(1675, 30) }

impl AdvancedAi {
    /// Our points when a wonder worth `points` lands in `turns`: those held
    /// now, its own, and [`STATUE_SESSION_POINTS`] for each Congress session
    /// before it lands.
    pub(super) fn statue_points_at_landing(
        &self,
        g: &Game,
        pid: usize,
        points: f64,
        turns: f64,
    ) -> f64 {
        let session = g.standard_duration(STATUE_SESSION_STANDARD_TURNS()).max(1) as f64;
        let sessions = (turns.max(0.0) / session).floor();
        g.players[pid].dvp as f64 + points + sessions * STATUE_SESSION_POINTS()
    }

    /// Whether the wonder claim takes a wonder worth `points`, `turns` from
    /// done with `clock` turns left, past its 30-turn bar. False with the
    /// gene off, with Diplomatic Victory off, for a lesser wonder, past the
    /// turn limit, or when its points do not make twenty. See the module.
    pub(super) fn statue_counts_to_twenty(
        &self,
        g: &Game,
        pid: usize,
        points: f64,
        turns: f64,
        clock: f64,
    ) -> bool {
        self.statue_claim_counts_to_twenty
            && g.victory_conditions.diplomatic
            && points >= DIPLO_FINISHER_POINTS()
            && turns <= clock
            && self.statue_points_at_landing(g, pid, points, turns)
                >= crate::game::DIPLOMATIC_VICTORY_POINTS as f64
    }
}

#[cfg(test)]
mod tests;
