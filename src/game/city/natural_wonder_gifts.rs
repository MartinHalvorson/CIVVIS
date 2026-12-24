//! What the Natural Wonders give beyond the yields of `data/features.json`.
//! All are `GameModifiers`, so they are anybody's.
//!
//! To a city or its owner:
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
//! To the units that visit, for good (`Permanent`) unless noted:
//!
//! - Giant's Causeway: `ABILITY_SPEAR_OF_FIONN`, 5 Combat Strength;
//! - Matterhorn: `ABILITY_ALPINE_TRAINING`, Hills cost 1 and 3 Combat Strength
//!   over Hills;
//! - Mount Everest: `ABILITY_ALTITUDE_TRAINING`, Hills cost 1, religious units;
//! - the Fountain of Youth: `ABILITY_WATER_OF_LIFE`, 10 more healing anywhere;
//! - the Bermuda Triangle: `ABILITY_MYSTERIOUS_CURRENTS`, 1 Movement, ships;
//! - Lysefjord: a warship's next promotion, once;
//! - the Dead Sea: a land unit beside it heals fully, while it is there.
//!
//! The Triangle also moves whoever enters it to a far ocean. Where to is
//! compiled, and it is not modelled.

use super::*;

const IK_KIL_PRODUCTION: f64 = 0.5;
const PAITITI_ROUTE_GOLD: f64 = 4.0;
/// Of each class, every turn.
pub(in crate::game) const ZHANGYE_POINTS: f64 = 2.0;
/// `ERA_ATOMIC`.
const ATOMIC_ERA: usize = 6;
/// The Dead Sea's `Amount`.
pub(in crate::game) const DEAD_SEA_HEAL: i32 = 100;

/// The bits of [`Unit::wonder_gifts`].
const SPEAR_OF_FIONN: u8 = 1;
const ALPINE_TRAINING: u8 = 1 << 1;
const ALTITUDE_TRAINING: u8 = 1 << 2;
const WATER_OF_LIFE: u8 = 1 << 3;
const MYSTERIOUS_CURRENTS: u8 = 1 << 4;
const LYSEFJORD_PROMOTION: u8 = 1 << 5;
/// The two that make Hills cost 1.
pub(in crate::game) const WONDER_GIFTS_ON_HILLS: u8 = ALPINE_TRAINING | ALTITUDE_TRAINING;

/// The Combat Strength a unit was given for good, wherever it fights.
#[inline]
pub(in crate::game) fn wonder_gift_strength(unit: &Unit) -> f64 {
    if unit.wonder_gifts & SPEAR_OF_FIONN != 0 {
        5.0
    } else {
        0.0
    }
}

/// What a unit was given to heal by, in any territory.
#[inline]
pub(in crate::game) fn wonder_gift_heal(unit: &Unit) -> i32 {
    if unit.wonder_gifts & WATER_OF_LIFE != 0 {
        10
    } else {
        0
    }
}

