use super::*;
use crate::setup::GameSpeed;

const FAITH: &str = "test_faith";

/// Two capitals side by side, the first of them following `FAITH`.
fn board(speed: GameSpeed) -> (Game, u32, u32) {
    let (mut game, cities) = city_state_unique_tests::game_with_capitals(2, 89_052);
    let (source, target) = (cities[0], cities[1]);
    let beside = game.nbrs(game.cities[&source].pos)[0];
    game.cities.get_mut(&target).unwrap().pos = beside;
    game.players[0].religion = Some(FAITH.to_string());
    game.cities
        .get_mut(&source)
        .unwrap()
        .pressure
        .insert(FAITH.to_string(), 100.0);
    game.game_speed = speed;
    (game, source, target)
}

/// What one turn adds to the target.
fn gained(game: &mut Game, target: u32) -> f64 {
    let read = |game: &Game| {
        let pressure = &game.cities[&target].pressure;
        pressure.get(FAITH).copied().unwrap_or(0.0)
    };
    let before = read(game);
    game.process_pressure(0);
    read(game) - before
}

#[cfg(any())]
fn an_online_city_exerts_two_four_with_a_holy_site_and_eight_as_a_holy_city() {
    let (mut game, source, target) = board(GameSpeed::Online);
    assert_eq!(gained(&mut game, target), 2.0);
    game.players[0].holy_city = Some(source);
    assert_eq!(gained(&mut game, target), 8.0);
    // The Holy Site adds nothing to a Holy City.
    city_state_unique_tests::install_district(&mut game, source, "holy_site");
    assert_eq!(gained(&mut game, target), 8.0);
    game.players[0].holy_city = None;
    assert_eq!(gained(&mut game, target), 4.0);
}

#[cfg(any())]
fn passive_pressure_follows_the_speed_and_a_trade_routes_does_not() {
    for (speed, city, holy_site) in [
        (GameSpeed::Online, 2.0, 4.0),
        (GameSpeed::Standard, 1.0, 2.0),
        (GameSpeed::Marathon, 1.0 / 3.0, 2.0 / 3.0),
    ] {
        let (mut game, source, target) = board(speed);
        let close = |got: f64, want: f64| assert!((got - want).abs() < 1e-9, "{got} not {want}");
        close(gained(&mut game, target), city);
        game.routes.push(TradeRoute {
            origin: source,
            dest: target,
            owner: 0,
            ends: 99,
        });
        close(gained(&mut game, target), city + 1.0);
        game.routes.clear();
        city_state_unique_tests::install_district(&mut game, source, "holy_site");
        close(gained(&mut game, target), holy_site);
    }
}

#[cfg(any())]
fn scripture_presses_a_quarter_harder_and_half_after_printing() {
    let (mut game, _, target) = board(GameSpeed::Online);
    game.players[0]
        .religion_beliefs
        .push(crate::name!("scripture"));
    game.players[0].techs.remove(&crate::name!("printing"));
    assert_eq!(gained(&mut game, target), 2.5);
    // The founder's Printing counts, whoever holds the city it presses on.
    game.players[1].techs.insert(crate::name!("printing"));
    assert_eq!(gained(&mut game, target), 2.5);
    game.players[0].techs.insert(crate::name!("printing"));
    assert_eq!(gained(&mut game, target), 3.0);
}

/// Hand `city` to `owner`, faith and all.
fn give(game: &mut Game, city: u32, owner: usize) {
    game.transfer_city(city, owner, false);
    let pressure = &mut game.cities.get_mut(&city).unwrap().pressure;
    pressure.clear();
    pressure.insert(FAITH.to_string(), 100.0);
}

