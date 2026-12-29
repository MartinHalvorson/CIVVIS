//! Combat rules that follow one shipped row each (docs/FIDELITY.md, "Combat
//! rules taken from their own rows").

use super::combat_scenarios::controlled_game;
use super::*;

fn promote(game: &mut Game, uid: u32, promotion: &str) {
    let unit = game.units.get_mut(&uid).unwrap();
    unit.promotions.insert(Name::new(promotion));
}

/// What `promotion` adds to `uid` against `opponent`.
fn promotion_is_worth(
    game: &mut Game,
    uid: u32,
    holder: u32,
    promotion: &str,
    opponent: u32,
    attacking: bool,
) -> f64 {
    let against = game.units[&opponent].clone();
    let before = game.matchup_bonus(uid, &against, attacking);
    promote(game, holder, promotion);
    let after = game.matchup_bonus(uid, &against, attacking);
    let unit = game.units.get_mut(&holder).unwrap();
    unit.promotions.remove(&Name::new(promotion));
    after - before
}

#[cfg(any())]
fn battlecry_also_counts_against_anti_cavalry() {
    let (mut game, center, ring) = controlled_game(512_001);
    let warrior = game.spawn_unit("warrior", 0, center);
    for (kind, worth) in [
        ("warrior", 7.0),
        ("archer", 7.0),
        ("spearman", 7.0),
        ("horseman", 0.0),
        ("catapult", 0.0),
    ] {
        let foe = game.spawn_unit(kind, 1, ring[0]);
        let gained = promotion_is_worth(&mut game, warrior, warrior, "battlecry", foe, true);
        assert_eq!(gained, worth, "{kind}");
        game.remove_unit(foe);
    }
}

#[cfg(any())]
fn hold_the_line_covers_an_ally_from_ranged_cavalry_too() {
    let (mut game, center, ring) = controlled_game(512_002);
    let archer = game.spawn_unit("archer", 0, center);
    let pikeman = game.spawn_unit("pikeman", 0, ring[1]);
    for (kind, worth) in [
        ("horseman", 10.0),
        ("knight", 10.0),
        ("keshig", 10.0),
        ("war_cart", 0.0),
        ("crossbowman", 0.0),
    ] {
        let foe = game.spawn_unit(kind, 1, ring[0]);
        let gained = promotion_is_worth(&mut game, archer, pikeman, "hold_the_line", foe, false);
        assert_eq!(gained, worth, "{kind}");
        game.remove_unit(foe);
    }
}

#[cfg(any())]
fn air_promotions_against_anti_air_hold_when_the_aircraft_attacks() {
    let (mut game, center, ring) = controlled_game(512_003);
    let fighter = game.spawn_unit("fighter", 0, center);
    for (kind, worth) in [
        ("anti_air_gun", 7.0),
        ("destroyer", 7.0),
        ("warrior", 0.0),
        ("giant_death_robot", 0.0),
    ] {
        let foe = game.spawn_unit(kind, 1, ring[0]);
        let against = game.units[&foe].clone();
        let plain = game.air_strike_unit_bonus(&game.units[&fighter], &against);
        promote(&mut game, fighter, "cockpit_armor");
        let armored = game.air_strike_unit_bonus(&game.units[&fighter], &against);
        assert_eq!(armored - plain, worth, "{kind}");
        let unit = game.units.get_mut(&fighter).unwrap();
        unit.promotions.clear();
        game.remove_unit(foe);
    }
}

