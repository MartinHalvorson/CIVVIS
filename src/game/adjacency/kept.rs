//! What stands around a district, and what the district's own rules pay for it, kept from one
//! question to the next.
//!
//! A city asks for its districts' yields whenever its citizens are placed, for every player
//! several times a turn, and the ground around a district hardly ever changes in between. An
//! answer is kept with everything it was read from, and all of that is compared before it is
//! given again. So it holds for any copy of the board with the same ground, such as a seat's
//! own view of it.
//!
//! What cards, Governors, Wonders, leaders and pantheons pay for the same neighbours is asked
//! each time ([`super::earned`]).

use super::leaders::LeaderAdjacency;
use super::surroundings::{Look, NeighborKinds, Surroundings};
use super::tables::{AdjacencyTables, DistrictPay};
use super::PlanAssumption;
use crate::fast_map::FastMap;
use crate::game::Game;
use crate::name::Name;
use crate::rules::Yields;
use crate::small_list::SmallList;
use crate::world::Tile;
use std::cell::RefCell;

/// The neighbours of a district, counted, and what its own rules pay for them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::game) struct Ring {
    pub(in crate::game) around: Surroundings,
    pub(super) pays: Yields,
}

/// More districts than any world has. A thread that plays many games in a row starts again
/// here.
const MOST: usize = 4_096;

thread_local! {
    /// By the tile's place in the map, and the district.
    static KEPT: RefCell<FastMap<(u32, Name), Kept>> = RefCell::default();
}

struct Kept {
    ground: Ground,
    /// Whose the cities are that hold a neighbouring district or stand beside this one.
    owners: SmallList<(u32, Option<usize>), 6>,
    /// Whether the City Centers beside it lie in ruins.
    ruins: SmallList<(u32, bool), 2>,
    /// Whether the owner sees the neighbouring resources that not everybody sees.
    deposits: SmallList<(Name, bool), 6>,
    ring: Ring,
}

/// All that a look at a district's neighbours reads of the board, but for what the cities and
/// resources it finds there are to the district's owner.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Ground {
    rules: u64,
    pid: usize,
    /// Gaul's districts are not districts to one another.
    gaul: bool,
    excludes_river: bool,
    river: bool,
    /// Nothing for a neighbour off the map: a tile always has a terrain.
    neighbors: [[u32; 4]; 6],
    /// The city that holds each neighbour, and the one whose centre it is.
    cities: [[Option<u32>; 2]; 6],
}

impl Ground {
    fn read(game: &Game, pid: usize, district: &DistrictPay, index: usize) -> Self {
        let plot = &game.map.tiles.values().as_slice()[index];
        let mut ground = Self {
            rules: game.rules.id(),
            pid,
            gaul: game.players[pid].civ == "Gaul",
            excludes_river: LeaderAdjacency::excludes_river_gold(game, pid, district.family),
            river: plot.has_river(),
            neighbors: [[0; 4]; 6],
            cities: [[None; 2]; 6],
        };
        for (at, (tile, center)) in game.neighbors_at(index).enumerate() {
            ground.neighbors[at] = Self::of(tile);
            ground.cities[at] = [tile.owner_city, center];
        }
        ground
    }

    /// Everything of a neighbour that [`Look::around`] reads, its cities aside.
    #[inline]
    fn of(tile: &Tile) -> [u32; 4] {
        let id = |name: Option<Name>| name.map_or(0, |name| name.id() + 1);
        let two = |low, high| id(low) | (id(high) << 16);
        let site = tile.district_foundation.as_ref().map(|site| site.district);
        let marks = u32::from(tile.hills)
            | (u32::from(tile.pillaged) << 1)
            | (u32::from(tile.wonder.is_some()) << 2);
        [
            two(Some(tile.terrain), tile.feature),
            two(tile.resource, tile.improvement),
            two(tile.district, site),
            marks,
        ]
    }
}

