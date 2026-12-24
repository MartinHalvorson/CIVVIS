//! What two Natural Wonders give the city beside them, beyond the yields of
//! `data/features.json`. Both are `GameModifiers`, so they are anybody's.
//!
//! Ik-Kil (`IKKIL_PRODUCTION_DISTRICT`, `IKKIL_PRODUCTION_WONDER`: 50): "+50%
//! Production when producing wonders and districts in adjacent tiles."
//! Paititi (`PAITITI_GOLD_FROM_INTERNATIONAL_TRADE_ROUTES`: Gold, 4): "The city
//! that owns the tile receives +4 Gold on its outgoing international Trade
//! Routes."

use super::*;

const IK_KIL_PRODUCTION: f64 = 0.5;
const PAITITI_ROUTE_GOLD: f64 = 4.0;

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
}
