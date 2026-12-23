use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

/// A city that can finish the two-point Mahabodhi Temple in a few turns, with
/// the turn limit far away and `dvp` points in hand.
fn board(dvp: i64) -> (Game, u32, Item) {
    let (mut game, city) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    let production = game.city_yields(city).production;
    std::sync::Arc::make_mut(&mut game.rules)
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap()
        .cost = 10.0 * production;
    let item = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == "mahabodhi_temple"))
        .expect("fixture: the Mahabodhi Temple is producible");
    game.turn = 130;
    game.max_turns = 1_000;
    game.players[0].dvp = dvp;
    (game, city, item)
}

/// A Science seat under the armed claim and the every-lane Statue road.
fn science_seat(last_points: bool) -> AdvancedAi {
    let mut seat = AdvancedAi::targeting(VictoryTarget::Science);
    seat.enable_diplo_seat_wonder_claim();
    seat.enable_diplo_seat_statue_harbor_2();
    if last_points {
        seat.enable_last_points_take_any_wonder();
    }
    seat
}

fn claims(seat: &AdvancedAi, game: &Game, plan: &StrategicPlan) -> bool {
    let mut after = game.clone();
    seat.claim_last_points_wonder(&mut after, 0, plan);
    after.player_city_ids(0).into_iter().any(|cid| {
        after.cities[&cid]
            .queue
            .first()
            .is_some_and(|head| diplomatic_points(&after, head) > 0.0)
    })
}

#[test]
fn last_points_take_any_wonder_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "last-points-take-any-wonder",
        |ai| ai.last_points_take_any_wonder,
    );
}

/// From fourteen points a Science seat takes the two-point wonder, and keeps
/// it at the head; with fewer, or with the gene off, it does not.
#[test]
fn a_science_seat_near_twenty_takes_the_lesser_wonder() {
    let (game, city, item) = board(LAST_POINTS_FROM);
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    assert!(science_seat(false).diplo_wonder_claim_on(&game));
    assert!(!claims(&science_seat(false), &game, &plan), "off: nothing");
    let seat = science_seat(true);
    let mut after = game.clone();
    seat.claim_last_points_wonder(&mut after, 0, &plan);
    assert_eq!(after.cities[&city].queue.first(), Some(&item));
    assert!(seat.diplo_wonder_holds(&after, 0, city, &plan, &item));

    let (early, ..) = board(LAST_POINTS_FROM - 1);
    assert!(!claims(&seat, &early, &plan), "too far from twenty");
}

/// Not with the Diplomatic victory off, not past the turn limit, not in a
/// threatened or freshly struck city.
#[test]
fn it_must_count_land_in_time_and_be_safe() {
    let (game, city, _) = board(17);
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    let seat = science_seat(true);
    assert!(claims(&seat, &game, &plan));

    let mut closed = game.clone();
    closed.victory_conditions.diplomatic = false;
    assert!(!claims(&seat, &closed, &plan));

    let mut late = game.clone();
    late.max_turns = late.turn + 5;
    assert!(!claims(&seat, &late, &plan));

    let threatened = StrategicPlan {
        threatened_city: Some(city),
        ..plan.clone()
    };
    assert!(!claims(&seat, &game, &threatened));

    let mut struck = game.clone();
    struck.cities.get_mut(&city).unwrap().last_attacked = struck.turn - 1;
    assert!(!claims(&seat, &struck, &plan));
}

/// One lesser wonder at a time, and it does not stop the Statue's claim.
#[test]
fn a_lesser_wonder_leaves_room_for_the_statue() {
    let (mut game, city, item) = board(17);
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    let seat = science_seat(true);
    seat.claim_last_points_wonder(&mut game, 0, &plan);
    assert_eq!(game.cities[&city].queue.first(), Some(&item));
    let before = game.clone();
    seat.claim_last_points_wonder(&mut game, 0, &plan);
    for cid in game.player_city_ids(0) {
        assert_eq!(game.cities[&cid].queue, before.cities[&cid].queue);
    }
    assert!(!seat.point_wonder_bars_the_statue(2.0));
    assert!(seat.point_wonder_bars_the_statue(4.0));
    assert!(!seat.point_wonder_bars_the_statue(0.0));
    let plain = science_seat(false);
    assert!(plain.point_wonder_bars_the_statue(2.0));
}

/// A Harbor city is kept for the Statue while nobody of ours builds it.
#[test]
fn the_statues_city_is_kept_for_the_statue() {
    let (game, city, _) = board(17);
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    let seat = science_seat(true);
    assert!(AdvancedAi::statue_still_open(&game), "fixture: it is open");
    assert!(!seat.last_points_city_is_busy(&game, 0, city, &plan, true, false));
    let mut harbor = game.clone();
    let pos = harbor.cities[&city].pos;
    harbor
        .cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("harbor"), pos);
    assert!(seat.last_points_city_is_busy(&harbor, 0, city, &plan, true, false));
    assert!(!seat.last_points_city_is_busy(&harbor, 0, city, &plan, false, false));
}
