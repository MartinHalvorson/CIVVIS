use super::*;

fn setup_siege_aura_game() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 20, 14, 912_404, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    g.turn = 160;
    g.players[0].techs.insert(crate::name!("flight"));
    g.players[0].techs.insert(crate::name!("computers"));
    g.players[0].techs.insert(crate::name!("sanitation"));
    g.players[0].techs.insert(crate::name!("combustion"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));

    let cid = g.found_city_for(0, (5, 5), Some("Arsenal".into()));
    g.cities.get_mut(&cid).unwrap().pop = 8;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 70.0,
            ..Default::default()
        },
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
    };
    (g, cid, plan)
}

#[test]
fn off_by_default_and_frozen_parity() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "siege-auras-bring-balloons-drones-and-convoys",
        |ai| ai.siege_auras_bring_balloons_drones_and_convoys,
    );
    let (mut g, cid, plan) = setup_siege_aura_game();
    g.spawn_unit("artillery", 0, (6, 5));

    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    off.claim_siege_aura_supports(&mut g, 0, &plan);
    assert!(g.cities[&cid].queue.is_empty());

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_siege_auras_bring_balloons_drones_and_convoys();
    frozen.claim_siege_aura_supports(&mut g, 0, &plan);
    assert!(g.cities[&cid].queue.is_empty());
}

#[test]
fn claims_drone_for_artillery_then_supply_convoy_and_links_spotter_to_siege() {
    let (mut g, cid, plan) = setup_siege_aura_game();
    let art = g.spawn_unit("artillery", 0, (6, 5));
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_siege_auras_bring_balloons_drones_and_convoys();

    // With an Artillery on the map and no spotter, claims a Drone first.
    ai.claim_siege_aura_supports(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("drone")
        })
    );

    // Once Drone exists and army has >= 4 land units, claims Supply Convoy.
    g.cities.get_mut(&cid).unwrap().queue.clear();
    let drone = g.spawn_unit("drone", 0, (6, 5));
    let tank = g.spawn_unit("tank", 0, (6, 5));
    g.spawn_unit("infantry", 0, (7, 5));
    g.spawn_unit("infantry", 0, (7, 6));
    ai.claim_siege_aura_supports(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("supply_convoy")
        })
    );

    // Escort key must rank Artillery ahead of Tank for a Drone.
    let art_key = ai.siege_aura_escort_key(&g, &g.units[&drone], &g.units[&art]);
    let tank_key = ai.siege_aura_escort_key(&g, &g.units[&drone], &g.units[&tank]);
    assert!(
        art_key > tank_key,
        "expected Drone escort key to rank Artillery ({art_key:?}) ahead of Tank ({tank_key:?})"
    );
}
