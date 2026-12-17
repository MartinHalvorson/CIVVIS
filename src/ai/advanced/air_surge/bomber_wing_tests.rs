use super::bomber_wing::SURGE_BOMBER_BUY_RESERVE;
use super::*;
use crate::name;

/// Two cities before Flight, the first the more productive: the reservation
/// keeps its last specialty slot for the airfield (see `field_slot_tests`).
fn slot_fixture() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(2, 40, 24, 370700, 500, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let first = g.found_city_for(0, (6, 12), None);
    let second = g.found_city_for(0, (12, 12), None);
    let target = g.found_city_for(1, (22, 12), None);
    g.players[0].techs.insert(name!("currency"));
    g.current = 0;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_air_surge_2();
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: target,
        objective_pos: (22, 12),
        body_unit: name!("knight"),
        body_is_cavalry: true,
        opened_at_war: false,
        phase: AirSurgePhase::Beeline,
        appointed_turn: 1,
        tech_turn: None,
        declared_turn: None,
        last_reviewed_turn: 1,
        recovery_assessments: 0,
    });
    assert!(g.city_yields(first).production > g.city_yields(second).production);
    (g, ai, first, second)
}

/// The slot fixture with an Aluminum bank that fuels the launch wing.
fn fuelled_slot_fixture() -> (Game, AdvancedAi, u32, u32) {
    let (mut g, ai, first, second) = slot_fixture();
    g.players[0]
        .strategic_resources
        .insert(name!("aluminum"), 400.0);
    assert!(AdvancedAi::air_surge_bomber_goal(&g, 0) > 0);
    (g, ai, first, second)
}

fn hub(g: &Game, city: u32) -> Item {
    Item::District {
        district: name!("commercial_hub"),
        pos: g.district_sites(city, name!("commercial_hub"))[0],
    }
}

/// Advanced Flight known, Aluminum banked and Gold in hand; the first city
/// holds the airfield.
fn wing_fixture() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(2, 40, 24, 936000, 1000, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let first = g.found_city_for(0, (6, 12), None);
    let second = g.found_city_for(0, (12, 12), None);
    let target = g.found_city_for(1, (20, 12), None);
    for cid in [first, second] {
        g.cities.get_mut(&cid).unwrap().pop = 12;
    }
    let ancestors = g.rules.tech_ancestors[AIR_SURGE_GOAL_TECH].clone();
    for tech in ancestors {
        g.players[0].techs.insert(Name::new(&tech));
    }
    g.players[0].techs.insert(Name::new(AIR_SURGE_GOAL_TECH));
    g.players[0]
        .strategic_resources
        .insert(name!("aluminum"), 400.0);
    g.players[0].gold = 10_000.0;
    g.players[0].gold_per_turn = 100.0;
    g.players[0].met.insert(1);
    g.at_war.clear();
    g.turn = 150;
    g.current = 0;
    let field = g.district_sites(first, name!("aerodrome"))[0];
    g.cities
        .get_mut(&first)
        .unwrap()
        .districts
        .insert(name!("aerodrome"), field);
    g.map.tiles.get_mut(&field).unwrap().district = Some(name!("aerodrome"));
    let mut ai = AdvancedAi::new();
    ai.enable_air_surge_2();
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: target,
        objective_pos: g.cities[&target].pos,
        body_unit: name!("musketman"),
        body_is_cavalry: false,
        opened_at_war: false,
        phase: AirSurgePhase::Arm,
        appointed_turn: 140,
        tech_turn: Some(150),
        declared_turn: None,
        last_reviewed_turn: 150,
        recovery_assessments: 0,
    });
    ai.air_surge_status = ai.air_surge_status(&g, 0, ai.air_surge_plan.as_ref().unwrap());
    (g, ai, first, second)
}

fn bombers(g: &Game) -> usize {
    g.units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "bomber")
        .count()
}
