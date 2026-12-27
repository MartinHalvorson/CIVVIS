//! The strength a city fights with, beside the one on its banner. The numbers
//! are logged fights and banners (`docs/FIDELITY.md`, "The strength a city
//! fights with").

use super::*;

/// A rival's city on open ground with nobody in it.
fn rival_city(difficulty: &str) -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 24, 16, 71_201, 250, 0, false);
    let ids: Vec<u32> = game.units.keys().copied().collect();
    for id in ids {
        game.remove_unit(id);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
    }
    let pos = *game
        .map
        .tiles
        .keys()
        .find(|pos| game.wdisk(**pos, 2).len() == 19)
        .unwrap();
    let city = game.found_city_for(1, pos, None);
    game.human_seats.insert(0);
    game.difficulty = difficulty.to_string();
    (game, city, pos)
}

fn banner(game: &mut Game, city: u32, strength: f64) {
    Arc::make_mut(&mut game.observed_city_strength).insert(city, strength);
}

#[cfg(any())]
fn a_banner_leaves_out_the_ground_the_wounds_and_the_difficulty_bonus() {
    // `(banner, on hills, hit points, difficulty, strength in the fight)`.
    for (printed, hills, hp, difficulty, fights_with) in [
        (39.0, true, 120, "deity", 42.0),
        (49.0, true, 132, "deity", 53.0),
        (49.0, true, 167, "deity", 54.0),
        (60.0, false, 168, "prince", 58.0),
        (60.0, false, 137, "prince", 57.0),
        (39.0, false, 200, "king", 40.0),
    ] {
        let (mut game, city, pos) = rival_city(difficulty);
        banner(&mut game, city, printed);
        game.map.tiles.get_mut(&pos).unwrap().hills = hills;
        game.cities.get_mut(&city).unwrap().hp = hp;
        assert_eq!(game.city_strength(city).round(), fights_with, "{printed}");
        assert_eq!(game.city_banner_strength(city), printed);
    }
}

#[cfg(any())]
fn floodplains_cost_a_city_two_points() {
    let (mut game, city, pos) = rival_city("king");
    banner(&mut game, city, 86.0);
    game.map.tiles.get_mut(&pos).unwrap().feature = Some(crate::name!("floodplains"));
    game.cities.get_mut(&city).unwrap().hp = 148;
    assert_eq!(game.city_strength(city).round(), 82.0);
}

#[cfg(any())]
fn a_city_without_a_banner_takes_the_difficulty_bonus_like_its_units() {
    let (even, city, _) = rival_city("prince");
    let (deity, same, _) = rival_city("deity");
    assert_eq!(deity.city_strength(same), even.city_strength(city) + 4.0);
    assert_eq!(
        deity.city_banner_strength(same),
        even.city_banner_strength(city)
    );
}

#[cfg(any())]
fn a_garrison_counts_its_strength_and_formation_less_its_wounds() {
    let (mut game, city, pos) = rival_city("prince");
    let empty = game.city_banner_strength(city);
    let garrison = game.spawn_test_unit("knight", 1, pos);
    game.players[1]
        .counters
        .insert("strongest_unit_built".into(), 20);
    let knight = game.rules.units["knight"].strength;
    let militia = game.militia_or_garrison_strength(&game.cities[&city], pos);
    assert_eq!(militia, knight);
    game.units.get_mut(&garrison).unwrap().hp = 45;
    let wounds = crate::game::wounded_penalty(45);
    assert_eq!(
        game.militia_or_garrison_strength(&game.cities[&city], pos),
        knight - wounds
    );
    game.units.get_mut(&garrison).unwrap().formation = 1;
    assert_eq!(
        game.militia_or_garrison_strength(&game.cities[&city], pos),
        knight + 10.0 - wounds
    );
    game.remove_unit(garrison);
    assert_eq!(game.city_banner_strength(city), empty);
}

