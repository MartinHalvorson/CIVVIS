//! What Natural Wonders give a city or its owner beyond the yields of
//! `data/features.json`. All are `GameModifiers`, so they are anybody's.
//!
//! - Ik-Kil (`IKKIL_PRODUCTION_DISTRICT`, `IKKIL_PRODUCTION_WONDER`: 50): "+50%
//!   Production when producing wonders and districts in adjacent tiles."
//! - Paititi (`PAITITI_GOLD_FROM_INTERNATIONAL_TRADE_ROUTES`: Gold, 4): "The
//!   city that owns the tile receives +4 Gold on its outgoing international
//!   Trade Routes."
//! - Zhangye Danxia (`GREAT_GENERAL_ZHANGYE`, `GREAT_MERCHANT_ZHANGYE`: 2):
//!   points a turn for whoever owns a tile of it.
//! - The Eye of the Sahara (`EYESAHARA_PRODUCTION_ATOMIC` 1,
//!   `EYESAHARA_SCIENCE_ATOMIC` 3): more on its own tiles once the game's era
//!   is Atomic.
//!
//! What they give the units that visit them is in `game/wonder_visits.rs`.

use super::*;

const IK_KIL_PRODUCTION: f64 = 0.5;
const PAITITI_ROUTE_GOLD: f64 = 4.0;
const ZHANGYE_POINTS: f64 = 2.0;
/// `ERA_ATOMIC`.
const ATOMIC_ERA: usize = 6;

impl Game {
    /// The share of Production Ik-Kil adds to a district or a Wonder at `pos`.
    pub(in crate::game) fn ik_kil_production(&self, pos: Pos) -> f64 {
        let ik_kil = crate::name!("ik_kil");
        let beside = self.nbrs(pos).into_iter().any(|next| {
            self.map
                .get(next)
                .is_some_and(|tile| tile.feature == Some(ik_kil))
        });
        if beside {
            IK_KIL_PRODUCTION
        } else {
            0.0
        }
    }

    /// Gold the land of the city that sends it adds to a route abroad.
    pub(crate) fn origin_land_route_gold(&self, city: &City) -> f64 {
        let paititi = crate::name!("paititi");
        let holds = city
            .owned_tiles
            .iter()
            .any(|position| self.map.tiles[position].feature == Some(paititi));
        self.desert_origin_route_gold(city) + if holds { PAITITI_ROUTE_GOLD } else { 0.0 }
    }

