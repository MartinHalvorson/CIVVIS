//! Whom a captured city can be given back to, and what that is worth, against
//! `RazeCity_Expansion2.lua` and the cities given back in 330 logged games.

use super::*;

/// `players` capitals, all met, and a fourth city that civilization 1 founded.
fn world(players: usize, seed: u64) -> (Game, u32) {
    let mut game = Game::new_full(players, 26, 16, seed, 300, 0, false);
    for pid in 0..players {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    for first in 0..players {
        for second in first + 1..players {
            game.record_contact(first, second);
        }
    }
    let free = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| game.city_at(*position).is_none())
        .unwrap();
    let city = game.found_city_for(1, free, Some("Amasya".to_string()));
    (game, city)
}

fn offers(game: &Game, pid: usize) -> [bool; 2] {
    let legal = game.pending_city_capture_actions(pid);
    [
        legal
            .iter()
            .any(|action| matches!(action, Action::LiberateCity { .. })),
        legal
            .iter()
            .any(|action| matches!(action, Action::RestoreCity { .. })),
    ]
}

/// The screen's two buttons: the founder, and `GetOwnerBeforeOccupation` when
/// that is somebody else and not the one it was just taken from.
#[cfg(any())]
fn a_city_goes_back_to_its_founder_or_to_whoever_held_it_before_the_war() {
    let (mut game, city) = world(4, 911_024);
    // Civilization 2 takes it and holds it through the peace, so it is theirs.
    game.capture_city(city, 2);
    assert_eq!(offers(&game, 2), [false, false], "taken from its founder");
    game.do_keep_city(2, city).unwrap();
    game.cities.get_mut(&city).unwrap().occupied_from = None;
    // Civilization 3 takes it from them, and we take it from 3.
    game.capture_city(city, 3);
    assert_eq!(offers(&game, 3), [true, false]);
    game.do_keep_city(3, city).unwrap();
    game.capture_city(city, 0);
    assert_eq!(offers(&game, 0), [true, true]);

    let mut founder = game.clone();
    founder.do_liberate_city(0, city).unwrap();
    assert_eq!(founder.cities[&city].owner, 1);
    game.do_restore_city(0, city).unwrap();
    assert_eq!(game.cities[&city].owner, 2);
    assert_eq!(game.cities[&city].original_owner, 1);
}

/// While the first occupation lasts, the owner before it is the founder: one
/// button, not two.
#[cfg(any())]
fn an_occupied_city_goes_back_to_the_one_it_was_taken_from_first() {
    let (mut game, city) = world(4, 911_024);
    game.capture_city(city, 2);
    game.do_keep_city(2, city).unwrap();
    game.capture_city(city, 0);
    assert_eq!(game.cities[&city].held_before, Some(1));
    assert_eq!(offers(&game, 0), [true, false]);
    assert!(game.do_restore_city(0, city).is_err());
}

/// Off what each other major holds against the liberator: 32, whoever's city it was.
/// Chuncheon (civvis-t12-20261215T073116Z, turn 168): 322 to 290 with one at war, 286 to
/// 252 with its owner, whose Grievances also fade by 2 a turn.
#[cfg(any())]
fn freeing_a_city_takes_a_flat_sum_off_every_grievance() {
    let relief = |from_free_cities: bool, minor: bool| {
        let (mut game, city) = world(4, 911_024);
        if minor {
            game.players[1].is_minor = true;
        }
        let holder = if from_free_cities {
            game.ensure_free_city_player()
        } else {
            2
        };
        if from_free_cities {
            game.transfer_city(city, holder, false);
        } else {
            game.capture_city(city, holder);
            game.do_keep_city(holder, city).unwrap();
        }
        game.capture_city(city, 0);
        game.players[3].grievances.insert(0, 150.0);
        game.do_liberate_city(0, city).unwrap();
        150.0 - game.players[3].grievances.get(&0).copied().unwrap_or(0.0)
    };
    assert_eq!(relief(false, false), 32.0);
    assert_eq!(relief(false, true), 32.0);
    assert_eq!(relief(true, true), 32.0);
    assert_eq!(relief(true, false), 32.0);
}

/// `not localPlayer:GetStats():GetHasRevivedPlayer(eOriginalOwner)`.
#[cfg(any())]
fn a_civilization_is_brought_back_for_favor_once() {
    let (mut game, _) = world(3, 911_025);
    let mut paid = Vec::new();
    for _ in 0..2 {
        for city in game.player_city_ids(1) {
            game.capture_city(city, 2);
            game.do_keep_city(2, city).unwrap();
        }
        assert!(!game.players[1].alive);
        let last = game
            .player_city_ids(2)
            .into_iter()
            .find(|city| game.cities[city].original_owner == 1)
            .unwrap();
        game.capture_city(last, 0);
        game.players[0].diplomatic_favor = 0.0;
        game.do_liberate_city(0, last).unwrap();
        assert!(game.players[1].alive);
        paid.push(game.players[0].diplomatic_favor);
    }
    assert_eq!(paid, [300.0, 100.0]);
}

/// "This city will be immune to Loyalty pressure from your cities and
/// governors", for as long as the one it was given back to holds it.
#[cfg(any())]
fn a_freed_city_feels_no_pressure_from_its_liberator() {
    let (mut game, city) = world(3, 911_026);
    game.capture_city(city, 2);
    game.do_keep_city(2, city).unwrap();
    game.capture_city(city, 0);
    game.do_liberate_city(0, city).unwrap();
    let at = game.cities[&city].pos;
    let home = game.player_city_ids(0)[0];
    let pressure = |game: &Game| {
        let (_, foreign, _) = game.citizen_pressures(1, at, Some(city));
        foreign
    };
    game.cities.get_mut(&home).unwrap().pop = 1;
    let small = pressure(&game);
    game.cities.get_mut(&home).unwrap().pop = 20;
    assert_eq!(pressure(&game), small);

    let mut lost = game.clone();
    lost.transfer_city(city, 2, true);
    assert_eq!(lost.cities[&city].freed_by, None);
    game.cities.get_mut(&city).unwrap().freed_by = None;
    assert_eq!(
        pressure(&game) > small,
        game.wdist(game.cities[&home].pos, at) <= 9
    );
}

/// Its liberator is its Suzerain, whatever war there was between the two before
/// it fell to somebody else.
#[cfg(any())]
fn a_freed_city_state_is_at_peace_with_its_liberator() {
    let (mut game, city) = world(4, 911_027);
    game.players[1].is_minor = true;
    game.world_era = 3;
    game.at_war.insert(pair(0, 1));
    game.sync_war_log();
    for held in game.player_city_ids(1) {
        game.capture_city(held, 2);
        game.do_keep_city(2, held).unwrap();
    }
    assert!(!game.players[1].alive);
    game.capture_city(city, 0);
    game.do_liberate_city(0, city).unwrap();

    assert_eq!(game.suzerain_of(1), Some(0));
    assert!(!game.is_at_war(0, 1));
    game.sync_war_log();
    assert!(!game.wars.contains_key(&pair(0, 1)));
}
