//! Tests for planning wartime air defense and power-plant decommission guards.

use super::*;
use crate::ai::advanced::production_arms::ProductionFrame;
use crate::game::{HostMenuEntry, Item};
use std::sync::Arc;

fn clear_units(g: &mut Game) {
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
}

fn air_board() -> (Game, u32, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 32, 20, 94_501, 250, 0, false);
    clear_units(&mut g);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.current = 0;
    g.turn = 180;
    g.world_era = 6;
    g.found_city_for(0, (4, 8), None);
    g.found_city_for(0, (12, 8), None);
    g.found_city_for(1, (26, 8), None);

    let cap = g.player_city_ids(0)[0];
    let second = g.player_city_ids(0)[1];
    for &cid in &[cap, second] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 10;
        city.production = 60.0;
    }
    g.players[0].techs.insert(crate::name!("guidance_systems"));
    g.players[0]
        .techs
        .insert(crate::name!("advanced_ballistics"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let sam = Item::Unit {
        unit: crate::name!("mobile_sam"),
    };
    let aa = Item::Unit {
        unit: crate::name!("anti_air_gun"),
    };
    for &cid in &[cap, second] {
        let entry = Arc::make_mut(&mut g.host_buildable).entry(cid).or_default();
        entry.insert(
            Game::production_block_key(&sam),
            HostMenuEntry {
                cost: Some(295.0),
                turns: Some(6.0),
            },
        );
        entry.insert(
            Game::production_block_key(&aa),
            HostMenuEntry {
                cost: Some(200.0),
                turns: Some(5.0),
            },
        );
    }
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, cap, second, plan)
}

#[test]
fn unseen_air_strike_triggers_ground_anti_air_for_planning_seats() {
    let (mut g, _cap, second, plan) = air_board();
    // Pillaged district on `second` in Modern+ war with no visible enemy ground unit nearby.
    let dist_pos = (13, 8);
    g.cities
        .get_mut(&second)
        .unwrap()
        .districts
        .insert(crate::name!("commercial_hub"), dist_pos);
    g.map.tiles.get_mut(&dist_pos).unwrap().district = Some(crate::name!("commercial_hub"));
    g.map.tiles.get_mut(&dist_pos).unwrap().pillaged = true;
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(ai.planning_air_defense_covered(&g, 0, second), Some(true));
    ai.claim_planning_air_defense(&mut g, 0, &plan);
    assert!(
        g.cities[&second]
            .queue
            .first()
            .is_some_and(|item| anti_air_item(&g, item)),
        "bombed city should start Mobile SAM or Anti-Air Gun, got {:?}",
        g.cities[&second].queue
    );

    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;
    assert_eq!(frozen.planning_air_defense_covered(&g, 0, second), None);
}

#[test]
fn ground_contact_does_not_masquerade_as_unseen_bomber_strike() {
    let (mut g, _cap, second, _plan) = air_board();
    let dist_pos = (13, 8);
    g.cities
        .get_mut(&second)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), dist_pos);
    g.map.tiles.get_mut(&dist_pos).unwrap().district = Some(crate::name!("campus"));
    g.map.tiles.get_mut(&dist_pos).unwrap().pillaged = true;
    // Place an enemy tank 2 tiles away (visible): this is ground raiding, not an unseen bomber.
    g.spawn_test_unit("tank", 1, (14, 8));
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(ai.planning_air_defense_covered(&g, 0, second), None);
}

#[test]
fn non_diplomatic_and_wartime_seats_refuse_decommissioning_power_plants() {
    let (mut g, cap, _second, recovery_plan) = air_board();
    let iz_pos = (5, 8);
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz_pos);
    g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
    g.cities
        .get_mut(&cap)
        .unwrap()
        .buildings
        .push(crate::name!("oil_power_plant"));
    let decomm = Item::Project {
        project: crate::name!("decommission_oil_power_plant"),
    };
    Arc::make_mut(&mut g.host_buildable)
        .entry(cap)
        .or_default()
        .insert(
            Game::production_block_key(&decomm),
            HostMenuEntry {
                cost: Some(400.0),
                turns: Some(7.0),
            },
        );
    g.board_written();

    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    let counts = EmpireCounts::default();
    let score = culture.project_production_value(
        &ProductionFrame {
            g: &g,
            pid: 0,
            cid: cap,
            item: &decomm,
            plan: &recovery_plan,
            counts: &counts,
            city: &g.cities[&cap],
            city_count: g.player_city_ids(0).len(),
            specialization_active: false,
            turns: 7.0,
            remaining_turns: 70.0,
            threatened: false,
            strategic_land_force_gap: false,
        },
        &crate::name!("decommission_oil_power_plant"),
    );
    assert!(
        score <= -9_000.0,
        "wartime Culture seat in Recovery must refuse decommission_oil_power_plant, got {score}"
    );
}