#[cfg(any())]
fn an_allys_land_heals_like_our_own() {
    let (mut game, center, _) = controlled_game(512_004);
    game.at_war.clear();
    let city = game.found_city_for(1, center, None);
    let land = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|pos| **pos != center)
        .unwrap();
    assert_eq!(
        game.healing_location(0, land),
        HealingLocation::EnemyTerritory
    );
    let alliance = AllianceState {
        kind: "military".to_string(),
        points: 0.0,
        level: 1,
        ends: game.turn + 30,
    };
    game.players[0].alliances.insert(1, alliance.clone());
    game.players[1].alliances.insert(0, alliance);
    assert_eq!(
        game.healing_location(0, land),
        HealingLocation::FriendlyTerritory
    );
    game.map.tiles.get_mut(&land).unwrap().terrain = crate::name!("coast");
    let galley = game.spawn_unit("galley", 0, land);
    game.units.get_mut(&galley).unwrap().hp = 50;
    assert_eq!(game.unit_heal_rate(galley), 20);
}

#[cfg(any())]
fn norwegian_melee_ships_heal_in_neutral_waters() {
    let (mut game, center, _) = controlled_game(512_005);
    game.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("coast");
    for (civ, kind, rate) in [
        ("Rome", "galley", 0),
        ("Norway", "galley", 10),
        ("Norway", "quadrireme", 0),
    ] {
        game.players[0].civ = civ.to_string();
        let ship = game.spawn_unit(kind, 0, center);
        game.units.get_mut(&ship).unwrap().hp = 50;
        assert_eq!(game.unit_heal_rate(ship), rate, "{civ} {kind}");
        game.remove_unit(ship);
    }
}

#[cfg(any())]
fn an_air_strike_earns_experience_and_the_rewards_of_a_kill() {
    let (mut game, center, ring) = controlled_game(512_007);
    game.players[0].civ = "Scythia".to_string();
    game.found_city_for(0, center, None);
    let far = *game
        .map
        .tiles
        .keys()
        .find(|pos| game.wdist(**pos, center) == 5)
        .unwrap();
    let city = game.found_city_for(1, far, None);
    let lookout = game.nbrs(far)[0];
    game.spawn_unit("scout", 0, lookout);
    let bomber = game.spawn_unit("bomber", 0, center);
    game.units.get_mut(&bomber).unwrap().hp = 50;
    let strike = |game: &mut Game, unit: u32, target: Pos| {
        game.apply(0, &Action::AirStrike { unit, target }).unwrap();
    };
    strike(&mut game, bomber, far);
    assert!(game.cities[&city].hp > 0);
    assert_eq!(game.units[&bomber].xp, 3);

    let fighter = game.spawn_unit("fighter", 0, center);
    let prey = game.spawn_unit("warrior", 1, ring[0]);
    game.units.get_mut(&prey).unwrap().hp = 1;
    game.units.get_mut(&fighter).unwrap().hp = 50;
    strike(&mut game, fighter, ring[0]);
    assert!(!game.units.contains_key(&prey));
    assert_eq!(game.units[&fighter].hp, 80, "Killer of Cyrus");
}

#[cfg(any())]
fn a_barbary_corsair_raids_without_spending_movement() {
    for (kind, sails_on) in [("privateer", false), ("barbary_corsair", true)] {
        let (mut game, center, _) = controlled_game(512_008);
        let city = game.found_city_for(1, center, None);
        let target = *game.cities[&city]
            .owned_tiles
            .iter()
            .find(|pos| **pos != center)
            .unwrap();
        game.map.tiles.get_mut(&target).unwrap().improvement = Some(crate::name!("farm"));
        let origin = game
            .nbrs(target)
            .into_iter()
            .find(|pos| *pos != center)
            .unwrap();
        game.map.tiles.get_mut(&origin).unwrap().terrain = crate::name!("coast");
        let raider = game.spawn_test_unit(kind, 0, origin);
        let before = game.units[&raider].moves_left;
        let raid = Action::CoastalRaid {
            unit: raider,
            target,
        };
        game.apply(0, &raid).unwrap();
        let left = game.units[&raider].moves_left;
        assert_eq!(left, if sails_on { before } else { 0.0 }, "{kind}");
        assert!(game.map.tiles[&target].pillaged);
    }
}

