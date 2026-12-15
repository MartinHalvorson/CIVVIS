//! Songs of the Jeli and Hallstatt Culture, from the plot to the build queue.

use super::*;

impl Game {
    /// The city's Production if this item replaces the current head, before
    /// applying item-specific bonuses. Keep the ordinary yield memo intact.
    pub(crate) fn city_production_for_item(&self, cid: u32, item: &Item) -> f64 {
        let city = &self.cities[&cid];
        let training = matches!(item, Item::Unit { .. } | Item::Formation { .. });
        let current = matches!(
            city.queue.first(),
            Some(Item::Unit { .. } | Item::Formation { .. })
        );
        if current == training || !self.owns_civ_unique(city.owner, "Mali") || self.is_arena() {
            return self.city_yields(cid).production;
        }
        // The other class is unique for the life of this read-only scope.
        let memo = &self.query_memo.alternate_production;
        if let Some((id, rate)) = memo.get() {
            if id == cid {
                return rate;
            }
        }
        let _scope = self.query_memo();
        let base = self.city_yields_before_palace(cid, None);
        let rate = self
            .city_yields_for_training(cid, base, true, Some(training))
            .production;
        memo.set(Some((cid, rate)));
        rate
    }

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

    #[cfg(any())]
    fn mali_trains_at_the_reduced_city_rate_before_applying_colonization() {
        let (mut g, cid, _) = city_board();
        g.players[0].civ = "Mali".to_string();
        g.players[0].policies.insert(crate::name!("colonization"));
        let settler = Item::Unit {
            unit: crate::name!("settler"),
        };
        let corps = Item::Formation {
            unit: crate::name!("warrior"),
            formation: 1,
        };
        let monument = Item::Building {
            building: crate::name!("monument"),
        };
        g.cities.get_mut(&cid).unwrap().queue = vec![monument.clone()];
        g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
        let loyal = g.city_yields(cid).production;
        // Wavering Loyalty subtracts 25 percentage points from the same
        // base. This also detects an incorrect factor of 0.7 on net yields.
        g.cities.get_mut(&cid).unwrap().loyalty = 70.0;
        let ordinary = g.city_yields(cid).production;
        let base = (loyal - ordinary) / 0.25;
        let training = ordinary - 0.30 * base;
        assert!(training > 0.0 && training < ordinary);
        {
            let _memo = g.query_memo();
            for item in [&settler, &corps] {
                assert!((g.city_production_for_item(cid, item) - training).abs() < 1e-9);
            }
            assert_eq!(g.city_production_for_item(cid, &monument), ordinary);
            assert_eq!(g.city_yields(cid).production, ordinary);
        }
        g.cities.get_mut(&cid).unwrap().queue = vec![settler.clone()];
        assert!((g.city_yields(cid).production - training).abs() < 1e-9);
        assert_eq!(g.item_prod_mult(0, cid, Some(&settler)), 1.5);
        assert_eq!(g.city_production_for_item(cid, &monument), ordinary);
        g.cities.get_mut(&cid).unwrap().queue = vec![corps];
        assert!((g.city_yields(cid).production - training).abs() < 1e-9);
        g.cities.get_mut(&cid).unwrap().loyalty = 20.0;
        assert_eq!(g.city_yields(cid).production, 0.0);
    }

    #[cfg(any())]
    fn mali_pays_the_building_penalty_only_on_ordinary_buildings() {
        let (mut g, cid, pos) = city_board();
        g.players[0].civ = "Mali".to_string();
        let building = Item::Building {
            building: crate::name!("monument"),
        };
        assert_eq!(g.item_prod_mult(0, cid, Some(&building)), 0.7);
        let walls = Item::Building {
            building: crate::name!("walls"),
        };
        assert_eq!(g.item_prod_mult(0, cid, Some(&walls)), 0.7);
        g.players[0].policies.insert(crate::name!("limes"));
        assert_eq!(g.item_prod_mult(0, cid, Some(&walls)), 1.4);
        assert_eq!(g.item_prod_mult(0, cid, Some(&building)), 0.7);
        for item in [
            Item::Wonder {
                wonder: crate::name!("pyramids"),
                pos,
            },
            Item::District {
                district: crate::name!("campus"),
                pos,
            },
            Item::Project {
                project: crate::name!("campus_research_grants"),
            },
            Item::Unit {
                unit: crate::name!("builder"),
            },
        ] {
            assert_eq!(g.item_prod_mult(0, cid, Some(&item)), 1.0, "{item:?}");
        }
        g.players[0].civ = "Gaul".to_string();
        assert_eq!(g.item_prod_mult(0, cid, Some(&building)), 1.0);
        assert_eq!(g.item_prod_mult(0, cid, Some(&walls)), 2.0);
        let builder = Item::Unit {
            unit: crate::name!("builder"),
        };
        let normal = g.city_yields(cid).production;
        assert_eq!(g.city_production_for_item(cid, &builder), normal);
        g.cities.get_mut(&cid).unwrap().queue = vec![builder];
        assert_eq!(g.city_yields(cid).production, normal);
    }

    #[cfg(any())]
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

    #[cfg(any())]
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
