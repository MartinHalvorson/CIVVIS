use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

/// The Mahabodhi Temple raised to the Statue of Liberty's four points, twenty
/// turns of the fixture city's work, on turn 150 at Standard speed (the
/// Statue's road opens at 135).
fn statue_board() -> (Game, u32) {
    let (mut game, city) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    let production = game.city_yields(city).production;
    let wonder = std::sync::Arc::make_mut(&mut game.rules)
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap();
    wonder.cost = 20.0 * production;
    wonder
        .effects
        .insert("diplomatic_victory_points".to_string(), 4.0);
    game.turn = 150;
    game.max_turns = 1_000;
    (game, city)
}

/// The three assignments the older road leaves out: none, Domination, Score.
fn seats(on: bool) -> Vec<AdvancedAi> {
    [
        AdvancedAi::new(),
        AdvancedAi::targeting(VictoryTarget::Domination),
        AdvancedAi::targeting(VictoryTarget::Score),
    ]
    .into_iter()
    .map(|mut seat| {
        seat.enable_diplo_seat_wonder_claim();
        seat.enable_diplo_seat_statue_harbor_2();
        if on {
            seat.enable_every_seat_takes_the_statue();
        }
        seat
    })
    .collect()
}

fn claims(seat: &AdvancedAi, game: &Game) -> bool {
    let mut game = game.clone();
    let plan = wonder_plan(GrandStrategy::Science, game.turn);
    seat.claim_diplo_wonder(&mut game, 0, &plan);
    let started = game.player_city_ids(0).into_iter().any(|cid| {
        matches!(
            game.cities[&cid].queue.first(),
            Some(Item::Wonder { wonder, .. }) if *wonder == "mahabodhi_temple"
        )
    });
    started
}

#[test]
fn every_seat_takes_the_statue_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "every-seat-takes-the-statue",
        |ai| ai.every_seat_takes_the_statue,
    );
}

/// Each of the three seats claims the four points with the gene, none of them
/// without it.
#[test]
fn unassigned_domination_and_score_seats_claim_the_statue() {
    let (game, _) = statue_board();
    for (index, seat) in seats(true).iter().enumerate() {
        assert!(seat.statue_harbor_seat(&game), "seat {index}");
        assert!(claims(seat, &game), "seat {index}: with the gene");
    }
    for (index, seat) in seats(false).iter().enumerate() {
        assert!(!seat.statue_harbor_seat(&game), "seat {index}");
        assert!(!claims(seat, &game), "seat {index}: without it");
    }
}

/// Not with Diplomatic Victory off, not before the road's turn, not without
/// the road's own gene, and never a lesser wonder.
#[test]
fn the_roads_own_conditions_stand() {
    let (game, _) = statue_board();
    let mut closed = game.clone();
    closed.victory_conditions.diplomatic = false;
    let mut early = game.clone();
    early.turn = 134;
    let mut lesser = game.clone();
    std::sync::Arc::make_mut(&mut lesser.rules)
        .wonders
        .get_mut("mahabodhi_temple")
        .unwrap()
        .effects
        .insert("diplomatic_victory_points".to_string(), 2.0);
    for (index, seat) in seats(true).into_iter().enumerate() {
        assert!(!claims(&seat, &closed), "seat {index}: victory off");
        assert!(!claims(&seat, &early), "seat {index}: a turn early");
        assert!(!claims(&seat, &lesser), "seat {index}: two points");
        let mut bare = seat;
        bare.disable_diplo_seat_statue_harbor_2();
        assert!(!claims(&bare, &game), "seat {index}: no road");
    }
}
