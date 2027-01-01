//! What a city's citizens can work, kept from one plan to the next.
//!
//! Late in a game a city's citizens are placed some eighteen times a turn: for its owner's
//! orders, for every rival's look at it, for a card or an order that somebody weighs. In 97 of
//! 100 plans its tiles pay what they paid the last time. So the list is kept with everything it
//! was read from, and all of that is compared before the list is used again: it holds for any
//! copy of the board where that is the same, such as a seat's own view.
//!
//! The ground is compared by the map's stamps, and tile by tile where a stamp has moved. What
//! an empire's research pays is compared as part of the bonuses, not what it has learned: a
//! view hides most of what a rival knows, and few technologies pay a tile. A tile that asks for
//! more than that ([`Game::tile_pays_by_the_ground`]) is on the list without its yields.
//! `CIVVIS_PUBLIC_RATE_AUDIT=1` compares each list with one made afresh, and so does every test.

use super::*;
use crate::fast_map::FastMap;
use crate::setup::BaseRuleset;
use crate::world::{Tile, TileGrid, Topology};
use std::cell::RefCell;

/// A tile that a citizen can work.
#[derive(Clone, Copy)]
pub(super) struct WorkTile {
    pub(super) pos: Pos,
    /// Its place in the map.
    index: usize,
    /// What it pays before the host's own corrections.
    pub(super) yields: Yields,
    pub(super) is_farm: bool,
    /// What it pays may change without anything that a list compares.
    is_asked_afresh: bool,
}

/// What else of the board and the city the list was read from.
#[derive(PartialEq)]
struct Asked {
    /// Which tiles lie beside each other.
    world: (Topology, i32, i32),
    base: BaseRuleset,
    owner: usize,
    center: Pos,
    range: i32,
}

impl Asked {
    fn of(game: &Game, city: &City) -> Self {
        Self {
            world: (game.map.topology, game.map.width, game.map.height),
            base: game.base_ruleset,
            owner: city.owner,
            center: city.pos,
            range: game.city_work_range(city.id),
        }
    }
}

/// Tiles under one of the map's stamps.
struct Patch {
    /// The place of the stamp.
    at: usize,
    stamp: u64,
    /// How many tiles of [`Kept::ground`] it covers.
    tiles: usize,
}

struct Kept {
    asked: Asked,
    owned: Vec<Pos>,
    bonuses: CityTileBonuses,
    /// Whether the owner sees the resources that not everybody sees.
    deposits: Vec<(Name, bool)>,
    patches: Vec<Patch>,
    /// The city's tiles and all beside them, by their place in the map.
    ground: Vec<(usize, Tile)>,
    tiles: Vec<WorkTile>,
}

/// How many lists are kept before all of them are dropped.
const KEPT: usize = 512;

thread_local! {
    /// By the rules and the city's number: a seat's view has rules of its own, and is asked in
    /// turn with the board. The lists belong to no board, for each says what it was read from.
    static LISTS: RefCell<FastMap<(u64, u32), Kept>> = RefCell::default();
}

fn is_audited() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    cfg!(test)
        || *ON.get_or_init(|| {
            std::env::var_os("CIVVIS_PUBLIC_RATE_AUDIT").is_some_and(|value| value != "0")
        })
}

/// `tile` without what no citizen's yields ask about: roads, a passing storm, and whose the
/// land is if it is not `city`'s.
#[inline]
fn as_read(tile: &Tile, city: u32) -> Tile {
    Tile {
        road: 0,
        pillaged_road: 0,
        storm: None,
        owner_city: tile.owner_city.filter(|owner| *owner == city),
        ..*tile
    }
}