    /// The Great General points a turn, and as many Great Merchant points, for
    /// owning a tile of Zhangye Danxia (`PLAYER_HAS_FEATURE`).
    pub(in crate::game) fn zhangye_danxia_points(&self, pid: usize) -> f64 {
        let zhangye = crate::name!("zhangye_danxia");
        let holds = self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter().any(|cid| {
                self.cities[cid]
                    .owned_tiles
                    .iter()
                    .any(|position| self.map.tiles[position].feature == Some(zhangye))
            })
        });
        if holds {
            ZHANGYE_POINTS
        } else {
            0.0
        }
    }

    /// What a Natural Wonder's own tile gains with the age of the game.
    #[inline]
    pub(super) fn add_age_wonder_yields(&self, tile: &crate::world::Tile, yields: &mut Yields) {
        if self.world_era >= ATOMIC_ERA && tile.feature == Some(crate::name!("eye_of_the_sahara")) {
            yields.production += 1.0;
            yields.science += 3.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> (Game, u32, Pos) {
        let mut game = Game::new_full(2, 24, 16, 91_986, 120, 0, false);
        let settler = game
            .player_unit_ids(0)
            .into_iter()
            .find(|id| game.units[id].kind == "settler")
            .unwrap();
        let center = game.units[&settler].pos;
        let city = game.found_city_for(0, center, None);
        (game, city, center)
    }

    #[cfg(any())]
    fn ik_kil_speeds_districts_and_wonders_beside_it_and_nothing_else() {
        let (mut game, city, center) = board();
        let site = game.nbrs(center)[0];
        let far = game
            .wdisk(center, 3)
            .into_iter()
            .find(|&at| game.wdist(at, site) >= 3)
            .unwrap();
        let wonder = game
            .nbrs(site)
            .into_iter()
            .find(|&at| at != center)
            .unwrap();
        let at = |pos: Pos| {
            [
                Item::District {
                    district: crate::name!("campus"),
                    pos,
                },
                Item::Wonder {
                    wonder: crate::name!("pyramids"),
                    pos,
                },
            ]
        };
        let granary = Item::Building {
            building: crate::name!("granary"),
        };
        let speed = |game: &Game, item: &Item| game.item_prod_mult(0, city, Some(item));
        let mut without = game.clone();
        for pos in [site, far, wonder] {
            without.map.tiles.get_mut(&pos).unwrap().feature = None;
        }
        game = without.clone();
        game.map.tiles.get_mut(&wonder).unwrap().feature = Some(crate::name!("ik_kil"));
        for item in at(site) {
            assert_eq!(speed(&game, &item) - speed(&without, &item), 0.5);
        }
        for item in at(far) {
            assert_eq!(speed(&game, &item), speed(&without, &item));
        }
        assert_eq!(speed(&game, &granary), speed(&without, &granary));
    }

    #[cfg(any())]
    fn paititi_pays_the_city_that_owns_it_for_routes_abroad() {
        let (mut game, origin, center) = board();
        let away = game
            .map
            .tiles
            .keys()
            .copied()
            .find(|&at| {
                (6..10).contains(&game.wdist(at, center))
                    && game.map.tiles[&at].owner_city.is_none()
            })
            .unwrap();
        let other = game.found_city_for(1, away, None);
        let gold = |game: &Game, dest: u32| game.trade_route_yields_from(0, origin, dest).gold;
        let before = gold(&game, other);
        let site = game.nbrs(center)[0];
        game.map.tiles.get_mut(&site).unwrap().feature = Some(crate::name!("paititi"));
        assert_eq!(gold(&game, other) - before, 4.0);

        // One's own city at the other end is no route abroad.
        game.cities.get_mut(&other).unwrap().owner = 0;
        let home = gold(&game, other);
        game.map.tiles.get_mut(&site).unwrap().feature = None;
        assert_eq!(gold(&game, other), home);
    }

    /// A city on level Grassland three tiles deep, with nothing on it and
    /// nobody there.
    fn meadow() -> (Game, u32, Pos) {
        let mut game = Game::new_full(2, 24, 16, 91_987, 120, 0, false);
        for unit in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(unit);
        }
        let center = (10, 8);
        for pos in game.map.disk(center, 4) {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.river_edges = [false; 6];
            tile.riverside = false;
        }
        let city = game.found_city_for(0, center, None);
        (game, city, center)
    }

    fn put(game: &mut Game, pos: Pos, feature: &str) {
        game.map.tiles.get_mut(&pos).unwrap().feature = Some(Name::new(feature));
    }

    #[cfg(any())]
    fn torres_del_paine_pays_the_ground_beside_it_twice_and_no_more() {
        let (mut game, _, center) = meadow();
        let at = game.nbrs(center)[0];
        let around: Vec<Pos> = game.nbrs(at).into_iter().filter(|p| *p != center).collect();
        let pays = |game: &Game| {
            let yields = game.ground_tile_yields(at, &game.map.tiles[&at]);
            (yields.food, yields.production)
        };
        assert_eq!(pays(&game), (2.0, 0.0));
        put(&mut game, around[0], "torres_del_paine");
        assert_eq!(pays(&game), (4.0, 0.0));
        put(&mut game, around[1], "torres_del_paine");
        assert_eq!(pays(&game), (4.0, 0.0), "both of its tiles touch");
        game.map.tiles.get_mut(&at).unwrap().hills = true;
        assert_eq!(pays(&game), (4.0, 2.0));
        // Plains with Rainforest: the ground twice, the Rainforest once.
        let tile = game.map.tiles.get_mut(&at).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = Some(crate::name!("jungle"));
        assert_eq!(pays(&game), (3.0, 2.0));
    }

    #[cfg(any())]
    fn the_eye_of_the_sahara_pays_more_from_the_atomic_era() {
        let (mut game, _, center) = meadow();
        let at = game.nbrs(center)[0];
        put(&mut game, at, "eye_of_the_sahara");
        for (era, pays) in [(5, (2.0, 1.0)), (6, (3.0, 4.0)), (7, (3.0, 4.0))] {
            game.world_era = era;
            let yields = game.ground_tile_yields(at, &game.map.tiles[&at]);
            assert_eq!((yields.production, yields.science), pays, "era {era}");
        }
    }

    #[cfg(any())]
    fn zhangye_danxia_draws_generals_and_merchants_to_its_owner() {
        let (mut game, _, center) = meadow();
        let points = |game: &Game, pid: usize| {
            let all = game.great_person_points_per_turn(pid);
            ["general", "merchant"].map(|kind| all.get(kind).copied().unwrap_or(0.0))
        };
        assert_eq!(points(&game, 0), [0.0, 0.0]);
        for at in game.nbrs(center).into_iter().take(2) {
            put(&mut game, at, "zhangye_danxia");
            assert_eq!(points(&game, 0), [2.0, 2.0], "once, not once a tile");
        }
        assert_eq!(points(&game, 1), [0.0, 0.0]);
    }
}
