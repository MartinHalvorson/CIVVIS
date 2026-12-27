use super::*;

fn setup_modern_spaceport_game() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 24, 16, 910_101, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    g.world_era = 6;
    g.players[0].techs.insert(crate::name!("guidance_systems"));
    g.players[0].techs.insert(crate::name!("rocketry"));
    let cid = g.found_city_for(0, (6, 6), Some("Launch".to_string()));
    let pad_pos = (7, 6);
    g.map.tiles.get_mut(&pad_pos).unwrap().district = Some(crate::name!("spaceport"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad_pos);
    g.cities.get_mut(&cid).unwrap().pop = 12;
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 60.0,
            ..Default::default()
        },
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, cid, plan)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (mut g, cid, plan) = setup_modern_spaceport_game();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    off.claim_hub_anti_air(&mut g, 0, &plan);
    assert!(g.cities[&cid].queue.is_empty());

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_anti_air_shields_spaceports_and_hubs();
    frozen.claim_hub_anti_air(&mut g, 0, &plan);
    assert!(g.cities[&cid].queue.is_empty());
}

#[test]
fn claims_mobile_sam_for_uncovered_spaceport_and_spares_launch() {
    let (mut g, cid, plan) = setup_modern_spaceport_game();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_anti_air_shields_spaceports_and_hubs();
    ai.claim_hub_anti_air(&mut g, 0, &plan);
    assert!(
        matches!(
            g.cities[&cid].queue.first(),
            Some(Item::Unit { unit }) if unit == "mobile_sam" || unit == "anti_air_gun"
        ),
        "expected ground AA claim, got {:?}",
        g.cities[&cid].queue.first()
    );
    let head = g.cities[&cid].queue.first().unwrap().clone();
    assert!(ai.hub_anti_air_holds(&g, 0, cid, &head));

    // Must never displace an active Space Race launch project.
    let (mut g2, cid2, plan2) = setup_modern_spaceport_game();
    g2.cities.get_mut(&cid2).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    ai.claim_hub_anti_air(&mut g2, 0, &plan2);
    assert_eq!(
        g2.cities[&cid2].queue.first(),
        Some(&Item::Project {
            project: crate::name!("launch_earth_satellite"),
        })
    );
}
