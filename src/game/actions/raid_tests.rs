//! What a Coastal Raid meets, who may be linked, merged or disbanded, who repairs, and
//! where a nuclear device may go off: the tests of the shipped game's own functions.

use super::*;
use crate::game::combat_scenarios::controlled_game;

/// Our ship at sea beside a Farm of an enemy's city. Returns the ship, the city and
/// the Farm.
fn a_ship_off_a_farm(kind: &str) -> (Game, u32, u32, Pos) {
    let (mut game, center, ring) = controlled_game(41_010);
    let city = game.found_city_for(1, center, None);
    let farm = *game
        .nbrs(ring[0])
        .iter()
        .find(|pos| ring.contains(pos))
        .unwrap();
    let sea = game.map.tiles.get_mut(&ring[0]).unwrap();
    sea.terrain = crate::name!("coast");
    let land = game.map.tiles.get_mut(&farm).unwrap();
    land.improvement = Some(crate::name!("farm"));
    land.owner_city = Some(city);
    let ship = game.spawn_test_unit(kind, 0, ring[0]);
    (game, ship, city, farm)
}

fn raid(game: &mut Game, unit: u32, target: Pos) -> Result<(), String> {
    game.apply(0, &Action::CoastalRaid { unit, target })
}

#[test]
fn only_a_barbary_corsair_sails_on_after_a_raid() {
    let (mut game, ship, ..) = a_ship_off_a_farm("privateer");
    let farm = game.coastal_raid_targets(0, &game.units[&ship])[0];
    raid(&mut game, ship, farm).unwrap();
    assert_eq!(game.units[&ship].moves_left, 0.0);

    let (mut game, ship, _, farm) = a_ship_off_a_farm("barbary_corsair");
    game.units.get_mut(&ship).unwrap().moves_left = 1.0;
    raid(&mut game, ship, farm).unwrap();
    assert_eq!(game.units[&ship].moves_left, 1.0);
    assert!(
        raid(&mut game, ship, farm).is_err(),
        "nothing is left there"
    );
    // It needs no Movement at all.
    game.units.get_mut(&ship).unwrap().moves_left = 0.0;
    game.map.tiles.get_mut(&farm).unwrap().pillaged = false;
    let again = Action::CoastalRaid {
        unit: ship,
        target: farm,
    };
    assert!(game.legal_actions(0).contains(&again));
    game.apply(0, &again).unwrap();
}

#[test]
fn a_raid_needs_the_movement_and_a_ship_at_sea() {
    let (mut game, ship, _, farm) = a_ship_off_a_farm("privateer");
    game.units.get_mut(&ship).unwrap().moves_left = 2.0;
    assert!(raid(&mut game, ship, farm).is_err());
    game.units.get_mut(&ship).unwrap().moves_left = 3.0;
    let berth = game.units[&ship].pos;
    game.map.tiles.get_mut(&berth).unwrap().terrain = crate::name!("plains");
    assert!(raid(&mut game, ship, farm).is_err(), "in port");
    game.map.tiles.get_mut(&berth).unwrap().terrain = crate::name!("coast");
    raid(&mut game, ship, farm).unwrap();
}

#[test]
fn a_raid_takes_a_builder_aboard_and_leaves_the_farm() {
    let (mut game, ship, _, farm) = a_ship_off_a_farm("privateer");
    let builder = game.spawn_test_unit("builder", 1, farm);
    raid(&mut game, ship, farm).unwrap();
    let taken = &game.units[&builder];
    assert_eq!((taken.owner, taken.moves_left), (0, 0.0));
    assert_eq!(taken.pos, game.units[&ship].pos);
    assert!(!game.map.tiles[&farm].pillaged);
    assert_eq!(game.units[&ship].moves_left, 0.0);
    // With the Farm already burnt there is still somebody to take.
    let (mut game, ship, _, farm) = a_ship_off_a_farm("privateer");
    game.map.tiles.get_mut(&farm).unwrap().pillaged = true;
    assert!(raid(&mut game, ship, farm).is_err());
    let settler = game.spawn_test_unit("settler", 1, farm);
    raid(&mut game, ship, farm).unwrap();
    assert_eq!(game.units[&settler].owner, 0);
}

