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

impl Game {
    /// Put every request to the next Special Session, at nobody's cost.
    pub(crate) fn call_every_request(&mut self) {
        for request in &mut self.pending_emergencies {
            request.called_by = Some(request.target);
        }
    }

    /// Hold a Special Session on every request, with the votes of all who were
    /// asked behind each.
    pub(crate) fn pass_every_request(&mut self) {
        self.call_every_request();
        self.process_congress();
        let requests: Vec<(String, BTreeSet<usize>)> = self
            .pending_emergencies
            .iter()
            .map(|request| {
                let resolution = Self::emergency_resolution_id(request.id);
                (resolution, request.eligible.clone())
            })
            .collect();
        for (resolution, guests) in requests {
            for guest in guests {
                self.do_congress_vote(guest, &resolution, "A:support", 1)
                    .unwrap();
            }
        }
        self.turn = self.congress.as_ref().unwrap().closes;
        self.process_congress();
    }
}

fn pass(game: &mut Game) {
    game.pass_every_request();
    assert_eq!(game.active_emergencies.len(), 1);
}

/// Player 0 has turned the Holy City of player 1. Players 1 and 2 founded a
/// religion, player 3 did not.
fn a_holy_city_is_turned() -> (Game, u32) {
    let mut game = world(4, 91_301);
    found_religion(&mut game, 0, "Buddhism");
    found_religion(&mut game, 2, "Islam");
    let holy_city = found_religion(&mut game, 1, "Catholicism");
    turn(&mut game, holy_city, "Buddhism");
    (game, holy_city)
}

/// `city` comes to follow `religion`, and the world hears of it.
fn turn(game: &mut Game, city: u32, religion: &str) {
    let before = game.religions_of(&[city]);
    follow(game, city, religion);
    game.answer_for_turned_holy_cities(&before);
}

#[cfg(any())]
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
    // `ShareVis` is 0 as well, and 1 for those that are a war.
    let elsewhere = game.cities[&game.player_city_ids(2)[0]].pos;
    assert_eq!(game.visibility_viewers(1), BTreeSet::from([1]));
    assert!(!game.player_visibility(1).contains(&elsewhere));
    game.active_emergencies[0].kind = "military".to_string();
    game.turn += 1;
    assert_eq!(game.visibility_viewers(1), BTreeSet::from([1, 2]));
    assert!(game.player_visibility(1).contains(&elsewhere));
}

#[cfg(any())]
fn turning_a_city_that_is_no_other_faiths_holy_city_calls_nobody() {
    let mut game = world(3, 91_302);
    let own = found_religion(&mut game, 0, "Buddhism");
    let theirs = found_religion(&mut game, 1, "Catholicism");
    found_religion(&mut game, 2, "Islam");
    let plain = game.found_city_for(2, open_land(&game), None);
    // A plain city, one's own Holy City, and a Holy City brought back.
    turn(&mut game, plain, "Buddhism");
    turn(&mut game, own, "Buddhism");
    follow(&mut game, theirs, "Buddhism");
    turn(&mut game, theirs, "Catholicism");
    // One that its founder has lost.
    let mut lost = game.clone();
    lost.players[1].holy_city = None;
    turn(&mut lost, theirs, "Buddhism");
    assert!(lost.pending_emergencies.is_empty());
    assert!(game.pending_emergencies.is_empty());
    turn(&mut game, theirs, "Buddhism");
    assert_eq!(game.pending_emergencies.len(), 1);
}

/// Land three tiles from every city.
fn open_land(game: &Game) -> Pos {
    game.map
        .tiles
        .iter()
        .filter(|(_, tile)| game.rules.is_passable(tile) && !game.rules.is_water(tile))
        .map(|(position, _)| *position)
        .find(|position| {
            game.cities
                .values()
                .all(|city| game.wdist(city.pos, *position) >= 3)
        })
        .unwrap()
}

