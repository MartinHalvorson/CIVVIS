use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn spy() -> Item {
    Item::Unit {
        unit: crate::name!("spy"),
    }
}
fn quote(g: &mut Game, cid: u32, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&spy()),
            HostMenuEntry {
                cost: Some(150.0),
                turns: Some(turns),
            },
        );
}
fn fixture() -> (Game, Vec<u32>, AdvancedAi) {
    let (mut g, cities) = producer_empire("SPYPRICESCIENCE", 94_402, 2);
    for cid in &cities {
        g.cities.get_mut(cid).unwrap().queue.clear();
        quote(&mut g, *cid, 50.0);
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_spies_price_the_science_head();
    (g, cities, ai)
}
#[cfg(any())]
fn off_in_both_controllers() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "spies-price-the-science-head",
        |ai| ai.spies_price_the_science_head,
    );
}
#[cfg(any())]
fn native_remaining_quote_beats_raw_production_and_off_keeps_old_order() {
    let (mut g, cities, mut ai) = fixture();
    quote(&mut g, cities[0], 12.0);
    quote(&mut g, cities[1], 5.0);
    let original = vec![(40.0, cities[0]), (20.0, cities[1])];
    let mut ranked = original.clone();
    ai.rank_spy_producers(&g, &mut ranked);
    assert_eq!(ranked[0].1, cities[1]);
    ai.disable_spies_price_the_science_head();
    ai.rank_spy_producers(&g, &mut ranked);
    assert_eq!(ranked, original);
}
#[cfg(any())]
fn equal_time_spares_university_but_shorter_time_keeps_science_producer() {
    let (mut g, cities, ai) = fixture();
    g.cities.get_mut(&cities[0]).unwrap().queue = vec![Item::Building {
        building: crate::name!("university"),
    }];
    quote(&mut g, cities[0], 5.0);
    quote(&mut g, cities[1], 5.0);
    let mut ranked = vec![(40.0, cities[0]), (20.0, cities[1])];
    ai.rank_spy_producers(&g, &mut ranked);
    assert_eq!(ranked[0].1, cities[1]);
    quote(&mut g, cities[0], 4.0);
    ai.rank_spy_producers(&g, &mut ranked);
    assert_eq!(ranked[0].1, cities[0]);
}
#[cfg(any())]
fn missing_invalid_or_nonpositive_quote_keeps_the_entire_original_ranking() {
    let (mut g, cities, ai) = fixture();
    quote(&mut g, cities[0], 12.0);
    for turns in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
        quote(&mut g, cities[1], turns);
        let mut ranked = vec![(20.0, cities[1]), (40.0, cities[0])];
        ai.rank_spy_producers(&g, &mut ranked);
        assert_eq!(ranked[0].1, cities[0]);
    }
    Arc::make_mut(&mut g.host_buildable).remove(&cities[1]);
    let mut ranked = vec![(20.0, cities[1]), (40.0, cities[0])];
    ai.rank_spy_producers(&g, &mut ranked);
    assert_eq!(ranked[0].1, cities[0]);
}
#[cfg(any())]
fn other_assignments_keep_raw_order_and_complete_ties_are_deterministic() {
    let (mut g, cities, _) = fixture();
    quote(&mut g, cities[0], 12.0);
    quote(&mut g, cities[1], 5.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_spies_price_the_science_head();
    let mut ranked = vec![(20.0, cities[1]), (40.0, cities[0])];
    ai.rank_spy_producers(&g, &mut ranked);
    assert_eq!(ranked[0].1, cities[0]);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_spies_price_the_science_head();
    quote(&mut g, cities[0], 5.0);
    let mut ranked = vec![(20.0, cities[1]), (20.0, cities[0])];
    ai.rank_spy_producers(&g, &mut ranked);
    assert_eq!(ranked[0].1, cities[0].min(cities[1]));
}
