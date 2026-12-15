use super::super::diplo_wonder_claim::DIPLO_WONDER_MAX_TURNS;
use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

/// The Mahabodhi Temple raised to the Statue of Liberty's four points, with
/// nothing invested: over the claim's 30-turn bar in the fixture's city, at
/// turn 150 so `diplo-seat-statue-harbor-2` gives a Science seat the claim,
/// with the turn limit far away.
fn statue_board() -> (Game, u32, Item) {
    let (mut game, city) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    std::sync::Arc::make_mut(&mut game.rules)
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap()
        .effects
        .insert("diplomatic_victory_points".to_string(), 4.0);
    let item = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == "mahabodhi_temple"))
        .expect("fixture: the four-point wonder is producible");
    game.turn = 150;
    // A far turn limit, so only the points decide; one test brings it close.
    game.max_turns = 1_000;
    (game, city, item)
}

/// A Science seat under the armed claim and the every-lane Statue road.
fn science_seat(counts: bool) -> AdvancedAi {
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_diplo_seat_statue_harbor_2();
    if counts {
        seat.enable_statue_claim_counts_to_twenty();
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
fn statue_claim_counts_to_twenty_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "statue-claim-counts-to-twenty",
        |ai| ai.statue_claim_counts_to_twenty,
    );
}

/// Our points now, the wonder's own, and two for each whole Congress
/// session (30 standard turns) before it lands.
#[cfg(any())]
fn the_points_at_landing_count_each_whole_session() {
    let (mut game, _, _) = statue_board();
    game.players[0].dvp = 10;
    let seat = science_seat(true);
    let session = game.standard_duration(STATUE_SESSION_STANDARD_TURNS) as f64;
    assert_eq!(seat.statue_points_at_landing(&game, 0, 4.0, 0.0), 14.0);
    assert_eq!(
        seat.statue_points_at_landing(&game, 0, 4.0, session - 1.0),
        14.0
    );
    assert_eq!(seat.statue_points_at_landing(&game, 0, 4.0, session), 16.0);
    assert_eq!(
        seat.statue_points_at_landing(&game, 0, 4.0, 2.5 * session),
        18.0
    );
}

/// The Science seat claims the four points past the bar exactly when they
/// make twenty as they land, and the claim then starts the wonder; one point
/// short, or without the tag, the bar stands as before.
#[cfg(any())]
fn a_science_seat_starts_the_statue_past_the_bar_when_it_makes_twenty() {
    let (mut game, city, statue) = statue_board();
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    game.players[0].dvp = 16;
    let plain = science_seat(false);
    assert!(
        plain.diplo_wonder_claim_on(&game),
        "fixture: the Science seat's claim is on"
    );
    assert!(
        plain.diplo_wonder_item(&game, 0, city, &plan).is_none(),
        "fixture: with nothing in, the wonder is over the 30-turn bar"
    );

    let seat = science_seat(true);
    let (item, points, turns) = seat
        .diplo_wonder_item(&game, 0, city, &plan)
        .expect("sixteen and four make twenty: the wonder is claimed past the bar");
    assert_eq!(item, statue);
    assert_eq!(points, 4.0);
    assert!(turns > DIPLO_WONDER_MAX_TURNS);
    let mut claimed = game.clone();
    seat.claim_diplo_wonder(&mut claimed, 0, &plan);
    assert!(statue_at_a_head(&claimed), "the claim starts it");
    let mut unclaimed = game.clone();
    plain.claim_diplo_wonder(&mut unclaimed, 0, &plan);
    assert!(!statue_at_a_head(&unclaimed), "without the tag it waits");

    // Exactly at twenty with the sessions before it lands, and not one short.
    let mut none = game.clone();
    none.players[0].dvp = 0;
    let from_nothing = seat.statue_points_at_landing(&none, 0, 4.0, turns) as i64;
    let at_twenty = crate::game::DIPLOMATIC_VICTORY_POINTS - from_nothing;
    let mut twenty = game.clone();
    twenty.players[0].dvp = at_twenty.max(0);
    assert!(seat.diplo_wonder_item(&twenty, 0, city, &plan).is_some());
    if at_twenty > 0 {
        let mut short = game.clone();
        short.players[0].dvp = at_twenty - 1;
        assert!(
            seat.diplo_wonder_item(&short, 0, city, &plan).is_none(),
            "nineteen at landing: the bar stands"
        );
    }
}

/// Nothing past the bar for a lesser wonder, with Diplomatic Victory off, or
/// when it would land after the turn limit.
#[cfg(any())]
fn only_a_four_point_wonder_that_lands_in_time_is_counted() {
    let (mut game, city, _) = statue_board();
    let plan = wonder_plan(GrandStrategy::Diplomacy, game.turn);
    game.players[0].dvp = 16;
    let mut seat = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_statue_claim_counts_to_twenty();
    let (_, _, turns) = seat
        .diplo_wonder_item(&game, 0, city, &plan)
        .expect("a Diplomacy seat counts too");
    assert!(turns > DIPLO_WONDER_MAX_TURNS);

    let mut lesser = game.clone();
    std::sync::Arc::make_mut(&mut lesser.rules)
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap()
        .effects
        .insert("diplomatic_victory_points".to_string(), 2.0);
    assert!(seat.diplo_wonder_item(&lesser, 0, city, &plan).is_none());

    let mut late = game.clone();
    late.max_turns = late.turn + 5;
    assert!(seat.diplo_wonder_item(&late, 0, city, &plan).is_none());

    assert!(!seat.statue_counts_to_twenty(&game, 0, 4.0, turns, turns - 1.0));
    assert!(seat.statue_counts_to_twenty(&game, 0, 4.0, turns, turns));
    let mut closed = game.clone();
    closed.victory_conditions.diplomatic = false;
    assert!(!seat.statue_counts_to_twenty(&closed, 0, 4.0, turns, f64::INFINITY));
}