/// `EMERGENCY_TRIGGER_CONVERT_CITY` is raised wherever a city's majority
/// changes, so pressure alone calls one, on the founder of the faith.
#[cfg(any())]
fn a_holy_city_turned_by_pressure_alone_calls_on_the_founder_of_the_faith() {
    let mut game = world(4, 91_306);
    let source = found_religion(&mut game, 0, "Buddhism");
    let holy_city = found_religion(&mut game, 1, "Catholicism");
    found_religion(&mut game, 2, "Islam");
    // A Trade Route of player 3 carries Buddhism there.
    game.routes.push(TradeRoute {
        origin: source,
        dest: holy_city,
        owner: 3,
        ends: game.turn + 20,
    });
    let city = game.cities.get_mut(&holy_city).unwrap();
    city.pressure.insert("Catholicism".to_string(), 1_000.0);
    city.pressure.insert("Buddhism".to_string(), 999.9);
    let majority = |game: &Game| {
        game.city_religion(&game.cities[&holy_city])
            .map(str::to_string)
    };
    assert_eq!(majority(&game).as_deref(), Some("Catholicism"));
    for _ in 0..200 {
        for pid in 0..4 {
            game.process_pressure(pid);
        }
        if majority(&game).as_deref() == Some("Buddhism") {
            break;
        }
        assert!(game.pending_emergencies.is_empty());
    }
    assert_eq!(majority(&game).as_deref(), Some("Buddhism"));
    let request = &game.pending_emergencies[0];
    assert_eq!((request.target, request.city), (0, holy_city));
    assert_eq!(request.eligible, BTreeSet::from([1, 2]));
}

#[cfg(any())]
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
    // Nobody calls another on the same founder for 10 turns, at any speed.
    lost.turn += emergency_lockout("religious") - 1;
    follow(&mut lost, holy_city, "Catholicism");
    turn(&mut lost, holy_city, "Buddhism");
    assert!(lost.pending_emergencies.is_empty());
    lost.turn += 1;
    follow(&mut lost, holy_city, "Catholicism");
    turn(&mut lost, holy_city, "Buddhism");
    assert_eq!(lost.pending_emergencies.len(), 1);

    // Free from the first turn: won on turn 12, as six of eight were.
    let mut soon = game.clone();
    follow(&mut soon, holy_city, "Catholicism");
    while !soon.active_emergencies.is_empty() {
        soon.turn += 1;
        soon.process_emergencies();
    }
    assert_eq!(soon.turn - started, 12);
    assert_eq!(soon.players[0].diplomatic_favor, 0.0);

    // Freed after two turns: won after eleven turns off the new faith.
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
    assert_eq!(game.turn - started, 14);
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

#[cfg(any())]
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

#[cfg(any())]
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
    let route = TradeRoute {
        origin: game.player_city_ids(1)[0],
        dest: game.player_city_ids(2)[0],
        owner: 1,
        ends: game.turn + 20,
    };
    let mut at_peace = game.clone();
    at_peace.active_emergencies.clear();
    let paid = |game: &Game| game.whole_route_yields(&route).production;
    assert_eq!(paid(&game), paid(&at_peace) + 2.0);
    // The city it goes to gets as much.
    let received = |game: &Game| {
        let mut with = game.clone();
        with.routes.push(route.clone());
        let production = |game: &Game| game.city_yields(route.dest).production;
        production(&with) - production(game)
    };
    assert!(received(&game) > received(&at_peace) + 1.5);

    // Taken: the betrayer fights the members who fought at -3 from now on.
    let mut taken = game.clone();
    taken.active_emergencies[0].contributions.insert(1, 5);
    taken.active_emergencies[0].contributions.insert(2, 5);
    taken.capture_city(capital, 2);
    // It is decided there and then, and ends with the turn.
    assert_eq!(taken.active_emergencies.len(), 1);
    taken.turn += 1;
    taken.process_emergencies();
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

#[cfg(any())]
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
    taken.active_emergencies[0].contributions.insert(1, 5);
    taken.capture_city(capital, 1);
    taken.turn += 1;
    taken.process_emergencies();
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

