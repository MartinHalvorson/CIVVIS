//! `docs/FIDELITY.md`, "An air strike always lands".

use super::*;
use crate::game::combat_scenarios::controlled_game;

/// The tile beside `target` in the game's own order: 0 is north-east.
fn beside(game: &Game, target: Pos, at: usize) -> Pos {
    game.map.step(target, HEADINGS[at]).unwrap()
}

fn patrol(game: &mut Game, kind: &str, owner: usize, base: Pos, over: Pos) -> u32 {
    let fighter = game.spawn_test_unit(kind, owner, base);
    let unit = game.units.get_mut(&fighter).unwrap();
    unit.air_patrol = true;
    unit.air_patrol_pos = Some(over);
    fighter
}

fn far_from(game: &Game, target: Pos) -> Pos {
    let tiles = game.map.tiles.keys().copied();
    tiles
        .filter(|pos| (3..=6).contains(&game.wdist(target, *pos)))
        .min()
        .unwrap()
}

#[cfg(any())]
fn an_aircraft_that_is_shot_down_has_struck_all_the_same() {
    let (mut game, target, _) = controlled_game(31_501);
    let base = far_from(&game, target);
    let bomber = game.spawn_test_unit("bomber", 0, base);
    game.units.get_mut(&bomber).unwrap().hp = 5;
    let victim = game.spawn_test_unit("infantry", 1, target);
    let gun = game.spawn_test_unit("anti_air_gun", 1, beside(&game, target, 0));
    game.do_air_strike(0, bomber, target).unwrap();
    assert!(!game.units.contains_key(&bomber));
    assert!(game.units[&victim].hp < 100);
    assert_eq!(game.units[&gun].hp, 100, "nobody shoots at the gun");
    assert_eq!(game.players[1].counters.get("kills"), Some(&1));
    // It learns from what it lived through, as from any shot.
    assert!(game.units[&victim].xp > 0);
    assert_eq!(game.units[&gun].xp, 0);
}

#[cfg(any())]
fn a_patrol_and_an_aircraft_of_any_kind_trade_blows_and_the_strike_goes_on() {
    for kind in ["bomber", "fighter"] {
        let (mut game, target, _) = controlled_game(31_502);
        let base = far_from(&game, target);
        let aircraft = game.spawn_test_unit(kind, 0, base);
        let victim = game.spawn_test_unit("infantry", 1, target);
        let over = beside(&game, target, 2);
        let interceptor = patrol(&mut game, "biplane", 1, base, over);
        game.do_air_strike(0, aircraft, target).unwrap();
        assert!(game.units[&aircraft].hp < 100, "{kind}");
        assert!(game.units[&interceptor].hp < 100, "{kind}");
        assert!(game.units[&interceptor].xp > 0, "{kind}");
        assert!(game.units[&victim].hp < 100, "{kind}");
        assert_eq!(game.units[&aircraft].attacks_left, 0, "{kind}");
    }
}

