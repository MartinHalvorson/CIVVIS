//! Songs of the Jeli and Hallstatt Culture, from the plot to the build queue,
//! and what Mali has for its Gold and Faith: Sahel Merchants and the Suguba's
//! buildings.

use super::*;

impl Game {
    /// The city's Production if this item replaces the current head, before
    /// applying item-specific bonuses. Keep the ordinary yield memo intact.
    pub(crate) fn city_production_for_item(&self, cid: u32, item: &Item) -> f64 {
        let city = &self.cities[&cid];
        let order = OrderKind::of(Some(item));
        let current = OrderKind::of(city.queue.first());
        if current == order
            || self.is_arena()
            || self.order_production_pct(city, order) == self.order_production_pct(city, current)
        {
            return self.city_yields(cid).production;
        }
        let memo = &self.memo.alternate_production;
        if let Some((id, kind, rate)) = memo.get() {
            if (id, kind) == (cid, order) {
                return rate;
            }
        }
        let _scope = self.query_memo();
        let base = self.city_yields_before_palace(cid, None);
        let rate = self
            .city_yields_for_order(cid, base, true, Some(order))
            .production;
        memo.set(Some((cid, order, rate)));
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
            // BBG pays the Mines of the Desert alone: `LeaderLand::Jeli`.
            if !self.base_ruleset.uses_bbg() {
                changes.gold += 4.0;
                changes.production -= 1.0;
            }
        } else if self.owns_civ_unique(pid, "Gaul")
            && (!self.base_ruleset.uses_bbg()
                || (self.expanded_leader_is(pid, "LEADER_SUK_VERCINGETORIX_DLC")
                    && self.players[pid]
                        .techs
                        .contains(&crate::name!("bronze_working"))))
        {
            changes.culture += 1.0;
        }
        changes
    }

    /// What a leader adds to a City Center, on top of its minimum yield and
    /// without employing a citizen: Mali's Desert, and Canada's Tundra in BBG.
    pub(crate) fn leader_center_yields(&self, pid: usize, center: Pos) -> Yields {
        if self.base_ruleset.uses_bbg() {
            return self.league_center_yields(pid, center);
        }
        if !self.owns_civ_unique(pid, "Mali") {
            return Yields::default();
        }
        // The adjacency asks for no ownership of the Desert. Hills share the
        // base terrain.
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

    /// BBG's `BBG_TOUNDRA[_HILLS]_CITY_EXTRA_FOOD` pays Canada 1 Food for a
    /// center on Tundra. Its `BBG_MALI_FAITH_NEXT_*` pay Mali 2 Faith for one
    /// on Desert and for the Capital wherever it stands, once, from Foreign Trade.
    fn league_center_yields(&self, pid: usize, center: Pos) -> Yields {
        let mut yields = Yields::default();
        let stands_on = |terrain: Name| self.map.tiles[&center].terrain == terrain;
        if self.has_last_best_west(pid) {
            yields.food = f64::from(u8::from(stands_on(crate::name!("tundra"))));
        } else if self.league_centers_pay_faith(pid)
            && (stands_on(crate::name!("desert"))
                || self
                    .city_at(center)
                    .is_some_and(|city| self.cities[&city].is_capital))
        {
            yields.faith = 2.0;
        }
        yields
    }

    /// Whether BBG's Mali has its Faith from City Centers yet. The value of a site
    /// changes with it, and no tile is written.
    pub(crate) fn league_centers_pay_faith(&self, pid: usize) -> bool {
        self.base_ruleset.uses_bbg()
            && self.owns_civ_unique(pid, "Mali")
            && self.players[pid]
                .civics
                .contains(&crate::name!("foreign_trade"))
    }

    /// `TRAIT_PURCHASE_COMMERCIAL_HUB_BUILDINGS_FAITH`: Mali buys the
    /// buildings of its Commercial Hub, the Suguba, with Faith as well. The
    /// modifier is Valletta's, `MODIFIER_PLAYER_CITIES_ENABLE_BUILDING_FAITH_PURCHASE`,
    /// for another district.
    pub(crate) fn buys_commercial_buildings_with_faith(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Mali")
    }

    /// Mansa Musa's own trait, Sahel Merchants. The simulator seats him for
    /// Mali; a host that names another leader has its own.
    fn has_sahel_merchants(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Mali")
            && self
                .observed_leader_types
                .get(&pid)
                .is_none_or(|leader| leader == "LEADER_MANSA_MUSA")
    }

    /// `GOLDEN_AGE_TRADE_ROUTE`: a Trade Route more for every Golden Age
    /// entered, kept when it ends. In the live logs to 2026-12-21, each of
    /// Mansa Musa's 25 Golden Ages over 16 games added one, the six in a row
    /// of `civvis-t11-20261215T172910Z` too, and no end of one took it back.
    /// Sundiata Keita's 25, over 16 games, added none. BBG gives one Trade
    /// Route at Banking instead (`TRAIT_BBG_MANSA_FREE_TRADER_BANKS`).
    pub(in crate::game) fn sahel_merchants_trade_routes(&self, pid: usize) -> i64 {
        if self.has_sahel_merchants(pid) {
            let player = &self.players[pid];
            if self.base_ruleset.uses_bbg() {
                i64::from(player.techs.contains(&crate::name!("banking")))
            } else {
                player.past_golden_ages
            }
        } else {
            0
        }
    }

    /// `TRADE_ROUTE_GOLD_DESERT_ORIGIN`: an international route earns a Gold
    /// for each flat Desert tile of the city that sends it
    /// (`TerrainType=TERRAIN_DESERT`, `Origin=1`), so Desert Hills and
    /// mountains earn none. BBG deletes it.
    pub(crate) fn desert_origin_route_gold(&self, city: &City) -> f64 {
        if self.base_ruleset.uses_bbg() || !self.has_sahel_merchants(city.owner) {
            return 0.0;
        }
        let desert = crate::name!("desert");
        self.count_tiles_in_reach(city, |tile| tile.terrain == desert && !tile.hills)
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
        assert_eq!(g.leader_center_yields(0, center), Yields::default());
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

    #[cfg(any())]
    fn mansa_musa_keeps_a_route_for_every_golden_age_entered() {
        let (mut g, _, _) = city_board();
        g.players[0].civ = "Mali".to_string();
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        let usual = g.trade_capacity(0);
        assert!(usual > 0);
        // Entered, over, then a second and a third in a row.
        for (age, entered) in [("golden", 1), ("normal", 1), ("heroic", 2), ("golden", 3)] {
            g.players[0].age = age.to_string();
            g.players[0].past_golden_ages = entered;
            assert_eq!(g.trade_capacity(0), usual + entered, "{age}");
        }
        Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_SUNDIATA_KEITA".to_string());
        assert_eq!(g.trade_capacity(0), usual);
        Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_MANSA_MUSA".to_string());
        assert_eq!(g.trade_capacity(0), usual + 3);
        g.players[0].civ = "Rome".to_string();
        assert_eq!(g.trade_capacity(0), usual);
    }

    #[cfg(any())]
    fn mansa_musas_routes_abroad_earn_the_senders_flat_desert() {
        let (mut g, origin, center) = city_board();
        let away = g
            .map
            .tiles
            .keys()
            .copied()
            .find(|&pos| {
                g.wdist(pos, center) > 5 && g.map.tiles[&pos].terrain == crate::name!("grassland")
            })
            .unwrap();
        let abroad = g.found_city_for(1, away, None);
        let ring = g.nbrs(center).into_iter().collect::<Vec<_>>();
        for (i, pos) in ring.iter().take(3).enumerate() {
            let tile = g.map.tiles.get_mut(pos).unwrap();
            tile.terrain = crate::name!("desert");
            tile.hills = i == 2;
        }
        g.routes.push(TradeRoute {
            origin,
            dest: abroad,
            owner: 0,
            ends: g.turn + 30,
        });
        // The same land and route, read as each civilization.
        let mut paid = |civ: &str, owner: usize| {
            g.cities.get_mut(&abroad).unwrap().owner = owner;
            g.players[0].civ = civ.to_string();
            let with = g.city_yields(origin).gold;
            let route = g.routes.pop().unwrap();
            let without = g.city_yields(origin).gold;
            g.routes.push(route);
            let quoted = g.trade_route_yields_from(0, origin, abroad).gold;
            (with - without, quoted)
        };
        let (usual, usual_quote) = paid("Gaul", 1);
        let (mali, mali_quote) = paid("Mali", 1);
        assert!(usual > 0.0);
        assert_eq!(
            mali - usual,
            2.0,
            "two flat Desert tiles, and no Gold for the Hills"
        );
        assert_eq!(
            mali_quote - usual_quote,
            2.0,
            "the quote says what the city is paid"
        );
        assert_eq!(
            paid("Mali", 0),
            paid("Gaul", 0),
            "a route at home earns none"
        );
    }
}
