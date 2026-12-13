//! `trade-district-spares-the-claimed-zone`: the trade district claims
//! (`trade-district-follows-the-campus`, `trade-district-before-the-library`
//! and the Culture seat's version) leave an Industrial Zone or Workshop at a
//! queue's head alone while `industrial-zone-claims-the-producer-queue` holds
//! it ([`AdvancedAi::producer_zone_claim_holds`]).
//!
//! **Why (live T11/T12 runs, 12-11..13).** The producer claim runs before the
//! trade claim in the same turn, and the trade claim's shared rule
//! ([`AdvancedAi::trade_claim_may_pass`]) gives "the second slot" to the
//! trade district: an Industrial Zone with no Production in it may be
//! displaced. The producer claim's fresh zone never has Production in it, so
//! the trade claim undoes it the turn it is made, and `Action::Produce`
//! replaces the head without queueing the zone again.
//! - Over the runs on disk a trade claim displaced an Industrial Zone or
//!   Workshop 136 times: 129 the same turn the producer claim had queued it
//!   in that city (Science 79, Domination 40, Religion 10, other 7).
//! - 27 of the 136 cities still held no zone 20 turns later.
//! - `civvis-t12-20261213T000445Z` (Immortal duel against Georgia):
//!   - Hobart claimed its Industrial Zone at t122 and t132, and Adelaide at
//!     t136. Each time `trade-district-before-the-library` took the queue for
//!     a Commercial Hub that turn.
//!   - At t130 the empire's ten cities held seven Campuses and no Industrial
//!     Zone, at 119 Production a turn against Georgia's 710.
//!   - It still held none when the capital fell at t144.
//!
//! The factory claim already reads the producer claim's hold, and the
//! producer claim reads the trade claim's. This makes the pair symmetric:
//! whichever claim takes a queue first keeps it.
//!
//! **What the gene does.** Inside `trade_claim_may_pass`, a head the producer
//! claim holds keeps its queue, like the Granary, Builder, Aqueduct and
//! University heads the rule already keeps. Off, nothing changes.

use super::{AdvancedAi, StrategicPlan};
use crate::game::{Game, Item};

impl AdvancedAi {
    /// Whether the trade claims leave `head` at `cid` alone: an Industrial
    /// Zone or Workshop the producer claim holds. Always false with the gene
    /// off.
    pub(super) fn trade_claim_spares_the_zone(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        head: &Item,
    ) -> bool {
        self.trade_district_spares_the_claimed_zone
            && self.producer_zone_claim_holds(g, pid, cid, plan, head)
    }
}

#[cfg(test)]
mod tests;
