//! A civilization without a city: a Settler keeps it in the game until it has
//! founded its first and never after, and nothing which kills that Settler
//! forgets to ask.

use super::*;

/// Three founded capitals and nothing else on the board: no units, no camps.
fn three_capitals(seed: u64) -> Game {
    let mut game = Game::new_full(3, 40, 24, seed, 300, 0, false);
    for pid in 0..3 {
        let site = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .map(|uid| game.units[&uid].pos)
            .expect("every seat opens with a Settler");
        game.found_city_for(pid, site, None);
    }
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    game.turn = 50;
    game
}

/// Put `pid` back to before its first city: one Settler on open land well away
/// from the others. Returns the Settler and where it stands.
fn down_to_a_settler(game: &mut Game, pid: usize) -> (u32, Pos) {
    for city in game.player_city_ids(pid) {
        let owned = game.cities[&city].owned_tiles.clone();
        for pos in owned {
            game.map.tiles.get_mut(&pos).unwrap().owner_city = None;
        }
        let pos = game.cities[&city].pos;
        game.city_by_pos.remove(&game.map.tiles, pos);
        game.cities.remove(&city);
    }
    let pos = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.terrain_allows_founding(tile) && tile.owner_city.is_none())
        .map(|(pos, _)| *pos)
        .find(|pos| {
            game.cities
                .values()
                .all(|city| game.wdist(city.pos, *pos) > 5)
        })
        .expect("the fixture has open land");
    (game.spawn_test_unit("settler", pid, pos), pos)
}

fn final_war(seed: u64) -> Game {
    let mut game = three_capitals(seed);
    assert!(game.set_winner(0, "science"));
    assert!(game.play_on(PlayOnMode::LastCivStanding));
    game
}

#[cfg(any())]
fn a_settler_keeps_a_civ_that_has_not_founded_and_not_in_the_final_war() {
    let mut ordinary = three_capitals(90_301);
    let (settler, _) = down_to_a_settler(&mut ordinary, 2);
    ordinary.check_elimination(2);
    assert!(ordinary.players[2].alive, "it can still found its first");
    assert!(ordinary.units.contains_key(&settler));

    let mut last = final_war(90_301);
    let (settler, _) = down_to_a_settler(&mut last, 2);
    last.check_elimination(2);
    assert!(
        !last.players[2].alive,
        "no city left in the final war is out"
    );
    assert!(
        !last.units.contains_key(&settler),
        "and its units go with it"
    );
    assert!(!last.is_finished(), "two civilizations are still fighting");
}

/// The last city is the end whatever becomes of it, with a Settler free
/// elsewhere. A city lost before the last one is not.
#[cfg(any())]
fn a_settler_does_not_outlive_its_last_city() {
    for raze in [false, true] {
        let mut game = three_capitals(90_307);
        let open = |game: &Game| {
            *game
                .map
                .tiles
                .iter()
                .find(|(pos, tile)| {
                    game.terrain_allows_founding(tile)
                        && tile.owner_city.is_none()
                        && (game.cities.values()).all(|city| game.wdist(city.pos, **pos) > 5)
                })
                .expect("the fixture has open land")
                .0
        };
        let capital = game.player_city_ids(2)[0];
        let site = open(&game);
        let second = game.found_city_for(2, site, None);
        game.cities.get_mut(&second).unwrap().pop = 3;
        let camp = open(&game);
        let settler = game.spawn_test_unit("settler", 2, camp);
        game.at_war.insert(pair(0, 2));
        game.current = 0;

        game.capture_city(capital, 0);
        game.apply(0, &Action::KeepCity { city: capital }).unwrap();
        assert!(game.players[2].alive, "one city is left");
        assert!(game.units.contains_key(&settler));

        game.capture_city(second, 0);
        let fate = if raze {
            Action::RazeCity { city: second }
        } else {
            Action::KeepCity { city: second }
        };
        game.apply(0, &fate).unwrap();
        assert!(!game.players[2].alive, "raze: {raze}");
        assert!(!game.units.contains_key(&settler), "raze: {raze}");
        assert!(game.players[1].alive);
    }
}

/// Whatever took the last city, the next turn boundary settles it.
#[cfg(any())]
fn a_turn_boundary_retires_a_cityless_civ_and_crowns_the_survivor() {
    let mut game = final_war(90_302);
    down_to_a_settler(&mut game, 2);
    let current = game.current;
    game.apply(current, &Action::EndTurn).unwrap();
    assert!(!game.players[2].alive);
    assert!(!game.is_finished());

    down_to_a_settler(&mut game, 1);
    let current = game.current;
    game.apply(current, &Action::EndTurn).unwrap();
    assert!(!game.players[1].alive);
    assert_eq!(game.winner, Some(0));
    assert_eq!(game.victory_type.as_deref(), Some(LAST_CIV_VICTORY));
}

