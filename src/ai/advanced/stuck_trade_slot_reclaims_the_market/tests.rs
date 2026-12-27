//! `stuck-trade-slot-reclaims-the-market`: unit tests.
use super::*;
use crate::ai::commercial_hub::tests::emperor_empire;
use crate::game::install_test_district;
use crate::rules::Yields;
use std::sync::Arc;

const TAG: &str = "stuck-trade-slot-reclaims-the-market:";

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 70,
    }
}

fn building(kind: &str) -> Item {
    Item::Building {
        building: Name::new(kind),
    }
}

fn unit(kind: &str) -> Item {
    Item::Unit {
        unit: Name::new(kind),
    }
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.base.book_pos = 4;
    if gene {
        ai.enable_stuck_trade_slot_reclaims_the_market();
    }
    ai
}

/// Set `cid`'s Production to `production` a turn.
fn set_production(g: &mut Game, cid: u32, production: f64) {
    Arc::make_mut(&mut g.observed_city_yield_adjustments).remove(&cid);
    let base = g.city_yields(cid).production;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        Yields {
            production: production - base,
            ..Default::default()
        },
    );
}

/// The six-city shape at turn 70 Online (Currency in hand), at peace, trade
/// capacity `capacity`, every city making 20 Production with `head` queued,
/// and a standing Commercial Hub in each of `hubs` (ranks).
fn empire(tag: &str, capacity: i64, head: &Item, hubs: &[usize]) -> (Game, Vec<u32>) {
    let (mut g, ranked) = emperor_empire(tag, 61_204);
    Arc::make_mut(&mut g.observed_trade_capacity).insert(0, capacity);
    for cid in &ranked {
        g.cities.get_mut(cid).unwrap().queue = vec![head.clone()];
        set_production(&mut g, *cid, 20.0);
    }
    for rank in hubs {
        install_test_district(&mut g, ranked[*rank], "commercial_hub");
    }
    (g, ranked)
}

fn heads(g: &Game, ranked: &[u32]) -> Vec<Option<Item>> {
    ranked
        .iter()
        .map(|cid| g.cities[cid].queue.first().cloned())
        .collect()
}

/// Run the claim with a recording journal and return its thoughts' details.
fn claim(ai: &mut AdvancedAi, g: &mut Game) -> Vec<String> {
    let journal = crate::reasoning::Journal::recording();
    journal.begin_turn(g.turn, 0);
    ai.attach_journal(journal.handle());
    ai.claim_stuck_trade_slot_market(g, 0, &plan());
    journal
        .since(0)
        .thoughts
        .into_iter()
        .map(|thought| thought.detail)
        .collect()
}

#[test]
fn stuck_trade_slot_reclaims_the_market_is_an_opt_in_off_in_both_controllers() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "stuck-trade-slot-reclaims-the-market",
        |ai| ai.stuck_trade_slot_reclaims_the_market,
    );
}

#[test]
fn the_shortfall_is_one_slot_per_three_cities_past_foreign_trade() {
    let (mut g, _) = empire("STUCKSLOTFLOOR", 1, &building("amphitheater"), &[]);
    // Six cities want 1 + 2 slots.
    assert_eq!(AdvancedAi::stuck_trade_slot_shortfall(&g, 0), 2);
    Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 3);
    assert_eq!(AdvancedAi::stuck_trade_slot_shortfall(&g, 0), 0);
    // No Foreign Trade slot yet: nothing to fill.
    Arc::make_mut(&mut g.observed_trade_capacity).insert(0, 0);
    assert_eq!(AdvancedAi::stuck_trade_slot_shortfall(&g, 0), 0);
}

/// The live shape: a standing Hub whose Market a Theater building displaced.
/// Off, the Amphitheater keeps the head; on, the Market takes it back.
#[test]
fn a_standing_hub_takes_its_market_back_from_a_theater_building() {
    let amphitheater = building("amphitheater");
    let (mut off_game, ranked) = empire("STUCKSLOTMARKET", 1, &amphitheater, &[1]);
    let mut on_game = off_game.clone();
    assert!(on_game.can_produce(0, ranked[1], &building("market")));

    claim(&mut seat(false), &mut off_game);
    assert_eq!(heads(&off_game, &ranked)[1], Some(amphitheater.clone()));

    let lines = claim(&mut seat(true), &mut on_game);
    let after = heads(&on_game, &ranked);
    assert_eq!(after[1], Some(building("market")), "{after:?}");
    for rank in [0, 2, 3, 4, 5] {
        assert_eq!(after[rank], Some(amphitheater.clone()), "rank {rank}");
    }
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with(TAG) && line.contains("capacity 1 for 6 cities")),
        "{lines:?}"
    );
}

#[test]
fn a_filled_floor_leaves_every_queue_alone() {
    let amphitheater = building("amphitheater");
    let (mut g, ranked) = empire("STUCKSLOTFULL", 3, &amphitheater, &[1, 2]);
    let lines = claim(&mut seat(true), &mut g);
    assert!(heads(&g, &ranked)
        .iter()
        .all(|h| h.as_ref() == Some(&amphitheater)));
    assert!(lines.is_empty(), "{lines:?}");
}

