use super::*;
use crate::game::Action;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

fn board() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(1, 24, 16, 914_371_002, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    g.players[0].techs.insert(crate::name!("pottery"));
    let cid = g.player_city_ids(0)[0];
    g.cities.get_mut(&cid).unwrap().pop = 4;
    g.cities.get_mut(&cid).unwrap().food = 0.0;
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    set_housing(&mut g, cid, 4.0);
    set_amenities(&mut g, cid, 0);
    set_yields(&mut g, cid, 18.0, 10.0);
    let plan = StrategicPlan {
        strategy: super::super::GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, cid, plan)
}

fn set_housing(g: &mut Game, cid: u32, housing: f64) {
    Arc::make_mut(&mut g.observed_city_housing_adjustments).remove(&cid);
    let current = g.city_housing(&g.cities[&cid]);
    Arc::make_mut(&mut g.observed_city_housing_adjustments).insert(cid, housing - current);
}

fn set_amenities(g: &mut Game, cid: u32, amenities: i64) {
    Arc::make_mut(&mut g.observed_city_amenity_adjustments).remove(&cid);
    let current = g.city_amenity_surplus(&g.cities[&cid]);
    Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cid, amenities - current);
}

fn set_yields(g: &mut Game, cid: u32, food: f64, production: f64) {
    Arc::make_mut(&mut g.observed_city_yield_adjustments).remove(&cid);
    let current = g.city_yields(cid);
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        Yields {
            food: food - current.food,
            production: production - current.production,
            ..Yields::default()
        },
    );
}

fn ai() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}

#[test]
fn granary_payback_changes_the_reservation_before_an_owed_library() {
    let (mut original, cid, plan) = board();
    crate::game::install_test_district(&mut original, cid, "campus");
    original.players[0].techs.insert(crate::name!("writing"));
    set_yields(&mut original, cid, 8.0, 10.0);
    let mut candidate = original.clone();
    let mut controller = AdvancedAi::new();
    controller.enable_first_granary_reserve();
    controller.advanced_production(&mut original, 0, &plan, false);
    controller.advanced_production(&mut candidate, 0, &plan, false);
    assert_eq!(
        original.cities[&cid].queue.first(),
        Some(&Item::Building {
            building: crate::name!("granary")
        })
    );
    assert_eq!(
        candidate.cities[&cid].queue.first(),
        Some(&Item::Building {
            building: crate::name!("library")
        })
    );
}
