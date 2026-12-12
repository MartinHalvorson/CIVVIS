//! Connected dry ground for the capital's explorers and settlers.
use super::BasicAi;
use crate::game::Game;
use crate::Pos;

/// The room check takes mutually usable sites in ascending plot order.
/// Landfall checks only need membership.
#[derive(Default)]
pub(crate) struct CapitalLandmass(Vec<Pos>);

impl CapitalLandmass {
    fn from_home(g: &Game, home: Pos) -> Self {
        let grid = &g.map.tiles;
        let tiles = grid.values().as_slice();
        let mut seen = vec![false; tiles.len()];
        if let Some(index) = grid.index_of(home) {
            seen[index] = true;
        }
        // This board is immutable. Mark both dry plots and the shoreline
        // on first sight. The accepted plots double as the flood's queue.
        // Keep the keys returned by the map even on a hand-built grid.
        let mut plots = vec![home];
        let mut head = 0;
        while let Some(&pos) = plots.get(head) {
            head += 1;
            for next in g.nbrs(pos) {
                let Some(index) = grid.index_of(next) else {
                    continue;
                };
                if seen[index] {
                    continue;
                }
                seen[index] = true;
                let tile = &tiles[index];
                if !g.rules.is_unknown(tile) && !g.rules.is_water(tile) {
                    plots.push(next);
                }
            }
        }
        plots.sort_unstable();
        Self(plots)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn contains(&self, pos: &Pos) -> bool {
        self.0.binary_search(pos).is_ok()
    }

    pub(super) fn iter(&self) -> std::slice::Iter<'_, Pos> {
        self.0.iter()
    }
}

impl BasicAi {
    /// The connected dry ground underneath the Palace city. A map's
    /// continent annotation can be absent or split a single island.
    pub(crate) fn capital_landmass(g: &Game, pid: usize) -> CapitalLandmass {
        g.player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| g.cities.get(&cid))
            .min_by_key(|city| (std::cmp::Reverse(g.city_has_palace(city)), city.id))
            .map(|city| CapitalLandmass::from_home(g, city.pos))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::WorldMap;
    use std::collections::BTreeSet;

    fn connected(g: &Game, home: Pos) -> BTreeSet<Pos> {
        let mut plots = BTreeSet::from([home]);
        loop {
            let before = plots.len();
            let next: Vec<_> = plots.iter().flat_map(|&p| g.nbrs(p)).collect();
            for p in next {
                if g.map
                    .get(p)
                    .is_some_and(|t| !g.rules.is_unknown(t) && !g.rules.is_water(t))
                {
                    plots.insert(p);
                }
            }
            if before == plots.len() {
                return plots;
            }
        }
    }

    #[test]
    fn home_plots_match_the_ordered_set_on_every_surface() {
        let mut g = Game::new_full(2, 24, 18, 9_143_273, 120, 0, false);
        g.clear_mirror_cities();
        assert!(BasicAi::capital_landmass(&g, 0).is_empty());
        std::sync::Arc::make_mut(&mut g.rules).enable_unknown_terrain();
        for map in [
            WorldMap::new(1, 5),
            WorldMap::new(9, 7),
            WorldMap::arena(8, 7),
            WorldMap::mobius(7, 6),
            WorldMap::globe(2),
        ] {
            g.map = map;
            let mut positions: Vec<_> = g.map.tiles.keys().copied().collect();
            positions.push((-1, -1));
            for pass in 0..4 {
                for (i, tile) in g.map.tiles.values_mut().enumerate() {
                    tile.feature = None;
                    tile.terrain = match (pass, i % 7) {
                        (0, _) => crate::name!("grassland"),
                        (1, _) | (_, 0 | 1) => crate::name!("coast"),
                        (_, 2) => crate::name!("unknown"),
                        _ => crate::name!("plains"),
                    };
                }
                if pass == 3 {
                    // The position printed on the tile can disagree with
                    // the key that still addresses its slot.
                    g.map.tiles.values_mut().next().unwrap().pos = positions[1];
                }
                for &p in &positions {
                    let reference = connected(&g, p);
                    let answer = CapitalLandmass::from_home(&g, p);
                    assert!(answer.iter().eq(reference.iter()));
                    for q in &positions {
                        assert_eq!(answer.contains(q), reference.contains(q));
                    }
                }
            }
        }
    }
}
