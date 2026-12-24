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

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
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

#[test]
fn a_pa_heals_the_maori_unit_that_acted() {
    let (mut game, center, ring) = controlled_game(512_006);
    for pos in [center, ring[2]] {
        game.map.tiles.get_mut(&pos).unwrap().hills = true;
    }
    game.map.tiles.get_mut(&center).unwrap().improvement = Some(crate::name!("maori_pa"));
    for (civ, healed) in [("Rome", 50), ("Maori", 60)] {
        game.players[0].civ = civ.to_string();
        let unit = game.spawn_unit("warrior", 0, center);
        let state = game.units.get_mut(&unit).unwrap();
        state.hp = 50;
        state.acted = true;
        game.begin_turn(0);
        assert_eq!(game.units[&unit].hp, healed, "{civ}");
        game.remove_unit(unit);
    }
}

#[test]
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

#[test]
fn a_barbary_corsair_raids_without_spending_movement() {
    for (kind, spent) in [("privateer", 3.0), ("barbary_corsair", 0.0)] {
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
        assert_eq!(before - left, spent, "{kind}");
        assert!(game.map.tiles[&target].pillaged);
    }
}

#[test]
fn a_janissary_takes_a_citizen_of_a_city_its_owner_founded() {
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
    game.cities.get_mut(&city).unwrap().pop = 1;
    assert!(!game.can_produce(0, city, &item), "PrereqPopulation is 2");
    game.cities.get_mut(&city).unwrap().pop = 2;
    assert!(game.can_produce(0, city, &item));
    assert!(game.complete_item(0, city, &item));
    assert_eq!(game.cities[&city].pop, 2, "a city of two keeps both");
    game.cities.get_mut(&city).unwrap().pop = 4;
    assert!(game.can_produce(0, city, &item));
    assert!(game.complete_item(0, city, &item));
    assert_eq!(game.cities[&city].pop, 3);

    game.cities.get_mut(&city).unwrap().original_owner = 1;
    assert!(game.complete_item(0, city, &item));
    assert_eq!(
        game.cities[&city].pop, 3,
        "a captured city gives it for free"
    );
    let musketman = Item::Unit {
        unit: crate::name!("musketman"),
    };
    game.cities.get_mut(&city).unwrap().original_owner = 0;
    assert!(game.complete_item(0, city, &musketman));
    assert_eq!(game.cities[&city].pop, 3);
}

#[test]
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

#[test]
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
    assert_eq!(share(&game, "knight", false), 0.15, "not our faith");
    game.players[0].religion = Some("ours".to_string());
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

#[test]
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

#[test]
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

#[test]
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