#[cfg(any())]
fn scripture_is_the_founders_own_cities_and_itinerant_preachers_every_city_of_the_faith() {
    let (mut game, cities) = city_state_unique_tests::game_with_capitals(3, 89_052);
    game.game_speed = GameSpeed::Online;
    game.players[0].religion = Some(FAITH.to_string());
    game.players[0].religion_beliefs = vec![
        crate::name!("scripture"),
        crate::name!("itinerant_preachers"),
    ];
    let more = |game: &Game, city: u32| game.belief_pressure_pct(&game.cities[&city], FAITH);
    assert_eq!(more(&game, cities[0]), 25.0);
    // Scripture leaves out another player's city of the same faith, Printing or not.
    assert_eq!(more(&game, cities[1]), 0.0);
    game.players[1].techs.insert(crate::name!("printing"));
    assert_eq!(more(&game, cities[1]), 0.0);
    game.players[0].techs.insert(crate::name!("printing"));
    assert_eq!(more(&game, cities[0]), 50.0);
    // Itinerant Preachers go with the faith, whoever holds the city.
    let reached = |game: &Game, away: i32| {
        let mut game = game.clone();
        let from = game.cities[&cities[0]].pos;
        let at = |pos: &Pos| game.wdist(from, *pos) == away;
        let site = game.map.tiles.keys().copied().find(at).unwrap();
        game.cities.get_mut(&cities[1]).unwrap().pos = site;
        gained(&mut game, cities[1]) > 0.0
    };
    give(&mut game, cities[0], 2);
    assert_eq!(more(&game, cities[0]), 0.0);
    assert_eq!(
        [10, 13, 14].map(|away| reached(&game, away)),
        [true, true, false]
    );
    game.players[0].religion_beliefs.clear();
    assert_eq!([10, 11].map(|away| reached(&game, away)), [true, false]);
}

/// 252 readings of our cities beside a city whose religion had lost its founder
/// three turns before or more: the game showed a pressure a turn and added none in
/// 242 of them.
#[cfg(any())]
fn a_religion_presses_on_its_founders_turn_alone() {
    let (mut game, _, target) = board(GameSpeed::Online);
    let pressure = |game: &Game| game.cities[&target].pressure.get(FAITH).copied();
    let before = pressure(&game);
    game.process_pressure(1);
    assert_eq!(pressure(&game), before);
    game.process_pressure(0);
    assert_eq!(pressure(&game).unwrap() - before.unwrap_or(0.0), 2.0);
}

#[cfg(any())]
fn a_religious_alliance_adds_no_pressure_at_any_level() {
    let (mut game, source, target) = board(GameSpeed::Online);
    // The row's 20% is on the city screen alone. What is added leaves it out.
    game.players[1].religion = Some("allied_faith".to_string());
    game.players[0].holy_city = Some(source);
    game.cities.get_mut(&target).unwrap().pop = 10;
    let allied = |level: i32, pressure: &[(&str, f64)]| {
        let mut game = game.clone();
        for (a, b) in [(0, 1), (1, 0)] {
            let pact = AllianceState {
                kind: "religious".to_string(),
                points: 0.0,
                level,
                ends: 99,
            };
            game.players[a].alliances.insert(b, pact);
        }
        let row = &mut game.cities.get_mut(&target).unwrap().pressure;
        row.extend(
            pressure
                .iter()
                .map(|(faith, held)| (faith.to_string(), *held)),
        );
        gained(&mut game, target)
    };
    assert_eq!(allied(2, &[]), 8.0);
    assert_eq!(allied(3, &[]), 8.0);
    assert_eq!(allied(3, &[(FAITH, 300.0), ("allied_faith", 280.0)]), 8.0);
}

#[cfg(any())]
fn citadel_of_god_keeps_its_owners_faith_whole_and_strangers_from_gaining() {
    let (mut game, city, _) = board(GameSpeed::Online);
    game.players[1].religion = Some("theirs".to_string());
    game.players[0].governor_roster.insert(
        "moksha".to_string(),
        GovernorState {
            city: Some(city),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: ["citadel_of_god".to_string()].into(),
        },
    );
    game.turn = 10;
    game.sync_governor_cities(0);
    assert!(game.citadel_of_god(&game.cities[&city]));
    let pos = game.cities[&city].pos;
    let after = |game: &Game, winner: &str, loser: &str| {
        let mut game = game.clone();
        let rows = &mut game.cities.get_mut(&city).unwrap().pressure;
        for faith in [FAITH, "theirs", "third"] {
            rows.insert(faith.to_string(), 1_000.0);
        }
        game.religious_combat_pressure(Some((winner, 1)), loser, pos, 6, 250.0);
        [FAITH, "theirs", "third"].map(|faith| game.cities[&city].pressure[faith])
    };
    assert_eq!(after(&game, "theirs", FAITH), [1_000.0, 1_000.0, 1_000.0]);
    assert_eq!(after(&game, FAITH, "theirs"), [1_250.0, 750.0, 1_000.0]);
    assert_eq!(after(&game, "theirs", "third"), [1_000.0, 1_000.0, 750.0]);
    // With no religion of its own there is nothing to keep.
    game.players[0].religion = None;
    assert_eq!(after(&game, "theirs", FAITH), [750.0, 1_250.0, 1_000.0]);
}
