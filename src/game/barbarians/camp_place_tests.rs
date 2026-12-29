//! Which plots a new camp takes.

use super::*;

/// A world of open grassland in four continents side by side, a civilization
/// with its capital at each of the places given, and no camp yet.
fn plain(capitals: &[(i32, i32)]) -> Game {
    let seed = crate::rng::fixture_seed("CAMPPLACES", 88_180);
    let mut game = Game::new_full(capitals.len().max(1), 74, 46, seed, 100, 0, true);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        let (column, _) = crate::hex::axial_to_offset(tile.pos.0, tile.pos.1);
        tile.continent = Some(column as usize / 19);
    }
    for (seat, (column, row)) in capitals.iter().enumerate() {
        game.found_city_for(seat, crate::hex::offset_to_axial(*column, *row), None);
    }
    game
}

fn camps(game: &Game) -> Vec<Pos> {
    game.barb_camps.keys().copied().collect()
}

#[cfg(any())]
fn the_first_camps_come_with_the_barbarians_first_turn() {
    let mut game = Game::new_full(6, 74, 46, 4_171, 500, 0, true);
    assert!(game.barb_camps.is_empty(), "none at setup");
    let wanted = game.barbarian_camps_wanted(&game.watched_by_civilizations());
    game.turn += 1;
    game.barbarian_phase();
    let share = wanted * 33 / 100;
    assert!((1..=share).contains(&game.barb_camps.len()), "{share}");
}

/// A third of the three camps a well watched world is short of rounds down to
/// none, and the share holds until there has been a camp. Four bring the first.
#[cfg(any())]
fn a_world_three_camps_short_has_none_yet() {
    let mut game = plain(&[(12, 12), (60, 34)]);
    let short = |game: &Game| game.barbarian_camps_wanted(&game.watched_by_civilizations());
    let mut watchers = Vec::new();
    let places: Vec<Pos> = game.map.tiles.keys().copied().step_by(7).collect();
    let mut places = places.into_iter();
    while short(&game) > 3 {
        let place = places.next().expect("the map is full of watchers");
        if game.unit_ids_at(place).is_empty() && game.city_at(place).is_none() {
            watchers.push(game.spawn_unit("scout", 0, place));
            game.refresh_all_visibility();
        }
    }
    for _ in 0..3 {
        assert_eq!(short(&game), 3);
        game.found_barbarian_camps();
        assert!(game.barb_camps.is_empty());
    }
    while short(&game) < 4 {
        game.remove_unit(watchers.pop().expect("a watcher"));
        game.refresh_all_visibility();
    }
    game.found_barbarian_camps();
    assert_eq!(game.barb_camps.len(), 1);
}

/// 40 of 80 camps that logged games showed by turn 12 within 12 tiles of our
/// capital stood 7 from it, and one farther.
#[cfg(any())]
fn the_first_camps_stand_seven_tiles_from_a_capital() {
    let capitals = [(12, 12), (36, 12), (60, 12), (12, 34), (36, 34), (60, 34)];
    let mut game = plain(&capitals);
    game.found_barbarian_camps();
    let (camps, cities) = (camps(&game), game.cities.clone());
    assert!(camps.len() > 2, "{camps:?}");
    let on: BTreeSet<_> = camps
        .iter()
        .map(|at| game.map.tiles[at].continent)
        .collect();
    assert_eq!(on.len(), camps.len(), "one to a continent");
    for camp in &camps {
        let nearest = cities
            .values()
            .map(|city| game.wdist(city.pos, *camp))
            .min();
        assert_eq!(nearest, Some(7), "{camp:?}");
        for other in camps.iter().filter(|other| *other != camp) {
            assert!(game.wdist(*camp, *other) > 7);
        }
    }
}

/// Of 984 logged camps no two stood 7 apart, and eleven pairs 8.
#[cfg(any())]
fn camps_stand_eight_tiles_apart_at_the_least() {
    let mut game = plain(&[(12, 12)]);
    let camp = crate::hex::offset_to_axial(40, 23);
    game.seat_barbarian_camp(camp);
    let nobody = TileBits::with_capacity(game.map.tiles.len());
    let near = game.barbarian_camp_plots(&nobody);
    let nearest = near.iter().map(|at| game.wdist(*at, camp)).min();
    assert_eq!(nearest, Some(8));
}

/// The score counts the two nearest camps that stand, the nearest there has
/// ever been, and the farthest city within seven tiles.
#[cfg(any())]
fn a_new_camp_takes_the_plot_with_the_best_score() {
    let mut game = plain(&[(12, 12), (60, 34)]);
    let at = |column, row| crate::hex::offset_to_axial(column, row);
    let (first, second, gone) = (at(30, 10), at(44, 30), at(12, 38));
    for camp in [first, second, gone] {
        game.seat_barbarian_camp(camp);
    }
    game.remove_barbarian_camp(gone);
    let watched = game.watched_by_civilizations();
    let cities: Vec<Pos> = game.cities.values().map(|city| city.pos).collect();
    let score = |game: &Game, at: Pos| {
        let by = |place: &Pos| game.wdist(*place, at);
        let ever = [first, second, gone].iter().map(by).min().unwrap();
        let city = cities.iter().map(by).filter(|steps| *steps <= 7).max();
        by(&first) + by(&second) + ever + city.unwrap_or(0)
    };
    let plots = game.barbarian_camp_plots(&watched);
    let best = plots.iter().map(|at| score(&game, *at)).max().unwrap();
    game.found_barbarian_camps();
    let new = camps(&game)
        .into_iter()
        .find(|camp| ![first, second].contains(camp))
        .expect("a third camp");
    assert_eq!(score(&game, new), best);
}

