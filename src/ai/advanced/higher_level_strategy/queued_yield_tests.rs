use super::*;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

fn board(gap: f64) -> (Game, AdvancedAi, StrategicPlan, [u32; 3], Item) {
    let mut g = Game::new(2, 32, 22, 914_357_002, 250, 0);
    g.game_speed = GameSpeed::Online;
    g.units.clear();
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
    }
    let cities = [(5, 5), (15, 5), (25, 5)].map(|pos| g.found_city_for(0, pos, None));
    for cid in cities {
        let city = g.cities.get_mut(&cid).unwrap();
        city.queue.clear();
        city.buildings.clear();
        city.production = 0.0;
    }
    let mut ai = AdvancedAi::new();
    ai.enable_culture_building_catchup_3();
    let item = Item::Building {
        building: crate::name!("monument"),
    };
    g.turn = 40;
    g.record_contact(0, 1);
    g.players[0].gold = 1000.0;
    g.players[0].gold_per_turn = 10.0;
    for cid in &cities[1..] {
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            *cid,
            Yields {
                production: 100.0,
                ..Default::default()
            },
        );
    }
    let ours: f64 = cities.iter().map(|cid| g.city_yields(*cid).culture).sum();
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        1,
        Yields {
            culture: (ours + gap) / 0.7,
            ..Default::default()
        },
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, cities, item)
}

fn queue_due_next_turn(g: &mut Game, cid: u32, item: &Item) {
    let cost = g.item_cost_for_city(0, cid, item);
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue = vec![item.clone()];
    city.production = cost - 1.0;
}

#[test]
fn catchup_v3_waits_for_a_nearly_complete_sufficient_answer() {
    {
        let (mut g, ai, plan, cities, item) = board(1.0);
        queue_due_next_turn(&mut g, cities[0], &item);
        assert!(ai.higher_level_investment_target(&g, 0, &plan).is_none());
    }
}

#[test]
fn catchup_v3_preserves_recovery_threat_and_spaceport_reservations() {
    {
        let (mut g, ai, mut plan, cities, item) = board(100.0);
        g.cities.get_mut(&cities[0]).unwrap().queue = vec![item];
        plan.strategy = GrandStrategy::Recovery;
        assert!(ai.higher_level_investment_target(&g, 0, &plan).is_none());
        plan.strategy = GrandStrategy::Expansion;
        g.cities.get_mut(&cities[1]).unwrap().last_attacked = g.turn;
        plan.threatened_city = Some(cities[2]);
        assert!(ai.higher_level_investment_target(&g, 0, &plan).is_none());
        g.cities.get_mut(&cities[1]).unwrap().last_attacked = 0;
        plan.threatened_city = None;
        g.turn = 249;
        assert!(ai.higher_level_investment_target(&g, 0, &plan).is_none());
    }
}