/// Player 0 takes and keeps a second city of player 1 with `edit` applied first.
fn after_taking_a_city(edit: impl Fn(&mut Game)) -> Vec<EmergencyProposal> {
    a_city_is_taken(edit).0.pending_emergencies
}

fn a_city_is_taken(edit: impl Fn(&mut Game)) -> (Game, u32) {
    let mut game = world(4, 91_305);
    let site = open_land(&game);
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
    (game, city)
}

/// "Leading in some victory type" is true of everybody: see
/// `request_city_capture_emergency`.
#[cfg(any())]
fn a_military_emergency_is_called_on_whoever_takes_a_city() {
    // Player 3 leads in score, and player 2 in Diplomatic Victory points.
    let called = after_taking_a_city(|game| game.players[2].dvp = 6);
    assert_eq!(called.len(), 1);
    assert_eq!(called[0].kind, "military");
    assert_eq!(called[0].eligible, BTreeSet::from([1, 2, 3]));
}

#[cfg(any())]
fn an_emergency_needs_two_who_have_met_its_target() {
    let friends = |game: &mut Game, others: &[usize]| {
        for other in others {
            let until = game.turn + 60;
            game.players[0].friends_until.insert(*other, until);
            game.players[*other].friends_until.insert(0, until);
        }
    };
    assert_eq!(after_taking_a_city(|game| friends(game, &[2])).len(), 1);
    assert!(after_taking_a_city(|game| friends(game, &[2, 3])).is_empty());
    // A civilization that has not met the target is not asked.
    let strangers = |game: &mut Game, others: &[usize]| {
        for other in others {
            game.players[0].met.remove(other);
            game.players[*other].met.remove(&0);
        }
    };
    let called = after_taking_a_city(|game| strangers(game, &[3]));
    assert_eq!(called[0].eligible, BTreeSet::from([1, 2]));
    assert!(after_taking_a_city(|game| strangers(game, &[2, 3])).is_empty());
}

#[cfg(any())]
fn whoever_answers_for_one_already_is_called_on_for_no_other_conquest() {
    let running = |kind: &str, target: usize, members: &[usize]| Emergency {
        id: 900,
        kind: kind.to_string(),
        target,
        city: 0,
        original_owner: target,
        members: members.iter().copied().collect(),
        contributions: BTreeMap::new(),
        started: 90,
        ends: 130,
        religion: None,
        turns_held: 0,
    };
    // Its target, for any kind, and a member of one against the city's owner.
    for (blocked, emergency) in [
        (true, running("nuclear", 0, &[2, 3])),
        (true, running("nuclear", 1, &[0, 3])),
        (false, running("nuclear", 1, &[2, 3])),
        (false, running("nuclear", 2, &[0, 3])),
    ] {
        let called = after_taking_a_city(|game| {
            game.active_emergencies = vec![emergency.clone()];
        });
        assert_eq!(called.is_empty(), blocked, "{emergency:?}");
    }
    // One of a kind for each target, about whichever city.
    let mut game = betray(40.0);
    assert_eq!(game.pending_emergencies.len(), 1);
    let guests = game.emergency_guests(0, "betrayal");
    let elsewhere = game.player_city_ids(2)[0];
    game.call_emergency("betrayal", 0, elsewhere, None, guests.clone());
    assert_eq!(game.pending_emergencies.len(), 1);
    game.call_emergency("nuclear", 0, elsewhere, None, guests);
    assert_eq!(game.pending_emergencies.len(), 2);
}

#[cfg(any())]
fn an_emergency_is_called_off_if_the_city_goes_back_before_it_begins() {
    let (game, city) = a_city_is_taken(|_| {});
    let request = game.pending_emergencies[0].clone();
    assert!(game.emergency_still_stands(&request));
    assert_eq!(game.emergency_goal(&request), city);
    let held_by = |owner: usize| {
        let mut game = game.clone();
        game.cities.get_mut(&city).unwrap().owner = owner;
        game
    };
    assert!(!held_by(1).emergency_still_stands(&request));
    // A third civilization has it: the members are sent for the Capital.
    let mut moved = held_by(2);
    moved.cities.get_mut(&city).unwrap().original_owner = 3;
    assert!(moved.emergency_still_stands(&request));
    assert_eq!(moved.emergency_goal(&request), game.player_city_ids(0)[0]);
}

