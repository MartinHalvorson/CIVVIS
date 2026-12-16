use super::*;
use crate::ai::commercial_hub::tests::emperor_empire;

fn expansion() -> (Game, Vec<u32>, AdvancedAi, StrategicPlan) {
    let (mut g, ids) = emperor_empire("EARLYROUTE", 96_308);
    g.game_speed = crate::setup::GameSpeed::Online;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_trade_district_before_the_library();
    ai.enable_trade_district_follows_the_campus();
    ai.base.enable_land_grab();
    ai.base.enable_parallel_settlers();
    ai.base.book_pos = 4;
    ai.base.w.city_target = 12.0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 12,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ids, ai, plan)
}

fn settler() -> Item {
    Item::Unit {
        unit: crate::name!("settler"),
    }
}

#[test]
fn the_first_hub_can_replace_only_the_third_unstarted_settler() {
    let (mut g, ids, ai, plan) = expansion();
    let (fast, second, third) = (ids[0], ids[1], ids[2]);
    for &cid in &ids {
        // Keep the other queues off the table.
        g.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
            building: crate::name!("walls"),
        }];
    }
    for cid in [fast, second] {
        g.cities.get_mut(&cid).unwrap().queue = vec![settler()];
    }
    ai.claim_trade_district(&mut g, 0, &plan);
    assert!(!ids
        .iter()
        .any(|&cid| AdvancedAi::trade_district_held_or_queued(&g, cid)));
    g.cities.get_mut(&third).unwrap().queue = vec![settler()];
    ai.claim_trade_district(&mut g, 0, &plan);
    assert!(AdvancedAi::trade_district_held_or_queued(&g, fast));
    for cid in [second, third] {
        assert_eq!(g.cities[&cid].queue.first(), Some(&settler()));
    }
    assert!(!ai.first_trade_during_expansion(&g, 0, second, &plan, 4.0));
}

#[test]
fn a_finished_settler_counts_but_its_last_paid_turn_is_protected() {
    let (mut g, ids, ai, plan) = expansion();
    let fast = ids[0];
    for &cid in &ids {
        g.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
            building: crate::name!("walls"),
        }];
    }
    for &cid in &ids[1..=2] {
        g.spawn_unit("settler", 0, g.cities[&cid].pos);
    }
    let city = g.cities.get_mut(&fast).unwrap();
    city.queue = vec![settler()];
    city.production = 102.0;
    ai.claim_trade_district(&mut g, 0, &plan);
    assert_eq!(g.cities[&fast].queue.first(), Some(&settler()));
    // The next frame proposes a new Settler with zero production.
    g.cities.get_mut(&fast).unwrap().production = 0.0;
    ai.claim_trade_district(&mut g, 0, &plan);
    assert!(AdvancedAi::trade_district_held_or_queued(&g, fast));
}

#[test]
fn reserve_the_queue_without_a_library_or_with_progress_or_a_long_build() {
    let (mut g, ids, ai, plan) = expansion();
    let cid = ids[0];
    let open = |g: &Game, turns| ai.first_trade_during_expansion(g, 0, cid, &plan, turns);
    assert!(!open(&g, 4.0));
    g.cities.get_mut(&cid).unwrap().queue = vec![settler()];
    assert!(open(&g, 6.0));
    assert!(!open(&g, 7.0));
    assert!(!open(&g, f64::NAN));
    let c = g.cities.get_mut(&cid).unwrap();
    c.production_progress.insert("unit:builder".into(), 1.0);
    assert!(!open(&g, 4.0));
    g.cities.get_mut(&cid).unwrap().production_progress.clear();
    for c in g.cities.values_mut() {
        c.buildings.retain(|b| *b != "library");
    }
    assert!(!open(&g, 4.0));
}