/// The unit that holds a city lends it National Identity: half of what its health and
/// its walls cost it, and half of the unit's own.
#[cfg(any())]
fn national_identity_holds_a_garrisoned_city_up() {
    let (mut game, city, pos) = rival_city("prince");
    game.cities.get_mut(&city).unwrap().hp = 100;
    let hurt_and_empty = game.city_strength(city);
    game.players[1]
        .counters
        .insert("strongest_ranged_built".into(), 40);
    game.players[1]
        .policies
        .insert(crate::name!("national_identity"));
    game.board_written();
    assert_eq!(game.city_strength(city), hurt_and_empty, "nobody holds it");

    let garrison = game.spawn_test_unit("knight", 1, pos);
    game.units.get_mut(&garrison).unwrap().hp = 60;
    let (with, strike) = (
        game.city_strength(city),
        game.strike_from_behind_walls(city, pos, 50, 100),
    );
    game.players[1].policies.clear();
    game.board_written();
    let (without, bare) = (
        game.city_strength(city),
        game.strike_from_behind_walls(city, pos, 50, 100),
    );
    // The game keeps a wound's cost in 256ths.
    assert!((with - without - (2.5 + 2.0)).abs() < 0.01);
    assert_eq!(strike - bare, 2.5);
}

/// `4e5a84`: the strongest unit its founder trained arms a Free City, not one the
/// Free Cities themselves have.
#[cfg(any())]
fn a_free_city_is_armed_by_its_founder() {
    let (mut game, city, pos) = rival_city("prince");
    let mut built = |pid: usize, strength: i64| {
        let strongest = "strongest_unit_built".to_string();
        game.players[pid].counters.insert(strongest, strength);
    };
    built(1, 48);
    built(0, 90);
    let free = game.ensure_free_city_player();
    game.players[free]
        .counters
        .insert("strongest_unit_built".into(), 70);
    game.cities.get_mut(&city).unwrap().owner = free;
    let militia = |game: &Game| game.militia_or_garrison_strength(&game.cities[&city], pos);
    assert_eq!(militia(&game), 38.0);
    game.cities.get_mut(&city).unwrap().original_owner = 0;
    assert_eq!(militia(&game), 80.0);
}

#[cfg(any())]
fn a_garrison_is_not_paid_the_difficulty_bonus_twice() {
    let (mut game, city, pos) = rival_city("deity");
    game.spawn_test_unit("knight", 1, pos);
    let banner = game.city_banner_strength(city);
    assert_eq!(game.city_strength(city), banner + 4.0);
}

#[cfg(any())]
fn an_encampment_is_held_by_the_unit_in_it() {
    let (mut game, city, _) = rival_city("king");
    let site = *game.cities[&city]
        .owned_tiles
        .iter()
        .find(|tile| **tile != game.cities[&city].pos)
        .unwrap();
    game.players[1]
        .counters
        .insert("strongest_unit_built".into(), 20);
    let empty = game.district_strength_from_health(city, site, 100, 0);
    game.spawn_test_unit("knight", 1, site);
    let held = game.district_strength_from_health(city, site, 100, 0);
    assert_eq!(held - empty, game.rules.units["knight"].strength - 10.0);
    // Eighty of a hundred gone cost it eight.
    assert_eq!(
        game.district_strength_from_health(city, site, 20, 0),
        held - 8.0
    );
}

#[cfg(any())]
fn a_rival_seen_through_fog_is_not_counted_twice() {
    let (mut game, city, pos) = rival_city("deity");
    game.map.tiles.get_mut(&pos).unwrap().hills = true;
    game.cities.get_mut(&city).unwrap().hp = 120;
    game.spawn_test_unit(
        "scout",
        0,
        game.wdisk(pos, 1)
            .into_iter()
            .find(|tile| *tile != pos)
            .unwrap(),
    );
    let view = game.player_decision_view(0);
    assert_eq!(view.city_strength(city), game.city_strength(city));
}

#[cfg(any())]
fn a_city_strikes_from_behind_what_is_left_of_its_walls() {
    let (mut game, city, pos) = rival_city("prince");
    Arc::make_mut(&mut game.observed_city_ranged_strength).insert(city, 40.0);
    let target = game
        .wdisk(pos, 1)
        .into_iter()
        .find(|tile| *tile != pos)
        .unwrap();
    let raider = game.spawn_test_unit("warrior", 0, target);
    let (whole, defense) = game.city_unit_strike_strengths(city, raider).unwrap();
    assert_eq!(whole, 40.0);
    let home = game.cities.get_mut(&city).unwrap();
    home.buildings.push(crate::name!("walls"));
    home.hp = 90;
    let walls = game.city_max_wall_hp(&game.cities[&city]);
    assert_eq!(walls, 100);
    for (left, off) in [(walls, 0.0), (45, 5.5), (0, 10.0)] {
        game.cities.get_mut(&city).unwrap().wall_hp = left;
        assert_eq!(
            game.city_unit_strike_strengths(city, raider).unwrap(),
            (40.0 - off, defense)
        );
    }
    // Its Encampment has walls of its own.
    assert_eq!(game.city_printed_ranged_strength(city), 40.0);
}

