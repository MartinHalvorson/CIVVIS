//! `industrial-zone-in-the-producers` through the strategic controller: the
//! native opt-in, the delegated governor's lent threat, the strategic
//! governor's idle queue and review, and the culture-defense Theater
//! reservation. See `BasicAi::industrial_zone_in_the_producers`.
use super::*;
use crate::ai::industrial_zones::tests::{is_zone, producer_empire};

#[test]
fn industrial_zone_in_the_producers_is_a_native_opt_in_off_in_both_controllers() {
    super::test_support::opt_in_off_in_both_controllers("industrial-zone-in-the-producers", |ai| {
        assert_eq!(
            ai.industrial_zone_in_the_producers, ai.base.industrial_zone_in_the_producers,
            "the controller and its delegated governor agree"
        );
        ai.industrial_zone_in_the_producers
    });
}

fn plan(strategy: GrandStrategy, threatened: Option<u32>) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: threatened,
        desired_cities: 6,
        assessed_turn: 90,
        rush: false,
    }
}

fn controller(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.base.book_pos = 4;
    ai.base.w.city_target = 6.0;
    if gene {
        ai.enable_industrial_zone_in_the_producers();
    }
    ai
}

/// Through the delegated governor the most productive city opens its zone
/// under the gene, the plan's threatened city keeps the stock queue, and the
/// threat is lent for the call only.
#[test]
fn the_delegated_governor_opens_the_zone_but_not_in_the_threatened_city() {
    let (game, ranked) = producer_empire("PRODUCERDELEGATED", 93_101, 2);
    let top = ranked[0];
    let run = |gene: bool, threatened: Option<u32>| {
        let mut game = game.clone();
        let mut ai = controller(gene);
        ai.delegated_cities(&mut game, 0, &plan(GrandStrategy::Expansion, threatened));
        assert_eq!(
            ai.base.plan_threatened_city, None,
            "the lend ends with the call"
        );
        game.cities[&top].queue.first().cloned()
    };
    let stock = run(false, None);
    assert!(stock.is_some(), "the stock governor builds something");
    assert!(
        !is_zone(&game, &stock),
        "fixture: the stock queue is no zone: {stock:?}"
    );
    let gene = run(true, None);
    assert!(is_zone(&game, &gene), "the gene opens the zone: {gene:?}");
    assert_eq!(
        run(true, Some(top)),
        run(false, Some(top)),
        "threatened: the stock queue"
    );
}

/// The strategic governor's idle queue: under the gene the most productive
/// idle city starts its zone before the scorer fills it, and a queued zone
/// with nothing invested yet survives the review.
#[test]
fn the_strategic_governor_starts_and_keeps_the_zone() {
    let (game, ranked) = producer_empire("PRODUCERSTRATEGIC", 93_103, 2);
    let top = ranked[0];
    let run = |gene: bool, game: &Game| {
        let mut game = game.clone();
        let mut ai = controller(gene);
        ai.advanced_production(&mut game, 0, &plan(GrandStrategy::Conquest, None), false);
        game.cities[&top].queue.first().cloned()
    };
    let gene = run(true, &game);
    assert!(is_zone(&game, &gene), "the gene starts the zone: {gene:?}");
    let stock = run(false, &game);
    assert_ne!(stock, gene, "fixture: the scorer picks something else");
    // A zone queued with nothing invested: the scorer's review keeps it under
    // the gene.
    let mut queued = game.clone();
    queued.cities.get_mut(&top).unwrap().queue = vec![gene.clone().unwrap()];
    assert_eq!(run(true, &queued), gene, "the review keeps the queued zone");
    // A city attacked a turn ago no longer holds it for the review.
    let mut threatened = queued.clone();
    threatened.cities.get_mut(&top).unwrap().last_attacked = 89;
    assert!(!controller(true).base.industrial_zone_build_holds(
        &threatened,
        top,
        gene.as_ref().unwrap(),
        None
    ));
}