/// A Settler is no city: a camp only keeps out of its sight.
#[cfg(any())]
fn a_settler_keeps_a_camp_out_of_its_sight_and_no_farther() {
    let mut game = plain(&[]);
    let start = crate::hex::offset_to_axial(30, 20);
    let settler = game.spawn_unit("settler", 0, start);
    let sight = game.unit_sight(settler);
    game.refresh_all_visibility();
    let plots = game.barbarian_camp_plots(&game.watched_by_civilizations());
    let nearest = plots.iter().map(|at| game.wdist(*at, start)).min();
    assert_eq!(nearest, Some(sight + 1));
}

/// The game counts the land no civilization and no Free City sees, and puts the
/// camp where nobody does: not a city-state, and not another tribe.
#[cfg(any())]
fn a_camp_keeps_out_of_everyones_sight_and_city_states_do_not_count() {
    let mut game = plain(&[(12, 12)]);
    let state = game.players.len();
    let barbarians = game.barb_pid.expect("a tribe");
    let far = crate::hex::offset_to_axial(40, 23);
    for (other, is_minor, is_free_city) in [(state, true, false), (state, false, true)] {
        let mut game = game.clone();
        let mut player = game.players[0].clone();
        player.id = other;
        player.is_minor = is_minor;
        player.is_free_city = is_free_city;
        game.players.push(player);
        let alone = game.barbarian_camps_wanted(&game.watched_by_civilizations());
        let dark = |game: &Game| {
            let watched = game.watched_by_civilizations();
            let slots = 0..game.map.tiles.len();
            slots.filter(|slot| !watched.contains(*slot)).count()
        };
        let before = dark(&game);
        let scout = game.spawn_unit("scout", other, far);
        let sight = game.unit_sight(scout);
        game.refresh_all_visibility();
        assert_eq!(dark(&game) < before, is_free_city);
        assert!(game.barbarian_camps_wanted(&game.watched_by_civilizations()) <= alone);
        let plots = game.barbarian_camp_plots(&game.watched_by_anyone());
        let nearest = plots.iter().map(|at| game.wdist(*at, far)).min();
        assert_eq!(nearest, Some(sight + 1));
    }
    let raider = game.spawn_unit("warrior", barbarians, far);
    let sight = game.unit_sight(raider);
    game.refresh_all_visibility();
    let plots = game.barbarian_camp_plots(&game.watched_by_anyone());
    let nearest = plots.iter().map(|at| game.wdist(*at, far)).min();
    assert_eq!(nearest, Some(sight + 1));
}

/// A continent needs more than ten tiles, and its islands count together.
#[cfg(any())]
fn a_continent_too_small_has_no_camp() {
    for (islands, tiles, camps) in [(1, 10, 0), (1, 11, 1), (2, 6, 1)] {
        let mut game = plain(&[(12, 12)]);
        let mut land = BTreeSet::new();
        for island in 0..islands {
            let middle = crate::hex::offset_to_axial(40 + 8 * island, 23);
            land.extend(game.wdisk(middle, 2).into_iter().take(tiles));
        }
        for tile in game.map.tiles.values_mut() {
            tile.continent = Some(0);
            if !land.contains(&tile.pos) {
                tile.terrain = crate::name!("ocean");
                tile.continent = None;
            }
        }
        game.found_barbarian_camps();
        assert_eq!(game.barb_camps.len(), camps, "{islands} of {tiles} tiles");
    }
}

/// `BARBARIAN_CAMP_EXTRA_DISTANCE_PER_LOW_DIFFICULTY`, a tile for each level
/// below Prince, round a person's cities only.
#[cfg(any())]
fn camps_keep_farther_from_a_beginner() {
    for (difficulty, human, room) in [
        ("settler", true, 7),
        ("warlord", true, 5),
        ("prince", true, 4),
        ("deity", true, 4),
        ("settler", false, 4),
    ] {
        let mut game = plain(&[(12, 12)]);
        game.difficulty = difficulty.to_string();
        if human {
            game.human_seats.insert(0);
        } else {
            game.human_seats.clear();
        }
        let nobody = TileBits::with_capacity(game.map.tiles.len());
        let city = game.cities.values().next().unwrap().pos;
        let plots = game.barbarian_camp_plots(&nobody);
        let nearest = plots.iter().map(|at| game.wdist(*at, city)).min();
        assert_eq!(nearest, Some(room), "{difficulty}, a person: {human}");
    }
}

/// Every tile's steps to the two nearest of some places, by the plain measure.
#[cfg(any())]
fn one_sweep_counts_the_steps_to_the_two_nearest() {
    let game = plain(&[(12, 12)]);
    let places: Vec<Pos> = [(3, 3), (40, 20), (41, 20), (70, 44)]
        .map(|(column, row)| crate::hex::offset_to_axial(column, row))
        .to_vec();
    for count in 0..=places.len() {
        let places = &places[..count];
        let steps = game.steps_from_each(places);
        for (slot, tile) in game.map.tiles.values().enumerate() {
            let mut far: Vec<i32> = places
                .iter()
                .map(|place| game.wdist(*place, tile.pos))
                .collect();
            far.sort_unstable();
            let expected = Steps {
                nearest: far.first().copied(),
                second: far.get(1).copied(),
            };
            assert_eq!(steps[slot], expected, "{:?}", tile.pos);
        }
    }
}