impl Kept {
    /// Whether all it was read from is still so.
    fn holds(
        &mut self,
        game: &Game,
        city: &City,
        asked: &Asked,
        bonuses: &CityTileBonuses,
    ) -> bool {
        let sees = |resource: Name| game.resource_visible_to(city.owner, resource);
        self.asked == *asked
            && self.owned == city.owned_tiles
            && (self.deposits.iter()).all(|&(resource, seen)| sees(resource) == seen)
            && self.bonuses.pays_like(bonuses)
            && self.stands_on(&game.map.tiles, city.id)
    }

    fn stands_on(&mut self, map: &TileGrid, city: u32) -> bool {
        let stamps = map.stamps();
        let tiles = map.values().as_slice();
        let mut ground = self.ground.as_slice();
        for patch in &mut self.patches {
            let (here, others) = ground.split_at(patch.tiles);
            ground = others;
            let stamp = stamps.get(patch.at).copied().unwrap_or(0);
            if stamp != 0 && stamp == patch.stamp {
                continue;
            }
            let is_so = |(index, was): &(usize, Tile)| {
                let tile = tiles.get(*index).filter(|tile| tile.pos == was.pos);
                tile.is_some_and(|tile| as_read(tile, city).same_contents(was))
            };
            if !here.iter().all(is_so) {
                return false;
            }
            patch.stamp = stamp;
        }
        true
    }

    /// The list `tiles` of `city`, written down in place of the one that was `kept`.
    fn renewed(
        kept: Option<Self>,
        game: &Game,
        city: &City,
        asked: Asked,
        bonuses: &CityTileBonuses,
        tiles: &[WorkTile],
    ) -> Self {
        let places = |tiles: &[WorkTile]| tiles.iter().map(|tile| tile.pos).collect::<Vec<_>>();
        // The same tiles have the same ones beside them.
        let same_places = kept.filter(|kept| {
            kept.asked == asked
                && kept.owned == city.owned_tiles
                && places(&kept.tiles) == places(tiles)
        });
        let map = &game.map.tiles;
        let mut kept = match same_places {
            Some(kept) => Self {
                bonuses: bonuses.clone(),
                ..kept
            },
            None => {
                let ground = Self::ground(game, city, tiles);
                let one_stamp = |a: &(usize, Tile), b: &(usize, Tile)| {
                    a.0 / TileGrid::STAMPED_TOGETHER == b.0 / TileGrid::STAMPED_TOGETHER
                };
                let patch = |tiles: &[(usize, Tile)]| Patch {
                    at: tiles[0].0 / TileGrid::STAMPED_TOGETHER,
                    stamp: 0,
                    tiles: tiles.len(),
                };
                Self {
                    asked,
                    owned: city.owned_tiles.clone(),
                    bonuses: bonuses.clone(),
                    deposits: Vec::new(),
                    patches: ground.chunk_by(one_stamp).map(patch).collect(),
                    ground,
                    tiles: Vec::new(),
                }
            }
        };
        kept.note_ground(map, city.id);
        kept.note_deposits(game, city, tiles);
        kept.tiles.clear();
        kept.tiles.extend_from_slice(tiles);
        kept
    }

    /// The tiles of `city` and all beside the ones that its citizens can work.
    fn ground(game: &Game, city: &City, tiles: &[WorkTile]) -> Vec<(usize, Tile)> {
        let map = &game.map.tiles;
        let mut indices: Vec<usize> = Vec::with_capacity(city.owned_tiles.len() + 6 * tiles.len());
        indices.extend(city.owned_tiles.iter().filter_map(|&pos| map.index_of(pos)));
        for tile in tiles {
            let beside = game.map.neighbor_indices(tile.index);
            indices.extend(beside.as_slice().iter().map(|&index| index as usize));
        }
        indices.sort_unstable_by_key_shared(|index| *index);
        indices.dedup();
        let all = map.values().as_slice();
        (indices.into_iter())
            .map(|index| (index, all[index]))
            .collect()
    }