#[cfg(any())]
fn a_city_strikes_a_ship_as_hard_as_a_soldier() {
    let (mut game, city, pos) = rival_city("prince");
    Arc::make_mut(&mut game.observed_city_ranged_strength).insert(city, 40.0);
    let sea = game
        .wdisk(pos, 1)
        .into_iter()
        .find(|tile| *tile != pos)
        .unwrap();
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    let galley = game.spawn_test_unit("galley", 0, sea);
    assert_eq!(
        game.city_unit_strike_strengths(city, galley).unwrap().0,
        40.0
    );
}

#[cfg(any())]
fn bastions_is_in_the_strike_a_city_prints_and_added_once_more() {
    let (mut game, city, _) = rival_city("prince");
    let (printed, blow) = (
        game.city_printed_ranged_strength(city),
        game.city_ranged_strength(city),
    );
    game.players[1].policies.insert(crate::name!("bastions"));
    assert_eq!(game.city_printed_ranged_strength(city), printed + 5.0);
    assert_eq!(game.city_ranged_strength(city), blow + 10.0);
    game.players[1].policies.clear();
    Arc::make_mut(&mut game.observed_city_ranged_strength).insert(city, 40.0);
    game.players[1].policies.insert(crate::name!("bastions"));
    assert_eq!(game.city_printed_ranged_strength(city), 40.0);
    assert_eq!(game.city_ranged_strength(city), 45.0);
}

/// Logged previews: a Domrey at an Aztec city has "+3 Intel on opponent's
/// movements", one at a German city +6. The host gives it by whose city it is.
#[cfg(any())]
fn a_unit_brings_its_intelligence_to_a_city() {
    let (mut game, city, pos) = rival_city("prince");
    let beside = game.nbrs(pos)[0];
    let two_off = *game
        .wdisk(pos, 2)
        .iter()
        .find(|tile| game.wdist(**tile, pos) == 2)
        .unwrap();
    let swordsman = game.spawn_unit("swordsman", 0, beside);
    let catapult = game.spawn_unit("catapult", 0, two_off);
    let strengths = |game: &Game| {
        (
            game.city_melee_exchange_strengths(swordsman, city).unwrap(),
            game.ranged_city_strengths(catapult, city).unwrap(),
        )
    };
    let level = |game: &Game| game.visibility_combat_bonus(0, 1);
    let (before, level_before) = (strengths(&game), level(&game));
    *game.players[0]
        .counters
        .entry("great_person:diplomatic_visibility".into())
        .or_default() += 1;
    let after = strengths(&game);
    let gained = level(&game) - level_before;
    assert!(gained > 0.0, "fixture: one level more of visibility");
    assert_eq!(after.0 .0 - before.0 .0, gained, "melee");
    assert_eq!(after.1 .0 - before.1 .0, gained, "ranged");
    assert_eq!(
        (after.0 .1, after.1 .1),
        (before.0 .1, before.1 .1),
        "the city"
    );
}

/// 1,103 logged shots of ours at a unit with "+3 Intel on opponent's movements"
/// did what the 3 say. A city has none of its own for its shot.
#[cfg(any())]
fn a_unit_keeps_its_intelligence_and_its_religion_under_a_citys_fire() {
    let (mut game, city, pos) = rival_city("prince");
    let raider = game.spawn_unit("swordsman", 0, game.nbrs(pos)[0]);
    let both = |game: &Game| {
        let (attack, defense) = game.city_unit_strike_strengths(city, raider).unwrap();
        let encampment = game.strength_under_city_fire(&game.units[&raider], 1, false);
        (attack, [defense, encampment])
    };
    let (attack, before) = both(&game);
    game.players[0].observed_visibility.insert(1, 2.0);
    game.players[1].observed_visibility.insert(0, 1.0);
    let intel = game.visibility_combat_bonus(0, 1);
    assert!(intel > 0.0);
    assert_eq!(both(&game), (attack, before.map(|was| was + intel)));
    game.players[0].observed_visibility.insert(1, 1.0);
    game.players[1].observed_visibility.insert(0, 2.0);
    assert_eq!(both(&game), (attack, before), "the city's own lead");
    // Wars of Religion.
    game.players[0].religion = Some("Buddhism".into());
    game.players[1].religion = Some("Islam".into());
    let card = crate::name!("wars_of_religion");
    game.players[0].policies.insert(card);
    let faith = game.wars_of_religion_strength(0, 1);
    assert!(faith > 0.0);
    assert_eq!(both(&game), (attack, before.map(|was| was + faith)));
}

