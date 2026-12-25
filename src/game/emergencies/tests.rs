//! The three Emergencies against their rows and the live games' own.

use super::*;

/// Every seat with its Capital, met, in an era the Congress sits in.
fn world(players: usize, seed: u64) -> Game {
    let mut game = Game::new_full(players, 26, 16, seed, 300, 0, false);
    for pid in 0..players {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    for one in 0..players {
        for other in one + 1..players {
            game.record_contact(one, other);
        }
    }
    game.game_speed = GameSpeed::Online;
    game.world_era = 2;
    game.turn = 100;
    game
}

fn found_religion(game: &mut Game, pid: usize, name: &str) -> u32 {
    let holy_city = game.player_city_ids(pid)[0];
    game.players[pid].religion = Some(name.to_string());
    game.players[pid].holy_city = Some(holy_city);
    follow(game, holy_city, name);
    holy_city
}

fn follow(game: &mut Game, city: u32, religion: &str) {
    let city = game.cities.get_mut(&city).unwrap();
    city.pop = city.pop.max(4);
    city.pressure.clear();
    city.pressure.insert(religion.to_string(), 5_000.0);
}

/// Seat the proposal, let everyone asked support it, and pass it.
fn pass(game: &mut Game) {
    let guests = game.pending_emergencies[0].eligible.clone();
    game.process_congress();
    let resolution = game.congress.as_ref().unwrap().resolutions[0].id.clone();
    for guest in guests {
        game.do_congress_vote(guest, &resolution, "A:support", 1)
            .unwrap();
    }
    game.turn = game.congress.as_ref().unwrap().closes;
    game.process_congress();
    assert_eq!(game.active_emergencies.len(), 1);
}

/// Player 0 has turned the Holy City of player 1. Players 1 and 2 founded a
/// religion, player 3 did not.
fn a_holy_city_is_turned() -> (Game, u32) {
    let mut game = world(4, 91_301);
    found_religion(&mut game, 0, "Buddhism");
    found_religion(&mut game, 2, "Islam");
    let holy_city = found_religion(&mut game, 1, "Catholicism");
    game.call_religious_emergency(0, holy_city, "Buddhism");
    follow(&mut game, holy_city, "Buddhism");
    (game, holy_city)
}

#[test]
fn a_turned_holy_city_calls_on_those_who_founded_a_religion() {
    let (mut game, holy_city) = a_holy_city_is_turned();
    let proposal = &game.pending_emergencies[0];
    assert_eq!(proposal.kind, "religious");
    assert_eq!((proposal.target, proposal.city), (0, holy_city));
    assert_eq!(proposal.eligible, BTreeSet::from([1, 2]));
    pass(&mut game);
    let emergency = &game.active_emergencies[0];
    // 30 turns, 20 at Online: the 19 left that all 24 live ones began with.
    assert_eq!(emergency.ends - emergency.started, 20);
    // `WarOnTarget`, `OpenBorders` and `RemovesWarState` are 0.
    for member in [1, 2] {
        assert!(!game.is_at_war(0, member));
        assert!(!game.emergency_war_pair(0, member));
        assert_eq!(game.emergency_objective(member), None);
    }
    assert!(!game.players[1].open_borders_until.contains_key(&2));
    assert_eq!(game.emergency_strength_against_units(0, 1), 0.0);
}

#[test]
fn turning_a_city_that_is_no_other_faiths_holy_city_calls_nobody() {
    let mut game = world(3, 91_302);
    let own = found_religion(&mut game, 0, "Buddhism");
    let theirs = found_religion(&mut game, 1, "Catholicism");
    // A plain city, one's own Holy City, and a Holy City brought back.
    game.call_religious_emergency(0, game.player_city_ids(2)[0], "Buddhism");
    game.call_religious_emergency(0, own, "Buddhism");
    game.call_religious_emergency(2, theirs, "Catholicism");
    assert!(game.pending_emergencies.is_empty());
}

#[test]
fn a_religious_emergency_is_settled_as_soon_as_it_is_decided() {
    let (mut game, holy_city) = a_holy_city_is_turned();
    pass(&mut game);
    let started = game.active_emergencies[0].started;

    // Nobody frees the city: lost on turn 11 of 20, as nine of twelve were in
    // live games.
    let mut lost = game.clone();
    let before = lost.cities[&holy_city].pressure["Buddhism"];
    while !lost.active_emergencies.is_empty() {
        lost.turn += 1;
        lost.process_emergencies();
    }
    assert_eq!(lost.turn - started, 11);
    assert_eq!(lost.players[0].diplomatic_favor, 200.0);
    assert_eq!(
        lost.cities[&holy_city].pressure["Buddhism"],
        before + PRESSURE_BURST
    );

    // Freed after two turns: won after ten turns off the new faith.
    for _ in 0..2 {
        game.turn += 1;
        game.process_emergencies();
    }
    follow(&mut game, holy_city, "Catholicism");
    game.active_emergencies[0].contributions.insert(1, 3);
    while !game.active_emergencies.is_empty() {
        game.turn += 1;
        game.process_emergencies();
    }
    assert_eq!(game.turn - started, 12);
    // "All members who participated": player 2 has no score.
    let relics = |pid: usize| {
        game.players[pid]
            .counters
            .get("great_work:relic")
            .copied()
            .unwrap_or(0)
    };
    assert_eq!((relics(1), relics(2)), (1, 0));
    assert_eq!(game.players[1].diplomatic_favor, 100.0);
    assert_eq!(game.players[2].diplomatic_favor, 0.0);
}

#[test]
fn a_religious_emergency_scores_religious_units_in_the_holy_citys_land() {
    let (mut game, holy_city) = a_holy_city_is_turned();
    pass(&mut game);
    let inside = game.cities[&holy_city].pos;
    let elsewhere = game.cities[&game.player_city_ids(0)[0]].pos;
    game.spawn_test_unit("missionary", 1, inside);
    game.spawn_test_unit("warrior", 1, inside);
    game.spawn_test_unit("missionary", 2, elsewhere);
    game.record_emergency_presence(1);
    game.record_emergency_presence(2);
    assert_eq!(
        game.active_emergencies[0].contributions,
        BTreeMap::from([(1, 1)])
    );
}

/// Give 0 and 1 an Alliance that ended at `points`, and let 0 declare war.
fn betray(points: f64) -> Game {
    let mut game = world(4, 91_303);
    for (one, other) in [(0, 1), (1, 0)] {
        game.players[one].counters.insert(
            Game::alliance_points_key(other),
            (points * 4.0).round() as i64,
        );
    }
    let until = game.turn + 60;
    game.players[0].friends_until.insert(3, until);
    game.players[3].friends_until.insert(0, until);
    game.do_declare_war(0, 1).unwrap();
    game
}

#[test]
fn war_on_a_close_ally_of_old_calls_on_everyone() {
    // Level 2 takes 40 Alliance Points at Online.
    assert!(betray(39.0).pending_emergencies.is_empty());
    let mut game = betray(40.0);
    let capital = game.player_city_ids(0)[0];
    let proposal = &game.pending_emergencies[0];
    assert_eq!(proposal.kind, "betrayal");
    assert_eq!((proposal.target, proposal.city), (0, capital));
    // The target's friend is asked too.
    assert_eq!(proposal.eligible, BTreeSet::from([1, 2, 3]));
    pass(&mut game);
    let emergency = &game.active_emergencies[0];
    // 60 turns, 40 at Online: the 39 left of the four live ones.
    assert_eq!(emergency.ends - emergency.started, 40);
    assert!((1..4).all(|member| game.is_at_war(0, member)));
    assert!(!game.are_friends(0, 3));
    assert_eq!(game.emergency_objective(3).unwrap().city, capital);
    assert_eq!(game.emergency_strength_against_units(0, 3), -3.0);
    assert_eq!(game.emergency_strength_against_units(3, 0), 0.0);
    // Between two members, not with the target.
    assert_eq!(game.emergency_route_production(1, 2), 2.0);
    assert_eq!(game.emergency_route_production(1, 0), 0.0);

    // Taken: the betrayer fights the members who fought at -3 from now on.
    let mut taken = game.clone();
    taken.active_emergencies[0].contributions.insert(1, 5);
    taken.capture_city(capital, 2);
    assert!(taken.active_emergencies.is_empty());
    assert_eq!(taken.betrayal_strength_against(0, 1), -3.0);
    assert_eq!(taken.betrayal_strength_against(0, 2), -3.0);
    assert_eq!(taken.betrayal_strength_against(0, 3), 0.0);

    // Held: the row adds half to the weariness of a war with a member.
    let calm = game.war_weariness_multiplier(0, false);
    game.turn = game.active_emergencies[0].ends;
    game.process_emergencies();
    assert_eq!(game.war_weariness_multiplier(0, false), calm + 0.5);
    game.at_war.clear();
    assert_eq!(game.war_weariness_multiplier(0, false), calm);
}

#[test]
fn a_nuclear_strike_calls_on_the_world_and_ends_in_strength_or_loyalty() {
    let mut game = world(4, 91_304);
    let until = game.turn + 60;
    game.players[0].friends_until.insert(3, until);
    game.players[3].friends_until.insert(0, until);
    game.call_nuclear_emergency(0);
    game.call_nuclear_emergency(0);
    assert_eq!(game.pending_emergencies.len(), 1);
    let capital = game.player_city_ids(0)[0];
    assert_eq!(game.pending_emergencies[0].city, capital);
    assert_eq!(game.pending_emergencies[0].eligible, BTreeSet::from([1, 2]));
    pass(&mut game);
    assert_eq!(
        game.active_emergencies[0].ends - game.active_emergencies[0].started,
        40
    );
    assert_eq!(game.emergency_strength_against_units(0, 1), -2.0);

    let mut taken = game.clone();
    taken.capture_city(capital, 1);
    assert_eq!(taken.emergency_strength_against_units(0, 1), -3.0);
    assert_eq!(taken.emergency_strength_against_units(0, 2), 0.0);

    let member_city = game.player_city_ids(1)[0];
    let pressure = |game: &Game| {
        game.citizen_pressure_source(0, &game.cities[&member_city], None)
            .unwrap()
            .0
    };
    let before = pressure(&game);
    game.turn = game.active_emergencies[0].ends;
    game.process_emergencies();
    assert_eq!(pressure(&game), before - 1.0);
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        restored.players[1].emergency_marks,
        game.players[1].emergency_marks
    );
}

