//! BBG's worship buildings and religious Wonders.

use super::*;
use crate::game::Item;
use crate::rules::Rules;
use crate::setup::{BaseRuleset, GameSpeed};

const RULES: [BaseRuleset; 3] = [
    BaseRuleset::Civ6,
    BaseRuleset::Bbg,
    BaseRuleset::CplPractice,
];

fn temple(base: BaseRuleset) -> (Game, u32) {
    let (mut game, city) = founded_two_cities();
    game.base_ruleset = base;
    game.rules = Rules::base(base);
    game.game_speed = GameSpeed::Online;
    game.players[0].civ = "Rome".into();
    enable_faith_purchase(&mut game, city);
    game.players[0].religion = Some("Home".into());
    game.players[0]
        .religion_beliefs
        .push(crate::name!("mosque"));
    game.players[0].civics.insert(crate::name!("theology"));
    let c = game.cities.get_mut(&city).unwrap();
    c.buildings.push(crate::name!("temple"));
    c.pressure.insert("Home".into(), 1_000.0);
    (game, city)
}

#[cfg(any())]
fn a_pagoda_pays_influence_in_the_league_and_favor_elsewhere() {
    for base in RULES {
        let (mut game, city) = temple(base);
        game.players[0].government = Some("chiefdom".into());
        let mut without = game.clone();
        without.process_influence(0);
        let pagoda = crate::name!("pagoda");
        game.cities.get_mut(&city).unwrap().buildings.push(pagoda);
        for active in [true, false] {
            let mut check = game.clone();
            if !active {
                check
                    .cities
                    .get_mut(&city)
                    .unwrap()
                    .pillaged_buildings
                    .insert(pagoda);
            }
            check.process_influence(0);
            assert_eq!(
                check.players[0].influence - without.players[0].influence,
                if active && base.uses_bbg() { 1.0 } else { 0.0 }
            );
            assert_eq!(
                check.favor_per_turn(0) - without.favor_per_turn(0),
                if active && !base.uses_bbg() { 1.0 } else { 0.0 }
            );
        }
    }
}

#[cfg(any())]
fn dar_e_mehr_gives_flat_culture_and_faith_in_the_league() {
    for base in RULES {
        let (mut game, city) = temple(base);
        game.world_era = 2;
        let mut with = game.clone();
        assert!(with.complete_item(
            0,
            city,
            &Item::Building {
                building: crate::name!("dar_e_mehr")
            }
        ));
        for (era, stock_faith) in [(2, 3.0), (5, 6.0)] {
            game.world_era = era;
            with.world_era = era;
            let before = game.city_yields_uncached(city);
            let after = with.city_yields_uncached(city);
            assert_eq!(
                after.faith - before.faith,
                if base.uses_bbg() { 3.0 } else { stock_faith }
            );
            assert_eq!(
                after.culture - before.culture,
                if base.uses_bbg() { 3.0 } else { 0.0 }
            );
        }
    }
}

#[cfg(any())]
fn a_mosque_grants_one_preacher_and_local_charges() {
    for base in RULES {
        let (mut game, city) = temple(base);
        let league = base.uses_bbg();
        let mosque = crate::name!("mosque");
        game.apply(
            0,
            &Action::BuyBuilding {
                city,
                building: mosque,
                currency: "faith".into(),
            },
        )
        .unwrap();
        // A stale duplicate in the production queue must not repeat the grant.
        game.complete_item(0, city, &Item::Building { building: mosque });
        let preachers: Vec<_> = game
            .units
            .values()
            .filter(|u| u.kind == "missionary")
            .collect();
        assert_eq!(preachers.len(), usize::from(league));
        if league {
            assert_eq!(preachers[0].religion.as_deref(), Some("Home"));
            assert_eq!(preachers[0].charges, 5);
        }
        let price = if league { 80.0 } else { 70.0 };
        assert_eq!(
            game.unit_purchase_cost(0, city, "missionary", "faith"),
            Some(price)
        );
        let faith = game.players[0].faith;
        game.apply(
            0,
            &Action::Buy {
                city,
                unit: crate::name!("missionary"),
                formation: 0,
                currency: "faith".into(),
            },
        )
        .unwrap();
        assert_eq!(game.players[0].faith, faith - price);
        let expected = if league { 5 } else { 4 };
        let paid = game.units.values().filter(|u| u.kind == "missionary");
        assert_eq!(
            paid.filter(|u| u.charges == expected).count(),
            1 + usize::from(league)
        );
        let home = game.cities[&city].pos;
        for unit in ["apostle", "inquisitor", "guru"] {
            let id = game.spawn_test_unit(unit, 0, home);
            let charges = if unit == "guru" { 3 } else { expected };
            assert_eq!(game.units[&id].charges, charges, "{base:?} {unit}");
        }
    }
}

