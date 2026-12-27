//! The board's land: how much is passable, and how much is known.

use super::*;
use std::cell::RefCell;
use std::sync::{Arc, Weak};

const ASSESS_T_UNKNOWN: u8 = 1;
const ASSESS_T_WATER: u8 = 2;
const ASSESS_T_PASSABLE: u8 = 4;

struct AssessmentTerrainTable {
    terrain_flags: Vec<u8>,
    impassable_feature: Vec<bool>,
}

impl AssessmentTerrainTable {
    fn build(rules: &crate::rules::Rules) -> Self {
        let mut terrain_flags = Vec::new();
        for (&name, spec) in &rules.terrains {
            let id = name.id() as usize;
            if id >= terrain_flags.len() {
                terrain_flags.resize(id + 1, 0);
            }
            let mut f = 0u8;
            if spec.unknown {
                f |= ASSESS_T_UNKNOWN;
            }
            if spec.water {
                f |= ASSESS_T_WATER;
            }
            if spec.passable {
                f |= ASSESS_T_PASSABLE;
            }
            terrain_flags[id] = f;
        }
        let mut impassable_feature = Vec::new();
        for (&name, spec) in &rules.features {
            if spec.impassable {
                let id = name.id() as usize;
                if id >= impassable_feature.len() {
                    impassable_feature.resize(id + 1, false);
                }
                impassable_feature[id] = true;
            }
        }
        Self {
            terrain_flags,
            impassable_feature,
        }
    }

    /// Returns `(is_unknown, is_passable_non_water)`.
    #[inline]
    fn classify(&self, tile: &crate::world::Tile) -> (bool, bool) {
        let tf = self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0);
        let is_unknown = (tf & ASSESS_T_UNKNOWN) != 0;
        if (tf & ASSESS_T_WATER) != 0 {
            return (is_unknown, false);
        }
        if tile.feature.is_some_and(|f| {
            self.impassable_feature
                .get(f.id() as usize)
                .copied()
                .unwrap_or(false)
        }) {
            return (is_unknown, false);
        }
        let passable = if is_unknown {
            tile.assumed_traversable
        } else {
            (tf & ASSESS_T_PASSABLE) != 0
        };
        (is_unknown, passable)
    }
}

/// The tiles of one board, counted.
#[derive(Clone, Copy)]
pub(super) struct LandCount {
    board: usize,
    /// Passable land, with the unknown tiles assumed to be some.
    pub(super) land: usize,
    known: usize,
    known_land: usize,
}

/// Boards whose count each thread keeps: the seats of a game look in turn.
#[allow(non_snake_case)]
#[inline(always)]
fn COUNTS_KEPT() -> usize { crate::ai::knobs::z(361, 16) }

/// A count, and the tiles and rules it was taken with.
struct KeptCount {
    /// Holding the allocation keeps its address from being used again.
    rules: Weak<crate::rules::Rules>,
    tiles_state_id: u64,
    count: LandCount,
}

thread_local! {
    /// The latest counts, last used first.
    static COUNTS: RefCell<Vec<KeptCount>> = const { RefCell::new(Vec::new()) };
}

impl LandCount {
    /// The count of `g`'s board, kept from an earlier look at the same tiles
    /// or taken now.
    pub(super) fn of(g: &Game) -> Self {
        let tiles_state_id = g.map.tiles.state_id();
        // A board without an id cannot be told from another.
        if tiles_state_id == 0 {
            return Self::taken(g);
        }
        COUNTS.with(|counts| {
            let mut counts = counts.borrow_mut();
            let known = counts.iter().position(|kept| {
                kept.tiles_state_id == tiles_state_id
                    && kept.count.board == g.map.tiles.len()
                    && std::ptr::eq(kept.rules.as_ptr(), Arc::as_ptr(&g.rules))
            });
            match known {
                Some(at) => counts[..=at].rotate_right(1),
                None => {
                    counts.truncate(COUNTS_KEPT() - 1);
                    counts.insert(
                        0,
                        KeptCount {
                            rules: Arc::downgrade(&g.rules),
                            tiles_state_id,
                            count: Self::taken(g),
                        },
                    );
                }
            }
            counts[0].count
        })
    }

    fn taken(g: &Game) -> Self {
        let table = g
            .rules
            .assessment_terrain_table
            .get_or_init(|| AssessmentTerrainTable::build(&g.rules));
        let mut count = Self {
            board: g.map.tiles.len(),
            land: 0,
            known: 0,
            known_land: 0,
        };
        for tile in g.map.tiles.values().as_slice() {
            let (is_unknown, passable_land) = table.classify(tile);
            count.land += usize::from(passable_land);
            count.known += usize::from(!is_unknown);
            count.known_land += usize::from(passable_land && !is_unknown);
        }
        count
    }

    /// The whole board's passable land, extrapolated from the share of the
    /// KNOWN plots that are passable land. Never below `counted_land`, and
    /// equal to it on a board with no unknown terrain. See `fog_land_capacity`.
    pub(super) fn through_the_fog(&self, counted_land: usize) -> usize {
        self.known_land
            .saturating_mul(self.board)
            .checked_div(self.known)
            .map_or(counted_land, |estimate| estimate.max(counted_land))
    }
}

impl AdvancedAi {
    /// See [`LandCount::through_the_fog`].
    #[cfg(test)]
    pub(crate) fn fog_land_estimate(g: &Game, counted_land: usize) -> usize {
        LandCount::of(g).through_the_fog(counted_land)
    }
}
