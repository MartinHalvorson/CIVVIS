//! Whom each seat is at war with, kept until something that decides it changes.
//!
//! Late in a game two seats' war is asked about some fifty thousand times a turn, by every
//! zone of control, every threat and every city on a front. The answer is more than the
//! declared wars: teams, the barbarians, Free Cities, and city-states that follow their
//! Suzerain. So a seat's whole row is worked out once, and read until then as one bit.
//!
//! A board that is copied starts without rows. Most copies try one action and are dropped.

use super::Game;
use std::cell::Cell;

/// The seats that have a row. A world with more of them asks each pair on its own.
const SEATS: usize = 64;

/// All that an answer is read from: equal stamps, equal rows.
#[derive(Clone, Copy, Default)]
struct Stamp {
    /// Teams, who is alive, what kind of seat each is, Envoys, Governors.
    players: u64,
    /// The city that Amani sits in may change hands.
    cities: u64,
    /// The declared wars.
    wars: u64,
    /// The turn (Amani may be disabled until one), the barbarians' seat, and whether
    /// this is an arena or is played to the last civilization.
    rest: u64,
}

impl Stamp {
    /// One comparison rather than four: nearly every question finds them equal.
    #[inline]
    fn is(self, other: Self) -> bool {
        (self.players ^ other.players)
            | (self.cities ^ other.cities)
            | (self.wars ^ other.wars)
            | (self.rest ^ other.rest)
            == 0
    }
}

pub(super) struct WarRows {
    stamp: Cell<Stamp>,
    /// The seats whose row is worked out.
    known: Cell<u64>,
    /// The seats asked about since the stamp was set. A row costs some ten questions, so
    /// one is worked out for a seat that is asked about again.
    asked: Cell<u64>,
    /// Bit `b` of row `a` is set where the two are at war.
    rows: [Cell<u64>; SEATS],
}

impl Default for WarRows {
    fn default() -> Self {
        Self {
            stamp: Cell::default(),
            known: Cell::new(0),
            asked: Cell::new(0),
            rows: [const { Cell::new(0) }; SEATS],
        }
    }
}

impl WarRows {
    #[inline]
    fn row(&self, seat: usize) -> Option<u64> {
        ((self.known.get() >> seat) & 1 == 1).then(|| self.rows[seat].get())
    }
}

impl Game {
    #[inline]
    fn war_stamp(&self) -> Stamp {
        let barbarians = self.barb_pid.map_or(0, |seat| seat as u64 + 1);
        Stamp {
            players: self.players.epoch_beyond_sight(),
            cities: self.cities.generation(),
            wars: self.at_war.written(),
            rest: u64::from(self.turn)
                ^ (barbarians << 32)
                ^ (u64::from(self.is_arena()) << 62)
                ^ (u64::from(self.plays_to_the_last_civ()) << 63),
        }
    }

    /// The rows, where they still hold.
    #[inline]
    fn war_rows(&self) -> Option<&WarRows> {
        let rows = self.memo.war_rows.get()?;
        rows.stamp.get().is(self.war_stamp()).then_some(rows)
    }

    /// The rows, emptied if they no longer hold.
    fn war_rows_afresh(&self) -> &WarRows {
        let rows = self.memo.war_rows.get_or_init(Default::default);
        let stamp = self.war_stamp();
        if !rows.stamp.get().is(stamp) {
            rows.stamp.set(stamp);
            rows.known.set(0);
            rows.asked.set(0);
        }
        rows
    }

    #[inline]
    pub fn is_at_war(&self, a: usize, b: usize) -> bool {
        if a == b {
            return false;
        }
        let seats = self.players.len();
        if seats > SEATS || a >= seats || b >= seats {
            return self.is_at_war_uncached(a, b);
        }
        let kept = self.war_rows().and_then(|rows| {
            let of_a = rows.row(a).map(|row| (row >> b) & 1 == 1);
            of_a.or_else(|| rows.row(b).map(|row| (row >> a) & 1 == 1))
        });
        let at_war = kept.unwrap_or_else(|| self.is_at_war_first_asked(a, b));
        debug_assert_eq!(at_war, self.is_at_war_uncached(a, b), "{a} and {b}");
        at_war
    }

    #[cold]
    #[inline(never)]
    fn is_at_war_first_asked(&self, a: usize, b: usize) -> bool {
        let rows = self.war_rows_afresh();
        let asked = rows.asked.get();
        rows.asked.set(asked | (1 << a) | (1 << b));
        let (seat, other) = if (asked >> a) & 1 == 1 {
            (a, b)
        } else if (asked >> b) & 1 == 1 {
            (b, a)
        } else {
            return self.is_at_war_uncached(a, b);
        };
        match self.war_mask_first_asked(seat) {
            Some(row) => (row >> other) & 1 == 1,
            None => self.is_at_war_uncached(a, b),
        }
    }

    /// The seats `owner` is at war with, one bit each. `None` in a world with more than
    /// [`SEATS`] of them.
    #[inline]
    pub(crate) fn war_mask_cached(&self, owner: usize) -> Option<u64> {
        if owner >= SEATS || self.players.len() > SEATS {
            return None;
        }
        let kept = self.war_rows().and_then(|rows| rows.row(owner));
        debug_assert!(
            kept.is_none() || kept == self.war_mask_for(owner),
            "{owner}"
        );
        kept.or_else(|| self.war_mask_first_asked(owner))
    }

    #[cold]
    #[inline(never)]
    fn war_mask_first_asked(&self, owner: usize) -> Option<u64> {
        let row = self.war_mask_for(owner)?;
        let rows = self.war_rows_afresh();
        rows.rows[owner].set(row);
        rows.known.set(rows.known.get() | (1 << owner));
        Some(row)
    }
}

#[cfg(test)]
mod tests;
