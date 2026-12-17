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
use super::BasicAi;

impl BasicAi {}

#[cfg(test)]
mod tests;
