use super::super::{GrandStrategy, VictoryTarget};
use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::commercial_hub::tests::emperor_empire;
use crate::name::Name;

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 70,
        rush: false,
    }
}

/// `trade-district-follows-the-campus`'s seat past its opening book, with the
/// producer claim and this gene as asked.
fn controller(producer_claim: bool, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.base.book_pos = 4;
    ai.base.w.city_target = 6.0;
    ai.enable_trade_district_follows_the_campus();
    if producer_claim {
        ai.enable_industrial_zone_claims_the_producer_queue();
    }
    if gene {
        ai.enable_trade_district_spares_the_claimed_zone();
    }
    ai
}

/// The six-city Emperor shape at turn 70 Online, every city a Campus and its
/// Library, every queue a Settler, except the last city: an Industrial Zone
/// with nothing in it, the head the trade claim takes in
/// `an_unstarted_industrial_zone_waits_and_the_kept_heads_keep`.
fn zone_board() -> (Game, Vec<u32>, Item) {
    let (mut game, ranked) = emperor_empire("TRADESPARES", 96_301);
    let settler = Item::Unit {
        unit: Name::new("settler"),
    };
    for cid in &ranked {
        game.cities.get_mut(cid).unwrap().queue = vec![settler.clone()];
    }
    game.players[0].techs.insert(Name::new("apprenticeship"));
    game.players[0].gold = 1_000.0;
    let site = game
        .district_sites(ranked[5], Name::new("industrial_zone"))
        .into_iter()
        .next()
        .expect("an Industrial Zone site");
    let zone = Item::District {
        district: Name::new("industrial_zone"),
        pos: site,
    };
    game.cities.get_mut(&ranked[5]).unwrap().queue = vec![zone.clone()];
    (game, ranked, zone)
}

fn heads(game: &Game, ranked: &[u32]) -> Vec<Option<Item>> {
    ranked
        .iter()
        .map(|cid| game.cities[cid].queue.first().cloned())
        .collect()
}

#[cfg(any())]
fn trade_district_spares_the_claimed_zone_is_opt_in() {
    opt_in_off_in_both_controllers("trade-district-spares-the-claimed-zone", |ai| {
        ai.trade_district_spares_the_claimed_zone
    });
}

#[cfg(any())]
fn a_zone_the_producer_claim_holds_keeps_its_queue() {
    let (mut game, ranked, zone) = zone_board();
    let ai = controller(true, true);
    assert!(
        ai.producer_zone_claim_holds(&game, 0, ranked[5], &plan(), &zone),
        "the producer claim holds the zone"
    );
    let before = heads(&game, &ranked);
    for _ in 0..3 {
        ai.claim_trade_district(&mut game, 0, &plan());
    }
    assert_eq!(heads(&game, &ranked), before, "every head keeps its queue");
}

#[cfg(any())]
fn off_or_without_the_producer_claim_the_zone_gives_way() {
    for (producer_claim, gene) in [(true, false), (false, true)] {
        let (mut game, ranked, zone) = zone_board();
        let ai = controller(producer_claim, gene);
        for _ in 0..3 {
            ai.claim_trade_district(&mut game, 0, &plan());
        }
        let after = heads(&game, &ranked);
        assert_ne!(after[5], Some(zone), "{producer_claim} {gene}");
        let trade_district = matches!(&after[5], Some(Item::District { district, .. })
            if matches!(game.district_family(*district).as_str(), "commercial_hub" | "harbor"));
        assert!(trade_district, "{producer_claim} {gene}: {after:?}");
    }
}

#[cfg(any())]
fn only_a_held_zone_is_spared() {
    let (game, ranked, zone) = zone_board();
    let ai = controller(true, true);
    let settler = Item::Unit {
        unit: Name::new("settler"),
    };
    assert!(ai.trade_claim_spares_the_zone(&game, 0, ranked[5], &plan(), &zone));
    assert!(!ai.trade_claim_spares_the_zone(&game, 0, ranked[5], &plan(), &settler));
    let threatened = StrategicPlan {
        threatened_city: Some(ranked[5]),
        ..plan()
    };
    assert!(!ai.trade_claim_spares_the_zone(&game, 0, ranked[5], &threatened, &zone));
}
