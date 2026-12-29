//! What a camp's Scout makes of what it sees, and the next Scout.

use super::*;

/// A Scout two tiles from a tile of player 0's land that its city, five tiles
/// off, has yet to put to use.
fn watched_land() -> (Game, u32, Pos, Pos) {
    let seed = crate::rng::fixture_seed("SCOUTREPORT", 88_170);
    let mut game = Game::new_full(2, 44, 30, seed, 100, 0, true).with_opening_camps();
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        if !game.players[game.units[&unit].owner].is_barbarian {
            game.remove_unit(unit);
        }
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        if tile.improvement.is_some_and(|it| it != "barbarian_camp") {
            tile.improvement = None;
        }
    }
    let city = crate::hex::offset_to_axial(22, 15);
    let field = crate::hex::offset_to_axial(27, 15);
    let watch = crate::hex::offset_to_axial(29, 15);
    let id = game.found_city_for(0, city, None);
    // A settler apiece, so that neither seat has lost the game.
    for (seat, column) in [(0, 2), (1, 4)] {
        game.spawn_unit("settler", seat, crate::hex::offset_to_axial(column, 2));
    }
    game.map.tiles.get_mut(&field).unwrap().owner_city = Some(id);
    let barbarian = game.barb_pid.unwrap();
    let scout = game.spawn_unit("scout", barbarian, watch);
    assert!(game.unit_visible_tiles(scout).contains(&field));
    assert!(!game.unit_visible_tiles(scout).contains(&city));
    (game, scout, city, field)
}

#[cfg(any())]
fn a_scout_reports_land_put_to_use_and_no_unit() {
    let (mut game, scout, city, field) = watched_land();
    let settler = game.spawn_unit("settler", 0, field);
    assert_eq!(game.what_the_scout_reports(scout), None, "bare land");
    game.remove_unit(settler);
    let farm = |game: &mut Game, there: bool| {
        game.map.tiles.get_mut(&field).unwrap().improvement = there.then(|| crate::name!("farm"));
    };
    farm(&mut game, true);
    assert_eq!(game.what_the_scout_reports(scout), Some(city));
    farm(&mut game, false);
    game.barb_report_pause.clear();
    game.map.tiles.get_mut(&field).unwrap().district = Some(crate::name!("campus"));
    assert_eq!(game.what_the_scout_reports(scout), Some(city));
}

/// 18 turns, less 3 for each level: none from Immortal up.
#[cfg(any())]
fn a_civilization_once_reported_is_left_alone_for_a_while() {
    for (difficulty, turns) in [
        ("settler", 18),
        ("prince", 9),
        ("emperor", 3),
        ("immortal", 0),
        ("deity", 0),
    ] {
        let (mut game, scout, city, field) = watched_land();
        game.set_barbarian_difficulty(difficulty).unwrap();
        game.map.tiles.get_mut(&field).unwrap().improvement = Some(crate::name!("farm"));
        assert_eq!(game.what_the_scout_reports(scout), Some(city));
        for _ in 0..turns {
            assert_eq!(game.what_the_scout_reports(scout), None, "{difficulty}");
            game.turn += 1;
        }
        assert_eq!(game.what_the_scout_reports(scout), Some(city));
    }
}

/// With a person at the table each civilization's own level sets its wait.
#[cfg(any())]
fn the_wait_is_that_of_the_lands_owner() {
    let (mut game, scout, city, field) = watched_land();
    game.map.tiles.get_mut(&field).unwrap().improvement = Some(crate::name!("farm"));
    game.difficulty = "immortal".to_string();
    game.human_seats.insert(1);
    assert_eq!(game.what_the_scout_reports(scout), Some(city));
    assert_eq!(game.what_the_scout_reports(scout), Some(city), "Immortal");
    // Dealt fair play, seat 0 is a Prince in the same game.
    game.seat_cheat_levels.insert(0, 0);
    assert_eq!(game.what_the_scout_reports(scout), Some(city));
    for _ in 0..9 {
        assert_eq!(game.what_the_scout_reports(scout), None);
        game.turn += 1;
    }
    assert_eq!(game.what_the_scout_reports(scout), Some(city));
}

/// The fifth turn without a Scout brings one, at any speed.
#[cfg(any())]
fn a_camp_raises_a_scout_on_the_fifth_turn_without_one() {
    let (mut game, scout, ..) = watched_land();
    game.remove_unit(scout);
    game.barb_scout_homes.clear();
    let camp = *game.barb_camps.keys().next().unwrap();
    let barbarian = game.barb_pid.unwrap();
    let has_one = |game: &Game| game.barb_scout_homes.values().any(|home| *home == camp);
    for _ in 0..TURNS_WITHOUT_A_SCOUT - 1 {
        game.camp_waits_for_a_scout(barbarian, camp);
        assert!(!has_one(&game));
    }
    game.camp_waits_for_a_scout(barbarian, camp);
    assert!(has_one(&game));
}