#[cfg(any())]
fn the_members_win_as_soon_as_the_target_loses_the_city_to_anybody() {
    let (mut game, city) = a_city_is_taken(|_| {});
    pass(&mut game);
    let ended = |mut game: Game| {
        game.active_emergencies[0].contributions.insert(2, 5);
        game.turn += 1;
        game.process_emergencies();
        let favor = |pid: usize| game.players[pid].diplomatic_favor;
        (game.active_emergencies.len(), favor(0), favor(2))
    };
    assert_eq!(ended(game.clone()), (1, 0.0, 0.0));
    // Lost to a revolt, destroyed, or its target gone.
    let mut revolt = game.clone();
    revolt.cities.get_mut(&city).unwrap().owner = 4;
    assert_eq!(ended(revolt), (0, 0.0, 100.0));
    let mut razed = game.clone();
    razed.cities.remove(&city);
    assert_eq!(ended(razed), (0, 0.0, 100.0));
    let mut gone = game.clone();
    gone.players[0].alive = false;
    assert_eq!(ended(gone), (0, 0.0, 100.0));
    // Taken by a member and taken back the same turn: it is won all the same.
    let mut regained = game.clone();
    regained.capture_city(city, 2);
    regained.cities.get_mut(&city).unwrap().owner = 0;
    assert_eq!(ended(regained), (0, 0.0, 100.0));
    // Nobody left to win it.
    for member in game.active_emergencies[0].members.clone() {
        game.players[member].alive = false;
    }
    assert_eq!(ended(game), (0, 200.0, 0.0));
}

#[cfg(any())]
fn a_military_emergency_asks_those_with_a_city_on_its_continent() {
    let called = after_taking_a_city(|game| {
        game.players[0].dvp = 5;
        let overseas = game.cities[&game.player_city_ids(2)[0]].pos;
        game.map.tiles.get_mut(&overseas).unwrap().continent = Some(1);
    });
    assert_eq!(called[0].eligible, BTreeSet::from([1, 3]));
}

/// A disaster has cost players 0 and 1 four citizens each.
fn two_ask_for_aid() -> Game {
    let mut game = world(4, 91_306);
    game.native_competitions = true;
    for pid in [0, 1] {
        let city = game.player_city_ids(pid)[0];
        game.cities.get_mut(&city).unwrap().pop = 20;
        game.one_disaster_kills(city, 4);
        // A second loss is the same request.
        game.one_disaster_kills(city, 4);
    }
    game
}

#[cfg(any())]
fn one_special_session_votes_on_every_request() {
    let mut game = two_ask_for_aid();
    assert_eq!(game.pending_emergencies.len(), 2);
    assert!(game.aid_requests.is_empty(), "nothing runs before the vote");
    game.call_every_request();
    game.process_congress();
    let session = game.congress.clone().unwrap();
    assert_eq!(session.resolutions.len(), 2);
    let ask = &session.resolutions[0].id;
    // The one that asks may only vote for itself, and a stranger not at all.
    assert!(game.do_congress_vote(0, ask, "B:oppose", 1).is_err());
    game.do_congress_vote(0, ask, "A:support", 1).unwrap();
    game.players[3].met.remove(&0);
    game.players[0].met.remove(&3);
    assert!(game.do_congress_vote(3, ask, "A:support", 1).is_err());
    game.do_congress_vote(2, ask, "A:support", 1).unwrap();
    game.do_congress_vote(1, ask, "B:oppose", 1).unwrap();
    // The other is refused: a tie does not pass.
    let other = &session.resolutions[1].id;
    game.do_congress_vote(2, other, "A:support", 1).unwrap();
    game.do_congress_vote(3, other, "B:oppose", 1).unwrap();
    game.turn = session.closes;
    game.process_congress();
    assert_eq!(game.aid_requests.len(), 1);
    let request = &game.aid_requests[0];
    assert_eq!(request.target, Some(0));
    assert_eq!(request.members, BTreeSet::from([2]));
    // 30 turns, 20 at Online: the 19 left of 87 live ones on their first.
    assert_eq!(request.ends - game.turn, 20);
    let answers = |pid| game.host_competition(pid, "EMERGENCY_SEND_AID").is_some();
    assert_eq!([0, 1, 2, 3].map(answers), [false, false, true, false]);
}

