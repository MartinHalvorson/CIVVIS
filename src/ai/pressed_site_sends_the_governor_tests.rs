//! `pressed-site-sends-the-governor`: the forecast counts a free Governor,
//! and a pressed colony takes it at once.

use super::*;
use crate::ai::advanced::SiteForecast;
use crate::game::{GovernorState, NativeSettlementPressure};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Our capital and two candidate sites four and five tiles away, with no
/// Governor yet.
fn board() -> (Game, u32, Pos, Pos) {
    let mut game = Game::new_full(2, 30, 20, 918, 250, 0, false);
    game.clear_mirror_cities();
    let land: Vec<Pos> = game
        .map
        .tiles
        .values()
        .filter(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
        .map(|tile| tile.pos)
        .collect();
    let home = land[0];
    let capital = game.found_city_for(0, home, None);
    game.cities.get_mut(&capital).unwrap().loyalty = 100.0;
    let near = *land
        .iter()
        .find(|site| game.wdist(home, **site) == 4)
        .expect("a site four tiles away");
    let far = *land
        .iter()
        .find(|site| game.wdist(home, **site) == 5 && game.wdist(near, **site) >= 4)
        .expect("a second site five tiles away");
    (game, capital, near, far)
}

/// Native nearby-city readings that leave `mild` losing about 3 Loyalty a
/// turn at founding and `severe` about 12, measured through the forecast.
fn press(game: &mut Game, mild: Pos, severe: Pos) {
    let reading = |game: &mut Game, plots: Vec<(Pos, f64)>| {
        game.observed_settlement_loyalty = Some(Arc::new(NativeSettlementPressure {
            player: 0,
            turn: game.turn,
            plots,
        }));
    };
    reading(game, vec![(mild, -20.0), (severe, -20.0)]);
    // The reading replaces only the nearby-city term, so the rest of the
    // site's rate is what -20 leaves plus 20.
    let rest = |game: &Game, site: Pos| {
        AdvancedAi::site_forecast_revolt(game, 0, site, &SiteForecast::new())
            .expect("a -20 reading revolts")
            .0
            + 20.0
    };
    let (mild_rest, severe_rest) = (rest(game, mild), rest(game, severe));
    reading(
        game,
        vec![
            (mild, (-3.0 - mild_rest).clamp(-20.0, 20.0)),
            (severe, (-12.0 - severe_rest).clamp(-20.0, 20.0)),
        ],
    );
    let rate =
        |site| AdvancedAi::site_forecast_revolt(game, 0, site, &SiteForecast::new()).map(|r| r.0);
    assert!(
        rate(mild).is_some_and(|r| (-6.0..0.0).contains(&r)),
        "{:?}",
        rate(mild)
    );
    assert!(rate(severe).is_some_and(|r| r < -6.0), "{:?}", rate(severe));
}

/// Seat `governor` in `city` and establish it.
fn seat(game: &mut Game, governor: &str, city: Option<u32>) {
    game.players[0].governor_roster.insert(
        governor.into(),
        GovernorState {
            city,
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    if let Some(city) = city {
        game.players[0].governors.push(city);
    }
}

fn observe_rate(game: &mut Game, city: u32, rate: f64) {
    Arc::make_mut(&mut game.observed_city_loyalty_per_turn).insert(city, rate);
}

fn advanced(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if on {
        ai.enable_pressed_site_sends_the_governor();
    } else {
        ai.disable_pressed_site_sends_the_governor();
    }
    ai
}

/// Whether the frontier verdict refuses `site` for its Loyalty forecast.
/// Other tests of the site (fog, a hidden border) are not this gene's.
fn refused_for_loyalty(ai: &AdvancedAi, game: &Game, site: Pos) -> bool {
    ai.settle_site_frontier_loyalty_verdict_with(game, 0, site, &SiteForecast::new())
        .is_some_and(|why| why.contains("Loyalty a turn"))
}

#[cfg(any())]
fn the_gene_ships_off_and_is_registered() {
    assert!(!BasicAi::new().pressed_site_sends_the_governor);
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "pressed-site-sends-the-governor",
        |ai| ai.pressed_site_sends_the_governor_on(),
    );
}

#[cfg(any())]
fn a_free_governor_holds_a_mildly_pressed_site_and_not_a_doomed_one() {
    let (mut game, capital, mild, severe) = board();
    press(&mut game, mild, severe);
    seat(&mut game, "magnus", Some(capital));
    observe_rate(&mut game, capital, 20.0);

    let off = advanced(false);
    assert!(refused_for_loyalty(&off, &game, mild));
    assert!(off
        .unheld_site_revolt(&game, 0, mild, &SiteForecast::new())
        .is_some());

    let on = advanced(true);
    assert!(!refused_for_loyalty(&on, &game, mild));
    assert!(on
        .unheld_site_revolt(&game, 0, mild, &SiteForecast::new())
        .is_none());
    // Twelve a turn is more than a Governor gives back.
    assert!(refused_for_loyalty(&on, &game, severe));
}

#[cfg(any())]
fn an_unassigned_governor_is_free_too() {
    let (mut game, _capital, mild, severe) = board();
    press(&mut game, mild, severe);
    seat(&mut game, "liang", None);
    assert!(!refused_for_loyalty(&advanced(true), &game, mild));
}

#[cfg(any())]
fn no_governor_or_none_to_spare_keeps_the_refusal() {
    let (mut game, capital, mild, severe) = board();
    press(&mut game, mild, severe);
    let on = advanced(true);
    // No Governor appointed yet.
    assert!(refused_for_loyalty(&on, &game, mild));
    // The only Governor sits in a capital that needs its 8.
    seat(&mut game, "magnus", Some(capital));
    observe_rate(&mut game, capital, 5.0);
    assert!(refused_for_loyalty(&on, &game, mild));
    // Or that has less than 90 Loyalty in hand.
    observe_rate(&mut game, capital, 20.0);
    game.cities.get_mut(&capital).unwrap().loyalty = 85.0;
    assert!(refused_for_loyalty(&on, &game, mild));
}

#[cfg(any())]
fn a_city_already_losing_loyalty_is_owed_the_free_governor_first() {
    let (mut game, capital, mild, severe) = board();
    press(&mut game, mild, severe);
    seat(&mut game, "magnus", Some(capital));
    observe_rate(&mut game, capital, 20.0);
    let colony = game.found_city_for(0, severe, None);
    observe_rate(&mut game, colony, -2.0);
    let on = advanced(true);
    assert!(refused_for_loyalty(&on, &game, mild));
    // Once that city holds, the Governor is free for the site again.
    observe_rate(&mut game, colony, 1.0);
    assert!(!refused_for_loyalty(&on, &game, mild));
}

/// A capital with an established Governor and a new colony four tiles away
/// losing 3 a turn at 97 Loyalty.
fn colony_board() -> (Game, u32, u32) {
    let (mut game, capital, near, _) = board();
    let colony = game.found_city_for(0, near, None);
    seat(&mut game, "magnus", Some(capital));
    observe_rate(&mut game, capital, 20.0);
    observe_rate(&mut game, colony, -3.0);
    game.cities.get_mut(&capital).unwrap().loyalty = 100.0;
    game.cities.get_mut(&colony).unwrap().loyalty = 97.0;
    game.cities.get_mut(&colony).unwrap().pop = 1;
    (game, capital, colony)
}

fn governor_city(game: &Game) -> Option<u32> {
    game.players[0]
        .governor_roster
        .get("magnus")
        .and_then(|state| state.city)
}

fn alarmed(on: bool) -> BasicAi {
    let mut ai = BasicAi::new();
    ai.loyalty_rate_alarm = true;
    ai.pressed_site_sends_the_governor = on;
    ai
}

#[cfg(any())]
fn a_pressed_colony_takes_the_seated_governor_at_once() {
    let (mut game, capital, colony) = colony_board();
    // The ordinary rule waits for a 20-Loyalty gap.
    assert!(!alarmed(false).reassign_governor_for_loyalty(&mut game, 0));
    assert_eq!(governor_city(&game), Some(capital));
    assert!(alarmed(true).reassign_governor_for_loyalty(&mut game, 0));
    assert_eq!(governor_city(&game), Some(colony));
}

#[cfg(any())]
fn a_grown_city_or_a_city_that_needs_its_governor_keeps_the_rule() {
    let (mut game, capital, colony) = colony_board();
    game.cities.get_mut(&colony).unwrap().pop = PRESSED_CITY_MAX_POP + 1;
    assert!(!alarmed(true).reassign_governor_for_loyalty(&mut game, 0));
    assert_eq!(governor_city(&game), Some(capital));

    let (mut game, capital, _colony) = colony_board();
    observe_rate(&mut game, capital, 6.0);
    assert!(!alarmed(true).reassign_governor_for_loyalty(&mut game, 0));
    assert_eq!(governor_city(&game), Some(capital));

    let (mut game, capital, colony) = colony_board();
    observe_rate(&mut game, colony, -0.5);
    assert!(!alarmed(true).reassign_governor_for_loyalty(&mut game, 0));
    assert_eq!(governor_city(&game), Some(capital));
}
