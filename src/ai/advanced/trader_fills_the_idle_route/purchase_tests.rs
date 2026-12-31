//! `gold-buys-the-idle-trader`.

use super::tests::two_city_trade_empire;
use super::*;

fn traders(game: &Game) -> usize {
    game.units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "trader")
        .count()
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_gold_buys_the_idle_trader();
    ai
}

#[test]
fn an_empty_slot_buys_a_trader_with_the_idle_bank() {
    let Some((mut game, _)) = two_city_trade_empire() else {
        panic!("fixture: two cities and a trade slot");
    };
    game.players[0].gold = 400.0;
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert!(ai.idle_trader_purchase(&mut game, 0, &plan));
    assert_eq!(traders(&game), 1);
    assert!(game.players[0].gold < 400.0);
    // The slot is answered: no second purchase.
    assert!(!ai.idle_trader_purchase(&mut game, 0, &plan));
    assert_eq!(traders(&game), 1);
}

#[test]
fn off_nothing_is_bought() {
    let Some((mut game, _)) = two_city_trade_empire() else {
        panic!("fixture");
    };
    game.players[0].gold = 400.0;
    let ai = AdvancedAi::new();
    let plan = ai.assess(&game, 0);
    assert!(!ai.idle_trader_purchase(&mut game, 0, &plan));
    assert_eq!(traders(&game), 0);
    assert_eq!(game.players[0].gold, 400.0);
}

#[test]
fn an_empty_bank_buys_nothing() {
    let Some((mut game, _)) = two_city_trade_empire() else {
        panic!("fixture");
    };
    game.players[0].gold = 5.0;
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert!(!ai.idle_trader_purchase(&mut game, 0, &plan));
    assert_eq!(traders(&game), 0);
}

#[test]
fn a_threatened_city_keeps_the_bank() {
    let Some((mut game, capital)) = two_city_trade_empire() else {
        panic!("fixture");
    };
    game.players[0].gold = 400.0;
    let ai = armed();
    let mut plan = ai.assess(&game, 0);
    plan.threatened_city = Some(capital);
    assert!(!ai.idle_trader_purchase(&mut game, 0, &plan));
    assert_eq!(traders(&game), 0);
}

fn trader_due_in_one_turn() -> (Game, u32) {
    let (mut g, _) = two_city_trade_empire().expect("two safe origins");
    g.players[0].gold = 215.0;
    let last = *g.player_city_ids(0).last().unwrap();
    let trader = Item::Unit {
        unit: crate::name!("trader"),
    };
    let key = Game::production_block_key(&trader);
    let city = g.cities.get_mut(&last).unwrap();
    city.queue = vec![trader];
    city.production = 40.0;
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(last)
        .or_default()
        .insert(
            key,
            crate::game::HostMenuEntry {
                cost: Some(42.0),
                turns: Some(1.0),
            },
        );
    (g, last)
}

#[test]
fn the_last_slot_waits_for_the_paid_trader_even_with_another_seller() {
    let (mut g, last) = trader_due_in_one_turn();
    let ai = armed();
    let plan = ai.assess(&g, 0);
    let before = g.cities[&last].queue.clone();
    assert_eq!(g.trade_capacity(0), 1);
    assert!(!ai.idle_trader_purchase(&mut g, 0, &plan));
    assert_eq!(traders(&g), 0);
    assert_eq!(g.players[0].gold, 215.0);
    assert_eq!(g.cities[&last].queue, before);
    assert_eq!(g.cities[&last].production, 40.0);
}

#[test]
fn a_later_finish_an_unpaid_head_or_another_slot_still_allows_a_purchase() {
    let (g, last) = trader_due_in_one_turn();
    let ai = armed();
    let plan = ai.assess(&g, 0);
    let mut later = g.clone();
    let key = Game::production_block_key(&g.cities[&last].queue[0]);
    std::sync::Arc::make_mut(&mut later.host_buildable)
        .get_mut(&last)
        .unwrap()
        .get_mut(&key)
        .unwrap()
        .turns = Some(2.0);
    assert!(ai.idle_trader_purchase(&mut later, 0, &plan));
    let mut unpaid = g.clone();
    unpaid.cities.get_mut(&last).unwrap().production = 0.0;
    assert!(ai.idle_trader_purchase(&mut unpaid, 0, &plan));
    let mut extra = g;
    std::sync::Arc::make_mut(&mut extra.observed_trade_capacity).insert(0, 2);
    assert!(ai.idle_trader_purchase(&mut extra, 0, &plan));
}

