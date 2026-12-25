//! Which wonders the world has, for the menus of every city that could build one.

use super::menu::NameSet;
use super::*;

/// A wonder on a tile, by the tile's index: whether it stands or is under way.
type OnTile = (usize, Name, bool);

/// The wonders on one map's tiles, as they stood at one of its states.
struct TileWonders {
    map: std::sync::Weak<Vec<u32>>,
    map_ptr: usize,
    tiles_len: usize,
    state_id: u64,
    /// In no order.
    wonders: Vec<OnTile>,
}

/// Maps whose wonders are kept, the last one asked about first.
const KEPT_MAPS: usize = 16;
/// Past this many tiles written since, a map is read again from the start.
const WRITES_TO_REPLAY: usize = 256;

thread_local! {
    static KEPT: RefCell<Vec<TileWonders>> = RefCell::new(Vec::with_capacity(KEPT_MAPS));
}

impl Game {
    /// Every wonder that stands in a city or on a tile of the map.
    pub(super) fn standing_wonders(&self) -> NameSet<32> {
        let mut standing = NameSet::new();
        for city in self.cities.values() {
            city.wonders
                .keys()
                .for_each(|&wonder| standing.push(wonder));
        }
        self.with_tile_wonders(|wonders| {
            wonders
                .iter()
                .filter(|(_, _, stands)| *stands)
                .for_each(|&(_, wonder, _)| standing.push(wonder));
        });
        standing
    }

    /// The wonders `pid` has begun: which, in which city, and on which tile.
    pub(in crate::game) fn wonders_begun_by(&self, pid: usize) -> Vec<(Name, u32, Pos)> {
        self.with_tile_wonders(|wonders| {
            let begun = wonders.iter().filter(|(_, _, stands)| !stands);
            begun
                .filter_map(|&(index, wonder, _)| {
                    let tile = &self.map.tiles.values().as_slice()[index];
                    let city = tile.owner_city?;
                    (self.cities.owner_of(city)? == pid).then_some((wonder, city, tile.pos))
                })
                .collect()
        })
    }

    /// Every tile where somebody has begun `wonder`.
    pub(in crate::game) fn ground_begun_for(&self, wonder: Name) -> Vec<Pos> {
        self.with_tile_wonders(|wonders| {
            let tiles = self.map.tiles.values().as_slice();
            wonders
                .iter()
                .filter(|&&(_, begun, stands)| !stands && begun == wonder)
                .map(|&(index, _, _)| tiles[index].pos)
                .collect()
        })
    }