/// Our seat's score in 2,332 logged turns of Send Aid, those without a gift, a project or
/// a war: 2,294 lost what this rule allows, and 238 of the 241 that lost anything.
#[cfg(any())]
fn carbon_over_the_average_costs_points_in_an_aid_request() {
    let mut game = two_ask_for_aid();
    game.pass_every_request();
    game.at_war.clear();
    assert_eq!(game.players.iter().filter(|p| p.is_major()).count(), 4);
    for (pid, points) in [(0, 0.0), (1, 0.0), (2, 40.0), (3, 9.0)] {
        game.players[pid].co2_this_turn = points * Game::CO2_PER_POINT;
    }
    game.score_competition_holdings(2);
    game.score_competition_holdings(3);
    // 49 points between four is 12 each: 28 over it cost 11, and 9 is under it.
    for request in &game.aid_requests {
        assert_eq!(request.scores, BTreeMap::from([(2, -11.0)]));
    }
}

#[cfg(any())]
fn requests_run_side_by_side_and_pay_on_their_own() {
    let mut game = two_ask_for_aid();
    game.pass_every_request();
    assert_eq!(game.aid_requests.len(), 2);
    game.score_aid_gift(2, 1, 300.0);
    game.score_aid_gift(1, 1, 300.0);
    let aid = game.rules.projects["send_aid"].clone();
    let gold = |game: &Game| [0, 1, 2, 3].map(|pid| game.players[pid].gold);
    let before = gold(&game);
    game.score_competition_project(3, &aid);
    // Both who asked get the aid, and it costs the sender no Gold.
    assert_eq!(
        gold(&game),
        [before[0] + 200.0, before[1] + 200.0, before[2], before[3]]
    );
    let scores: Vec<_> = game
        .aid_requests
        .iter()
        .map(|request| request.scores.clone())
        .collect();
    assert_eq!(scores[0], BTreeMap::from([(3, 200.0)]));
    assert_eq!(scores[1], BTreeMap::from([(2, 300.0), (3, 200.0)]));
    // Its target asks for no more while it runs.
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().pop = 20;
    game.one_disaster_kills(city, 4);
    assert!(game.pending_emergencies.is_empty());
    let points = |game: &Game| [2, 3].map(|pid| game.players[pid].dvp);
    let before = points(&game);
    game.turn = game.aid_requests[0].ends;
    let ended = game.turn;
    game.close_native_competition();
    assert!(game.aid_requests.is_empty());
    assert_eq!(points(&game), [before[0] + 2, before[1] + 2]);
    game.one_disaster_kills(city, 4);
    assert!(
        game.pending_emergencies.is_empty(),
        "locked out for 30 turns"
    );
    // Of 44 live repeats the soonest began 32 turns after the last one's end.
    game.turn = ended + 29;
    game.one_disaster_kills(city, 4);
    assert!(game.pending_emergencies.is_empty());
    game.turn = ended + 30;
    game.one_disaster_kills(city, 4);
    assert_eq!(game.pending_emergencies.len(), 1);

    // One voted down counts from the turn it was asked for.
    let asked = game.turn;
    game.call_every_request();
    game.turn += 5;
    game.process_congress();
    let id = game.congress.as_ref().unwrap().resolutions[0].id.clone();
    game.do_congress_vote(2, &id, "B:oppose", 1).unwrap();
    game.turn = game.congress.as_ref().unwrap().closes;
    game.process_congress();
    assert!(game.pending_emergencies.is_empty() && game.aid_requests.is_empty());
    for (turn, asks) in [(asked + 29, false), (asked + 30, true)] {
        game.turn = turn;
        game.cities.get_mut(&city).unwrap().pop = 20;
        game.one_disaster_kills(city, 4);
        assert_eq!(!game.pending_emergencies.is_empty(), asks, "{turn}");
    }
}