/// Three standing Hubs, two slots short: two Markets, the third waits.
#[test]
fn it_claims_no_more_markets_than_the_capacity_is_short() {
    let amphitheater = building("amphitheater");
    let (mut g, ranked) = empire("STUCKSLOTCOUNT", 1, &amphitheater, &[1, 2, 3]);
    claim(&mut seat(true), &mut g);
    let markets = heads(&g, &ranked)
        .into_iter()
        .filter(|h| h.as_ref() == Some(&building("market")))
        .count();
    assert_eq!(markets, 2);
}

/// Soldiers, Traders, Walls and anything finishing this turn keep the head;
/// a Settler or a district gives way.
#[test]
fn defence_traders_and_finishing_work_keep_their_queue() {
    let ai = seat(true);
    let (g, ranked) = empire("STUCKSLOTKEPT", 1, &unit("warrior"), &[1]);
    let cid = ranked[1];
    for kept in [
        unit("warrior"),
        unit("trader"),
        building("walls"),
        building("granary"),
    ] {
        assert!(
            !ai.stuck_market_passes(&g, 0, cid, &plan(), &kept),
            "{kept:?}"
        );
    }
    // A Settler gives way, unless it finishes this turn.
    set_production_and_check_finishing(&ai, g.clone(), cid);
    assert!(ai.stuck_market_passes(&g, 0, cid, &plan(), &unit("settler")));
    let pos = g.cities[&cid].pos;
    let district = Item::District {
        district: crate::name!("theater_square"),
        pos,
    };
    assert!(ai.stuck_market_passes(&g, 0, cid, &plan(), &district));
}

fn set_production_and_check_finishing(ai: &AdvancedAi, mut g: Game, cid: u32) {
    let settler = unit("settler");
    assert!(ai.stuck_market_passes(&g, 0, cid, &plan(), &settler));
    set_production(&mut g, cid, 10_000.0);
    assert!(
        !ai.stuck_market_passes(&g, 0, cid, &plan(), &settler),
        "a head finishing this turn keeps the queue"
    );
}

/// The plan's threatened city keeps its queue.
#[test]
fn the_threatened_city_keeps_its_queue() {
    let amphitheater = building("amphitheater");
    let (mut g, ranked) = empire("STUCKSLOTTHREAT", 1, &amphitheater, &[1]);
    let mut threatened = plan();
    threatened.threatened_city = Some(ranked[1]);
    seat(true).claim_stuck_trade_slot_market(&mut g, 0, &threatened);
    assert_eq!(heads(&g, &ranked)[1], Some(amphitheater));
}

#[test]
fn trade_hub_in_half_the_empire_raises_floor_at_four_plus_cities_and_respects_legacy_and_frozen() {
    let amphitheater = building("amphitheater");
    // 6-city empire at trade capacity 3 with 3 standing Hubs (two have filled
    // the 1-per-3 floor; the third sits without a Market).
    let (mut g, ranked) = empire("TRADEHALF", 3, &amphitheater, &[1, 2, 3]);

    // Off by default, legacy, and frozen rivals see 0 shortfall at capacity 3.
    let mut off = seat(true);
    off.enable_trade_district_before_the_library();
    assert_eq!(off.stuck_trade_slot_shortfall_for_seat(&g, 0), 0);
    assert_eq!(off.trade_floor_districts(6), 2);
    assert_eq!(off.trade_floor_districts(3), 1);

    let mut legacy = AdvancedAi::legacy();
    legacy.enable_stuck_trade_slot_reclaims_the_market();
    assert_eq!(legacy.stuck_trade_slot_shortfall_for_seat(&g, 0), 0);

    let mut frozen = seat(true);
    frozen.enable_trade_hub_in_half_the_empire();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.stuck_trade_slot_shortfall_for_seat(&g, 0), 0);
    assert_eq!(frozen.trade_floor_districts(6), 2);

    // With the gene on, 6 cities want 3 Hubs (4 total routes), while 3 cities
    // stay untouched at 1 Hub.
    let mut on = seat(true);
    on.enable_trade_district_before_the_library();
    on.enable_trade_hub_in_half_the_empire();
    assert_eq!(on.trade_floor_districts(3), 1);
    assert_eq!(on.trade_floor_districts(4), 2);
    assert_eq!(on.trade_floor_districts(6), 3);
    assert_eq!(on.stuck_trade_slot_shortfall_for_seat(&g, 0), 1);

    // Reclaims one Market (bringing capacity toward 1 + 6/2 = 4).
    claim(&mut on, &mut g);
    let markets = heads(&g, &ranked)
        .into_iter()
        .filter(|h| h.as_ref() == Some(&building("market")))
        .count();
    assert_eq!(markets, 1);
}
