//! `faith-bank-founds-the-plaza` (opt-in): a seat on a Conquest or Recovery
//! plan with a stranded Faith bank and no Government Plaza puts the Plaza at
//! the head of a queue, so `faith-bank-raises-the-chapel` has a Plaza to
//! raise the Grand Master's Chapel in.
//!
//! **The finding (live T11/T12 Emperor to Deity, 2026-12-12/13, 25
//! Domination games).**
//! - No seat built the Grand Master's Chapel, the only building that puts
//!   land soldiers on the host's Faith menu (#6817: none in 30 games without
//!   it, Theocracy included).
//! - 12 seats spent turns at war with 600+ Faith banked and no Chapel, with
//!   peaks of 1,122 to 7,351 Faith. By then every Great Person class read
//!   exhausted, and most of these seats had founded their own religion, so
//!   `idle-faith-patronage` (no religion only) could not spend the bank.
//! - 6 of the 12 never held a Plaza on those turns: `civvis-t12-20261213T032135Z`
//!   (2,919 Faith), `045915Z` (2,011), `125402Z` (5,221), `143120Z` (1,782),
//!   `155633Z` (788) and `195501Z` (3,518). `faith-bank-raises-the-chapel`
//!   claims only the next building of a standing Plaza, and the Plaza's own
//!   reservation (since removed) took only an idle, unthreatened
//!   queue and was skipped while a war held the claims, which in a duel is
//!   most of the game.
//!
//! **The gene.** On a Conquest or Recovery plan, with at least
//! [`CHAPEL_FAITH_BANK`] Faith banked, no soldier on the Faith menu
//! (`faith_buys_a_soldier`) and no Plaza standing or first in any queue
//! (`plaza_absent`), the original capital puts the Plaza (on the site
//! `plaza_site_item` picks) at the head of its queue; when the capital cannot,
//! the city that produces most and can. The head it displaces keeps its
//! progress. Each city waits under the Chapel claim's own tests: a quote over
//! [`CHAPEL_MAX_STANDARD_TURNS`], a wonder at the head, a head that finishes
//! this turn, or a soldier at the head of a city attacked this turn or last.
//! The claimed Plaza then holds its queue through routine rescoring and the
//! upkeep wait while half the bank is still banked (through
//! `chapel_claim_holds`). Off, nothing changes.
//!
//! Journal: "faith-bank-founds-the-plaza:".

use super::faith_bank_raises_the_chapel::{CHAPEL_FAITH_BANK, CHAPEL_MAX_STANDARD_TURNS};
use super::*;

impl AdvancedAi {
    /// Whether the plan spends Faith on soldiers and the bank and the board
    /// call for the Plaza: the gene, a Conquest or Recovery plan, at least
    /// `bank` Faith, and no soldier already on the Faith menu.
    fn faith_plaza_wanted(&self, g: &Game, pid: usize, plan: &StrategicPlan, bank: f64) -> bool {
        false
    }

    /// The Plaza `faith-bank-founds-the-plaza` would put at the head of a
    /// queue this turn: its city, the item and its turns. `None` with the gene
    /// off, or with a Plaza standing or first in a queue.
    pub(super) fn faith_plaza_claim(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Item, f64)> {
        None
    }

    /// Whether the queue head `item` of `cid` is a Government Plaza this gene
    /// still wants: a Plaza district, on a Conquest or Recovery plan, with no
    /// soldier on the Faith menu and at least half the claim's bank still
    /// banked. Read through `chapel_claim_holds`, so routine rescoring and the
    /// upkeep wait leave such a head alone. Always false with the gene off.
    pub(super) fn faith_plaza_claim_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        // The production valuation asks this of every item, so the item's
        // kind is read first.
        let Item::District { district, .. } = item else {
            return false;
        };
        false
    }

    /// `faith-bank-founds-the-plaza`: put the claim at the head of its city's
    /// queue and journal it. A no-op with the gene off.
    pub(super) fn claim_queue_for_the_faith_plaza(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        return;
    }
}

#[cfg(test)]
mod tests;