    /// Write down the tiles under every stamp that has moved.
    fn note_ground(&mut self, map: &TileGrid, city: u32) {
        let stamps = map.stamps();
        let tiles = map.values().as_slice();
        let mut ground = self.ground.as_mut_slice();
        for patch in &mut self.patches {
            let (here, others) = ground.split_at_mut(patch.tiles);
            ground = others;
            let stamp = stamps.get(patch.at).copied().unwrap_or(0);
            if stamp == 0 || stamp != patch.stamp {
                for (index, was) in here {
                    *was = as_read(&tiles[*index], city);
                }
                patch.stamp = stamp;
            }
        }
    }

    fn note_deposits(&mut self, game: &Game, city: &City, tiles: &[WorkTile]) {
        let all = game.map.tiles.values().as_slice();
        self.deposits.clear();
        for tile in tiles {
            let Some(resource) = all[tile.index].resource else {
                continue;
            };
            let may_be_unseen = (game.rules.resources.get_interned(resource))
                .is_none_or(|spec| spec.tech.is_some() || spec.civic.is_some());
            if may_be_unseen && self.deposits.iter().all(|(known, _)| *known != resource) {
                let seen = game.resource_visible_to(city.owner, resource);
                self.deposits.push((resource, seen));
            }
        }
    }
}

impl Game {
    /// Fill `work` with the tiles that the citizens of `city` can work, in the order in which it
    /// holds them, and with what each pays. `asked` holds the answers of this query so far.
    pub(super) fn fill_work_tiles(
        &self,
        city: &City,
        bonuses: &mut Option<CityTileBonuses>,
        cs_mask: Option<u16>,
        mut asked: Option<&mut FastMap<Pos, Yields>>,
        work: &mut Vec<WorkTile>,
    ) {
        work.clear();
        // A policy trace notes what is read, and this query may know the tiles already.
        let is_known = |asked: &FastMap<Pos, Yields>| Self::first_is_known(city, asked);
        let may_keep = !self.query_memo.policy_reads_on.get()
            && self.base_ruleset != BaseRuleset::CplPractice
            && city.keepsakes.breathtaking_gold == 0
            && !asked.as_deref().is_some_and(is_known)
            && bonuses
                .get_or_insert_with(|| self.city_tile_bonuses(city, cs_mask))
                .pays_by_the_ground();
        let Some(paid) = bonuses.as_ref().filter(|_| may_keep) else {
            self.work_tiles_afresh(city, bonuses, cs_mask, asked, false, work);
            return;
        };
        let key = Asked::of(self, city);
        let place = (self.rules.id(), city.id);
        let holds = LISTS.with(|lists| {
            let mut lists = lists.borrow_mut();
            let Some(kept) = lists.get_mut(&place) else {
                return false;
            };
            let holds = kept.holds(self, city, &key, paid);
            if holds {
                work.extend_from_slice(&kept.tiles);
            }
            holds
        });
        if !holds {
            self.work_tiles_afresh(city, bonuses, cs_mask, asked, true, work);
            if let Some(paid) = bonuses.as_ref() {
                LISTS.with(|lists| {
                    let mut lists = lists.borrow_mut();
                    let kept = lists.remove(&place);
                    if lists.len() >= KEPT {
                        lists.clear();
                    }
                    let kept = Kept::renewed(kept, self, city, key, paid, work);
                    lists.insert(place, kept);
                });
            }
            return;
        }
        let tables = super::super::worked_yield_tables(&self.rules);
        let map = self.map.tiles.values().as_slice();
        for tile in work.iter_mut().filter(|tile| tile.is_asked_afresh) {
            tile.yields = self.workable_tile_yields_for_city_with_memo(
                city,
                tile.pos,
                Some(tile.index),
                &map[tile.index],
                tables,
                bonuses,
                asked.as_deref_mut(),
                false,
                cs_mask,
            );
        }
        if is_audited() {
            let mut anew = Vec::new();
            self.work_tiles_afresh(city, bonuses, cs_mask, None, true, &mut anew);
            let seen = |tile: &WorkTile| (tile.pos, tile.index, tile.yields, tile.is_farm);
            assert!(
                work.iter().map(seen).eq(anew.iter().map(seen)),
                "kept work tiles of city {} on turn {}: {:?}, afresh {:?}",
                city.id,
                self.turn,
                work.iter().map(seen).collect::<Vec<_>>(),
                anew.iter().map(seen).collect::<Vec<_>>(),
            );
        }
    }