#[cfg(any())]
fn a_city_of_one_trains_no_janissary() {
    // PrereqPopulation is 2.
    for (people, trains) in [(1, false), (2, true)] {
        let (mut game, center, _) = controlled_game(512_009);
        game.players[0].civ = "Ottomans".to_string();
        game.players[0].techs.insert(crate::name!("gunpowder"));
        game.players[0]
            .strategic_resources
            .insert(crate::name!("niter"), 50.0);
        let city = game.found_city_for(0, center, None);
        let item = Item::Unit {
            unit: crate::name!("janissary"),
        };
        game.cities.get_mut(&city).unwrap().pop = people;
        assert_eq!(game.can_produce(0, city, &item), trains);
        assert_eq!(game.producible_items(0, city).contains(&item), trains);
    }
}

#[cfg(any())]
fn the_garrison_promotion_holds_in_a_fort() {
    let (mut game, center, _) = controlled_game(512_010);
    let archer = game.spawn_unit("archer", 0, center);
    for (improvement, pillaged, worth) in [
        (None, false, 0.0),
        (Some("farm"), false, 0.0),
        (Some("fort"), false, 10.0),
        (Some("great_wall"), false, 10.0),
        (Some("fort"), true, 0.0),
    ] {
        let tile = game.map.tiles.get_mut(&center).unwrap();
        tile.improvement = improvement.map(Name::new);
        tile.pillaged = pillaged;
        let plain = game.unit_strength(&game.units[&archer], true);
        promote(&mut game, archer, "garrison");
        let covered = game.unit_strength(&game.units[&archer], true);
        game.units.get_mut(&archer).unwrap().promotions.clear();
        assert_eq!(covered - plain, worth, "{improvement:?} {pillaged}");
    }
}

#[cfg(any())]
fn an_encampment_wall_takes_what_a_city_wall_takes() {
    let (mut game, center, _) = controlled_game(512_011);
    let city = game.found_city_for(1, center, None);
    let rules = game.rules.clone();
    let share = |game: &Game, kind: &str, ram: bool| {
        game.melee_wall_damage(0, &rules.units[kind], city, ram)
    };
    assert_eq!(share(&game, "swordsman", false), 0.15);
    assert_eq!(share(&game, "swordsman", true), 1.0);
    game.players[0].civ = "Byzantium".to_string();
    // Basil founded no religion and the city follows none: the game takes the two
    // for the same.
    assert_eq!(share(&game, "knight", false), 1.0, "neither has a faith");
    game.players[0].religion = Some("ours".to_string());
    assert_eq!(share(&game, "knight", false), 0.15, "not our faith");
    game.cities.get_mut(&city).unwrap().pop = 1;
    game.cities
        .get_mut(&city)
        .unwrap()
        .pressure
        .insert("ours".to_string(), 1_000.0);
    assert_eq!(game.city_religion(&game.cities[&city]), Some("ours"));
    assert_eq!(share(&game, "knight", false), 1.0);
    assert_eq!(share(&game, "swordsman", false), 0.15);
}

#[cfg(any())]
fn a_polder_slows_whoever_enters_it() {
    let (mut game, center, _) = controlled_game(512_012);
    game.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("coast");
    let mut cost = |improvement: Option<Name>| {
        game.map.tiles.get_mut(&center).unwrap().improvement = improvement;
        let tables = game.movement_tables();
        tables.move_cost(&game.rules, &game.map.tiles[&center])
    };
    assert_eq!(cost(None), 1.0);
    assert_eq!(cost(Some(crate::name!("polder"))), 3.0);
}

#[cfg(any())]
fn an_oppidum_pays_no_plunder() {
    for (district, science) in [
        ("industrial_zone", true),
        ("hansa", true),
        ("oppidum", false),
    ] {
        let (mut game, center, _) = controlled_game(512_013);
        let warrior = game.spawn_unit("warrior", 0, center);
        let before = game.players[0].research_overflow;
        game.grant_pillage_reward(0, warrior, district, false, false);
        let gained = game.players[0].research_overflow - before;
        assert_eq!(gained > 0.0, science, "{district}: {gained}");
    }
}

