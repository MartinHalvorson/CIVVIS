//! Pass on a Great Person only while a rival can claim them.
//!
//! `space-person-is-worth-the-wait` and `stranded-scientist-passes-the-claim`
//! pass on a person the seat does not want, to keep the points for the next
//! one. Passing costs a fifth of the price, and the person stays on offer
//! until **another civilization** claims them. Until then the whole class
//! gives us nobody, whatever we have banked.
//!
//! **Why (filmed Hot Seat games, Lv 4 Prince).** The wait was measured at
//! Deity, where rivals earn points as fast as we do. At Prince a person who
//! costs 980 or more after the pass can outlast the game:
//! - `rhai5-ffa-20261225T042810Z`, Science seat: passed on Mary Leakey on
//!   turn 148 for 245 points. She was still on offer when the game ended on
//!   turn 180, and 3,043 Scientist points were never spent.
//! - `rhai5-ffa-20261224T133025Z`: Margaret Mead passed on turn 154, claimed
//!   29 turns later.
//! - `rhai5-ffa-20261224T213307Z`: Mead passed on turn 161, claimed 9 turns
//!   later; Janaki Ammal passed on turn 172, on offer to the end.
//!
//! At 660 points and below, rivals already had the points and most passes
//! moved the class on the next turn.
//!
//! **The rule.** The host's Great People screen prints every major's points
//! and points a turn. A pass is worth it while some rival reaches the reduced
//! price before we would earn it again ourselves, and within [`PATIENCE`]
//! turns. Otherwise the seat claims the person and the class moves on at once.
//! On an export without those numbers the seat passes as before.

use super::AdvancedAi;
use crate::game::Game;

/// The share of the price a pass costs us, and by which the person gets
/// cheaper for everyone else: 1,225 to 980 in `rhai5-ffa-20261225T042810Z`.
#[allow(non_snake_case)]
#[inline(always)]
fn PASS_SHARE() -> f64 { crate::ai::knobs::f(1179, 0.2) }

/// The longest wait for a rival's claim that a pass is still worth, in turns.
#[allow(non_snake_case)]
#[inline(always)]
fn PATIENCE() -> f64 { crate::ai::knobs::f(1180, 10.0) }

/// What to do about a person on offer the seat does not want.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnwantedPerson {
    /// The points are short of the price: order nothing for the class.
    Hold,
    /// Pass, and a rival takes them.
    Pass,
    /// Claim them, because nobody else can and the class would stop.
    Claim,
}

impl AdvancedAi {
    /// The choice for the person on offer in `kind`, whom the seat does not
    /// want.
    pub(super) fn unwanted_person(g: &Game, pid: usize, kind: &str) -> UnwantedPerson {
        if g.live_great_person_offer_passed(pid, kind) {
            return UnwantedPerson::Hold;
        }
        let points = g.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
        let price = g.gp_cost(pid, kind);
        if points + f64::EPSILON < price {
            UnwantedPerson::Hold
        } else if Self::a_rival_can_claim(g, pid, kind, price * (1.0 - PASS_SHARE())) {
            UnwantedPerson::Pass
        } else {
            UnwantedPerson::Claim
        }
    }

    /// Whether some rival reaches `price` in class `kind` before we would earn
    /// it again, within [`PATIENCE`].
    fn a_rival_can_claim(g: &Game, pid: usize, kind: &str, price: f64) -> bool {
        let Some(rivals) = g.players[pid].live_great_person_rival_points.as_ref() else {
            return true;
        };
        let ours = g
            .great_person_points_per_turn(pid)
            .get(kind)
            .copied()
            .unwrap_or(0.0);
        let wait = if ours > 0.0 {
            (price / ours).min(PATIENCE())
        } else {
            PATIENCE()
        };
        rivals.get(kind).is_some_and(|banks| {
            banks
                .iter()
                .any(|[points, rate]| points + rate * wait >= price)
        })
    }
}

#[cfg(test)]
#[path = "passed_person_needs_a_taker/tests.rs"]
mod tests;