#[test]
fn a_raid_destroys_a_ram_and_lets_an_apostle_be() {
    let (mut game, ship, _, farm) = a_ship_off_a_farm("privateer");
    let ram = game.spawn_test_unit("battering_ram", 1, farm);
    raid(&mut game, ship, farm).unwrap();
    assert!(!game.units.contains_key(&ram));
    assert!(!game.map.tiles[&farm].pillaged);

    let (mut game, ship, _, farm) = a_ship_off_a_farm("privateer");
    let apostle = game.spawn_test_unit("apostle", 1, farm);
    raid(&mut game, ship, farm).unwrap();
    assert_eq!(game.units[&apostle].owner, 1);
    assert!(!game.map.tiles[&farm].pillaged, "the Apostle was met first");
    // And it is no reason for a raid of its own.
    game.begin_turn(0);
    game.map.tiles.get_mut(&farm).unwrap().improvement = None;
    assert!(raid(&mut game, ship, farm).is_err());
}

#[test]
fn soldiers_and_neutrals_keep_a_raid_off() {
    let (mut game, ship, _, farm) = a_ship_off_a_farm("privateer");
    let guard = game.spawn_test_unit("warrior", 1, farm);
    assert!(raid(&mut game, ship, farm).is_err());
    game.remove_unit(guard);
    let own = game.spawn_test_unit("builder", 0, farm);
    assert!(raid(&mut game, ship, farm).is_err());
    game.remove_unit(own);
    game.at_war.clear();
    assert!(raid(&mut game, ship, farm).is_err());
}

#[test]
fn a_raid_claims_a_village_and_plunders_nobodys_land() {
    let (mut game, ship, city, farm) = a_ship_off_a_farm("privateer");
    game.cities
        .get_mut(&city)
        .unwrap()
        .owned_tiles
        .retain(|pos| *pos != farm);
    let land = game.map.tiles.get_mut(&farm).unwrap();
    land.owner_city = None;
    land.improvement = Some(crate::name!("goody_hut"));
    raid(&mut game, ship, farm).unwrap();
    assert_eq!(game.map.tiles[&farm].improvement, None);
    assert_eq!(game.players[0].counters["goody_huts_claimed"], 1);

    for (builder, allowed) in [(Some(0), false), (Some(1), true), (None, true)] {
        game.begin_turn(0);
        let land = game.map.tiles.get_mut(&farm).unwrap();
        land.improvement = Some(crate::name!("farm"));
        land.improvement_owner = builder;
        land.pillaged = false;
        let went = raid(&mut game, ship, farm).is_ok();
        assert_eq!(went, allowed, "built by {builder:?}");
        assert_eq!(game.map.tiles[&farm].pillaged, allowed);
    }
}

#[test]
fn a_captured_builder_has_no_movement_left() {
    let (mut game, center, ring) = controlled_game(41_011);
    game.found_city_for(1, center, None);
    let horse = game.spawn_test_unit("horseman", 0, ring[0]);
    let on = *game
        .nbrs(ring[0])
        .iter()
        .find(|pos| ring.contains(pos))
        .unwrap();
    let builder = game.spawn_test_unit("builder", 1, on);
    let step = Action::Move {
        unit: horse,
        to: on,
    };
    game.apply(0, &step).unwrap();
    let taken = &game.units[&builder];
    assert_eq!((taken.owner, taken.moves_left), (0, 0.0));
    game.begin_turn(0);
    assert!(game.units[&builder].moves_left > 0.0);
}

#[test]
fn a_formation_takes_no_religious_unit_and_no_trader() {
    let (mut game, center, _) = controlled_game(41_012);
    game.found_city_for(0, center, None);
    let guard = game.spawn_test_unit("warrior", 0, center);
    for (kind, joins) in [
        ("missionary", false),
        ("apostle", false),
        ("inquisitor", false),
        ("guru", false),
        ("trader", false),
        ("settler", true),
        ("great_general", true),
        ("battering_ram", true),
    ] {
        let other = game.spawn_test_unit(kind, 0, center);
        let link = Action::LinkUnits {
            unit: guard,
            with: other,
        };
        assert_eq!(game.clone().apply(0, &link).is_ok(), joins, "{kind}");
        game.remove_unit(other);
    }
}

#[test]
fn only_the_unit_that_forms_a_corps_needs_movement() {
    let (mut game, center, ring) = controlled_game(41_013);
    game.players[0].civics.insert(crate::name!("nationalism"));
    let first = game.spawn_test_unit("warrior", 0, center);
    let second = game.spawn_test_unit("warrior", 0, ring[0]);
    let order = |unit, with| Action::CombineUnits { unit, with };
    // The older unit has none, so the younger gives the order, and the menu says so.
    game.units.get_mut(&first).unwrap().moves_left = 0.0;
    let offers = game.legal_actions_within(0, ActionFamilies::FORMATIONS);
    assert!(offers.contains(&order(second, first)));
    assert!(!offers.contains(&order(first, second)));
    assert!(game.clone().apply(0, &order(first, second)).is_err());
    game.apply(0, &order(second, first)).unwrap();
    assert_eq!(game.units[&second].formation, 1);
}