#[test]
fn a_city_training_a_trader_is_where_it_is_bought() {
    let Some((mut game, _)) = two_city_trade_empire() else {
        panic!("fixture");
    };
    game.players[0].gold = 400.0;
    let cities = game.player_city_ids(0);
    let last = *cities.last().unwrap();
    game.cities.get_mut(&last).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("trader"),
    }];
    let ai = armed();
    let plan = ai.assess(&game, 0);
    assert!(ai.idle_trader_purchase(&mut game, 0, &plan));
    let bought = game
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "trader")
        .unwrap();
    assert_eq!(bought.pos, game.cities[&last].pos);
}

#[test]
fn the_next_city_sells_where_the_first_may_not_send_a_trader() {
    let (mut game, _) = two_city_trade_empire().expect("two safe origins");
    game.players[0].gold = 400.0;
    let cities = game.player_city_ids(0);
    let last = *cities.last().unwrap();
    let ai = armed();
    let plan = ai.assess(&game, 0);
    let turn = game.turn.max(1);
    game.turn = turn;
    let city = game.cities.get_mut(&last).unwrap();
    city.queue = vec![Item::Unit {
        unit: crate::name!("trader"),
    }];
    city.last_attacked = turn;
    assert!(ai.idle_trader_purchase(&mut game, 0, &plan));
    let bought = (game.units.values())
        .find(|unit| unit.owner == 0 && unit.kind == "trader")
        .unwrap();
    assert_ne!(bought.pos, game.cities[&last].pos);
    assert_eq!(traders(&game), 1);
}

fn luxury_opening() -> (Game, AdvancedAi, [Pos; 2]) {
    let (mut g, cid) = two_city_trade_empire().unwrap();
    g.victory_conditions.religious = false;
    g.victory_conditions.diplomatic = false;
    g.turn = 17;
    let mut ai = armed();
    ai.enable_gold_buys_the_opening_builder();
    ai.victory_target = Some(VictoryTarget::Science);
    let city = &g.cities[&cid];
    let plots: Vec<_> = city
        .owned_tiles
        .iter()
        .copied()
        .filter(|&p| p != city.pos)
        .take(2)
        .collect();
    for tile in g.map.tiles.values_mut() {
        tile.resource = None;
    }
    for (&pos, resource) in plots
        .iter()
        .zip([crate::name!("spices"), crate::name!("tea")])
    {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.resource = Some(resource);
    }
    g.players[0].techs.insert(crate::name!("irrigation"));
    g.players[0].gold = 400.0;
    g.players[0].gold_per_turn = 5.0;
    let price = g.unit_purchase_cost(0, cid, "builder", "gold").unwrap();
    g.players[0].gold = price - 10.0;
    (g, ai, [plots[0], plots[1]])
}

#[test]
fn two_luxuries_save_the_builder_price_then_release_the_route() {
    let (mut g, ai, _) = luxury_opening();
    let plan = ai.assess(&g, 0);
    assert!(!ai.idle_trader_purchase(&mut g, 0, &plan));
    assert_eq!(traders(&g), 0);
    g.players[0].gold += 10.0;
    assert!(ai.opening_builder_purchase(&mut g, 0, &plan));
    g.players[0].gold = 400.0;
    assert!(ai.idle_trader_purchase(&mut g, 0, &plan));
}

#[test]
fn duplicates_a_long_wait_and_other_lanes_keep_the_trader() {
    let (g, ai, [_, second]) = luxury_opening();
    let plan = ai.assess(&g, 0);
    let mut duplicate = g.clone();
    duplicate.map.tiles.get_mut(&second).unwrap().resource = Some(crate::name!("spices"));
    assert!(ai.idle_trader_purchase(&mut duplicate, 0, &plan));
    let mut poor = g.clone();
    poor.players[0].gold_per_turn = 1.0;
    assert!(ai.idle_trader_purchase(&mut poor, 0, &plan));
    let mut other = g.clone();
    other.victory_conditions.religious = true;
    assert!(ai.idle_trader_purchase(&mut other, 0, &plan));
    let mut off = g.clone();
    assert!(armed().idle_trader_purchase(&mut off, 0, &plan));
}

