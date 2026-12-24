use super::super::diplo_wonder_claim::DIPLO_WONDER_MAX_TURNS;
use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

/// The Mahabodhi Temple raised to the Statue of Liberty's four points, over
/// the claim's 30-turn bar in the fixture's city, on turn 150 with the turn
/// limit far away and no points yet.
fn statue_board() -> (Game, u32, Item) {
    let (mut game, city) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    // Forty-five turns of this city's work: past the bar, inside the patience.
    let production = game.city_yields(city).production;
    let wonder = std::sync::Arc::make_mut(&mut game.rules)
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap();
    wonder.cost = 45.0 * production;
    wonder
        .effects
        .insert("diplomatic_victory_points".to_string(), 4.0);
    let item = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == "mahabodhi_temple"))
        .expect("fixture: the four-point wonder is producible");
    game.turn = 150;
    game.max_turns = 1_000;
    game.players[0].dvp = 0;
    (game, city, item)
}

/// A Science seat under the armed claim and the every-lane Statue road.
fn science_seat(today: bool) -> AdvancedAi {
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_diplo_seat_statue_harbor_2();
    seat.enable_statue_claim_counts_to_twenty();
    if today {
        seat.enable_statue_starts_the_day_it_can();
    }
    seat
}

fn statue_at_a_head(g: &Game) -> bool {
    g.player_city_ids(0).into_iter().any(|cid| {
        matches!(
            g.cities[&cid].queue.first(),
            Some(Item::Wonder { wonder, .. }) if *wonder == "mahabodhi_temple"
        )
    })
}

#[cfg(any())]
fn statue_starts_the_day_it_can_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "statue-starts-the-day-it-can",
        |ai| ai.statue_starts_the_day_it_can,
    );
}

/// With no points yet the older rules wait; the gene starts it at once.
#[cfg(any())]
fn a_seat_far_from_twenty_starts_the_statue_past_the_bar() {
    let (game, city, statue) = statue_board();
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    let waits = science_seat(false);
    assert!(
        waits.diplo_wonder_claim_on(&game),
        "fixture: the claim is on"
    );
    assert!(waits.diplo_wonder_item(&game, 0, city, &plan).is_none());

    let seat = science_seat(true);
    let (item, points, turns) = seat
        .diplo_wonder_item(&game, 0, city, &plan)
        .expect("the wonder is claimed past the bar");
    assert_eq!((item, points), (statue, 4.0));
    assert!(turns > DIPLO_WONDER_MAX_TURNS);
    let mut claimed = game.clone();
    seat.claim_diplo_wonder(&mut claimed, 0, &plan);
    assert!(statue_at_a_head(&claimed), "the claim starts it");
}

/// Not past the turn limit, not past the patience, not for a lesser wonder,
/// not with Diplomatic Victory off.
#[cfg(any())]
fn it_must_land_in_time_and_count() {
    let (game, ..) = statue_board();
    let seat = science_seat(true);
    let patience = f64::from(game.standard_duration(STATUE_PATIENCE_STANDARD_TURNS));
    assert!(seat.statue_starts_today(&game, 4.0, patience, f64::INFINITY));
    assert!(!seat.statue_starts_today(&game, 4.0, patience + 1.0, f64::INFINITY));
    assert!(!seat.statue_starts_today(&game, 4.0, 40.0, 39.0));
    assert!(!seat.statue_starts_today(&game, 2.0, 40.0, f64::INFINITY));
    let mut closed = game.clone();
    closed.victory_conditions.diplomatic = false;
    assert!(!seat.statue_starts_today(&closed, 4.0, 40.0, f64::INFINITY));
    assert!(!science_seat(false).statue_starts_today(&game, 4.0, 40.0, f64::INFINITY));
}

/// A threatened city never starts it, gene or no gene.
#[cfg(any())]
fn a_threatened_city_still_does_not() {
    let (game, city, _) = statue_board();
    let mut plan = wonder_plan(GrandStrategy::Science, game.turn);
    plan.threatened_city = Some(city);
    assert!(science_seat(true)
        .diplo_wonder_item(&game, 0, city, &plan)
        .is_none());
}

/// Down to one city, the four points are still claimed; without the gene the
/// claim asks for three, even with sixteen points in hand.
#[cfg(any())]
fn an_empire_of_one_city_claims_it_too() {
    let (mut game, city, _) = statue_board();
    for other in game.player_city_ids(0) {
        if other != city {
            game.cities.remove(&other);
        }
    }
    assert_eq!(game.player_city_ids(0), vec![city]);
    game.players[0].dvp = 16;
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    assert!(science_seat(false)
        .diplo_wonder_item(&game, 0, city, &plan)
        .is_none());
    assert!(science_seat(true)
        .diplo_wonder_item(&game, 0, city, &plan)
        .is_some());
}
