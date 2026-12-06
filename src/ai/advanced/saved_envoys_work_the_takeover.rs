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
//! Live T7/T11 games after `idle-envoys-pay-the-confederation` was armed
//! (it pays only while Merchant Confederation is slotted, and its surplus
//! path needs `bank-envoys`): civvis-t7-20261204T172312Z (Lv 8) logged the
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
//! still saves. Off by default, a no-op without `envoy-building-dividends`
//! and while `idle-envoys-pay-the-confederation` spends a surplus.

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
    /// horizon. Exactly `saved` with the gene off, during a surplus, or when
    /// `saved` already pays.
    pub(super) fn saved_envoy_work_score(
        &self,
        saved: i64,
        shipped: i64,
        settled: bool,
        surplus: bool,
        distance: impl FnOnce() -> Option<i64>,
    ) -> i64 {
        if !self.saved_envoys_work_the_takeover || surplus || saved > 0 {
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
    /// placed. Always false with the gene off or during a surplus.
    pub(super) fn saved_envoy_work_chosen(&self, score: i64, surplus: bool) -> bool {
        self.saved_envoys_work_the_takeover && !surplus && score < 0 && score > NOT_WORKED
    }

    /// The shipped score to print for a worked placement.
    pub(super) fn saved_envoy_work_shown_score(&self, surplus: bool, score: i64) -> i64 {
        if self.saved_envoy_work_chosen(score, surplus) {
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
