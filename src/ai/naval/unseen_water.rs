//! Whether any water is left that a seat has not seen.
//!
//! Every warship asks before it sails, and late in a game the answer is mostly
//! no, which takes a look at every tile of the map. Between two of those
//! questions one ship has moved, so what the last look found is kept.

use super::*;
use crate::explored_set::{ExploredSet, ExploredSnapshot};
use crate::world::{Tile, TileGridWeak};

/// A board without unseen water: its tiles, its rules, and what was explored.
/// It has none either way for a seat that has explored as much or more.
struct Charted {
    grid: TileGridWeak,
    rules: std::sync::Weak<crate::rules::Rules>,
    explored: ExploredSnapshot,
}

impl Charted {
    fn of(g: &Game, explored: &ExploredSet) -> Self {
        Self {
            grid: g.map.tiles.weak_token(),
            rules: std::sync::Arc::downgrade(&g.rules),
            explored: explored.snapshot(),
        }
    }

    /// The tiles of `g` written since, by index: only these can be unseen water
    /// now. `None` when this says nothing about `g`.
    fn written_since(&self, g: &Game, explored: &ExploredSet) -> Option<Vec<usize>> {
        let grid = &g.map.tiles;
        if !self.grid.same_shape(grid)
            || self.rules.as_ptr() != std::sync::Arc::as_ptr(&g.rules)
            || !self.explored.is_subset_of(explored)
        {
            return None;
        }
        let writes = grid.single_writes_since_state(self.grid.state_id())?;
        writes
            .iter()
            .map(|&(_, _, pos)| grid.index_of(pos?))
            .collect()
    }
}

struct LastLook {
    /// Where unseen water was found. It is looked at again before it counts.
    found: usize,
    charted: Option<Charted>,
}

thread_local! {
    static LAST_LOOK: std::cell::RefCell<LastLook> =
        const { std::cell::RefCell::new(LastLook { found: 0, charted: None }) };
}

/// Whether `tile` is water that a ship could look at and nobody has.
#[inline]
fn is_unseen_water(info: &WaterwayRulesInfo, explored: &ExploredSet, tile: &Tile) -> bool {
    let terrain = info.terrain_flag(tile.terrain);
    let unknown = (terrain & WATERWAY_FLAG_UNKNOWN) != 0;
    if tile.assumed_navigable && unknown {
        return true;
    }
    if (terrain & WATERWAY_FLAG_WATER) == 0 {
        return false;
    }
    let passable = if unknown {
        tile.assumed_traversable
    } else {
        (terrain & WATERWAY_FLAG_PASSABLE) != 0
    };
    passable
        && (tile.feature).is_none_or(|feature| !info.is_impassable_feature(feature))
        && !explored.contains(&tile.pos)
}

impl BasicAi {
    /// Whether there is still water this empire has not seen — the sea's
    /// "somewhere left to go", read by the production arm and by the
    /// explorer roster alike.
    ///
    /// ★★★★★ ON THE LIVE SEAT THIS WAS FALSE FOR THE WHOLE GAME, EVERY GAME.
    /// The original test — a water tile outside `explored` — describes a
    /// native board, where the whole map exists and `explored` is the part
    /// of it the seat has looked at. The Civilization VI mirror has no such
    /// tile: it writes only revealed plots, `explored` IS the revealed set,
    /// and everything else is `unknown` terrain, which is not water. So the
    /// naval recon arm was dead on the seat it was built for — 25 live runs
    /// on 2026-08-18, zero sea-scout reservations, zero hulls in a 169-turn
    /// game with Cartography — while its tests, all on native boards, stayed
    /// green. Unseen water on a mirror is the fog at the edge of charted
    /// water: an `unknown` tile the mirror's frontier growth has marked
    /// `assumed_navigable`. Native boards never set that flag, so their
    /// answer is exactly the old one. See `mirror::grow_frontier`.
    pub(crate) fn unseen_water_remains(g: &Game, pid: usize) -> bool {
        let explored = &g.players[pid].explored;
        let tiles = g.map.tiles.values().as_slice();
        with_waterway_rules(&g.rules, |info| {
            let unseen = |tile: &Tile| is_unseen_water(info, explored, tile);
            LAST_LOOK.with(|last| {
                let mut last = last.borrow_mut();
                if tiles.get(last.found).is_some_and(unseen) {
                    return true;
                }
                let written =
                    (last.charted.as_ref()).and_then(|charted| charted.written_since(g, explored));
                let found = match &written {
                    Some(written) => (written.iter().copied()).find(|&at| unseen(&tiles[at])),
                    None => tiles.iter().position(unseen),
                };
                if let Some(at) = found {
                    last.found = at;
                } else if written.is_none_or(|written| !written.is_empty()) {
                    last.charted = Some(Charted::of(g, explored));
                }
                found.is_some()
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The question as it was before anything was kept.
    fn searched(g: &Game, pid: usize) -> bool {
        let explored = &g.players[pid].explored;
        (g.map.tiles.values()).any(|tile| {
            (tile.assumed_navigable && g.rules.is_unknown(tile))
                || (g.rules.is_water(tile)
                    && g.rules.is_passable(tile)
                    && !explored.contains(&tile.pos))
        })
    }

    #[test]
    fn what_is_kept_answers_as_a_search_of_the_whole_map() {
        let mut g = Game::new_full(2, 30, 20, 20261230, 250, 0, false);
        let every: Vec<Pos> = g.map.tiles.values().map(|tile| tile.pos).collect();
        let (sea, land): (Vec<Pos>, Vec<Pos>) =
            (every.iter().copied()).partition(|pos| g.rules.is_water(&g.map.tiles[pos]));
        let land = land[0];
        let (mut yes, mut no) = (0, 0);
        let mut roll = 7u64;
        let mut boards = vec![g.clone()];
        for step in 0..600 {
            roll = roll
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let pick = |of: &[Pos]| of[(roll >> 33) as usize % of.len()];
            match step % 10 {
                // Everything is seen, then one player loses sight of a tile.
                0 => g.players[0].explored.extend(every.iter().copied()),
                1 => g.players[1].explored.extend(every.iter().copied()),
                2 if roll & 1 == 0 => {
                    g.players[0].explored.remove(&pick(&sea));
                }
                // Land turns to sea where nobody has been, and back.
                3 => {
                    g.players[1].explored.remove(&land);
                    g.map.tiles.get_mut(&land).unwrap().terrain = crate::name!("coast");
                }
                5 => g.map.tiles.get_mut(&land).unwrap().terrain = crate::name!("plains"),
                // A write that changes no water, one tile or all of them.
                6 => g.map.tiles.get_mut(&pick(&every)).unwrap().hills ^= true,
                7 if roll & 3 == 0 => {
                    for tile in g.map.tiles.values_mut() {
                        tile.pillaged = false;
                    }
                }
                8 => boards.push(g.clone()),
                9 => g = boards[(roll >> 40) as usize % boards.len()].clone(),
                _ => {}
            }
            for pid in [0, 1, 0] {
                let remains = BasicAi::unseen_water_remains(&g, pid);
                assert_eq!(remains, searched(&g, pid), "step {step}, player {pid}");
                *(if remains { &mut yes } else { &mut no }) += 1;
            }
        }
        assert!(yes > 200 && no > 200, "{yes} yes, {no} no");
    }
}