/// Only a world played to its last civilization is swept: a seat that has
/// not founded yet plays its turns.
#[cfg(any())]
fn a_turn_boundary_leaves_a_cityless_civ_alone_in_an_ordinary_game() {
    let mut game = three_capitals(90_303);
    let (settler, _) = down_to_a_settler(&mut game, 2);
    for _ in 0..6 {
        let current = game.current;
        game.apply(current, &Action::EndTurn).unwrap();
    }
    assert!(game.players[2].alive);
    assert!(game.units.contains_key(&settler));
}

/// "Last civ standing" pressed on a world where somebody is already down to a
/// Settler: it is out at once, and if that leaves one side the world is over.
#[cfg(any())]
fn one_more_turn_counts_out_whoever_has_no_city() {
    let mut game = three_capitals(90_304);
    down_to_a_settler(&mut game, 2);
    assert!(game.set_winner(0, "science"));
    assert!(game.play_on(PlayOnMode::LastCivStanding));
    assert!(!game.players[2].alive);
    assert!(!game.is_finished());

    let mut game = three_capitals(90_304);
    down_to_a_settler(&mut game, 1);
    down_to_a_settler(&mut game, 2);
    assert!(game.set_winner(0, "science"));
    assert!(game.play_on(PlayOnMode::LastCivStanding));
    assert_eq!(game.winner, Some(0));
    assert_eq!(game.victory_type.as_deref(), Some(LAST_CIV_VICTORY));
}

/// A last Settler lost to anything but a soldier. Each of these used
/// to leave a civilization with no city and no unit in the game for good: one
/// world of 24 stood at "0" for 267 turns (seed 108, 2026-12-24).
#[cfg(any())]
fn a_last_settler_the_world_kills_takes_its_civ_with_it() {
    type Death = fn(&mut Game, u32, Pos);
    let deaths: [(&str, Death); 5] = [
        ("fallout", |game, settler, pos| {
            game.units.get_mut(&settler).unwrap().hp = 1;
            game.map.tiles.get_mut(&pos).unwrap().fallout_until = game.turn + 10;
            game.irradiate_units(2);
        }),
        ("an area disaster", |game, _, pos| {
            game.damage_disaster_tile(pos, 1_000);
        }),
        ("a storm", |game, _, pos| {
            let rows = crate::rules::DisasterDamage {
                civilian_killed: 1.0,
                ..Default::default()
            };
            let mut rng = Rng::new(7);
            game.strike_tile_by_rows(pos, rows, &mut rng);
        }),
        ("disbanding it", |game, settler, _| {
            game.do_disband_unit(2, settler).unwrap();
        }),
        ("a nuclear strike", |game, _, pos| {
            let launch = game.player_city_ids(0)[0];
            let radius = game.rules.wmds["thermonuclear_device"].blast_radius;
            for seen in game.wdisk(pos, radius) {
                game.players[0].explored.insert(seen);
            }
            game.install_test_silo(launch);
            game.players[0]
                .counters
                .insert("project_effect:thermonuclear_devices".to_string(), 1);
            game.at_war.insert(pair(0, 2));
            game.current = 0;
            game.apply(
                0,
                &Action::WmdStrike {
                    city: launch,
                    target: pos,
                    thermonuclear: true,
                },
            )
            .unwrap();
            let strike = game.chronicle.nuclear_strikes.last().unwrap();
            assert_eq!(strike.units_destroyed, 1, "the strike is on record");
        }),
    ];
    for (cause, kill) in deaths {
        let mut game = three_capitals(90_309);
        let (settler, pos) = down_to_a_settler(&mut game, 2);
        kill(&mut game, settler, pos);
        assert!(!game.units.contains_key(&settler), "{cause} kills it");
        assert!(!game.players[2].alive, "{cause} ends the civilization");
        assert!(game.players[1].alive, "{cause} ends nobody else");
    }
}

/// A captured city can be handed back to a civilization or a city-state that
/// is out of the game, which brings it back. Not in a world played to its last
/// civilization.
#[cfg(any())]
fn nobody_out_of_the_final_war_is_liberated_back_into_it() {
    for (last_war, city_state) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut game = three_capitals(90_306);
        game.players[2].is_minor = city_state;
        if last_war {
            assert!(game.set_winner(0, "science"));
            assert!(game.play_on(PlayOnMode::LastCivStanding));
        }
        // Seat 2 is out and seat 1 held its capital, which seat 0 has taken.
        let city = game.player_city_ids(2)[0];
        game.cities.get_mut(&city).unwrap().owner = 1;
        game.check_elimination(2);
        assert!(!game.players[2].alive);
        let taken = game.cities.get_mut(&city).unwrap();
        taken.owner = 0;
        taken.captured_from = Some(1);
        game.current = 0;

        let liberate = Action::LiberateCity { city };
        let offered = game.legal_city_disposition_actions(0).contains(&liberate);
        assert_eq!(offered, !last_war, "last war: {last_war}");
        assert_eq!(game.apply(0, &liberate).is_ok(), !last_war);
        assert_eq!(game.players[2].alive, !last_war);
        if last_war {
            game.apply(0, &Action::KeepCity { city }).unwrap();
            assert_eq!(game.cities[&city].owner, 0);
        }
    }
}