    /// A number for the set of wonders on the map's tiles, standing or under way. A player's
    /// own board can lose one that no city on it held: the sea took the tile, and the player
    /// has just seen it.
    pub(super) fn tile_wonders_sig(&self) -> u64 {
        self.with_tile_wonders(|wonders| {
            let spread = |name: Name| {
                let id = (u64::from(name.id()) + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                (id ^ (id >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9)
            };
            wonders.iter().fold(0, |sig, &(index, wonder, stands)| {
                let site = if stands { 0 } else { index as u64 + 1 };
                spread(wonder)
                    .rotate_left((site % 63) as u32)
                    .wrapping_add(site)
                    .wrapping_add(sig)
            })
        })
    }

    fn with_tile_wonders<R>(&self, read: impl FnOnce(&[OnTile]) -> R) -> R {
        if self.map.tiles.state_id() == 0 {
            return read(&self.read_tile_wonders());
        }
        KEPT.with(|kept| read(self.keep_tile_wonders(&mut kept.borrow_mut())))
    }

    fn read_tile_wonders(&self) -> Vec<OnTile> {
        let tiles = self.map.tiles.values().as_slice().iter().enumerate();
        tiles
            .filter_map(|(index, tile)| Self::wonder_on(index, tile))
            .collect()
    }

    fn wonder_on(index: usize, tile: &Tile) -> Option<OnTile> {
        let stands = tile.wonder.map(|wonder| (index, wonder, true));
        stands.or_else(|| tile.wonder_foundation.map(|begun| (index, begun, false)))
    }

    /// The wonders on this map now, first in `kept` from here on.
    fn keep_tile_wonders<'k>(&self, kept: &'k mut Vec<TileWonders>) -> &'k [OnTile] {
        let tiles = &self.map.tiles;
        let (map, tiles_len) = (tiles.slot_arc(), tiles.values().as_slice().len());
        let map_ptr = Arc::as_ptr(map) as usize;
        let is_this_map = |known: &TileWonders| {
            known.map_ptr == map_ptr && known.tiles_len == tiles_len && known.map.strong_count() > 0
        };
        let state_id = tiles.state_id();
        let current = kept
            .iter()
            .position(|known| known.state_id == state_id && is_this_map(known));
        let at = current.unwrap_or_else(|| {
            let earlier = kept.iter().filter(|known| is_this_map(known));
            let fresh = TileWonders {
                map: Arc::downgrade(map),
                map_ptr,
                tiles_len,
                state_id,
                wonders: self
                    .replay_tile_wonders(earlier)
                    .unwrap_or_else(|| self.read_tile_wonders()),
            };
            // In the place of a map that is gone, or of the one unasked for longest.
            if let Some(gone) = kept.iter().position(|known| known.map.strong_count() == 0) {
                kept[gone] = fresh;
                return gone;
            }
            kept.truncate(KEPT_MAPS - 1);
            kept.push(fresh);
            kept.len() - 1
        });
        kept[..=at].rotate_right(1);
        &kept[0].wonders
    }

    /// Brings the least outdated of `earlier` up to date from the tiles written since.
    fn replay_tile_wonders<'k>(
        &self,
        earlier: impl Iterator<Item = &'k TileWonders>,
    ) -> Option<Vec<OnTile>> {
        let tiles = &self.map.tiles;
        let (known, writes) = earlier
            .filter_map(|known| Some((known, tiles.single_writes_since_state(known.state_id)?)))
            .filter(|(_, writes)| writes.len() <= WRITES_TO_REPLAY)
            .min_by_key(|(_, writes)| writes.len())?;
        let mut wonders = known.wonders.clone();
        for &(_, _, written) in writes {
            let index = tiles.index_of(written?)?;
            wonders.retain(|&(held, _, _)| held != index);
            wonders.extend(Self::wonder_on(index, &tiles.values().as_slice()[index]));
        }
        Some(wonders)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sea can take a Wonder's tile, and a player who was not looking remembers the
    /// Wonder until it sees the tile again. The list that a city kept meanwhile must follow,
    /// however far the tile is, though no city's own Wonders change on that player's board.
    #[test]
    fn a_wonder_seen_and_gone_on_a_far_tile_closes_and_opens_it_here() {
        let mut game = Game::new_full(2, 44, 28, 73_905, 300, 0, false);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let center = game.units[&settler].pos;
        let cid = game.found_city_for(0, center, None);
        game.remove_unit(settler);
        let all = game.rules.techs.keys().copied().collect::<Vec<_>>();
        game.players[0].techs.extend(all);
        let far = *game
            .map
            .tiles
            .keys()
            .find(|tile| game.wdist(center, **tile) >= 12)
            .unwrap();

        let offered = |game: &Game| -> Vec<Name> {
            game.query_memo.producible.borrow_mut().clear();
            let items = game.producible_items(0, cid);
            assert_eq!(items, game.fresh_producible_items(0, cid));
            let wonders = items.iter().filter_map(|item| match item {
                Item::Wonder { wonder, .. } => Some(*wonder),
                _ => None,
            });
            wonders.collect()
        };
        let wonder = offered(&game)[0];
        game.map.tiles.get_mut(&far).unwrap().wonder = Some(wonder);
        assert!(!offered(&game).contains(&wonder));
        game.map.tiles.get_mut(&far).unwrap().wonder = None;
        assert!(offered(&game).contains(&wonder));
    }
}
