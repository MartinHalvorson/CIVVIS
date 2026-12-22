//! `saved-envoys-work-the-takeover`: a dividend save is placed toward the
//! city-state it is waiting for.
//!
//! With `envoy-building-dividends` on, `advanced_envoys` prices a city-state
//! only by a 1/3/6 type-bonus package or a takeover the pool on hand can
//! finish. When none is affordable it logs "Saving envoys for a paying
//! threshold" and keeps the pool. A save has no end condition: on a board of
//! two or three met city-states, each already giving its 1-Envoy bonus,
//! each held by a rival with 6-15 Envoys, and the 3- and 6-tier buildings
//! not built, nothing is ever affordable, and the pool waits for the rest of
//! the game.
//!
//! Live T7/T11 games: civvis-t7-20261204T172312Z (Lv 8) logged the
//! save 211 times from t49 to t167 and ended with 6 Envoys unplaced, its
//! board Brussels 15/13 (ours), Taruga 3/13 and Lahore 2/10;
//! civvis-t11-20261204T235538Z (Lv 6) logged it 217 times from t61 to t211,
//! with Buenos Aires 6/11 one pool short of a takeover at the end.
//!
//! An Envoy placed stays placed, so placing it now on the city-state the
//! save would have finished first reaches the same delegation sooner and
//! leaves nothing idle. With the gene on, a city-state with no affordable
//! package is ranked by its nearest paying step (a type bonus that pays with
//! the buildings standing, or a takeover) within `SAVED_ENVOY_HORIZON`
//! Envoys, nearest first, the shipped scorer breaking ties. Every affordable
//! package still outranks it. A city-state already securely ours or shared
//! by an allied Suzerain is never worked: when nothing else is open the seat
//! still saves. Off by default, a no-op without `envoy-building-dividends`.
//!
//! **The bank does not hold a worked envoy.** `bank-envoys` is fixed on in
//! every seat, live and simulated. It keeps up to six envoys while the best
//! score is negative, and every work encoding is negative, so it banked
//! nearly every envoy this gene had chosen a place for. Over 101 six-player
//! live games of 2026-12-20 to 22 an envoy was carried from one turn to the
//! next on 4,126 turns (41 a game), and two of those games replayed logged
//! "Banking" on 23 and 32 first frames and "Working toward" on none, with
//! best scores like -2921 (three envoys away). Four simulated games logged
//! "Banking" 311 times. `advanced_envoys` now asks `saved_envoy_work_chosen`
//! before it banks.

use super::*;

/// The largest pool a save is allowed to be waiting for. A takeover further
/// away than this is not worked.
pub(super) const SAVED_ENVOY_HORIZON: i64 = 24;

/// One step of distance in the work encoding; the shipped score breaks ties
/// inside a step.
const WORK_STEP: i64 = 1_000;

/// Below every work encoding: a city-state that is not worked.
const NOT_WORKED: i64 = -(SAVED_ENVOY_HORIZON + 2) * WORK_STEP;

impl AdvancedAi {
    /// The dividend score of one city-state with the gene's ranking applied.
    /// `saved` is the shipped dividend score, `shipped` the scorer without
    /// dividends, `settled` a city-state securely ours or shared by an ally,
    /// `distance` the placements to its nearest paying step within the
    /// horizon. Exactly `saved` with the gene off or when
    /// `saved` already pays.
    pub(super) fn saved_envoy_work_score(
        &self,
        saved: i64,
        shipped: i64,
        settled: bool,
        distance: impl FnOnce() -> Option<i64>,
    ) -> i64 {
        if !self.saved_envoys_work_the_takeover || saved > 0 {
            return saved;
        }
        if settled {
            return NOT_WORKED;
        }
        Self::saved_envoy_work_encoding(distance(), shipped)
    }

    /// Nearest step first (always negative, above `NOT_WORKED`).
    pub(super) fn saved_envoy_work_encoding(distance: Option<i64>, shipped: i64) -> i64 {
        let Some(distance) = distance else {
            return NOT_WORKED;
        };
        let tie = shipped.clamp(1 - WORK_STEP / 2, WORK_STEP / 2 - 1);
        -distance.clamp(1, SAVED_ENVOY_HORIZON) * WORK_STEP + tie
    }

    /// Whether the chosen target's score is a work encoding, so the save is
    /// placed. Always false with the gene off.
    pub(super) fn saved_envoy_work_chosen(&self, score: i64) -> bool {
        self.saved_envoys_work_the_takeover && score < 0 && score > NOT_WORKED
    }

    /// The shipped score to print for a worked placement.
    pub(super) fn saved_envoy_work_shown_score(&self, score: i64) -> i64 {
        if self.saved_envoy_work_chosen(score) {
            let tie = score.rem_euclid(WORK_STEP);
            if tie >= WORK_STEP / 2 {
                tie - WORK_STEP
            } else {
                tie
            }
        } else {
            score
        }
    }
}
