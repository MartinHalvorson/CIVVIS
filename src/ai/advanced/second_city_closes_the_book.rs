//! `second-city-closes-the-book`: the capital's four-build opening book ends
//! the turn the empire holds its second city, however many of its slots it
//! has played.
//!
//! **Why (hot seat duel `duel-dev-20261129T0248Z`, 2026-11-28: the Religion
//! seat `holy`, Japan, against a person, Duel Pangaea, Online, Prince, the
//! live genome).**
//! - The book's slots are spent only when the book itself plays one. The
//!   capital's queue went to the under-fire Warrior (t3, t7),
//!   `rapid-city-expansion-2`'s Settler (t10, t14, t17: "reserves this next
//!   build while preserving the rest of the opening book") and the opening's
//!   barbarian defenders (t11 Slinger, t24 Archer). The book stood at its
//!   first slot, the Scout of t2, until its own Settler slot played at t27:
//!   a third Settler, with the second still pinned in the capital.
//! - Every strategic production writer waits for the book (`take_turn_inner`'s
//!   `if self.base.book_pos < 4`): `religious_production` and the idle-queue
//!   claims, among them `prophet-builds-its-site`,
//!   `capital-monument-after-the-second-city`, `backlog-builder-takes-the-queue`
//!   and the land recon reserve. To turn 30 the seat placed no Holy Site, built
//!   no Monument, earned 0 to 1 Faith a turn, and its first Builder was Tokyo's
//!   ordinary pick at t28, though Astrology came at t11 and Tokyo at t22.
//! - The same frozen decider on the same boards with the book counted as
//!   played (`--resumed`, the state of a decider restarted mid-game) queues
//!   the Holy Site at t22, t23, t24 and t27 (`prophet-builds-its-site`), the
//!   capital's Monument and Tokyo's backlog Builder at t24.
//!
//! **What it does.** While the book is still in play, in the production pass
//! of a turn on which the empire holds two or more cities, the book is closed
//! (`BasicAi::skip_opening_book`) and the journal says how many of its four
//! builds it played. Every queue is the strategic layer's from then on, so a
//! Religion seat's Holy Site starts the turn the second city stands, as
//! `astrology-before-the-second-city` assumes. Off, for a minor or a barbarian,
//! below two cities, or once the book is done, nothing changes.

use super::*;

/// The city count at which the opening book has done its work.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn BOOK_CLOSING_CITIES() -> usize { crate::ai::knobs::z(109, 2) }

/// The opening book's length, `BasicAi::cities`' `book_pos < 4`.
const BOOK_SLOTS: usize = 4;

impl AdvancedAi {
    /// See the module. Exact no-op with the gene off, for a minor or a
    /// barbarian, once the book is played, and below two cities.
    pub(super) fn close_the_book_at_the_second_city(&mut self, g: &Game, pid: usize) {
        if !self.second_city_closes_the_book
            || self.base.minor
            || self.base.barb
            || self.base.opening_book_played()
        {
            return;
        }
        let cities = g.player_city_ids(pid).len();
        if cities < BOOK_CLOSING_CITIES() {
            return;
        }
        let played = self.base.book_pos.min(BOOK_SLOTS);
        self.base.skip_opening_book();
        think!(self.journal(), Cities, Decision,
               "The opening book closes at the second city";
               "second-city-closes-the-book: {played} of {BOOK_SLOTS} opening builds played and \
                {cities} cities stand; the strategic claims take every queue from here");
    }
}

#[cfg(test)]
mod tests;