#[test]
fn only_count_a_pending_plantation_if_irrigation_is_close() {
    let (mut g, ai, _) = luxury_opening();
    g.players[0].techs.remove(&crate::name!("irrigation"));
    g.players[0].techs.insert(crate::name!("pottery"));
    let plan = ai.assess(&g, 0);
    assert!(ai.idle_trader_purchase(&mut g.clone(), 0, &plan));
    g.players[0].research = Some("irrigation".into());
    g.players[0].research_progress = g.science_left(0, crate::name!("irrigation")) - 1.0;
    assert!(!ai.idle_trader_purchase(&mut g, 0, &plan));
    assert!(!g.players[0].techs.contains(&crate::name!("irrigation")));
}

fn add_wartime_major(game: &mut Game) -> usize {
    let rival = game.players.len();
    let mut player = game.players[0].clone();
    player.id = rival;
    player.alive = true;
    player.is_minor = false;
    player.is_barbarian = false;
    player.met.clear();
    player.met.insert(0);
    game.players.push(player);
    game.players[0].met.insert(rival);
    game.at_war.insert((0, rival));
    game.at_war.insert((rival, 0));
    assert!(game.at_war_with_a_major(0));
    rival
}

#[test]
fn wartime_idle_trader_buys_in_safe_rear_city_and_respects_upgrade_reserve() {
    let Some((mut game, capital)) = two_city_trade_empire() else {
        panic!("fixture: two cities and a trade slot");
    };
    let _rival = add_wartime_major(&mut game);
    let ai = armed();
    let mut plan = ai.assess(&game, 0);
    plan.threatened_city = None;

    // Give player 0 an Archer with Machinery known so it has an immediately
    // legal Crossbowman Gold upgrade inside friendly territory.
    game.players[0].techs.insert(crate::name!("archery"));
    game.players[0].techs.insert(crate::name!("machinery"));
    game.players[0].gold = 1000.0;
    let home_pos = game.cities[&capital].pos;
    let archer = game.spawn_test_unit("archer", 0, home_pos);
    let (_, upgrade_gold, _) = game
        .unit_gold_upgrade_offer(0, archer)
        .expect("fixture: legal Archer -> Crossbowman upgrade");
    let trader_price = game
        .unit_purchase_cost(0, capital, "trader", "gold")
        .expect("fixture: Trader purchase price");
    let floor = ai.purchase_upkeep_floor(&game, 0, 0.0);

    // With enough Gold for the Trader alone, but NOT enough to also cover the
    // wartime upgrade reserve, the purchase holds off.
    game.players[0].gold = floor + trader_price + upgrade_gold - 5.0;
    assert!(
        !ai.idle_trader_purchase(&mut game, 0, &plan),
        "wartime Trader purchase must preserve Gold for ready military upgrades"
    );
    assert_eq!(traders(&game), 0);

    // Once Gold covers upkeep floor + upgrade reserve + Trader, a safe rear
    // city buys the Trader during war.
    game.players[0].gold = floor + trader_price + upgrade_gold + 20.0;
    assert!(
        ai.idle_trader_purchase(&mut game, 0, &plan),
        "safe rear city buys idle Trader at war above upgrade reserve"
    );
    assert_eq!(traders(&game), 1);
}

#[test]
fn wartime_idle_trader_skips_front_cities_with_visible_hostiles() {
    let Some((mut game, _)) = two_city_trade_empire() else {
        panic!("fixture: two cities and a trade slot");
    };
    let rival = add_wartime_major(&mut game);
    game.players[0].gold = 600.0;
    // Place visible wartime hostiles beside every own city so no safe rear
    // seller exists.
    for cid in game.player_city_ids(0) {
        let pos = game.cities[&cid].pos;
        let adj = game
            .nbrs(pos)
            .into_iter()
            .find(|p| !game.rules.is_water(&game.map.tiles[p]))
            .expect("adjacent land tile");
        game.spawn_test_unit("warrior", rival, adj);
    }
    let ai = armed();
    let mut plan = ai.assess(&game, 0);
    plan.threatened_city = None;
    assert!(
        !ai.idle_trader_purchase(&mut game, 0, &plan),
        "cities with visible wartime hostiles must not buy Traders"
    );
    assert_eq!(traders(&game), 0);
}
