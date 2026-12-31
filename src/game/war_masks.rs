//! Whom each player is at war with, kept while a guard for queries lives.
//!
//! Most of a turn's questions about war come out of loops over units or cities that
//! ask the same player about one owner after another. Each answer reads both players,
//! the list of wars and, for a city-state, its Suzerain. While a guard lives the board
//! cannot change, so after a few questions about one player all of its answers are
//! worked out together, and the next question about it reads one bit.
use super::Game;
use std::cell::Cell;

/// How many questions about a player go by before all of its answers are worked out.
const A_FEW: u8 = 8;
/// The players a mask has room for.
const ROOM: usize = 64;

pub(in crate::game) struct WarMasks {
    /// The players whose mask is kept, a bit for each.
    kept: Cell<u64>,
    masks: [Cell<u64>; ROOM],
    /// How often each player without a mask was asked about.
    asked: [Cell<u8>; ROOM],
    /// The players with a count in `asked`, a bit for each.
    counted: Cell<u64>,
}

impl Default for WarMasks {
    fn default() -> Self {
        Self {
            kept: Cell::new(0),
            masks: [const { Cell::new(0) }; ROOM],
            asked: [const { Cell::new(0) }; ROOM],
            counted: Cell::new(0),
        }
    }
}

impl WarMasks {
    /// Whom `player` is at war with, if that is kept.
    #[inline]
    pub(in crate::game) fn of(&self, player: usize) -> Option<u64> {
        (player < ROOM && self.kept.get() >> player & 1 != 0).then(|| self.masks[player].get())
    }

    fn keep(&self, player: usize, mask: u64) {
        self.masks[player].set(mask);
        self.kept.set(self.kept.get() | 1 << player);
    }

    /// Counts a question about `player`, and says whether it is the one after which its
    /// mask is worth working out. It says so once: the mask is worked out from questions
    /// of its own, and those must not ask for it again.
    fn asked_often(&self, player: usize) -> bool {
        let Some(asked) = self.asked.get(player) else {
            return false;
        };
        let times = asked.get().saturating_add(1);
        asked.set(times);
        self.counted.set(self.counted.get() | 1 << player);
        times == A_FEW
    }

    /// The board may change now.
    pub(in crate::game) fn forget(&self) {
        self.kept.set(0);
        let mut counted = self.counted.replace(0);
        while counted != 0 {
            self.asked[counted.trailing_zeros() as usize].set(0);
            counted &= counted - 1;
        }
    }
}

impl Game {
    /// Bitmask of the players `owner` is at war with, when there are at most 64, kept
    /// for the guard that is alive so that repeated checks of zones of control, movement
    /// and combat share it.
    #[inline]
    pub(crate) fn war_mask_cached(&self, owner: usize) -> Option<u64> {
        self.memo
            .wars
            .of(owner)
            .or_else(|| self.work_out_wars_of(owner))
    }

    #[inline(never)]
    fn work_out_wars_of(&self, owner: usize) -> Option<u64> {
        let mask = self.war_mask_for(owner)?;
        if self.memo.any_open() {
            self.memo.wars.keep(owner, mask);
        }
        Some(mask)
    }

    #[inline]
    pub fn is_at_war(&self, a: usize, b: usize) -> bool {
        if a == b {
            return false;
        }
        let wars = &self.memo.wars;
        let known = match (wars.of(a), wars.of(b)) {
            (Some(mask), _) => Some((mask, b)),
            (_, Some(mask)) => Some((mask, a)),
            _ => None,
        };
        match known {
            Some((mask, other)) if other < self.players.len() => {
                let at_war = mask >> other & 1 != 0;
                debug_assert_eq!(at_war, self.is_at_war_uncached(a, b));
                at_war
            }
            _ => self.is_at_war_unkept(a, b),
        }
    }

    #[inline(never)]
    fn is_at_war_unkept(&self, a: usize, b: usize) -> bool {
        if self.memo.any_open() {
            for (player, other) in [(a, b), (b, a)] {
                if self.memo.wars.asked_often(player) && other < self.players.len() {
                    if let Some(mask) = self.work_out_wars_of(player) {
                        return mask >> other & 1 != 0;
                    }
                }
            }
        }
        self.is_at_war_uncached(a, b)
    }
}

#[cfg(test)]
mod tests;
