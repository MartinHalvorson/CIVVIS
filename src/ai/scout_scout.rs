//! `scout-scout-opening` (opt-in): the capital follows its opening Scout with
//! a second Scout.
//!
//! Operator, 2026-12-04: "why never lead scout scout? try this and collect
//! data on it". Of the 1,863 finished Lv 8 games on the run ledger whose
//! capital build order is on record, not one capital finished a Scout and
//! then another (Scout then Slinger 850, Scout then Settler 537, Scout then
//! Builder 102). It is not rare, it is impossible:
//!
//! - the opening book (`Weights::open0..open3`, places in `OPENING_MENU`)
//!   holds one Scout slot, the first;
//! - every pick after the book is priced by a scorer that values a Scout at
//!   `-2_000` while the empire owns one (the unit arm of `AdvancedAi`'s item
//!   value: `unit == "scout" && counts.scouts >= 1`), unless the opt-in
//!   `early-contact-window` gene is on, and `BasicAi::pick_item` only
//!   rebuilds recon that is missing.
//!
//! With this on, the first time the capital's queue is empty while the
//! empire holds exactly one recon unit and has none queued, before its
//! second city and before [`SECOND_SCOUT_BY_TURNS`] standard turns (turn 25
//! at Online), the capital starts a second Scout ahead of the book's next
//! slot. On the live book (Scout, Settler, Builder, Slinger) that is the
//! turn the first Scout comes out. The book's slot is not spent: it plays
//! on after the second Scout. Once a game. A first Scout that never stood
//! (the barbarian defence took its queue) leaves the gene silent, and the
//! barbarian defence, which runs before it, still takes the queue under
//! pressure.
use super::{BasicAi, UnitDoctrine};
use crate::game::{Action, Game, Item};
use crate::think;

/// `scout-scout-opening`: no second Scout is started at or after this many
/// standard turns (turn 25 at Online), the same bound as the opening Scout's
/// replacement (`scout_first::OPENING_SCOUT_LOSS_TURNS`). Early Empire closes
/// the city-states' borders at turns 23-30 of the deployment shape, so a
/// second pair of eyes after that meets nobody a Scout could not.
pub(crate) const SECOND_SCOUT_BY_TURNS: u32 = 37;

impl BasicAi {
    /// Recon units of ours on the board, and whether any city has one queued.
    fn scout_scout_recon(g: &Game, pid: usize) -> (usize, bool) {
        let fielded = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| Self::unit_doctrine(g, *uid) == UnitDoctrine::Recon)
            .count();
        let queued = g.player_city_ids(pid).into_iter().any(|cid| {
            g.cities[&cid].queue.iter().any(|item| match item {
                Item::Unit { unit } | Item::Formation { unit, .. } => g
                    .rules
                    .units
                    .get(unit)
                    .is_some_and(|spec| spec.promotion_class == "recon"),
                _ => false,
            })
        });
        (fielded, queued)
    }

    /// `scout-scout-opening`: the capital `cid`, idle, starts the empire's
    /// second Scout. True when it did. No-op with the gene off.
    pub(super) fn play_scout_scout_opening(&mut self, g: &mut Game, pid: usize, cid: u32) -> bool {
        if !self.scout_scout_opening || self.minor || self.barb || self.second_scout_ordered {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if !city.is_capital
            || city.owner != pid
            || !city.queue.is_empty()
            || g.turn >= g.standard_duration(SECOND_SCOUT_BY_TURNS)
            || g.player_city_ids(pid).len() != 1
        {
            return false;
        }
        let (fielded, queued) = Self::scout_scout_recon(g, pid);
        let item = Item::Unit {
            unit: crate::name!("scout"),
        };
        if fielded != 1
            || queued
            || !g.can_produce(pid, cid, &item)
            || g.apply(pid, &Action::Produce { city: cid, item }).is_err()
        {
            return false;
        }
        self.second_scout_ordered = true;
        think!(self.journal, Cities, Decision,
               "{} follows its Scout with a second Scout", g.cities[&cid].name;
               "scout-scout-opening: the first Scout is out, the empire has one city and no \
                other recon, and it is before turn {}; the opening book plays on after it",
               g.standard_duration(SECOND_SCOUT_BY_TURNS));
        true
    }
}

#[cfg(test)]
mod tests;
