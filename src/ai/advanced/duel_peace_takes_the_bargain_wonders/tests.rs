use super::super::tests::{strategic_wonder_fixture, wonder_plan};
use super::*;

/// The domination wonder tests' board: a two-player game at peace, three
/// cities, the capital with three buildings and 50 Production, and a Great
/// Bath whose banked overflow leaves three turns of work (a bargain).
fn bargain_board() -> (Game, u32, Item) {
    let (mut g, cid) = strategic_wonder_fixture(936032, "great_bath");
    g.players[0].civ = "Rome".to_string();
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 25;
    city.buildings.push(crate::name!("walls"));
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 50.0,
            ..Default::default()
        },
    );
    let item = Item::Wonder {
        wonder: crate::name!("great_bath"),
        pos: g.wonder_sites(cid, "great_bath")[0],
    };
    let cost = g.item_remaining_cost_for_city(0, cid, &item);
    let production = g.city_yields(cid).production.max(1.0);
    g.cities.get_mut(&cid).unwrap().production = (cost - 3.0 * production).max(0.0);
    (g, cid, item)
}

fn domination(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_live_wonder_race();
    ai.enable_cheapest_wonder_first();
    if gene {
        ai.enable_duel_peace_takes_the_bargain_wonders();
    }
    ai
}

fn value(ai: &AdvancedAi, g: &Game, cid: u32, item: &Item) -> f64 {
    ai.production_value(
        g,
        0,
        cid,
        item,
        &wonder_plan(GrandStrategy::Conquest, g.turn),
        &ai.counts(g, 0),
    )
}

#[test]
fn the_fixture_is_a_peaceful_duel_with_a_bargain_wonder() {
    let (g, cid, item) = bargain_board();
    let majors = g
        .players
        .iter()
        .filter(|player| player.alive && !player.is_minor && !player.is_barbarian)
        .count();
    assert_eq!(majors, 2, "a two-player game");
    assert!(!g.is_at_war(0, 1), "at peace");
    let turns = g.item_remaining_cost_for_city(0, cid, &item) / g.city_yields(cid).production;
    assert!(
        turns <= CHEAPEST_WONDER_TURNS,
        "a bargain: {turns:.1} turns"
    );
    let mut ordinary = AdvancedAi::new();
    ordinary.enable_live_wonder_race();
    ordinary.enable_cheapest_wonder_first();
    assert!(
        value(&ordinary, &g, cid, &item) > 0.0,
        "an untargeted seat races it"
    );
}

#[test]
fn a_domination_duel_at_peace_takes_the_bargain_wonder_under_the_gene() {
    let (g, cid, item) = bargain_board();
    let off = domination(false);
    assert!(!off.duel_peace_bargain_wonders(&g, 0));
    assert!(
        value(&off, &g, cid, &item) <= -10_000.0,
        "off, the Domination contract refuses the score race"
    );
    let on = domination(true);
    assert!(on.duel_peace_bargain_wonders(&g, 0));
    assert!(
        value(&on, &g, cid, &item) > 0.0,
        "on, the bargain opens in a duel at peace"
    );
}

#[test]
fn war_closes_the_bargain() {
    let (mut g, cid, item) = bargain_board();
    g.at_war.insert((0, 1));
    let on = domination(true);
    assert!(!on.duel_peace_bargain_wonders(&g, 0));
    assert!(value(&on, &g, cid, &item) <= -10_000.0);
}

#[test]
fn a_third_major_closes_the_bargain() {
    let (mut g, cid, item) = bargain_board();
    let mut third = g.players[1].clone();
    third.id = g.players.len();
    g.players.push(third);
    let on = domination(true);
    assert!(!on.duel_peace_bargain_wonders(&g, 0));
    assert!(value(&on, &g, cid, &item) <= -10_000.0);
}

#[test]
fn a_dear_wonder_stays_closed() {
    let (mut g, cid, item) = bargain_board();
    // Nothing banked: the Great Bath now takes its full cost at 50 a turn,
    // and with Production cut to 5 it is well past twelve turns.
    g.cities.get_mut(&cid).unwrap().production = 0.0;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 5.0,
            ..Default::default()
        },
    );
    let turns = g.item_remaining_cost_for_city(0, cid, &item) / g.city_yields(cid).production;
    assert!(turns > CHEAPEST_WONDER_TURNS, "fixture: {turns:.1} turns");
    let on = domination(true);
    assert!(on.duel_peace_bargain_wonders(&g, 0));
    assert!(
        value(&on, &g, cid, &item) <= -10_000.0,
        "only the bargain opens, not the ordinary race"
    );
}

#[test]
fn other_targets_and_the_bargain_genes_are_needed() {
    let (g, cid, item) = bargain_board();
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_live_wonder_race();
    science.enable_cheapest_wonder_first();
    science.enable_duel_peace_takes_the_bargain_wonders();
    assert!(!science.duel_peace_bargain_wonders(&g, 0));
    let mut bare = AdvancedAi::targeting(VictoryTarget::Domination);
    bare.enable_duel_peace_takes_the_bargain_wonders();
    assert!(bare.duel_peace_bargain_wonders(&g, 0));
    assert!(
        value(&bare, &g, cid, &item) <= -10_000.0,
        "without cheapest-wonder-first and live-wonder-race there is no bargain"
    );
}

#[test]
fn the_gene_is_a_native_opt_in() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.duel_peace_takes_the_bargain_wonders);
    assert!(!AdvancedAi::legacy().duel_peace_takes_the_bargain_wonders);
    ai.enable_duel_peace_takes_the_bargain_wonders();
    assert!(ai.duel_peace_takes_the_bargain_wonders);
    ai.disable_duel_peace_takes_the_bargain_wonders();
    assert!(!ai.duel_peace_takes_the_bargain_wonders);
}
