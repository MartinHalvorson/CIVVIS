use super::*;

fn setup_dq_game() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 20, 14, 912_101, 250, 0, false);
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
    g.turn = 95;
    g.players[0].techs.insert(crate::name!("mathematics"));
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    let cid = g.found_city_for(0, (5, 5), Some("Capital".into()));
    let dq_pos = (6, 5);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("diplomatic_quarter"), dq_pos);
    g.cities.get_mut(&cid).unwrap().pop = 7;
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    g.map.tiles.get_mut(&dq_pos).unwrap().district = Some(crate::name!("diplomatic_quarter"));
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 40.0,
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
    super::super::test_support::opt_in_off_in_both_controllers(
        "consulate-and-chancery-fuel-favor-and-envoys",
        |ai| ai.consulate_and_chancery_fuel_favor_and_envoys,
    );
    let (mut g, cid, plan) = setup_dq_game();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    off.claim_diplomatic_quarter_buildings(&mut g, 0, &plan);
    assert!(g.cities[&cid].queue.is_empty());

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_consulate_and_chancery_fuel_favor_and_envoys();
    frozen.claim_diplomatic_quarter_buildings(&mut g, 0, &plan);
    assert!(g.cities[&cid].queue.is_empty());
}

#[test]
fn claims_consulate_then_chancery_while_sparing_core_heads() {
    let (mut g, cid, plan) = setup_dq_game();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_consulate_and_chancery_fuel_favor_and_envoys();

    // Active Wonder head must be spared.
    let wonder = Item::Wonder {
        wonder: crate::name!("pyramids"),
        pos: (4, 5),
    };
    g.cities.get_mut(&cid).unwrap().queue = vec![wonder.clone()];
    ai.claim_diplomatic_quarter_buildings(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&wonder));

    // Idle Diplomatic Quarter city claims Consulate first.
    g.cities.get_mut(&cid).unwrap().queue.clear();
    ai.claim_diplomatic_quarter_buildings(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Building {
            building: crate::name!("consulate")
        })
    );

    // Once Consulate is built, claims Chancery next.
    g.cities.get_mut(&cid).unwrap().queue.clear();
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("consulate"));
    ai.claim_diplomatic_quarter_buildings(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Building {
            building: crate::name!("chancery")
        })
    );
}
