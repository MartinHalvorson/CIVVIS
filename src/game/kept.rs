//! A game as a turn that is kept holds it, to be gone back to.
//!
//! A copy of a game shares with it whatever neither has written to since. That
//! is no help with the ground or with what the players remember of it: each is
//! one piece, and a turn writes to a few hexes of it, so a kept turn held them
//! all again. Here they are folded (`crate::world::FoldedGround`), each block
//! shared with the turn kept before it where the two agree.

use super::{BlackSwan, Chronicle, Game};
use crate::actionlog::ActionLog;
use crate::world::{FoldedGround, FoldedMemory, TileGrid, TileMemory};

/// See the module.
#[derive(Clone)]
pub struct KeptGame {
    /// The game without its ground. It is not to be played or asked about the
    /// world, so it is not given out.
    rest: Game,
    ground: FoldedGround,
    remembered: Vec<FoldedMemory>,
}

impl KeptGame {
    /// Keep `game`. `earlier` is the turn kept before it, or any other world
    /// on the same map: what the two agree on is held once.
    pub fn of(game: &Game, earlier: Option<&Self>) -> Self {
        let grid = &game.map.tiles;
        let ground = FoldedGround::of(grid, earlier.map(|earlier| &earlier.ground));
        let remembered = game.players.iter().enumerate().map(|(seat, player)| {
            let earlier = earlier.and_then(|earlier| earlier.remembered.get(seat));
            FoldedMemory::of(&player.remembered_tiles, grid, earlier)
        });
        let remembered = remembered.collect();
        let mut rest = game.clone();
        rest.map.tiles = TileGrid::default();
        for seat in 0..rest.players.len() {
            *rest.players.sight_mut(seat).memory().remembered_tiles = TileMemory::default();
        }
        Self {
            rest,
            ground,
            remembered,
        }
    }

    /// The game that was kept, to play on.
    pub fn game(&self) -> Game {
        let mut game = self.rest.clone();
        game.map.tiles = self.ground.whole();
        for (seat, memory) in self.remembered.iter().enumerate() {
            *game.players.sight_mut(seat).memory().remembered_tiles = memory.whole();
        }
        game
    }

    pub fn action_log(&self) -> &ActionLog {
        &self.rest.log
    }

    pub fn chronicle(&self) -> &Chronicle {
        &self.rest.chronicle
    }

    pub fn world_era(&self) -> usize {
        self.rest.world_era
    }

    pub fn black_swans(&self) -> &[BlackSwan] {
        &self.rest.black_swans
    }

    /// Whether the game was over, or the first seat out of it.
    pub fn over_for_the_first_seat(&self) -> bool {
        self.rest.is_finished() || !self.rest.players[0].alive
    }

    /// For a test that plays nothing and needs the eras to turn.
    #[cfg(test)]
    pub(crate) fn set_world_era(&mut self, era: usize) {
        self.rest.world_era = era;
    }
}

#[cfg(test)]
mod tests;
