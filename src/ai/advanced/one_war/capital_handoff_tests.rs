use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::ai::VictoryTarget;
use crate::game::Action;
use std::sync::Arc;

fn captured_front() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new_full(4, 36, 22, 91_120, 500, 0, false);
    let ids: Vec<_> = g.units.keys().copied().collect();
    for id in ids {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.found_city_for(0, (0, 8), None);
    let capital = g.found_city_for(0, (5, 8), None);
    {
        let c = g.cities.get_mut(&capital).unwrap();
        c.is_capital = true;
        c.original_owner = 1;
        c.loyalty = 100.0;
    }
    let town = g.found_city_for(1, (8, 8), None);
    g.cities.get_mut(&town).unwrap().is_capital = false;
    g.found_city_for(2, (18, 8), None);
    let pressure = g.found_city_for(2, (21, 8), None);
    g.cities.get_mut(&pressure).unwrap().pop = 30;
    g.found_city_for(3, (25, 16), None);
    g.record_contact(0, 3);
    g.players[0].friends_until.insert(3, 1000);
    g.players[3].friends_until.insert(0, 1000);
    Arc::make_mut(&mut g.observed_city_loyalty_per_turn).insert(capital, 10.0);
    for other in [1, 2] {
        g.record_contact(0, other);
    }
    for _ in 0..4 {
        g.spawn_test_unit("modern_armor", 0, (5, 8));
    }
    for _ in 0..2 {
        g.spawn_test_unit("modern_armor", 2, (18, 8));
    }
    g.at_war.insert((0, 1));
    g.turn = 250;
    g.current = 0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(town),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    let mut ai = AdvancedAi::new();
    ai.retarget(VictoryTarget::Domination);
    ai.one_war_observe(&g, 0);
    (g, ai, plan, capital)
}

#[test]
fn the_next_capital_owner_precedes_mopping_up_the_finished_rival() {
    let (mut g, mut ai, _, _) = captured_front();
    g.apply(0, &Action::MakePeace { player: 1 }).unwrap();
    ai.one_war_observe(&g, 0);
    let next = g
        .cities
        .values()
        .find(|c| c.owner == 2 && c.is_capital)
        .unwrap()
        .id;
    assert!(
        AdvancedAi::should_defer_city_capture(&g, 0, next),
        "the next campaign may need frontier cities before the capital"
    );
    assert_eq!(
        ai.assess(&g, 0).target_player,
        Some(2),
        "prepare against an owner of a needed capital, not the completed rival's last town"
    );
}
