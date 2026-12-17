//! The native holdable-land queue yields only to a funded, quick first University.

use super::*;
use crate::ai::industrial_zones::tests::producer_empire;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn university() -> Item {
    Item::Building {
        building: crate::name!("university"),
    }
}

fn quote(g: &mut Game, city: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: None,
                turns: Some(turns),
            },
        );
}

fn fixture() -> (AdvancedAi, Game, Vec<u32>, StrategicPlan) {
    let (mut g, cities) = producer_empire("SETTLERUNIVERSITYHANDOFF", 79_92, 1);
    g.players[0].techs.insert(crate::name!("education"));
    let city = cities[0];
    let head = university();
    let slot = g.cities.get_mut(&city).unwrap();
    slot.queue = vec![head.clone()];
    slot.production = 45.0;
    quote(&mut g, city, &head, 6.0);
    quote(&mut g, city, &AdvancedAi::early_settler_item(), 12.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 11,
        assessed_turn: g.turn,
        rush: false,
    };
    (ai, g, cities, plan)
}
