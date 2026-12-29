//! What goes into a study, what waits, and what home tourists are counted from.
use super::*;

fn empire() -> Game {
    let mut game = Game::new_full(2, 24, 16, 730_102, 250, 0, false);
    game.players[0].civ = "Rome".into();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.world_era = game.rules.civics["feudalism"].era;
    game.players[0].civics.extend(
        ["code_of_laws", "craftsmanship", "early_empire"]
            .into_iter()
            .chain(["state_workforce", "defensive_tactics", "foreign_trade"])
            .map(Name::new),
    );
    game
}

#[cfg(any())]
fn a_windfall_of_culture_counts_only_as_civics_take_it() {
    let mut game = empire();
    let price = game.civic_cost("feudalism");
    game.do_civic(0, "feudalism").unwrap();
    game.study_with_culture(0, 1_000.0);
    assert_eq!(game.players[0].civic_progress, price);
    assert_eq!(game.players[0].civic_overflow, 1_000.0 - price);
    assert_eq!(game.players[0].culture_lifetime, price, "the rest waits");

    // Another choice takes what waits and leaves the first one paid.
    game.do_civic(0, "games_recreation").unwrap();
    let second = game.civic_cost("games_recreation");
    assert_eq!(game.players[0].civic_progress, second);
    assert_eq!(game.players[0].culture_lifetime, price + second);
    assert_eq!(game.banked_culture(0, crate::name!("feudalism")), price);
}

#[cfg(any())]
fn with_nothing_under_study_a_yield_waits_uncounted() {
    let mut game = empire();
    game.study_with_culture(0, 40.0);
    game.study_with_science(0, 30.0);
    assert_eq!(game.players[0].civic_overflow, 40.0);
    assert_eq!(game.players[0].research_overflow, 30.0);
    assert_eq!(game.players[0].culture_lifetime, 0.0);
    game.do_civic(0, "feudalism").unwrap();
    assert_eq!(game.players[0].culture_lifetime, 40.0);
    assert_eq!(game.players[0].civic_overflow, 0.0);
}

#[cfg(any())]
fn a_boost_pays_no_more_than_the_study_still_asks() {
    let mut game = empire();
    let civic = crate::name!("feudalism");
    let price = game.civic_cost("feudalism");
    game.do_civic(0, "feudalism").unwrap();
    game.study_with_culture(0, price - 10.0);
    game.grant_civic_inspiration(0, civic);
    assert_eq!(game.players[0].civic_progress, price);
    assert_eq!(game.players[0].civic_overflow, 0.0);
    assert_eq!(game.players[0].culture_lifetime, price);

    let tech = crate::name!("pottery");
    let price = game.tech_cost("pottery");
    game.begin_research(0, "pottery");
    game.study_with_science(0, price - 3.0);
    game.grant_eureka(0, tech);
    assert_eq!(game.players[0].research_progress, price);
    assert_eq!(game.players[0].research_overflow, 0.0);
}

/// Medieval Faires on turn 91 of civvis-20261223T065253Z: 202 Culture held
/// when the era cut its price to 168, and 34 of them went to the next civic.
#[cfg(any())]
fn a_study_whose_price_fell_hands_back_what_it_holds_too_much() {
    let mut game = empire();
    let price = game.civic_cost("feudalism");
    game.do_civic(0, "feudalism").unwrap();
    game.study_with_culture(0, price - 1.0);
    game.world_era += 1;
    let cheaper = game.civic_cost("feudalism");
    assert!(cheaper < price - 1.0);
    game.study_with_culture(0, 5.0);
    assert_eq!(game.players[0].civic_progress, price - 1.0);
    assert_eq!(game.players[0].civic_overflow, 5.0);
    assert_eq!(game.players[0].culture_lifetime, price - 1.0);
}