#[cfg(any())]
fn a_preacher_of_no_religion_is_offered_no_order_of_faith() {
    for base in [BaseRuleset::Bbg, BaseRuleset::CplPractice] {
        let (mut game, city) = temple(base);
        // The city lost its religion while the Mosque was being built.
        let founder = game.players[0].religion.take();
        let beliefs = std::mem::take(&mut game.players[0].religion_beliefs);
        game.cities.get_mut(&city).unwrap().pressure.clear();
        let mosque = crate::name!("mosque");
        assert!(game.complete_item(0, city, &Item::Building { building: mosque }));
        let missionary = game
            .player_unit_ids(0)
            .into_iter()
            .find(|id| game.units[id].kind == "missionary")
            .unwrap();
        let home = game.cities[&city].pos;
        let apostle = game.spawn_test_unit("apostle", 0, home);
        let offered = |game: &Game| {
            let acts = game.legal_actions(0);
            [
                acts.contains(&Action::Spread { unit: missionary }),
                acts.contains(&Action::Spread { unit: apostle }),
                acts.contains(&Action::LaunchInquisition { unit: apostle }),
                acts.iter()
                    .any(|act| matches!(act, Action::EvangelizeBelief { .. })),
            ]
        };
        assert_eq!(game.units[&missionary].religion, None);
        assert_eq!(game.units[&apostle].religion, None);
        assert_eq!(offered(&game), [false; 4], "{base:?}");
        for refused in [
            Action::LaunchInquisition { unit: apostle },
            Action::EvangelizeBelief {
                unit: apostle,
                belief: crate::name!("pagoda"),
            },
        ] {
            assert!(game.apply(0, &refused).is_err(), "{base:?} {refused:?}");
        }
        // With the religion of their founder both have all of them.
        for id in [missionary, apostle] {
            game.units.get_mut(&id).unwrap().religion = founder.clone();
        }
        game.players[0].religion = founder;
        game.players[0].religion_beliefs = beliefs;
        assert_eq!(offered(&game), [true; 4], "{base:?}");
    }
}

#[cfg(any())]
fn meenakshi_grants_apostles_on_crowded_ground_and_faith_on_woods_and_rainforest() {
    for base in RULES {
        let (mut game, city) = temple(base);
        let center = game.cities[&city].pos;
        let wonder = crate::name!("meenakshi_temple");
        let plot = game.nbrs(center)[0];
        let c = game.cities.get_mut(&city).unwrap();
        c.buildings.push(crate::name!("mosque"));
        c.pressure.insert("Adopted".into(), 10_000.0);
        let c = game.map.tiles.get_mut(&plot).unwrap();
        c.terrain = crate::name!("grassland");
        c.owner_city = Some(city);
        c.resource = None;
        c.feature = Some(crate::name!("forest"));
        c.improvement = None;
        let before = game.workable_tile_yields(plot).faith;
        let spec = game.rules.wonders[wonder].clone();
        let pos = game.nbrs(center)[1];
        game.cities
            .get_mut(&city)
            .unwrap()
            .wonders
            .insert(wonder, pos);
        game.apply_wonder_completion_effects(0, city, "meenakshi_temple", pos, &spec);
        let league = base.uses_bbg();
        let granted: Vec<_> = game
            .units
            .values()
            .filter(|u| u.kind == "guru" || u.kind == "apostle")
            .collect();
        assert_eq!(granted.len(), 2);
        assert_ne!(granted[0].pos, granted[1].pos);
        for unit in granted {
            assert_eq!(unit.kind, if league { "apostle" } else { "guru" });
            assert_eq!(unit.religion.as_deref(), Some("Adopted"));
            assert_eq!(unit.charges, if league { 5 } else { 3 });
        }
        let price = if league { 230.0 } else { 200.0 };
        assert_eq!(
            game.unit_purchase_cost(0, city, "apostle", "faith"),
            Some(price)
        );
        for feature in ["forest", "jungle", "marsh"] {
            game.map.tiles.get_mut(&plot).unwrap().feature = Some(Name::new(feature));
            let bonus = if league && feature != "marsh" {
                1.0
            } else {
                0.0
            };
            assert_eq!(
                game.workable_tile_yields(plot).faith,
                before + bonus,
                "{feature}"
            );
        }
    }
}

#[cfg(any())]
fn hagia_sophia_pays_for_active_shrines_instead_of_empire_charges() {
    for base in RULES {
        let (mut game, city) = temple(base);
        let home = game.cities[&city].pos;
        let far = game
            .map
            .tiles
            .values()
            .find(|tile| {
                game.rules.is_passable(*tile)
                    && !game.rules.is_water(*tile)
                    && game
                        .cities
                        .values()
                        .all(|city| game.wdist(city.pos, tile.pos) >= 4)
            })
            .unwrap()
            .pos;
        let other = game.found_city_for(0, far, None);
        let site = game.nbrs(far)[0];
        let before = game.city_yields(city).science;
        let mut with = game.clone();
        with.cities
            .get_mut(&other)
            .unwrap()
            .wonders
            .insert(crate::name!("hagia_sophia"), site);
        let change = if base.uses_bbg() { 2.0 } else { 0.0 };
        assert_eq!(with.city_yields(city).science, before + change);
        let id = with.spawn_test_unit("apostle", 0, home);
        assert_eq!(with.units[&id].charges, if base.uses_bbg() { 3 } else { 4 });
        for board in [&mut game, &mut with] {
            board
                .cities
                .get_mut(&city)
                .unwrap()
                .pillaged_buildings
                .insert(crate::name!("shrine"));
        }
        assert_eq!(
            with.city_yields(city).science,
            game.city_yields(city).science
        );
    }
}
