use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::game::Game;
use std::sync::Arc;

/// G187's shape at peace: player 1 the Science leader (the Zulu), player 2 a
/// nearer, weaker neighbour that out-researches nobody (Portugal). Both are
/// met, on open grassland, inside the declaration range. `leader_power` is
/// player 1's military against our 1,000.
fn leader_and_neighbour(leader_power: f64) -> (Game, AdvancedAi) {
    let mut g = Game::new_full(3, 44, 26, 187_120, 650, 0, false);
    let ids: Vec<_> = g.units.keys().copied().collect();
    for id in ids {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
    g.found_city_for(0, crate::hex::offset_to_axial(6, 14), None);
    g.found_city_for(2, crate::hex::offset_to_axial(14, 8), None);
    g.found_city_for(1, crate::hex::offset_to_axial(20, 16), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    let power = Arc::make_mut(&mut g.observed_military_power);
    power.insert(0, 1000.0);
    power.insert(1, leader_power);
    power.insert(2, 120.0);
    // The leader's host Science figure: 150 a turn over its one city.
    Arc::make_mut(&mut g.observed_yield_adjustments)
        .entry(1)
        .or_default()
        .science = 150.0;
    g.players[0].gold = 2000.0;
    g.turn = g.standard_duration(SCIENCE_LEADER_TURN) + 5;
    g.current = 0;
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    (g, ai)
}

fn set_science(g: &mut Game, seat: usize, science: f64) {
    let derived = AdvancedAi::seat_science_per_turn(g, seat)
        - g.observed_yield_adjustments
            .get(&seat)
            .map_or(0.0, |adjustment| adjustment.science);
    Arc::make_mut(&mut g.observed_yield_adjustments)
        .entry(seat)
        .or_default()
        .science = science - derived;
}
