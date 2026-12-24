//! `stacked-great-people-step-apart`: when two or more of our Great People
//! share a tile with an open Great Work slot one of them could fill, one
//! stays and the others step off, so the host lets the one left activate.
//!
//! **Why (tourney fixer, `great-works-people-left-idle`, four T11 games of
//! 2026-12-05).** Civ VI's Activate is refused to a Great Person sharing its
//! tile with another Great Person. Across the 60 T7/T11 runs on this host
//! from 2026-12-01, a Writer, Artist or Musician with moves standing on a
//! host activation plot with `slot_open: true` read `can_activate: true` 97
//! of 98 unit-turns when alone and 0 of 159 when another Great Person shared
//! the tile. The stock bridge pass reads that as a cooldown ("wait for the
//! next export") and gives neither person an order, and the control mod's
//! own fallback re-asks a MOVE_TO onto the tile it already stands on, so the
//! stack never breaks:
//! - civvis-t11-20261205T091546Z (Lv 7): the Palace was freed for Vivaldi at
//!   t109 (`palace-makes-room-for-the-music`); Vivaldi and Donatello (later
//!   Hokusai too) stood on it, slot open, for 44 turns (t110-t153) and
//!   neither activated. Donatello never placed a work in the game.
//! - civvis-t11-20261205T125505Z (Lv 6): the Palace freed at t144; Angelica
//!   Kauffman and Antonio Carlos Gomez stood on it t145-t152, slot open,
//!   until other slots drew both away.
//! - civvis-t11-20261205T103726Z t141: once Qiu Ying walked off the capital,
//!   Yatsuhashi Kengyo, alone on the freed Palace, activated the next turn.
//!
//! **What the gene does** (live bridge,
//! `civvis_orders/stacked_great_people_step_apart.rs`): on a tile holding
//! two or more of our Great People, none of whom the host lets activate, and
//! at least one unordered person on an open slot there, that person stays
//! (the one with the fewest other open slots, then a Musician before an
//! Artist before a Writer, then the lowest id) and every
//! other unordered person on the tile is sent to its own nearest other open
//! slot, or else to the nearest free land district tile of ours within three
//! tiles. The next export shows the keeper alone, and the stock pass
//! activates it. Persons the stock pass already ordered are never touched.
//!
//! **A person in the way.** A Great Person with nowhere to put a work stands
//! where it last was, often on a Theater Square another one needs, and two
//! cannot share a tile: `defer_great_person_plot_conflicts` drops the second
//! one's move every turn. In rhai5-match-20261219T094320Z a Writer with every
//! Writing slot full stood on Coba's Theater from t130 to t167, the last turn
//! read, while up to four Artists waited five tiles away for the three empty
//! slots of its Art Museum. Over 42 recorded seats the tile a Great Person
//! walked to was taken on 374 of 1,897 turns, 159 of them by one with no slot
//! at all. So an unordered person that can fill nothing where it stands steps
//! off a tile another one is ordered onto, to the nearest free land district
//! tile of ours within three tiles.
//!
//! Off, nothing changes. No victory target is assumed: a placed Great Work
//! is Culture and Tourism for any seat.

use super::*;

impl AdvancedAi {
    /// Whether the live bridge splits a stack of Great People on an open
    /// slot.
    pub fn stacked_great_people_step_apart_on(&self) -> bool {
        self.stacked_great_people_step_apart
    }
}
