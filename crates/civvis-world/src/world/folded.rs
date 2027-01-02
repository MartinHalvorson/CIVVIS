//! A map, and what each player remembers of it, as a turn that is kept holds
//! them: in small blocks, each shared with the kept turn before it for as long
//! as nothing in the block has changed.
//!
//! A game in play holds its hexes as one flat vector, which is what makes them
//! quick to read, and the first write after a copy copies them all. That suits
//! a look-ahead, which is soon dropped. A turn that is kept to be gone back to
//! stays, and nearly every hex in it is the one the turn before it kept: every
//! turn of a played game kept half a megabyte of ground again, and by the
//! hundredth turn nearly twice that of what the players remember of it
//! (`docs/SIM_DEBUGGER.md`).
//!
//! Nothing reads a hex out of these. [`FoldedGround::whole`] and
//! [`FoldedMemory::whole`] give back the map and the memory that were folded,
//! equal in every hex, and under the same numbers (`state_id`,
//! `content_epoch`), so what was worked out from them before still counts.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{RememberedTile, Tile, TileData, TileGrid, TileMemory};
use crate::Pos;

/// The hexes of a block. Late in a game a turn writes to a few dozen hexes all
/// over the map: with 64 to a block half of the blocks were kept again.
const BLOCK: usize = 16;
/// The hexes one of the grid's own versions is of (`TileData::chunk_ver`).
const VERSIONED: usize = 64;
/// Written for the turn a hex was last seen on when that is the newest such
/// turn of the memory, as it is for everything in sight: what stays in sight
/// stays the same.
const NEWEST: u32 = u32::MAX;

type Blocks<T> = Arc<[Arc<[T]>]>;

/// This block as it was kept before, when it is the same still.
fn shared<T: Copy + PartialEq>(now: &[T], before: Option<&Arc<[T]>>) -> Arc<[T]> {
    match before {
        Some(before) if **before == *now => Arc::clone(before),
        _ => Arc::from(now),
    }
}

/// The list of blocks as it was kept before, when every block in it is.
fn shared_list<T>(now: Vec<Arc<[T]>>, before: Option<&Blocks<T>>) -> Blocks<T> {
    let same = |before: &&Blocks<T>| {
        let pairs = || before.iter().zip(&now);
        before.len() == now.len() && pairs().all(|(a, b)| Arc::ptr_eq(a, b))
    };
    before.filter(same).cloned().unwrap_or_else(|| now.into())
}

/// A map's hexes in blocks. See the module.
#[derive(Clone)]
pub struct FoldedGround {
    /// The grid without its hexes.
    shell: TileGrid,
    blocks: Blocks<Tile>,
    /// The grid's own versions, each of [`VERSIONED`] hexes.
    versions: Vec<u64>,
}

impl FoldedGround {
    /// Fold `grid`, sharing what it can with the one folded before it.
    pub fn of(grid: &TileGrid, earlier: Option<&Self>) -> Self {
        let TileData { tiles, chunk_ver } = &*grid.tiles;
        let earlier = earlier.filter(|earlier| {
            Arc::ptr_eq(&earlier.shell.slot, &grid.slot)
                && earlier.versions.len() == chunk_ver.len()
        });
        let blocks = tiles.chunks(BLOCK).enumerate().map(|(index, hexes)| {
            let before = earlier.and_then(|earlier| earlier.blocks.get(index));
            // One version, the same hexes: see `TileData::chunk_ver`.
            let written_in = index * BLOCK / VERSIONED;
            let version = chunk_ver.get(written_in).filter(|version| **version != 0);
            let unwritten = version.is_some()
                && earlier.and_then(|earlier| earlier.versions.get(written_in)) == version;
            match before {
                Some(before) if unwritten => Arc::clone(before),
                before => shared(hexes, before),
            }
        });
        let blocks = shared_list(blocks.collect(), earlier.map(|earlier| &earlier.blocks));
        let mut shell = grid.clone();
        shell.tiles = Arc::default();
        // Nobody asks a kept turn what was written in the turns before it.
        shell.start_history();
        Self {
            shell,
            blocks,
            versions: chunk_ver.clone(),
        }
    }

    /// The grid that was folded.
    pub fn whole(&self) -> TileGrid {
        let mut grid = self.shell.clone();
        grid.tiles = Arc::new(TileData {
            tiles: self.blocks.concat(),
            chunk_ver: self.versions.clone(),
        });
        grid
    }
}