#[test]
fn a_levied_unit_is_not_ours_to_disband() {
    let (mut game, center, _) = controlled_game(41_014);
    let unit = game.spawn_test_unit("warrior", 0, center);
    game.spawn_test_unit("scout", 0, center);
    game.units.get_mut(&unit).unwrap().levied_from = Some(1);
    assert!(!game.unit_can_be_disbanded(unit));
    game.units.get_mut(&unit).unwrap().levied_from = None;
    assert!(game.unit_can_be_disbanded(unit));
}

/// A Missile Silo of ours, an enemy's city 5 tiles off, and a third civilization.
#[test]
fn a_device_spares_its_launcher_and_the_land_of_the_peaceful() {
    let (mut game, from, _) = controlled_game(41_015);
    let mut third = game.players[1].clone();
    third.id = 2;
    game.players.push(third);
    let home = game.found_city_for(0, from, None);
    game.install_test_silo(home);
    let devices = "project_effect:nuclear_devices".to_string();
    game.players[0].counters.insert(devices, 9);
    let at = |game: &Game, away: i32| {
        let mut ring = game.wdisk(from, away);
        ring.retain(|pos| game.wdist(from, *pos) == away);
        ring[0]
    };
    let strike = |target| Action::WmdStrike {
        city: home,
        target,
        thermonuclear: false,
    };
    // The blast of a Nuclear Device reaches one tile; what is beside the Silo is too near.
    for (away, goes) in [(1, false), (3, true)] {
        let target = at(&game, away);
        game.players[0].explored.insert(target);
        let went = game.clone().apply(0, &strike(target));
        assert_eq!(went.is_ok(), goes, "{away} tiles off: {went:?}");
    }
    // Empty land of a civilization at peace with us, at the edge of the blast.
    let target = at(&game, 5);
    let edge = *game
        .nbrs(target)
        .iter()
        .find(|pos| game.wdist(from, **pos) == 6)
        .unwrap();
    let theirs = game.found_city_for(1, edge, None);
    game.cities.get_mut(&theirs).unwrap().owner = 2;
    game.players[0].explored.insert(target);
    let refused = game.clone().apply(0, &strike(target)).unwrap_err();
    assert!(refused.contains("at peace"), "{refused}");
    game.at_war.insert(pair(0, 2));
    game.apply(0, &strike(target)).unwrap();
}

#[test]
fn whatever_has_a_build_charge_repairs_and_keeps_it() {
    for (kind, charges, repairs) in [
        ("builder", 1, true),
        ("legion", 1, true),
        ("legion", 0, false),
        ("military_engineer", 2, true),
        ("warrior", 0, false),
    ] {
        // Nobody's land will do.
        let (mut game, center, _) = controlled_game(41_016);
        let tile = game.map.tiles.get_mut(&center).unwrap();
        tile.improvement = Some(crate::name!("farm"));
        tile.pillaged = true;
        let unit = game.spawn_test_unit(kind, 0, center);
        game.units.get_mut(&unit).unwrap().charges = charges;
        let order = Action::RepairImprovement { unit };
        assert_eq!(game.legal_actions(0).contains(&order), repairs, "{kind}");
        assert_eq!(game.apply(0, &order).is_ok(), repairs, "{kind}");
        assert_eq!(game.map.tiles[&center].pillaged, !repairs);
        assert_eq!(game.units[&unit].charges, charges);
    }
}

/// `bd6c74` asks for a build charge, `bccd04` and `bd3dc4` for a civilian as well.
#[test]
fn whatever_has_a_build_charge_clears_woods_and_a_builder_alone_harvests() {
    for (kind, clears, harvests, stays) in [
        ("builder", true, true, false),
        ("military_engineer", true, false, false),
        ("legion", true, false, true),
        ("swordsman", false, false, true),
    ] {
        let (mut game, center, ring) = controlled_game(41_017);
        let city = game.found_city_for(0, center, None);
        for tech in ["mining", "pottery", "irrigation"] {
            game.players[0].techs.insert(Name::new(tech));
        }
        let (woods, field) = (ring[0], ring[1]);
        let tile = game.map.tiles.get_mut(&woods).unwrap();
        (tile.feature, tile.owner_city) = (Some(crate::name!("forest")), Some(city));
        let tile = game.map.tiles.get_mut(&field).unwrap();
        (tile.resource, tile.owner_city) = (Some(crate::name!("wheat")), Some(city));
        for (at, operation, may) in [
            (field, "harvest_resource", harvests),
            (woods, "chop_woods", clears),
        ] {
            let mut game = game.clone();
            let unit = game.spawn_test_unit(kind, 0, at);
            let charges = i32::from(kind != "swordsman");
            game.units.get_mut(&unit).unwrap().charges = charges;
            let order = Action::Improve {
                unit,
                improvement: Name::new(operation),
            };
            let offered = game.legal_actions(0).contains(&order);
            assert_eq!(offered, may, "{kind}: {operation}");
            assert_eq!(game.apply(0, &order).is_ok(), may, "{kind}: {operation}");
            assert_eq!(game.units.contains_key(&unit), stays || !may, "{kind}");
        }
    }
}

