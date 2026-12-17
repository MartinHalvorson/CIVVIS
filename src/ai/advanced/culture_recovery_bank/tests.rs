use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::install_test_district;

/// Seat 0 with two cities, the Cold War civic and a Theater Square in its
/// capital, so the capital sells a Rock Band for Faith; seat 1 a met rival.
fn culture_seat_in_the_cold_war() -> (Game, u32) {
    let mut g = Game::new_full(2, 32, 22, 41_007, 250, 0, false);
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = g.units[&settler].pos;
        g.found_city_for(pid, position, None);
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    g.current = 0;
    g.turn = 200;
    g.record_contact(0, 1);
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    let capital = g.player_city_ids(0)[0];
    if g.unit_purchase_cost(0, capital, "rock_band", "faith")
        .is_none()
    {
        install_test_district(&mut g, capital, "theater_square");
    }
    assert!(
        g.unit_purchase_cost(0, capital, "rock_band", "faith")
            .is_some(),
        "fixture: the capital sells a Rock Band"
    );
    (g, capital)
}

fn recovery() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: 200,
        rush: false,
    }
}
