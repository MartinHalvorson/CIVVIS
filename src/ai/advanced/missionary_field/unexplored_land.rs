//! Unexplored land shared by spreaders looking at the same board.
//!
//! Only the ground, the rules and the tiles the player has seen determine this
//! list. Each unit still checks its own range, entry, danger and route.

use crate::game::Game;
use std::cell::RefCell;

struct Land {
    tiles: u64,
    explored: u64,
    rules: u64,
    indices: Vec<usize>,
}

/// Keep one list in the grid's position order, including the origin if it
/// qualifies. A different unit can stand on a different tile.
pub(super) fn visit(g: &Game, pid: usize, mut visit: impl FnMut(usize)) {
    thread_local! {
        static LAST: RefCell<Option<Land>> = const { RefCell::new(None) };
    }
    let seen = &g.players[pid].explored;
    let tiles = g.map.tiles.state_id();
    let explored = seen.state_id();
    let rules = g.rules.id();
    let candidates = || {
        let tables = g.movement_tables();
        g.map
            .tiles
            .values()
            .enumerate()
            .filter_map(move |(index, tile)| {
                (!tables.is_water(tile) && !seen.contains(&tile.pos) && g.rules.is_passable(tile))
                    .then_some(index)
            })
    };
    // A state ID identifies the contents across clones and sibling edits.
    // Zero offers no such guarantee.
    if tiles == 0 || explored == 0 {
        candidates().for_each(visit);
        return;
    }
    LAST.with_borrow_mut(|last| {
        let land = match last {
            Some(land) if (land.tiles, land.explored, land.rules) == (tiles, explored, rules) => {
                land
            }
            slot => {
                let mut indices = slot.take().map_or_else(Vec::new, |old| old.indices);
                indices.clear();
                indices.extend(candidates());
                slot.insert(Land {
                    tiles,
                    explored,
                    rules,
                    indices,
                })
            }
        };
        for &idx in &land.indices {
            visit(idx);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pos;

    fn check(g: &Game, pid: usize) -> Vec<Pos> {
        let tiles = g.map.tiles.values().as_slice();
        let expected: Vec<_> = tiles
            .iter()
            .filter(|t| {
                !g.rules.is_water(*t)
                    && !g.players[pid].explored.contains(&t.pos)
                    && g.rules.is_passable(*t)
            })
            .map(|t| t.pos)
            .collect();
        for _ in 0..2 {
            let mut found = Vec::new();
            visit(g, pid, |i| found.push(tiles[i].pos));
            assert_eq!(found, expected);
        }
        expected
    }

    #[test]
    fn the_same_length_and_epoch_can_hide_different_land() {
        let mut g = Game::new_full(2, 24, 16, 514_679, 180, 0, false);
        let a = (6, 5);
        let b = (7, 5);
        for t in g.map.tiles.values_mut() {
            t.feature = None;
            t.terrain = crate::name!("grassland");
        }
        g.players[0].explored = [a].into_iter().collect();
        g.players[1].explored = [b].into_iter().collect();
        let first = check(&g, 0);
        assert_ne!(check(&g, 1), first);
        assert_eq!(check(&g, 0), first);
        let mut other = g.clone();
        other.players[0].explored.remove(&a);
        other.players[0].explored.insert(b);
        assert_ne!(check(&other, 0), first);
        assert_eq!(check(&g, 0), first);
        let mut sibling = g.clone();
        g.map.tiles.get_mut(&b).unwrap().terrain = crate::name!("coast");
        sibling.map.tiles.get_mut(&b).unwrap().terrain = crate::name!("grassland");
        assert_eq!(g.map.tiles.epoch(), sibling.map.tiles.epoch());
        assert!(!check(&g, 0).contains(&b));
        assert_eq!(check(&sibling, 0), first);
        sibling
            .edit_rules()
            .terrains
            .get_mut("grassland")
            .unwrap()
            .passable = false;
        assert!(check(&sibling, 0).is_empty());
        g.players[0].explored = Default::default();
        assert!(check(&g, 0).contains(&a));
    }
}