/// `bd3ad0` and `bd8ed8`: whose road a soldier wrecks, and who mends it.
#[test]
fn a_soldier_pillages_an_enemy_s_road_and_a_build_charge_repairs_it() {
    let (mut game, center, ring) = controlled_game(41_018);
    let rival = game.found_city_for(1, center, None);
    let ours = game.found_city_for(0, ring[3], None);
    let (theirs, home, wild) = (ring[0], ring[2], ring[4]);
    for (pos, owner) in [(theirs, Some(rival)), (home, Some(ours)), (wild, None)] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        (tile.owner_city, tile.road) = (owner, 2);
    }
    let pillaged = |game: &Game, at: Pos| {
        let mut game = game.clone();
        let unit = game.spawn_test_unit("warrior", 0, at);
        let order = Action::PillageRoad { unit };
        assert_eq!(
            game.legal_actions(0).contains(&order),
            game.clone().apply(0, &order).is_ok()
        );
        let gold = game.players[0].gold;
        game.apply(0, &order).ok()?;
        assert_eq!(game.units[&unit].moves_left, 0.0);
        assert_eq!(game.players[0].gold, gold);
        let tile = &game.map.tiles[&at];
        assert_eq!((tile.road, tile.pillaged_road), (0, 2));
        assert!(!game.legal_actions(0).contains(&order));
        Some(game)
    };
    game.at_war.clear();
    assert!(pillaged(&game, theirs).is_none(), "there is peace");
    assert!(pillaged(&game, wild).is_some());
    game.at_war.insert(pair(0, 1));
    assert!(pillaged(&game, home).is_none(), "the road is our own");
    let wrecked = pillaged(&game, theirs).unwrap();
    // Anybody with a build charge mends it, there too, and keeps the charge.
    for (kind, mends) in [("builder", true), ("legion", true), ("swordsman", false)] {
        let mut game = wrecked.clone();
        game.remove_unit(game.unit_ids_at(theirs)[0]);
        let unit = game.spawn_test_unit(kind, 0, theirs);
        game.units.get_mut(&unit).unwrap().charges = 1;
        let order = Action::RepairRoad { unit };
        assert_eq!(game.legal_actions(0).contains(&order), mends, "{kind}");
        assert_eq!(game.apply(0, &order).is_ok(), mends, "{kind}");
        let road = if mends { 2 } else { 0 };
        assert_eq!(game.map.tiles[&theirs].road, road, "{kind}");
        assert_eq!(game.units[&unit].charges, 1, "{kind}");
    }
}

/// `fc05d8` and `bd7f70`.
#[test]
fn a_builder_removes_an_improvement_and_keeps_its_charge() {
    let (mut game, center, ring) = controlled_game(41_019);
    let city = game.found_city_for(0, center, None);
    let tile = game.map.tiles.get_mut(&ring[0]).unwrap();
    (tile.improvement, tile.owner_city) = (Some(crate::name!("farm")), Some(city));
    let builder = game.spawn_test_unit("builder", 0, ring[0]);
    let charges = game.units[&builder].charges;
    let order = Action::RemoveImprovement { unit: builder };
    let offered = |game: &Game| game.legal_actions(0).contains(&order);
    assert!(offered(&game));
    let mut flooded = game.clone();
    flooded.map.tiles.get_mut(&ring[0]).unwrap().flooded = true;
    assert!(!offered(&flooded));
    let mut feitoria = game.clone();
    let tile = feitoria.map.tiles.get_mut(&ring[0]).unwrap();
    tile.improvement = Some(crate::name!("feitoria"));
    assert!(!offered(&feitoria));
    game.apply(0, &order).unwrap();
    assert_eq!(game.map.tiles[&ring[0]].improvement, None);
    assert_eq!(game.units[&builder].charges, charges);
    assert_eq!(game.units[&builder].moves_left, 0.0);
}
