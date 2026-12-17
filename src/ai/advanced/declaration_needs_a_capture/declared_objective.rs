//! `declared-capture-is-the-objective` (opt-in): the city that let our own
//! declaration through `declaration-needs-a-capture` is the campaign's first
//! objective, and so the board's Siege row, for the window the gate read it
//! in.
//!
//! # Why
//!
//! T11 `civvis-t11-20261211T050021Z` (Lv 8 Deity, Byzantium, Culture lane):
//! at t102 the gate read "Gondar reads 85% within 7 turns (calibrated; raw
//! 100%), walls 0" and the seat declared on Ethiopia at 1073 power against
//! 250. The campaign's first objective had been Lalibela (walls 100) since
//! t99, and the board opened only "Siege Lalibela". Task force 38 (13-18
//! land units, 762-846 strength against a bill of 85-181) stood at `stage`
//! from t102 to t116 with "breakers: 0 gun(s) fit ... nothing to open the
//! walls"; walls 100/100 and city 200/200 were never touched, and no Siege
//! Gondar row ever stood. By t137 we offered peace at parity, with no city
//! taken. `civvis-t11-20261211T010236Z` t192 is the same shape: the gate
//! passed on Gadir while the objective stayed Ziz (walls 400) until t197.
//! Nothing carried the gate's city into the campaign planner.
//!
//! # The rule
//!
//! - **Latch:** the turn the gate reads [`CaptureVerdict::Go`] on a city of
//!   a major we were at peace with, and we are at war with that major later
//!   the same turn (the gate reads only rivals at peace, so the war is our
//!   own declaration), while the plan aims at that major and its first
//!   objective is another city.
//! - **Hold:** the plan's `target_city` is the gate's city through the
//!   window the gate read it in ([`OPEN_WINDOW`] open, [`WALLED_WINDOW`]
//!   walled). The plan is rewritten after the turn's strategy settles and
//!   again right after diplomacy, so the declaration turn's own board reads
//!   it. One journal line a turn.
//! - **Release:** the window closes, the war ends, the city changes hands,
//!   the plan re-aims at another rival or at a city of ours (a home
//!   emergency), or the gate's own reading of the city, re-read once a turn,
//!   falls below [`DECLARE_P`] or finds walls nothing in the corps opens.
//!
//! Faith wars use the ungated opener and wars declared on us never pass the
//! gate, so neither latches. Off, nothing reads the memo's readings and every
//! plan is what it was.

use super::CaptureVerdict;
#[cfg(doc)]
use super::{OPEN_WINDOW, WALLED_WINDOW};
use crate::ai::advanced::AdvancedAi;

/// The latched city and its window.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DeclaredCapture {
    pub(crate) target: usize,
    pub(crate) city: u32,
    /// The objective the plan held at the declaration.
    pub(crate) displaced: Option<u32>,
    pub(crate) declared: u32,
    /// The last turn of the gate's window.
    pub(crate) until: u32,
    /// The turn of the last re-read, and whether it still held.
    read: Option<(u32, Result<f32, String>)>,
    journaled: Option<u32>,
}

impl AdvancedAi {}

/// Record a Go reading for the latch. Read only with the gene on.
pub(super) fn remember_go(memo: &mut super::CaptureMemo, target: usize, verdict: &CaptureVerdict) {
    if let CaptureVerdict::Go(reading) = verdict {
        memo.go.insert(target, reading.clone());
    }
}
