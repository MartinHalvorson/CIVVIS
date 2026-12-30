//! Allocation in an observed CplFfa planning world. A shared allocator tells
//! a player how many pieces have been created anywhere behind the fog.
//! Keep every issued id. Give each speculative phase an independent range
//! above the host ids. The normal binding code already requires a placement
//! match for any id at least as large as the opening host counter.

use super::Game;
use crate::game::DuelTrades;
use std::ops::RangeInclusive;

// Keep the sign bit clear even when the slot is full. Roster storage is
// sparse. No allocation or scan in this module scales with the id itself.
const FIRST: u32 = 1 << 28;
const SEATS: u32 = 64;
const PHASE: u32 = 4096;
const TURN: u32 = SEATS * 2 * PHASE;

impl Game {
    // An object created in the observed plan or its virtual upkeep has
    // a temporary number. It cannot supply the host's random card draw.
    // The next opening carries the issued number and its ordinary menu.
    pub(crate) fn uses_provisional_id(&self, id: u32) -> bool {
        id >= FIRST
            && self.next_id >= FIRST
            && self.duel_trades == Some(DuelTrades::CplFfa)
            && self.host_observed.is_empty()
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Slots(Option<u32>);

impl Slots {
    pub(super) fn observed(g: &Game) -> Option<Self> {
        if g.duel_trades != Some(DuelTrades::CplFfa) || !g.host_observed.is_empty() {
            return Some(Self::default());
        }
        // A board restored with a stale counter must not alias a real
        // piece with a reserved id. Rosters iterate in ascending id order.
        if g.units.keys().next_back().is_some_and(|id| *id >= FIRST)
            || g.cities.keys().next_back().is_some_and(|id| *id >= FIRST)
            || g.spies.keys().next_back().is_some_and(|id| *id >= FIRST)
            || g.pending_emergencies.iter().any(|r| r.id >= FIRST)
            || g.active_emergencies.iter().any(|r| r.id >= FIRST)
        {
            return None;
        }
        let start = FIRST.checked_add(g.turn.checked_mul(TURN)?)?;
        (g.next_id < FIRST
            && g.players.len() <= SEATS as usize
            && start.checked_add(TURN)? <= (1 << 31))
            .then_some(Self(Some(start)))
    }

    pub(super) fn orders(self, game: &mut Game, seat: usize) -> RangeInclusive<u32> {
        self.begin(game, seat, 0)
    }

    // Closing one seat on the rolling copy can train units for the next.
    // Never let their provisional ids reveal the previous allocation count.
    pub(super) fn upkeep(self, game: &mut Game, seat: usize) -> RangeInclusive<u32> {
        self.begin(game, seat, PHASE)
    }

    fn begin(self, game: &mut Game, seat: usize, offset: u32) -> RangeInclusive<u32> {
        let Some(start) = self.0 else {
            return 0..=u32::MAX;
        };
        let first = start + seat as u32 * 2 * PHASE + offset;
        game.next_id = first;
        first..=first + PHASE
    }
}