#[cfg(any())]
fn a_ship_with_guns_fires_back_beside_another_gun() {
    let (mut game, target, _) = controlled_game(31_503);
    let (base, near) = (far_from(&game, target), beside(&game, target, 0));
    for pos in [target, near] {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    let bomber = game.spawn_test_unit("bomber", 0, base);
    let struck = game.spawn_test_unit("battleship", 1, target);
    let state = game.units[&bomber].clone();
    assert_eq!(
        game.air_defenders(&state, target, Some(struck)),
        (None, None)
    );
    assert_eq!(
        game.air_defenders(&state, target, None),
        (None, Some(struck))
    );
    let mut alone = game.clone();
    alone.do_air_strike(0, bomber, target).unwrap();
    let from_one = 100 - alone.units[&bomber].hp;
    assert!((10..=60).contains(&from_one), "{from_one}");

    let other = game.spawn_test_unit("destroyer", 1, near);
    assert_eq!(
        game.air_defenders(&state, target, Some(struck)),
        (None, Some(other))
    );
    let met = game.meet_air_defense(bomber, target, Some(struck));
    assert!(met.from_gun > 0);
    game.do_air_strike(0, bomber, target).unwrap();
    let from_both = 100 - game.units.get(&bomber).map_or(0, |unit| unit.hp);
    assert!(from_both > from_one + 10, "{from_both} against {from_one}");
}

#[cfg(any())]
fn the_strongest_as_it_stands_is_sent_and_a_tie_goes_by_the_order_of_tiles() {
    let (mut game, target, _) = controlled_game(31_504);
    let base = far_from(&game, target);
    let bomber = game.spawn_test_unit("bomber", 0, base);
    let state = game.units[&bomber].clone();
    let (east, west) = (beside(&game, target, 1), beside(&game, target, 4));
    let far = game.spawn_test_unit("anti_air_gun", 1, west);
    let near = game.spawn_test_unit("anti_air_gun", 1, east);
    assert_eq!(game.air_defenders(&state, target, None).1, Some(near));
    game.units.get_mut(&near).unwrap().hp = 80;
    assert_eq!(game.air_defenders(&state, target, None).1, Some(far));
    let under = game.spawn_test_unit("anti_air_gun", 1, target);
    assert_eq!(game.air_defenders(&state, target, None).1, Some(under));

    let first = patrol(&mut game, "fighter", 1, base, west);
    let second = patrol(&mut game, "fighter", 1, base, east);
    assert_eq!(game.air_defenders(&state, target, None).0, Some(second));
    game.units.get_mut(&second).unwrap().hp = 90;
    assert_eq!(game.air_defenders(&state, target, None).0, Some(first));
}

#[cfg(any())]
fn support_comes_from_beside_the_target_by_the_health_it_has_left() {
    let (mut game, target, _) = controlled_game(31_505);
    let base = far_from(&game, target);
    let under = game.spawn_test_unit("anti_air_gun", 1, target);
    assert_eq!(game.guns_beside(&game.units[&under], target), 0.0);
    let near = game.spawn_test_unit("anti_air_gun", 1, beside(&game, target, 1));
    let hurt = game.spawn_test_unit("anti_air_gun", 1, beside(&game, target, 3));
    game.units.get_mut(&hurt).unwrap().hp = 50;
    assert_eq!(game.guns_beside(&game.units[&under], target), 7.5);
    // The one on the target's own tile gives nothing.
    assert_eq!(game.guns_beside(&game.units[&near], target), 2.5);

    let over = patrol(&mut game, "fighter", 1, base, target);
    let side = beside(&game, target, 5);
    let aside = patrol(&mut game, "fighter", 1, base, side);
    assert_eq!(game.patrols_beside(&game.units[&over], target), 5.0);
    assert_eq!(game.patrols_beside(&game.units[&aside], target), 0.0);
}

#[cfg(any())]
fn only_a_fighter_strikes_a_patrol_and_a_patrol_over_weaker_troops_takes_the_blow() {
    let (mut game, target, _) = controlled_game(31_506);
    let base = far_from(&game, target);
    let over = patrol(&mut game, "biplane", 1, base, target);
    let fighter = game.spawn_test_unit("fighter", 0, base);
    let bomber = game.spawn_test_unit("bomber", 0, base);
    assert!(game.enemy_air_strike_target_at(0, fighter, target));
    assert!(!game.enemy_air_strike_target_at(0, bomber, target));

    let warrior = game.spawn_test_unit("warrior", 1, target);
    let struck = |game: &Game, by: u32| {
        let state = game.units[&by].clone();
        game.unit_struck_from_the_air(0, &state, target)
    };
    assert_eq!(struck(&game, fighter), Some(over));
    assert_eq!(struck(&game, bomber), Some(warrior));
    game.do_air_strike(0, fighter, target).unwrap();
    assert_eq!(game.units[&warrior].hp, 100);
    assert!(game.units[&over].hp < 100);
    assert!(game.units[&fighter].hp < 100);
}

#[cfg(any())]
fn a_gun_alone_is_struck_against_its_own_strength_and_a_ram_is_not() {
    let (mut game, target, _) = controlled_game(31_507);
    let base = far_from(&game, target);
    let bomber = game.spawn_test_unit("bomber", 0, base);
    let mut ram = game.clone();
    let gun = game.spawn_test_unit("anti_air_gun", 1, target);
    game.do_air_strike(0, bomber, target).unwrap();
    assert!(
        (35..=85).contains(&game.units[&gun].hp),
        "{}",
        game.units[&gun].hp
    );
    assert!(game.units[&bomber].hp < 100, "it fires back");

    let unarmed = ram.spawn_test_unit("battering_ram", 1, target);
    ram.do_air_strike(0, bomber, target).unwrap();
    assert_eq!(ram.units[&unarmed].hp, 35);
    assert_eq!(ram.units[&bomber].hp, 100);
}

#[cfg(any())]
fn a_blow_falls_on_the_highest_plain_strength_whatever_its_wounds() {
    let (mut game, target, _) = controlled_game(31_508);
    game.map.tiles.get_mut(&target).unwrap().terrain = crate::name!("coast");
    let galley = game.spawn_test_unit("galley", 1, target);
    let warrior = game.spawn_test_unit("warrior", 1, target);
    game.units.get_mut(&warrior).unwrap().hp = 20;
    assert!(game.is_embarked(&game.units[&warrior]));
    let ship = game.rules.units["galley"].strength;
    let afloat = game.embarked_strength_of(1);
    let expected = if afloat > ship { warrior } else { galley };
    assert_eq!(game.who_is_struck([galley, warrior]), Some(expected));
    assert_eq!(game.who_is_struck([warrior]), Some(warrior));
    // As a Corps it is ten stronger than another of its kind.
    game.map.tiles.get_mut(&target).unwrap().terrain = crate::name!("plains");
    let corps = game.spawn_test_unit("warrior", 1, target);
    game.units.get_mut(&corps).unwrap().formation = 1;
    game.units.get_mut(&corps).unwrap().hp = 1;
    assert_eq!(game.who_is_struck([warrior, corps]), Some(corps));
}

/// Player 0 with one nuclear device and a city of its own, player 1 with a soldier
/// on the target.
fn device(seed: u64) -> (Game, u32, Pos, Pos) {
    let (mut game, target, _) = controlled_game(seed);
    let base = far_from(&game, target);
    let city = game.found_city_for(0, base, None);
    game.players[0]
        .counters
        .insert("project_effect:nuclear_devices".into(), 1);
    game.players[0].explored.insert(target);
    game.spawn_test_unit("infantry", 1, target);
    (game, city, base, target)
}

fn devices(game: &Game) -> i64 {
    let held = game.players[0]
        .counters
        .get("project_effect:nuclear_devices");
    held.copied().unwrap_or(0)
}

fn guard(game: &mut Game, target: Pos) {
    let gun = game.spawn_test_unit("mobile_sam", 1, beside(game, target, 0));
    game.units.get_mut(&gun).unwrap().hp = 100;
}

#[cfg(any())]
fn a_bomber_shot_below_half_its_health_loses_the_device() {
    let (mut game, city, base, target) = device(31_509);
    let bomber = game.spawn_test_unit("bomber", 0, base);
    game.units.get_mut(&bomber).unwrap().hp = 49;
    assert!(game.wmd_carriers(0, false).is_empty());
    game.units.get_mut(&bomber).unwrap().hp = 55;
    assert_eq!(game.wmd_carriers(0, false).len(), 1);
    let mut open = game.clone();
    open.do_wmd_strike(0, city, target, false).unwrap();
    assert_eq!(open.chronicle.nuclear_strikes.len(), 1);

    guard(&mut game, target);
    game.do_wmd_strike(0, city, target, false).unwrap();
    assert_eq!(devices(&game), 0);
    assert!(game.chronicle.nuclear_strikes.is_empty());
    assert!(game
        .units
        .get(&bomber)
        .is_none_or(|bomber| bomber.hp < 50 && bomber.attacks_left == 0));
    assert_eq!(game.map.tiles[&target].fallout_until, 0);
}

#[cfg(any())]
fn a_missile_from_a_silo_answers_to_the_walls_of_its_city() {
    let (mut game, city, _, target) = device(31_510);
    game.install_test_silo(city);
    assert_eq!(game.cities[&city].wall_hp, 0);
    let mut open = game.clone();
    open.do_wmd_strike(0, city, target, false).unwrap();
    assert_eq!(open.chronicle.nuclear_strikes.len(), 1);

    guard(&mut game, target);
    let mut bare = game.clone();
    bare.do_wmd_strike(0, city, target, false).unwrap();
    assert_eq!(devices(&bare), 0);
    assert!(bare.chronicle.nuclear_strikes.is_empty());

    // Behind Walls it is fired at against what the city strikes with, and a gun
    // that weak does little. Without them any gun will do.
    crate::rules::Rules::edit(&mut game.rules)
        .units
        .get_mut("mobile_sam")
        .unwrap()
        .anti_air_strength = 1.0;
    let base = game.cities[&city].pos;
    assert!(!game.silo_missile_gets_through(0, base, target));
    let held = game.cities.get_mut(&city).unwrap();
    held.buildings.push(crate::name!("walls"));
    held.wall_hp = 100;
    assert!(game.city_ranged_strength(city) > 1.0);
    assert!(game.silo_missile_gets_through(0, base, target));
}
