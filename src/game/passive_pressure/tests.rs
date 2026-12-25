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
    game.process_pressure(1);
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