/// A regular session at Online in the Modern Era, with its competition.
fn a_world_fair_is_voted_on() -> (Game, String) {
    let mut game = world(4, 91_307);
    game.native_competitions = true;
    game.world_era = 5;
    game.next_regular_congress = Some(game.turn);
    game.process_congress();
    let session = game.congress.as_ref().unwrap();
    let vote = session.resolutions.last().unwrap();
    assert_eq!(vote.id, "competition:EMERGENCY_WORLDS_FAIR");
    assert_eq!(vote.title, "World's Fair");
    let id = vote.id.clone();
    (game, id)
}

#[cfg(any())]
fn a_regular_session_votes_on_a_competition_and_its_supporters_run_it() {
    let (mut game, fair) = a_world_fair_is_voted_on();
    assert!(game.competition.is_none(), "nothing runs before the vote");
    for (pid, choice) in [(0, "A:support"), (1, "A:support"), (2, "B:oppose")] {
        game.do_congress_vote(pid, &fair, choice, 1).unwrap();
    }
    game.turn = game.congress.as_ref().unwrap().closes;
    game.process_congress();
    let running = game.competition.as_ref().unwrap();
    assert_eq!(running.members, BTreeSet::from([0, 1]));
    // 29 turns, 19 at Online: the 18 left of 88 live ones on their first.
    assert_eq!(running.ends - game.turn, 19);
    for pid in 0..4 {
        game.score_great_person_point_competition(pid, 9.0);
    }
    let scores = &game.competition.as_ref().unwrap().scores;
    assert_eq!(scores.keys().copied().collect::<Vec<_>>(), [0, 1]);
}

#[cfg(any())]
fn a_refused_competition_stays_away_for_sixty_turns() {
    let (mut game, fair) = a_world_fair_is_voted_on();
    let opened = game.turn;
    game.do_congress_vote(0, &fair, "A:support", 1).unwrap();
    game.do_congress_vote(1, &fair, "B:oppose", 1).unwrap();
    game.turn = game.congress.as_ref().unwrap().closes;
    game.process_congress();
    assert!(game.competition.is_none());
    game.turn = opened + 59;
    assert!(game.competitions_on_offer().is_empty());
    game.turn = opened + 60;
    assert_eq!(game.competitions_on_offer().len(), 1);
}

#[cfg(any())]
fn a_request_waits_until_somebody_pays_to_call_a_session() {
    let mut game = two_ask_for_aid();
    game.next_regular_congress = Some(game.turn + 90);
    game.players[3].diplomatic_favor = 500.0;
    game.at_war.insert(pair(2, 3));
    game.players[2].dvp = 5;
    game.call_nuclear_emergency(2);
    let ids: Vec<u32> = game.pending_emergencies.iter().map(|r| r.id).collect();
    let open = |game: &Game, pid: usize| -> Vec<u32> {
        let requests = game.requests_open_to(pid);
        requests.iter().map(|request| request.id).collect()
    };
    // Aid is its target's to ask for, the rest anybody's who is asked to join.
    assert_eq!(open(&game, 3), [ids[2]]);
    assert!(open(&game, 0).is_empty(), "30 Favor each");
    game.players[0].diplomatic_favor = 59.0;
    assert_eq!(open(&game, 0), [ids[0], ids[2]]);
    game.process_congress();
    assert!(game.congress.is_none(), "nobody has called one");
    assert_eq!(game.pending_emergencies.len(), 3);

    game.current = 0;
    let call = Action::CallSpecialSession { request: ids[0] };
    assert!(game.legal_actions(0).contains(&call));
    game.apply(0, &call).unwrap();
    assert!(game.apply(0, &call).is_err(), "once is enough");
    assert_eq!(game.players[0].diplomatic_favor, 29.0);
    // Another may add to the same session before the turn is over.
    assert_eq!(open(&game, 3), [ids[2]]);
    game.do_call_special_session(3, ids[2]).unwrap();
    game.turn += 1;
    let convened = game.turn;
    game.process_congress();
    let session = game.congress.as_ref().unwrap();
    assert_eq!(session.resolutions.len(), 2);

    // The one nobody called still waits. The next call is 15 turns after the
    // result, so that session opens 17 after this one.
    game.players[1].diplomatic_favor = 30.0;
    game.turn = session.closes;
    game.process_congress();
    assert_eq!(game.pending_emergencies.len(), 1);
    assert_eq!(game.turn, convened + 1);
    game.turn += 14;
    assert!(open(&game, 1).is_empty());
    game.turn += 1;
    assert_eq!(open(&game, 1), [ids[1]]);
}

