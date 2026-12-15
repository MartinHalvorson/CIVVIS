use super::*;

fn three_city_board() -> (Game, [u32; 3]) {
    let mut g = Game::new_full(2, 36, 24, 515_151, 250, 0, false);
    g.players[0].civ = "Gran Colombia".to_string();
    g.game_speed = crate::setup::GameSpeed::Online;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = true;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    let c0 = g.found_city_for(0, (8, 6), None);
    let c1 = g.found_city_for(0, (14, 6), None);
    let c2 = g.found_city_for(0, (20, 6), None);
    for cid in [c0, c1, c2] {
        g.cities.get_mut(&cid).unwrap().pop = 4;
    }
    (g, [c0, c1, c2])
}

fn default_plan(strategy: GrandStrategy, turn: u32) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: turn,
        rush: false,
    }
}

#[cfg(any())]
fn gene_ships_off_registers_and_toggles() {
    let ai = AdvancedAi::new();
    assert!(!ai.adaptive_and_diplomat_monuments);
    assert!(super::super::GENES.iter().any(|gene| gene.opt_in()
        && gene.tag == "adaptive-and-diplomat-monuments"
        && gene.field == "adaptive_and_diplomat_monuments"));
    let mut on = AdvancedAi::new();
    on.enable_adaptive_and_diplomat_monuments();
    assert!(on.adaptive_and_diplomat_monuments);
    on.disable_adaptive_and_diplomat_monuments();
    assert!(!on.adaptive_and_diplomat_monuments);
}

#[cfg(any())]
fn adaptive_and_diplomat_claim_monuments_and_are_noop_when_off() {
    for target in [None, Some(VictoryTarget::Diplomacy)] {
        let (mut g, cities) = three_city_board();
        let plan = default_plan(GrandStrategy::Science, g.turn);

        let mut off = match target {
            Some(t) => AdvancedAi::targeting(t),
            None => AdvancedAi::new(),
        };
        off.disable_adaptive_and_diplomat_monuments();
        off.claim_culture_monuments(&mut g, 0, &plan);
        assert!(
            cities.iter().all(|cid| g.cities[cid].queue.is_empty()),
            "exact no-op when off for target {target:?}"
        );

        let mut on = match target {
            Some(t) => AdvancedAi::targeting(t),
            None => AdvancedAi::new(),
        };
        on.enable_adaptive_and_diplomat_monuments();
        on.claim_culture_monuments(&mut g, 0, &plan);
        let monument = Item::Building {
            building: crate::name!("monument"),
        };
        assert!(
            cities
                .iter()
                .all(|cid| g.cities[cid].queue.first() == Some(&monument)),
            "all 3 cities should claim Monument when on for target {target:?}"
        );
    }
}

#[cfg(any())]
fn adaptive_skips_holy_site_after_prophet_race_closes_except_culture() {
    let mut g = Game::new_full(6, 36, 24, 515_151, 250, 0, false);
    // Fill all religion slots via rivals so Prophet race is closed for player 0.
    let slots = g.max_religions();
    for (idx, rival) in (1..g.players.len()).take(slots).enumerate() {
        g.players[rival].religion = Some(format!("RivalFaith{idx}"));
    }
    assert!(AdvancedAi::religion_race_lost(&g, 0));
    let sci_plan = default_plan(GrandStrategy::Science, g.turn);
    let cul_plan = default_plan(GrandStrategy::Culture, g.turn);

    let off = AdvancedAi::new();
    assert!(!off.adaptive_skips_lost_prophet_holy_site(&g, 0, &sci_plan, "holy_site"));

    let mut on = AdvancedAi::new();
    on.enable_adaptive_and_diplomat_monuments();
    assert!(on.adaptive_skips_lost_prophet_holy_site(&g, 0, &sci_plan, "holy_site"));
    assert!(
        !on.adaptive_skips_lost_prophet_holy_site(&g, 0, &cul_plan, "holy_site"),
        "Culture strategy retains Holy Site eligibility for Parks/Rock Bands"
    );
    assert!(
        !on.adaptive_skips_lost_prophet_holy_site(&g, 0, &sci_plan, "campus"),
        "non-Holy-Site districts are unaffected"
    );
}