/// Player 0 takes a second city of player 1 with `edit` applied first.
fn after_taking_a_city(edit: impl Fn(&mut Game)) -> Vec<EmergencyProposal> {
    let mut game = world(4, 91_305);
    let site = game
        .map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        .map(|(position, _)| *position)
        .find(|position| {
            game.cities
                .values()
                .all(|city| game.wdist(city.pos, *position) >= 3)
        })
        .unwrap();
    let city = game.found_city_for(1, site, None);
    for tile in game.map.tiles.values_mut() {
        tile.continent = Some(0);
    }
    game.at_war.insert(pair(0, 1));
    // Player 3 is far ahead in score, and nobody is ahead in anything else.
    for tech in game.rules.techs.keys().cloned().collect::<Vec<_>>() {
        game.players[3].techs.insert(tech);
    }
    edit(&mut game);
    game.capture_city(city, 0);
    // It is called when the city is kept.
    game.do_keep_city(0, city).unwrap();
    game.pending_emergencies
}

#[test]
fn a_military_emergency_is_called_on_the_leader_of_any_lane() {
    assert!(after_taking_a_city(|_| {}).is_empty());
    let called = after_taking_a_city(|game| game.players[0].dvp = 5);
    assert_eq!(called.len(), 1);
    assert_eq!(called[0].kind, "military");
    assert_eq!(called[0].eligible, BTreeSet::from([1, 2, 3]));
    // Level with another leader is leading; behind one is not.
    let behind = after_taking_a_city(|game| {
        game.players[0].dvp = 5;
        game.players[2].dvp = 6;
    });
    assert!(behind.is_empty());
}

#[test]
fn a_military_emergency_asks_those_with_a_city_on_its_continent() {
    let called = after_taking_a_city(|game| {
        game.players[0].dvp = 5;
        let overseas = game.cities[&game.player_city_ids(2)[0]].pos;
        game.map.tiles.get_mut(&overseas).unwrap().continent = Some(1);
    });
    assert_eq!(called[0].eligible, BTreeSet::from([1, 3]));
}