impl Kept {
    fn new(game: &Game, kinds: &NeighborKinds, ground: Ground, index: usize, ring: Ring) -> Self {
        let mut kept = Self {
            ground,
            owners: SmallList::new((0, None)),
            ruins: SmallList::new((0, false)),
            deposits: SmallList::new((crate::name!("coal"), false)),
            ring,
        };
        for (tile, center) in game.neighbors_at(index) {
            let is_built_on = tile.district.is_some() || tile.district_foundation.is_some();
            if is_built_on || center.is_some() {
                for city in [tile.owner_city, center].into_iter().flatten() {
                    kept.owners.push_new((city, game.cities.owner_of(city)));
                }
            }
            if let Some(city) = center {
                kept.ruins.push_new((city, Self::is_ruined(game, city)));
            }
            if let Some(resource) = tile.resource.filter(|it| kinds.may_be_unseen(*it)) {
                let seen = game.resource_visible_to(ground.pid, resource);
                kept.deposits.push_new((resource, seen));
            }
        }
        kept
    }

    fn is_ruined(game: &Game, city: u32) -> bool {
        (game.cities.get(&city)).is_some_and(|city| city.center_pillaged)
    }

    /// Whether all it was read from is still so.
    #[inline]
    fn holds(&self, game: &Game, ground: &Ground) -> bool {
        let mut owners = self.owners.iter();
        let mut ruins = self.ruins.iter();
        let mut deposits = self.deposits.iter();
        self.ground == *ground
            && owners.all(|&(city, owner)| game.cities.owner_of(city) == owner)
            && ruins.all(|&(city, ruined)| Self::is_ruined(game, city) == ruined)
            && deposits.all(|&(it, seen)| game.resource_visible_to(ground.pid, it) == seen)
    }
}

impl Game {
    /// What stands around the plot at `index`, as it pays a `district` of `owner` there.
    pub(in crate::game) fn ring_around(
        &self,
        name: Name,
        district: &DistrictPay,
        index: usize,
        owner: Option<usize>,
    ) -> Ring {
        let plot = &self.map.tiles.values().as_slice()[index];
        let kinds = &AdjacencyTables::get(&self.rules).kinds;
        // A district that is only thought of is asked about too seldom.
        let Some(pid) = owner.filter(|_| plot.district == Some(name)) else {
            return self.look_around(kinds, district, index, owner);
        };
        let ground = Ground::read(self, pid, district, index);
        let key = (index as u32, name);
        let kept = KEPT.with_borrow(|kept| {
            let kept = kept.get(&key)?;
            kept.holds(self, &ground).then_some(kept.ring)
        });
        if let Some(ring) = kept {
            if cfg!(debug_assertions) || self.audits_kept_yields() {
                assert_eq!(
                    ring,
                    self.look_around(kinds, district, index, owner),
                    "the neighbours kept for the {name} at {:?} of seat {pid} went stale",
                    plot.pos,
                );
            }
            return ring;
        }
        let ring = self.look_around(kinds, district, index, owner);
        let found = Kept::new(self, kinds, ground, index, ring);
        KEPT.with_borrow_mut(|kept| {
            if kept.len() >= MOST {
                kept.clear();
            }
            kept.insert(key, found);
        });
        ring
    }

    fn look_around(
        &self,
        kinds: &NeighborKinds,
        district: &DistrictPay,
        index: usize,
        owner: Option<usize>,
    ) -> Ring {
        let plot = &self.map.tiles.values().as_slice()[index];
        let look = Look::new(self, kinds, owner, PlanAssumption::default());
        let around = look.around(plot, self.neighbors_at(index));
        let excludes_river = owner
            .is_some_and(|pid| LeaderAdjacency::excludes_river_gold(self, pid, district.family));
        let pays = district.rows.pay(&around, excludes_river);
        Ring { around, pays }
    }
}

#[cfg(test)]
mod tests;