/// `OPPONENT_IS_DISTRICT` names no side. A logged Bombard was hit for 10 the
/// turn before it had Shells and for 5 and 5 the two turns after.
#[cfg(any())]
fn what_is_strong_against_districts_is_strong_under_their_fire() {
    let (mut game, _, pos) = rival_city("prince");
    let at = game.nbrs(pos)[0];
    let gained = |game: &mut Game, kind: &str, give: &dyn Fn(&mut Game, u32)| {
        let unit = game.spawn_test_unit(kind, 0, at);
        let fire = |game: &Game| game.strength_under_city_fire(&game.units[&unit], 1, true);
        let plain = fire(game);
        give(game, unit);
        let more = fire(game) - plain;
        game.remove_unit(unit);
        more
    };
    let promoted = |name: &'static str| {
        move |game: &mut Game, unit: u32| {
            let unit = game.units.get_mut(&unit).unwrap();
            unit.promotions.insert(Name::new(name));
        }
    };
    assert_eq!(gained(&mut game, "bombard", &promoted("shells")), 10.0);
    // The other two with the same effect are for attacks.
    let incendiaries = promoted("incendiaries");
    assert_eq!(gained(&mut game, "crossbowman", &incendiaries), 0.0);
    let rolling = promoted("rolling_barrage");
    assert_eq!(gained(&mut game, "battleship", &rolling), 0.0);
    let ottoman = |game: &mut Game, _: u32| game.players[0].civ = "Ottomans".into();
    assert_eq!(gained(&mut game, "bombard", &ottoman), 5.0);
    game.players[0].civ = "Rome".into();

    for (kind, more) in [
        ("gaesatae", 5.0),
        ("hypaspist", 5.0),
        ("de_zeven_provincien", 7.0),
        ("berserker", 0.0),
        ("swordsman", 0.0),
    ] {
        let unit = game.spawn_test_unit(kind, 0, at);
        let unit = game.units[&unit].clone();
        let fire = game.strength_under_city_fire(&unit, 1, true);
        let plain = game.unit_strength(&unit, true) + game.tile_defense_bonus(at);
        assert_eq!(fire - plain, more, "{kind}");
        game.remove_unit(unit.id);
    }
}

/// Sixty-eight logged shots at robots fall in two heaps, 30 points apart.
#[cfg(any())]
fn the_siege_cannon_steadies_a_robot_under_a_citys_fire() {
    let (mut game, _, pos) = rival_city("prince");
    let robot = game.spawn_test_unit("giant_death_robot", 0, game.nbrs(pos)[0]);
    let fire = |game: &Game| game.strength_under_city_fire(&game.units[&robot], 1, true);
    let before = fire(&game);
    let tech = crate::name!("advanced_power_cells");
    game.players[0].techs.insert(tech);
    assert_eq!(fire(&game) - before, 30.0);
}

#[cfg(any())]
fn aircraft_and_robots_arm_no_city_but_a_robot_garrisons_its_own() {
    let (mut game, city, pos) = rival_city("prince");
    let field = game.nbrs(pos)[0];
    game.spawn_test_unit("machine_gun", 1, field);
    game.spawn_test_unit("infantry", 1, field);
    let (defence, strike) = (
        game.city_banner_strength(city),
        game.city_printed_ranged_strength(city),
    );
    assert_eq!(strike, 85.0);
    for kind in ["jet_fighter", "giant_death_robot"] {
        let unit = game.spawn_test_unit(kind, 1, field);
        let own = game.rules.units[kind].clone();
        assert!(own.strength > defence && own.ranged_strength > strike);
        // With the counters, and from the units alone.
        for _ in 0..2 {
            assert_eq!(game.city_banner_strength(city), defence, "{kind}");
            assert_eq!(game.city_printed_ranged_strength(city), strike, "{kind}");
            game.players[1].counters.remove("strongest_unit_built");
            game.players[1].counters.remove("strongest_ranged_built");
        }
        game.remove_unit(unit);
    }
    game.spawn_test_unit("giant_death_robot", 1, pos);
    assert!(game.city_banner_strength(city) >= 130.0);
    assert_eq!(game.city_printed_ranged_strength(city), strike);
}
