//! Which wonders the world has, for the menus of every city that could build one.

use super::menu::NameSet;
use super::*;

/// The wonders on one map's tiles, as they stood at one of its states.
struct TileWonders {
    map: std::sync::Weak<Vec<u32>>,
    map_ptr: usize,
    tiles_len: usize,
    state_id: u64,
    /// `(tile index, wonder)`, in no order.
    wonders: Vec<(usize, Name)>,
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
        let mut add = |wonders: &[(usize, Name)]| {
            wonders
                .iter()
                .for_each(|&(_, wonder)| standing.push(wonder));
        };
        if self.map.tiles.state_id() == 0 {
            add(&self.read_tile_wonders());
        } else {
            KEPT.with(|kept| add(self.keep_tile_wonders(&mut kept.borrow_mut())));
        }
        standing
    }

    fn read_tile_wonders(&self) -> Vec<(usize, Name)> {
        let tiles = self.map.tiles.values().as_slice().iter().enumerate();
        tiles
            .filter_map(|(index, tile)| tile.wonder.map(|wonder| (index, wonder)))
            .collect()
    }

    /// The wonders on this map now, first in `kept` from here on.
    fn keep_tile_wonders<'k>(&self, kept: &'k mut Vec<TileWonders>) -> &'k [(usize, Name)] {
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
    ) -> Option<Vec<(usize, Name)>> {
        let tiles = &self.map.tiles;
        let (known, writes) = earlier
            .filter_map(|known| Some((known, tiles.single_writes_since_state(known.state_id)?)))
            .filter(|(_, writes)| writes.len() <= WRITES_TO_REPLAY)
            .min_by_key(|(_, writes)| writes.len())?;
        let mut wonders = known.wonders.clone();
        for &(_, _, written) in writes {
            let index = tiles.index_of(written?)?;
            wonders.retain(|&(held, _)| held != index);
            let wonder = tiles.values().as_slice()[index].wonder;
            wonders.extend(wonder.map(|wonder| (index, wonder)));
        }
        Some(wonders)
    }
}
