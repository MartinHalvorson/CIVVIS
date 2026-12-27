//! The opening floor can leave a paid Trader to finish while expansion proceeds.

use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn trader() -> Item {
    Item::Unit {
        unit: crate::name!("trader"),
    }
}

fn quote(g: &mut Game, cid: u32, item: &Item, cost: f64, turns: Option<f64>) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: Some(cost),
                turns,
            },
        );
}

fn opening() -> (Game, u32, u32, AdvancedAi, StrategicPlan) {
    let (mut g, capital, second) = idle_cities_with_players(2);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.spawn_unit("settler", 0, g.cities[&second].pos);
    for cid in [capital, second] {
        g.spawn_unit("warrior", 0, g.cities[&cid].pos);
    }
    let city = g.cities.get_mut(&capital).unwrap();
    city.queue = vec![trader()];
    city.production = 12.0;
    quote(&mut g, capital, &trader(), 23.0, Some(3.0));
    let settler = AdvancedAi::early_settler_item();
    quote(&mut g, capital, &settler, 70.0, Some(14.0));
    quote(&mut g, second, &settler, 70.0, Some(16.0));
    let mut ai = armed();
    ai.enable_trader_fills_the_idle_route();
    let mut plan = ai.assess(&g, 0);
    plan.desired_cities = 6;
    plan.threatened_city = None;
    assert!(ai.base.has_practical_settle_site(&g, 0));
    assert!(ai.idle_route_trader_holds(&g, 0, capital, &plan, &trader()));
    (g, capital, second, ai, plan)
}

#[cfg(any())]
fn the_other_city_can_expand_while_the_paid_trader_finishes() {
    let (mut g, capital, second, ai, plan) = opening();
    let mut off = g.clone();
    armed().claim_early_settler_floor(&mut off, 0, &plan);
    assert_eq!(settlers_queued(&off), vec![capital]);
    ai.claim_early_settler_floor(&mut g, 0, &plan);
    assert_eq!(settlers_queued(&g), vec![second]);
    assert_eq!(g.cities[&capital].queue.first(), Some(&trader()));
    assert_eq!(g.item_invested_production(capital, &trader()), 12.0);
}

#[cfg(any())]
fn the_only_expansion_or_wartime_expansion_keeps_priority() {
    let (mut g, capital, _, ai, plan) = opening();
    let mut war = g.clone();
    war.at_war.insert((0, 1));
    ai.claim_early_settler_floor(&mut war, 0, &plan);
    assert_eq!(settlers_queued(&war), vec![capital]);
    let walker = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    g.remove_unit(walker);
    ai.claim_early_settler_floor(&mut g, 0, &plan);
    assert_eq!(settlers_queued(&g), vec![capital]);
}

#[cfg(any())]
fn a_short_first_route_needs_quotes_paid_work_and_a_fresh_settler() {
    let (mut g, capital, second, ai, plan) = opening();
    let holds = |game: &Game| ai.first_trader_before_repeat_settler(game, 0, capital, &plan, 14.0);
    g.cities.get_mut(&capital).unwrap().production = 23.0 / 4.0;
    assert_eq!(holds(&g), Some(3.0));
    let mut light = g.clone();
    light.cities.get_mut(&capital).unwrap().production = 5.0;
    assert_eq!(holds(&light), None);
    let mut spare = g.clone();
    spare.spawn_unit("trader", 0, g.cities[&second].pos);
    assert_eq!(holds(&spare), None);
    for turns in [None, Some(0.0), Some(4.0)] {
        let mut slow = g.clone();
        quote(&mut slow, capital, &trader(), 23.0, turns);
        assert_eq!(holds(&slow), None);
    }
    let mut unknown = g.clone();
    let settler = AdvancedAi::early_settler_item();
    quote(&mut unknown, capital, &settler, 70.0, None);
    assert_eq!(holds(&unknown), None);
    assert_eq!(
        ai.first_trader_before_repeat_settler(&g, 0, capital, &plan, 5.0),
        None
    );
    let key = Game::item_progress_key(&settler);
    let mut paused = g.clone();
    paused
        .cities
        .get_mut(&capital)
        .unwrap()
        .production_progress
        .insert(key.clone(), 1.0);
    assert_eq!(holds(&paused), None);
    Arc::make_mut(&mut g.host_saved_work)
        .entry(capital)
        .or_default()
        .insert(key, 1.0);
    assert_eq!(holds(&g), None);
}
