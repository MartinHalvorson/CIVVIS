//! Songs of the Jeli and Hallstatt Culture pay on particular plots.

use super::*;

impl Game {
    /// Add to the Mine's printed yields both when pricing a Builder charge
    /// and when working the improvement. A pillaged Mine is already removed
    /// by the tile reader. The Production penalty offsets its base point.
    pub(crate) fn mine_yield_changes(&self, pid: usize) -> Yields {
        let mut changes = Yields {
            production: self.tree_effect(pid, "mine_production"),
            ..Yields::default()
        };
        if self.owns_civ_unique(pid, "Mali") {
            changes.gold += 4.0;
            changes.production -= 1.0;
        } else if self.owns_civ_unique(pid, "Gaul") {
            changes.culture += 1.0;
        }
        changes
    }

    /// Mali's adjacency belongs to the City Center. It comes on top of
    /// the minimum center yield, without employing a citizen on the desert
    /// or requiring that the city own it. Hills share the base terrain.
    pub(crate) fn desert_center_yields(&self, pid: usize, center: Pos) -> Yields {
        if !self.owns_civ_unique(pid, "Mali") {
            return Yields::default();
        }
        let desert = self
            .nbrs(center)
            .into_iter()
            .filter(|pos| self.map.tiles[pos].terrain == crate::name!("desert"))
            .count() as f64;
        Yields {
            food: desert,
            faith: desert,
            ..Yields::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn city_board() -> (Game, u32, Pos) {
        let mut g = Game::new_full(2, 24, 16, 91_986, 120, 0, false);
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|id| g.units[id].kind == "settler")
            .unwrap();
        let center = g.units[&settler].pos;
        let cid = g.found_city_for(0, center, None);
        g.remove_unit(settler);
        for pos in g.wdisk(center, 2) {
            let mut tile = crate::world::Tile::new(pos);
            tile.terrain = crate::name!("grassland");
            tile.owner_city = g.cities[&cid].owned_tiles.contains(&pos).then_some(cid);
            *g.map.tiles.get_mut(&pos).unwrap() = tile;
        }
        (g, cid, center)
    }

    #[test]
    fn builders_and_citizens_earn_the_same_mine_yields_with_and_without_apprenticeship() {
        let (mut g, cid, center) = city_board();
        let pos = *g.cities[&cid]
            .owned_tiles
            .iter()
            .find(|&&p| p != center)
            .unwrap();
        g.map.tiles.get_mut(&pos).unwrap().hills = true;
        let mine = crate::name!("mine");
        for (civ, production, gold, culture) in [
            ("Rome", 1.0, 0.0, 0.0),
            ("Mali", 0.0, 4.0, 0.0),
            ("Gaul", 1.0, 0.0, 1.0),
        ] {
            g.players[0].civ = civ.to_string();
            for researched in [false, true] {
                if researched {
                    g.players[0].techs.insert(crate::name!("apprenticeship"));
                } else {
                    g.players[0].techs.remove(&crate::name!("apprenticeship"));
                }
                let tile = g.map.tiles.get_mut(&pos).unwrap();
                tile.improvement = None;
                tile.pillaged = false;
                let bare = g.modeled_tile_yields(pos);
                let change = Yields {
                    production: production + if researched { 1.0 } else { 0.0 },
                    gold,
                    culture,
                    ..Yields::default()
                };
                assert_eq!(g.improvement_yield_change(0, pos, mine), change, "{civ}");
                let mut working = bare;
                working.add(change);
                g.map.tiles.get_mut(&pos).unwrap().improvement = Some(mine);
                assert_eq!(g.modeled_tile_yields(pos), working, "{civ}");
                g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
                assert_eq!(g.modeled_tile_yields(pos), bare, "{civ}");
                assert_eq!(g.improvement_yield_change(0, pos, mine), change, "{civ}");
            }
        }
    }

    #[test]
    fn only_adjacent_desert_feeds_malis_city_center_and_ownership_does_not_matter() {
        let (mut g, cid, center) = city_board();
        g.players[0].civ = "Mali".to_string();
        let ring = g.nbrs(center).into_iter().collect::<Vec<_>>();
        let far = g.wring(center, 2)[0];
        g.map.tiles.get_mut(&far).unwrap().terrain = crate::name!("desert");
        g.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("desert");
        assert_eq!(g.desert_center_yields(0, center), Yields::default());
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_city_worked_tiles)
            .insert(cid, Vec::new());
        let bare = g.city_yields_before_palace(cid, None);
        for (i, &pos) in ring.iter().take(2).enumerate() {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("desert");
            tile.hills = i == 1;
            tile.owner_city = None;
        }
        let mut expected = bare;
        expected.food += 2.0;
        expected.faith += 2.0;
        assert_eq!(g.city_yields_before_palace(cid, None), expected);
        g.players[0].civ = "Gaul".to_string();
        assert_eq!(g.city_yields_before_palace(cid, None), bare);
        for civ in ["Mali", "Gaul"] {
            assert!(!g.rules.civs[civ].effects.contains_key("city_production"));
            assert!(!g.rules.civs[civ].effects.contains_key("city_gold"));
            assert!(!g.rules.civs[civ].effects.contains_key("city_faith"));
            assert!(!g.rules.civs[civ].effects.contains_key("city_culture"));
        }
    }
}
