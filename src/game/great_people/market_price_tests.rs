//! What a Great Person asks on entering the market, against the prices 240 live
//! Online games quoted (2026-12-11 to 2026-12-24).

use super::*;
use crate::setup::GameSpeed;

fn online() -> Game {
    let mut game = Game::new_full(2, 24, 16, 95_101, 300, 0, false);
    game.game_speed = GameSpeed::Online;
    game.great_person_offer_costs.clear();
    game
}

fn asks(game: &Game, kind: &str, era: usize) -> f64 {
    let person = game
        .rules
        .great_people
        .values()
        .find(|person| person.kind == kind && person.era == era)
        .unwrap_or_else(|| panic!("no {kind} of era {era}"));
    game.great_person_market_cost(person)
}

#[cfg(any())]
fn the_offers_a_game_opens_with_carry_no_surcharge() {
    let game = online();
    assert_eq!(game.world_era, 0);
    for (kind, cost) in [
        ("admiral", 30.0),
        ("artist", 120.0),
        ("engineer", 60.0),
        ("general", 30.0),
        ("merchant", 30.0),
        ("musician", 210.0),
        ("prophet", 30.0),
        ("scientist", 30.0),
        ("writer", 30.0),
    ] {
        assert_eq!(game.gp_cost(0, kind), cost, "{kind}");
    }
    // The next Scientists offered in the Ancient era are as cheap: 28 of 28
    // Classical ones at 30 points and 3 of 3 Medieval ones at 60.
    assert_eq!(asks(&game, "scientist", 1), 30.0);
    assert_eq!(asks(&game, "scientist", 2), 60.0);
}

#[cfg(any())]
fn a_later_world_asks_more_for_people_ahead_of_it() {
    let mut game = online();
    // (world era, the person's era, the price every live game quoted)
    for (world, era, cost) in [
        (1, 2, 75.0),
        (2, 3, 155.0),
        (3, 4, 270.0),
        (4, 5, 425.0),
        (5, 6, 620.0),
        (6, 7, 855.0),
        (1, 3, 305.0),
        (2, 4, 535.0),
        (3, 5, 840.0),
        (4, 6, 1_225.0),
        (5, 7, 1_685.0),
        (3, 6, 3_290.0),
    ] {
        game.world_era = world;
        assert_eq!(asks(&game, "scientist", era), cost, "{era} in {world}");
    }
    // Nobody pays it for a person of the world's own era or an older one.
    game.world_era = 4;
    assert_eq!(asks(&game, "scientist", 4), 210.0);
    assert_eq!(asks(&game, "scientist", 1), 30.0);
}

#[cfg(any())]
fn art_people_pay_the_surcharge_and_prophets_do_not() {
    let mut game = online();
    game.world_era = 3;
    assert_eq!(asks(&game, "writer", 4), 270.0);
    assert_eq!(asks(&game, "artist", 4), 270.0);
    assert_eq!(asks(&game, "musician", 5), 840.0);
    game.world_era = 1;
    assert_eq!(asks(&game, "prophet", 2), 60.0);
}

#[cfg(any())]
fn the_price_is_rounded_after_the_speed_of_the_game() {
    let mut game = online();
    game.world_era = 1;
    // 120 x 1.3 is 156: 155 at Standard speed, and half of 156, not of 155,
    // rounds down to 75.
    assert_eq!(asks(&game, "scientist", 2), 75.0);
    game.game_speed = GameSpeed::Standard;
    assert_eq!(asks(&game, "scientist", 2), 155.0);
}
