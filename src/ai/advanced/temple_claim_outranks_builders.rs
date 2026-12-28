//! `temple-claim-outranks-builders`: the claim on the Mahabodhi Temple takes a
//! queue whose head is only a Builder for the worked backlog or a Granary for
//! a city at its housing.
//!
//! **Why (seven live Deity games against RHAI v5 that could build it,
//! six-player Online, Diplomatic Victory on, 2026-12-27).** The Temple pays
//! two of the twenty points, and the first civilization to finish it takes
//! them. In four of the seven the host offered it 4 to 14 turns before we
//! started it, and in each the city that could build it stood idle meanwhile:
//!
//! - `civvis-t12-20261228T030424Z`: Toronto was offered it from t69 at 10 to
//!   20 turns and trained seven Builders in a row until t83;
//! - `civvis-t12-20261228T052321Z`: the capital was offered it at 8 to 10
//!   turns and stood idle on t64, t66 and t68: two Builders, then a Settler.
//!   The Temple began in a slower city on t71;
//! - `civvis-t12-20261228T020543Z`: offered from t55, begun on t68 behind a
//!   Settler, three Builders and a Granary;
//! - `civvis-t12-20261228T024416Z`: a Granary took the queue on t71 and the
//!   Temple began on t75. A rival finished it on t79. That seat stood on 18
//!   points at the t152 Congress and lost to a Science victory on t159.
//!
//! `the-worked-backlog-gets-its-builder-first` claims an idle queue before the
//! wonder claim runs, and [`AdvancedAi::claim_diplo_wonder`] passed over every
//! city whose head that rule holds. An improvement can wait for ten turns; the
//! Temple cannot.
//!
//! **What stays ahead of it.** The early Settler floor, a deterrent or door
//! defender, a Trader for an empty route, repairs, a paused district, and
//! anything that finishes this turn. The displaced item keeps its progress.
//! Off, or for any other wonder, nothing changes.

use super::diplo_wonder_claim::MAHABODHI_TEMPLE;
use super::*;

impl AdvancedAi {
    /// Whether the claim on `item` may displace a backlog Builder or a bound
    /// city's Granary: the Mahabodhi Temple, while its points count.
    pub(super) fn temple_outranks_builders(&self, g: &Game, item: &Item) -> bool {
        self.temple_claim_outranks_builders
            && self.plays_planning_rules()
            && g.victory_conditions.diplomatic
            && matches!(item, Item::Wonder { wonder, .. } if *wonder == MAHABODHI_TEMPLE)
    }
}

#[cfg(test)]
mod tests;