    fn first_is_known(city: &City, asked: &FastMap<Pos, Yields>) -> bool {
        let first = city.owned_tiles.iter().find(|&&pos| pos != city.pos);
        first.is_some_and(|pos| asked.contains_key(pos))
    }

    /// The same, asking for every tile. `is_kept` when the list is to be kept.
    fn work_tiles_afresh(
        &self,
        city: &City,
        bonuses: &mut Option<CityTileBonuses>,
        cs_mask: Option<u16>,
        mut asked: Option<&mut FastMap<Pos, Yields>>,
        is_kept: bool,
        work: &mut Vec<WorkTile>,
    ) {
        if let Some(asked) = asked.as_deref_mut() {
            let need = city.owned_tiles.len();
            if asked.capacity() - asked.len() < need && !Self::first_is_known(city, asked) {
                asked.reserve(need);
            }
        }
        let farm = citizen_names().farm;
        let tables = super::super::worked_yield_tables(&self.rules);
        let map_tiles = self.map.tiles.values().as_slice();
        let dense_flat = self.map.sphere().is_none()
            && self.map.tiles.is_complete_dense()
            && matches!(
                self.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            );
        let width = self.map.width;
        let height = self.map.height;
        let wraps = self.map.topology == crate::world::Topology::Cylinder;
        let slot_slice = self.map.tiles.slot_slice();
        let work_range = self.city_work_range(city.id);
        // ★ Borders reach ring 5, citizens only ring 3 in stock rules
        // (or wider under Workable 4th Ring mods when observed). A city's
        // unworkable outer rings are its territory: their resources
        // and improvements count, nobody works them.
        let in_reach = self.tiles_in_reach(city, work_range);
        for &pos in in_reach.as_deref().unwrap_or(&city.owned_tiles) {
            if in_reach.is_none() && (pos == city.pos || self.wdist(city.pos, pos) > work_range) {
                continue;
            }
            let on_a_flat_map = || {
                if !dense_flat || (pos.1 as u32) >= (height as u32) {
                    return None;
                }
                let mut col = pos.0 + (pos.1 >> 1);
                if (col as u32) >= (width as u32) {
                    if !wraps {
                        return None;
                    }
                    col += if col < 0 { width } else { -width };
                    if (col as u32) >= (width as u32) {
                        col = col.rem_euclid(width);
                    }
                }
                Some(slot_slice[(pos.1 * width + col) as usize] as usize)
            };
            let index = on_a_flat_map().or_else(|| self.map.tiles.index_of(pos));
            let index = index.expect("a city holds tiles of its map");
            let tile = &map_tiles[index];
            if tile.district.is_some() || tile.is_a_building_site() || tile.wonder.is_some() {
                continue;
            }
            if tile
                .improvement
                .is_some_and(|improvement| tables.is_unworkable(improvement))
            {
                continue;
            }
            let yields = self.workable_tile_yields_for_city_with_memo(
                city,
                pos,
                Some(index),
                tile,
                tables,
                bonuses,
                asked.as_deref_mut(),
                false,
                cs_mask,
            );
            let beside = self.map.neighbor_indices(index);
            let neighbors = (beside.as_slice().iter()).map(|&near| &map_tiles[near as usize]);
            work.push(WorkTile {
                pos,
                index,
                yields,
                is_farm: !tile.pillaged && tile.improvement == Some(farm),
                is_asked_afresh: is_kept
                    && !self.tile_pays_by_the_ground(tables, city, tile, neighbors),
            });
        }
    }
}

#[cfg(test)]
mod tests;