#[cfg(any())]
fn the_live_seat_can_ask_only_for_its_own_disaster_aid() {
    let mut game = two_ask_for_aid();
    game.congress_host_joiners.insert(0);
    game.players[0].diplomatic_favor = SPECIAL_SESSION_FAVOR - 1.0;
    assert!(game.requests_open_to(0).is_empty());
    game.players[0].diplomatic_favor += 1.0;
    let available = game.requests_open_to(0);
    assert_eq!(available.len(), 1);
    assert_eq!(available[0].target, 0);
    let request = available[0].id;
    let disaster = &mut game.pending_emergencies[0];
    assert_eq!(disaster.id, request);
    disaster.kind = "send_military_aid".into();
    assert!(game.requests_open_to(0).is_empty());
    game.pending_emergencies[0].kind = "send_aid".into();
    game.do_call_special_session(0, request).unwrap();
    assert_eq!(game.players[0].diplomatic_favor, 0.0);
    assert_eq!(game.pending_emergencies[0].called_by, Some(0));
    game.players[0].diplomatic_favor = SPECIAL_SESSION_FAVOR;
    assert!(game.do_call_special_session(0, request).is_err());
    assert_eq!(game.players[0].diplomatic_favor, SPECIAL_SESSION_FAVOR);
}

/// 435 live games held 714 hostile Emergencies, and our seat voted on none.
#[cfg(any())]
fn a_seat_that_plays_as_the_live_one_votes_on_aid_alone() {
    let mut game = two_ask_for_aid();
    game.players[2].dvp = 5;
    game.call_nuclear_emergency(2);
    let aid = game.pending_emergencies[0].clone();
    let hostile = game.pending_emergencies.last().unwrap().clone();
    game.players[3].diplomatic_favor = 500.0;
    let seat_may = |game: &Game, request: &EmergencyProposal| {
        ["A:support", "B:oppose"].map(|choice| game.emergency_vote_open_to(3, request, choice))
    };
    assert_eq!(seat_may(&game, &hostile), [true, true]);
    assert!(!game.requests_open_to(3).is_empty());

    game.congress_host_joiners.insert(3);
    assert_eq!(seat_may(&game, &hostile), [false, false]);
    assert_eq!(seat_may(&game, &aid), [true, true]);
    assert!(game.requests_open_to(3).is_empty());

    // The Emergency passes on another's vote, and the seat is in no war.
    game.call_every_request();
    game.process_congress();
    let ballot = Game::emergency_resolution_id(hostile.id);
    assert!(game.do_congress_vote(3, &ballot, "A:support", 1).is_err());
    game.do_congress_vote(1, &ballot, "A:support", 1).unwrap();
    game.turn = game.congress.as_ref().unwrap().closes;
    game.process_congress();
    assert!(game.is_at_war(1, 2));
    assert!(!game.is_at_war(3, 2));
}
