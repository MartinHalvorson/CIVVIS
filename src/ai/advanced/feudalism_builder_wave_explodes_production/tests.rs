use super::*;

fn setup_feudalism_wave_game() -> (Game, Vec<u32>, StrategicPlan) {
    let mut g = Game::new_full(2, 24, 16, 911_202, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = true;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    g.turn = 80;
    g.players[0].techs.insert(crate::name!("mining"));
    g.players[0].civics.insert(crate::name!("feudalism"));
    g.players[0].policies.insert(crate::name!("serfdom"));
    let coords = [(4, 5), (10, 5), (16, 5)];
    let mut cities = Vec::new();
    for (idx, pos) in coords.into_iter().enumerate() {
        let cid = g.found_city_for(0, pos, Some(format!("City{idx}")));
        g.cities.get_mut(&cid).unwrap().pop = 5;
        g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            crate::rules::Yields {
                production: 15.0,
                ..Default::default()
            },
        );
        cities.push(cid);
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
    };
    (g, cities, plan)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (mut g, cities, plan) = setup_feudalism_wave_game();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    off.claim_feudalism_builder_wave(&mut g, 0, &plan);
    assert!(cities.iter().all(|cid| g.cities[cid].queue.is_empty()));

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_feudalism_builder_wave_explodes_production();
    frozen.claim_feudalism_builder_wave(&mut g, 0, &plan);
    assert!(cities.iter().all(|cid| g.cities[cid].queue.is_empty()));
}

#[test]
fn slots_serfdom_and_launches_bounded_peacetime_builder_wave() {
    let (mut g, cities, plan) = setup_feudalism_wave_game();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_feudalism_builder_wave_explodes_production();

    let mut timely = Vec::new();
    ai.apply_feudalism_builder_wave_card(&g, 0, &cities, false, plan.strategy, &mut timely);
    assert!(
        timely.contains(&"serfdom"),
        "expected serfdom in timely cards, got {timely:?}"
    );

    // Protect city 0 with a Wonder; cities 1 and 2 should launch the wave.
    let wonder = Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: (5, 5),
    };
    g.cities.get_mut(&cities[0]).unwrap().queue = vec![wonder.clone()];
    ai.claim_feudalism_builder_wave(&mut g, 0, &plan);
    assert_eq!(g.cities[&cities[0]].queue.first(), Some(&wonder));
    let claimed = cities
        .iter()
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "builder"
            )
        })
        .count();
    assert_eq!(
        claimed, 2,
        "expected 2 safe cities to launch 5-charge Builders"
    );
    assert!(ai.feudalism_builder_wave_holds(
        &g,
        0,
        cities[1],
        &plan,
        &Item::Unit {
            unit: crate::name!("builder"),
        }
    ));
}