/// What a player remembers of the map. See the module.
#[derive(Clone)]
pub struct FoldedMemory {
    /// The memory without its hexes, or all of it where `hexes` is `None`.
    shell: TileMemory,
    /// For each [`BLOCK`] of the map's hexes those of it that are remembered,
    /// in map order.
    hexes: Option<Blocks<RememberedTile>>,
    /// The turns those were last seen on, for each [`VERSIONED`] hexes of the
    /// map, with [`NEWEST`] for the `newest` of them.
    seen: Blocks<u32>,
    newest: u32,
}

impl FoldedMemory {
    /// Fold `memory` of `grid`, sharing what it can with the same player's
    /// folded before it.
    pub fn of(memory: &TileMemory, grid: &TileGrid, earlier: Option<&Self>) -> Self {
        let apart = || Self {
            shell: memory.clone(),
            hexes: None,
            seen: Blocks::default(),
            newest: 0,
        };
        if memory.is_empty() {
            return apart();
        }
        let ground = &grid.tiles.tiles;
        let count = ground.len().div_ceil(BLOCK);
        let kept = earlier.and_then(|earlier| earlier.hexes.as_ref());
        let kept = kept.filter(|blocks| blocks.len() == count);
        // The blocks written to since, where the memory can still name them.
        let written = earlier
            .filter(|_| kept.is_some())
            .and_then(|earlier| memory.writes_since(earlier.shell.content_epoch))
            .and_then(|places| {
                let mut written = vec![false; count];
                for pos in places {
                    written[grid.index_of(pos)? / BLOCK] = true;
                }
                Some(written)
            });
        let mut now = Vec::with_capacity(BLOCK);
        let hexes = ground.chunks(BLOCK).enumerate().map(|(index, ground)| {
            let before = kept.map(|blocks| &blocks[index]);
            match (&written, before) {
                (Some(written), Some(before)) if !written[index] => Arc::clone(before),
                _ => {
                    now.clear();
                    now.extend(ground.iter().filter_map(|tile| memory.get(&tile.pos)));
                    shared(&now, before)
                }
            }
        });
        let hexes: Vec<_> = hexes.collect();
        // A place the map does not have would be lost: such a memory is kept
        // as it is.
        if hexes.iter().map(|block| block.len()).sum::<usize>() != memory.len() {
            return apart();
        }

        let places = hexes.iter().flat_map(|block| block.iter());
        let mut turns: Vec<u32> = places.map(|hex| memory.seen_turn(&hex.tile.pos)).collect();
        let newest = turns.iter().copied().max().unwrap_or(0);
        for turn in &mut turns {
            if *turn == newest {
                *turn = NEWEST;
            }
        }
        let (mut from, before) = (0, earlier.map(|earlier| &earlier.seen));
        let seen = hexes.chunks(VERSIONED / BLOCK).enumerate();
        let seen = seen.map(|(index, blocks)| {
            let to = from + blocks.iter().map(|block| block.len()).sum::<usize>();
            let turns = &turns[std::mem::replace(&mut from, to)..to];
            shared(turns, before.and_then(|before| before.get(index)))
        });
        let seen = shared_list(seen.collect(), before);
        Self {
            shell: TileMemory {
                content_epoch: memory.content_epoch,
                ..TileMemory::default()
            },
            hexes: Some(shared_list(hexes, kept)),
            seen,
            newest,
        }
    }

    /// The memory that was folded.
    pub fn whole(&self) -> TileMemory {
        let mut memory = self.shell.clone();
        let Some(hexes) = &self.hexes else {
            return memory;
        };
        let hexes = || {
            let hexes = hexes.iter().flat_map(|block| block.iter());
            hexes.map(|hex| (hex.tile.pos, *hex))
        };
        let seen = self.seen.iter().flat_map(|block| block.iter());
        let seen = seen.map(|turn| if *turn == NEWEST { self.newest } else { *turn });
        let resources: Vec<(Pos, _)> = hexes()
            .filter_map(|(pos, hex)| Some((pos, hex.tile.resource?)))
            .collect();
        memory.stamps = Arc::new(hexes().map(|(pos, _)| pos).zip(seen).collect());
        memory.tiles = Arc::new(hexes().collect::<BTreeMap<_, _>>());
        memory.resource_positions = Arc::new(resources);
        memory
    }
}

#[cfg(test)]
mod tests;