#[cfg(any())]
fn a_legion_cleans_contamination_and_stays_a_legion() {
    let (mut game, center, _) = controlled_game(512_014);
    let legion = game.spawn_unit("legion", 0, center);
    game.units.get_mut(&legion).unwrap().charges = 1;
    game.map.tiles.get_mut(&center).unwrap().fallout_until = game.turn + 10;
    let clean = Action::ClearContamination { unit: legion };
    assert!(game.legal_actions(0).contains(&clean));
    game.apply(0, &clean).unwrap();
    assert_eq!(game.map.tiles[&center].fallout_until, 0);
    assert_eq!(game.units[&legion].charges, 0);
}

/// The two extra `PromotionClass` rows are attached to the Suzerain only.
/// Check both the UI estimate and the blow that lands on each kind of wall.
#[cfg(any())]
fn league_akkad_extends_wall_attacks_to_monks_and_nihangs() {
    use super::city_state_unique_tests::{add_city_state, make_suzerain};

    for (base_ruleset, league) in [
        (BaseRuleset::Civ6, false),
        (BaseRuleset::Bbg, true),
        (BaseRuleset::CplPractice, true),
    ] {
        let mut g = Game::new_with(GameOptions {
            base_ruleset,
            barbarians: false,
            ..GameOptions::new(2, 20, 14, 512_023, 40, 0)
        });
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            *tile = crate::world::Tile::new(tile.pos);
            tile.terrain = crate::name!("plains");
        }
        g.current = 0;
        g.at_war.insert(pair(0, 1));
        let akkad = add_city_state(&mut g, "Akkad");
        let center = (10, 6);
        let district = (11, 6);
        let cid = g.found_city_for(1, center, None);
        let fort = crate::name!("encampment");
        g.map.tiles.get_mut(&district).unwrap().district = Some(fort);
        let city = g.cities.get_mut(&cid).unwrap();
        city.districts.insert(fort, district);
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
        city.encampment_hp = 100;
        city.encampment_wall_hp = 100;
        let share = |g: &Game, kind: &str| g.melee_wall_damage(0, &g.rules.units[kind], cid, false);
        for kind in ["warrior", "spearman", "warrior_monk", "nihang"] {
            assert_eq!(share(&g, kind), 0.15);
        }
        make_suzerain(&mut g, 0, akkad);
        for kind in ["warrior", "spearman"] {
            assert_eq!(share(&g, kind), 1.0);
        }
        for kind in ["scout", "horseman", "archer"] {
            assert_eq!(share(&g, kind), 0.15);
        }
        for (kind, target, from) in [
            ("warrior_monk", center, (9, 6)),
            ("nihang", district, (12, 6)),
        ] {
            let mut blow = g.clone();
            let unit = blow.spawn_unit(kind, 0, from);
            blow.units.get_mut(&unit).unwrap().moves_left = 4.0;
            let forecast = blow.combat_forecast(0, unit, target, false).unwrap();
            let what = format!("{kind} {base_ruleset:?}");
            assert_eq!(forecast.defender_is_fort, target == district, "{what}");
            assert_eq!(
                forecast.walls_share,
                if league { 1.0 } else { 0.15 },
                "{what}"
            );
            assert!(!forecast.past_the_walls);
            let [low, _, high] = forecast.walls_lost(&g.rules.parameters);
            blow.apply(0, &Action::Attack { unit, target }).unwrap();
            let city = &blow.cities[&cid];
            let loss = 100
                - if target == district {
                    city.encampment_wall_hp
                } else {
                    city.wall_hp
                };
            assert!(
                (low..=high).contains(&loss) && loss > 0,
                "{what} took {loss}"
            );
        }
        make_suzerain(&mut g, 1, akkad);
        for kind in ["warrior", "spearman", "warrior_monk", "nihang"] {
            assert_eq!(share(&g, kind), 0.15);
        }
    }
}
