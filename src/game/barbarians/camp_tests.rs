//! How many camps the world wants, and where a new one stands.

use super::*;

/// Turns of four logged games (`Barbarians.csv`): camps standing before the
/// turn, the most the world wants, land plots no full civilization saw, land
/// plots, and whether a camp was added. Each stands at the limit or one short.
const LOGGED: &[(usize, usize, usize, usize, bool)] = &[
    (11, 18, 831, 1169, true),
    (12, 18, 818, 1169, false),
    (9, 18, 672, 1169, true),
    (1, 18, 111, 1147, false),
    (11, 18, 820, 1195, true),
    (12, 18, 807, 1195, false),
    (10, 18, 784, 1195, true),
    (11, 18, 744, 1195, false),
    (10, 18, 764, 1206, true),
    (10, 18, 699, 1206, false),
    (6, 18, 491, 1206, true),
    (6, 18, 425, 1206, false),
    (13, 18, 847, 1080, true),
    (13, 18, 838, 1080, false),
    (11, 18, 776, 1080, true),
    (11, 18, 699, 1080, false),
];

#[cfg(any())]
fn a_camp_is_added_on_the_logged_turns_and_no_others() {
    for &(standing, most, dark, land, added) in LOGGED {
        let wanted = Game::camps_for_the_dark(most, dark, land);
        assert_eq!(
            standing < wanted,
            added,
            "{standing} standing, {wanted} wanted, {dark} of {land} plots dark"
        );
    }
}

#[cfg(any())]
fn a_running_world_gets_a_camp_a_turn_until_it_has_what_it_wants() {
    let mut game = Game::new_full(6, 74, 46, 4_171, 500, 0, true);
    let mut full = 0;
    for _ in 0..20 {
        let before = game.barb_camps.len();
        let wanted = game.barbarian_camps_wanted(&game.watched_by_the_majors());
        game.turn += 1;
        game.barbarian_phase();
        assert_eq!(game.barb_camps.len(), before + usize::from(before < wanted));
        full += usize::from(before >= wanted);
    }
    assert!(full > 0, "twenty turns fill the world");
}

#[cfg(any())]
fn a_new_camp_stands_as_far_as_it_can_from_every_camp_there_has_been() {
    let mut game = Game::new_full(2, 44, 30, 88_103, 100, 0, true);
    // Cleared camps are remembered.
    for camp in game.barb_camps.keys().copied().collect::<Vec<_>>() {
        game.remove_barbarian_camp(camp);
    }
    let sites: Vec<Pos> = game.barb_camp_sites.keys().copied().collect();
    assert!(!sites.is_empty());
    let watched = game.watched_by_the_majors();
    let far = |game: &Game, at: Pos| sites.iter().map(|site| game.wdist(*site, at)).min();
    let best = game
        .barbarian_camp_plots(&watched)
        .into_iter()
        .filter(|at| Game::barbarian_camp_can_stand_on(&game.map.tiles[at]))
        .filter_map(|at| far(&game, at))
        .max();
    game.spawn_camp(&watched);
    let camp = *game.barb_camps.keys().next().expect("a new camp");
    assert_eq!(far(&game, camp), best);
    assert!(game.barb_camp_sites.contains_key(&camp));
}

#[cfg(any())]
fn a_camp_keeps_off_a_major_city_and_not_off_a_city_state() {
    let mut game = Game::new_full(2, 44, 30, 88_104, 100, 1, true);
    let nobody = TileBits::with_capacity(game.map.tiles.len());
    let near = |game: &Game, city: Pos| {
        game.barbarian_camp_plots(&nobody)
            .into_iter()
            .any(|at| game.wdist(at, city) < BARBARIAN_CAMP_MINIMUM_DISTANCE_CITY)
    };
    for tile in game.map.tiles.values_mut() {
        tile.terrain = Name::new("plains");
        tile.feature = None;
        tile.improvement = None;
        tile.resource = None;
    }
    game.barb_camps.clear();
    let of = |game: &Game, state: bool| {
        game.cities
            .values()
            .find(|city| game.players[city.owner].is_city_state() == state)
            .map(|city| city.pos)
    };
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("opening Settler");
    let home = game.units[&settler].pos;
    game.found_city_for(0, home, None);
    assert!(!near(&game, home));
    assert!(near(&game, of(&game, true).expect("a city-state")));
}

/// How far a camp's Scout gets in one turn on its way to a city eight tiles
/// off, over open land or over hills.
fn scout_day(hills: bool) -> i32 {
    let mut game = Game::new_full(1, 44, 30, 88_111, 100, 0, true);
    let barbarian = game.barb_pid.expect("barbarian-enabled fixture");
    let home = *game.barb_camps.keys().next().expect("opening camp");
    for tile in game.map.tiles.values_mut() {
        tile.terrain = Name::new("plains");
        tile.feature = None;
        tile.hills = hills;
        tile.river_edges = Default::default();
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let start = (12, 14);
    let scout = game.spawn_unit("scout", barbarian, start);
    game.barb_scout_homes.insert(scout, home);
    game.barb_scout_targets.clear();
    game.barbarian_scout_walks(scout, (24, 14), 1);
    game.wdist(game.units[&scout].pos, start)
}

#[cfg(any())]
fn a_scout_spends_its_whole_movement() {
    assert_eq!(scout_day(false), 3, "three open tiles");
    assert_eq!(
        scout_day(true),
        1,
        "two for a hill leave one, too few for another"
    );
}