/// The gifts a unit of this kind can hold: `TypeTags` of the abilities, and
/// the domain their `GameModifiers` ask for.
fn gifts_open_to(spec: &crate::rules::UnitSpec) -> u8 {
    let sea = spec.domain.as_deref() == Some("sea");
    let land = !sea && spec.domain.as_deref() != Some("air");
    match spec.class.as_str() {
        "religious" if land => ALTITUDE_TRAINING,
        "military" if sea => MYSTERIOUS_CURRENTS | LYSEFJORD_PROMOTION,
        "military" if land => {
            WATER_OF_LIFE
                | match spec.promotion_class.as_str() {
                    "recon" | "melee" | "ranged" | "siege" | "anti_cavalry" | "light_cavalry"
                    | "heavy_cavalry" => SPEAR_OF_FIONN | ALPINE_TRAINING,
                    "warrior_monk" => SPEAR_OF_FIONN,
                    _ => 0,
                }
        }
        _ => 0,
    }
}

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

    /// Whether `pid` owns a tile of Zhangye Danxia (`PLAYER_HAS_FEATURE`).
    pub(in crate::game) fn holds_zhangye_danxia(&self, pid: usize) -> bool {
        let zhangye = crate::name!("zhangye_danxia");
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter().any(|cid| {
                self.cities[cid]
                    .owned_tiles
                    .iter()
                    .any(|position| self.map.tiles[position].feature == Some(zhangye))
            })
        })
    }

    /// What a Natural Wonder's own tile gains with the age of the game.
    #[inline]
    pub(super) fn add_age_wonder_yields(&self, tile: &crate::world::Tile, yields: &mut Yields) {
        if self.world_era >= ATOMIC_ERA && tile.feature == Some(crate::name!("eye_of_the_sahara")) {
            yields.production += 1.0;
            yields.science += 3.0;
        }
    }

    /// Whether a unit at `pos` stands beside the Dead Sea.
    pub(in crate::game) fn beside_the_dead_sea(&self, pos: Pos) -> bool {
        let dead_sea = crate::name!("dead_sea");
        self.nbrs(pos).into_iter().any(|next| {
            self.map
                .get(next)
                .is_some_and(|tile| tile.feature == Some(dead_sea))
        })
    }

    /// The Combat Strength a unit was given for fighting over `ground`.
    #[inline]
    pub(in crate::game) fn wonder_gift_ground_strength(&self, unit: &Unit, ground: Pos) -> f64 {
        if unit.wonder_gifts & ALPINE_TRAINING != 0
            && self.map.get(ground).is_some_and(|tile| tile.hills)
        {
            3.0
        } else {
            0.0
        }
    }

    /// Give a unit what the Natural Wonders on and around its tile give. Every
    /// unit passes here when it appears and whenever it changes tiles.
    pub(in crate::game) fn take_wonder_gifts(&mut self, uid: u32) {
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        let Some(index) = self.map.tiles.index_of(unit.pos) else {
            return;
        };
        let tiles = self.map.tiles.values().as_slice();
        let mut offered = match tiles[index].feature {
            Some(feature) if feature == crate::name!("fountain_of_youth") => WATER_OF_LIFE,
            Some(feature) if feature == crate::name!("bermuda_triangle") => MYSTERIOUS_CURRENTS,
            _ => 0,
        };
        for &next in self.map.neighbor_indices(index).as_slice() {
            let Some(feature) = tiles[next as usize].feature else {
                continue;
            };
            if feature == crate::name!("giants_causeway") {
                offered |= SPEAR_OF_FIONN;
            } else if feature == crate::name!("matterhorn") {
                offered |= ALPINE_TRAINING;
            } else if feature == crate::name!("mount_everest") {
                offered |= ALTITUDE_TRAINING;
            } else if feature == crate::name!("lysefjord") {
                offered |= LYSEFJORD_PROMOTION;
            }
        }
        let new = offered & !unit.wonder_gifts;
        if new == 0 {
            return;
        }
        let new = new & gifts_open_to(&self.rules.units[unit.kind]);
        if new == 0 {
            return;
        }
        let unit = self.units.get_mut(&uid).expect("the unit was just read");
        unit.wonder_gifts |= new;
        if new & MYSTERIOUS_CURRENTS != 0 {
            unit.bonus_moves += 1.0;
        }
        if new & LYSEFJORD_PROMOTION != 0 {
            // `ADJUST_GRANT_EXPERIENCE` at -1: what the next promotion lacks.
            unit.xp = unit.xp.max(Self::promotion_threshold(unit.level));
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

    #[test]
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

    #[test]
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

    #[test]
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

    #[test]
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

    #[test]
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

    #[test]
    fn a_land_soldier_keeps_the_strength_of_the_giants_causeway() {
        let (mut game, _, center) = meadow();
        let near = game.nbrs(center)[0];
        let wonder = *game.nbrs(near).iter().find(|p| **p != center).unwrap();
        let far = game
            .map
            .disk(center, 4)
            .into_iter()
            .find(|pos| game.wdist(*pos, wonder) >= 3)
            .unwrap();
        put(&mut game, wonder, "giants_causeway");
        let warrior = game.spawn_unit("warrior", 0, far);
        let settler = game.spawn_unit("settler", 0, far);
        let strength = |game: &Game| game.ability_strength(&game.units[&warrior]);
        assert_eq!(strength(&game), 0.0);
        game.relocate(warrior, near);
        game.relocate(settler, near);
        assert_eq!(strength(&game), 5.0);
        game.relocate(warrior, far);
        assert_eq!(strength(&game), 5.0, "for good");
        assert_eq!(game.units[&settler].wonder_gifts, 0);
        // One that appears beside it has it at once.
        let archer = game.spawn_unit("archer", 0, near);
        assert_eq!(game.ability_strength(&game.units[&archer]), 5.0);
    }

    #[test]
    fn the_matterhorn_and_everest_teach_hills() {
        let (mut game, _, center) = meadow();
        let near = game.nbrs(center)[0];
        let wonder = *game.nbrs(near).iter().find(|p| **p != center).unwrap();
        let warrior = game.spawn_unit("warrior", 0, center);
        let missionary = game.spawn_unit("missionary", 0, center);
        let hills_cost =
            |game: &Game, uid: u32| game.unit_hills_move_cost_from_modifiers(&game.units[&uid]);

        put(&mut game, wonder, "mount_everest");
        game.relocate(warrior, near);
        game.relocate(missionary, near);
        assert_eq!(
            hills_cost(&game, warrior),
            0.0,
            "Everest teaches the devout"
        );
        assert_eq!(hills_cost(&game, missionary), 1.0);

        put(&mut game, wonder, "matterhorn");
        game.relocate(warrior, center);
        game.relocate(warrior, near);
        assert_eq!(hills_cost(&game, warrior), 1.0);
        let over = |game: &Game| game.ability_ground_strength(&game.units[&warrior], center);
        assert_eq!(over(&game), 0.0);
        game.map.tiles.get_mut(&center).unwrap().hills = true;
        assert_eq!(over(&game), 3.0);
    }

    #[test]
    fn the_dead_sea_and_the_fountain_of_youth_heal() {
        let (mut game, _, center) = meadow();
        let near = game.nbrs(center)[0];
        let wonder = *game.nbrs(near).iter().find(|p| **p != center).unwrap();
        let warrior = game.spawn_unit("warrior", 0, center);
        let usual = game.unit_heal_rate(warrior);

        put(&mut game, wonder, "dead_sea");
        assert_eq!(game.unit_heal_rate_at(warrior, near), 100);
        assert_eq!(game.unit_heal_rate(warrior), usual, "only beside it");

        put(&mut game, wonder, "fountain_of_youth");
        game.relocate(warrior, wonder);
        game.relocate(warrior, center);
        assert_eq!(game.unit_heal_rate(warrior), usual + 10);
    }

    #[test]
    fn warships_take_a_promotion_from_lysefjord_and_speed_from_the_triangle() {
        let (mut game, _, center) = meadow();
        let near = game.nbrs(center)[0];
        let wonder = *game.nbrs(near).iter().find(|p| **p != center).unwrap();
        for pos in game.map.disk(center, 4) {
            if pos != center {
                game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
            }
        }
        put(&mut game, wonder, "lysefjord");
        let galley = game.spawn_unit("galley", 0, near);
        let warrior = game.spawn_unit("warrior", 0, near);
        assert!(game.promotion_pending(galley));
        assert!(!game.promotion_pending(warrior));

        let speed = game.unit_max_moves(galley);
        put(&mut game, wonder, "bermuda_triangle");
        for _ in 0..2 {
            game.relocate(galley, wonder);
            assert_eq!(game.unit_max_moves(galley), speed + 1.0, "once");
            game.relocate(galley, near);
        }
    }
}
