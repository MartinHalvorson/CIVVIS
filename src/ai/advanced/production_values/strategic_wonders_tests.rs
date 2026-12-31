use super::*;

fn test_board_with_city() -> (Game, u32) {
    let mut g = Game::new_full(2, 28, 18, 99_991, 250, 2, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    let pos = g.units[&settler].pos;
    let cid = g.found_city_for(0, pos, None);
    g.remove_unit(settler);
    g.turn = 40;
    (g, cid)
}

#[test]
fn kilwa_scales_with_one_vs_two_scientific_suzerainties_and_skips_conquest() {
    let (mut g, cid) = test_board_with_city();
    let spec = g.rules.wonders["kilwa_kisiwani"].clone();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    let mut sci_minors = Vec::new();
    for idx in 0..g.players.len() {
        if g.players[idx].is_city_state() {
            g.players[idx].civ = "Geneva".into();
            g.players[idx].alive = true;
            sci_minors.push(g.players[idx].id);
        }
    }
    assert!(sci_minors.len() >= 2, "fixture requires two city-states");

    let none_val = ai.strategic_wonder_value(&g, 0, cid, &spec, GrandStrategy::Science);
    g.players[0].envoys.push((sci_minors[0], 6));
    let one_val = ai.strategic_wonder_value(&g, 0, cid, &spec, GrandStrategy::Science);
    g.players[0].envoys.push((sci_minors[1], 6));
    let two_val = ai.strategic_wonder_value(&g, 0, cid, &spec, GrandStrategy::Science);
    let conquest_val = ai.strategic_wonder_value(&g, 0, cid, &spec, GrandStrategy::Conquest);

    assert!(
        one_val > none_val,
        "1 suzerain should beat 0: {one_val} vs {none_val}"
    );
    assert!(
        two_val > one_val,
        "2 suzerains should add empire bonus: {two_val} vs {one_val}"
    );
    assert_eq!(conquest_val, 0.0, "Conquest lane stays strictly 0.0");
}

#[test]
fn mausoleum_scales_with_workable_coast_tiles_and_excludes_lakes() {
    let (mut g, cid) = test_board_with_city();
    g.cities.get_mut(&cid).unwrap().pop = 8;
    let spec = g.rules.wonders["mausoleum_at_halicarnassus"].clone();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    let tiles: Vec<Pos> = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .filter(|&pos| pos != g.cities[&cid].pos)
        .take(4)
        .collect();
    for &pos in &tiles {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("grassland");
    }
    let land_val = ai.strategic_wonder_value(&g, 0, cid, &spec, GrandStrategy::Science);

    for &pos in &tiles {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("lake");
    }
    let lake_val = ai.strategic_wonder_value(&g, 0, cid, &spec, GrandStrategy::Science);
    assert!(
        (lake_val - land_val).abs() < 1e-6,
        "Lakes must not count for Mausoleum coast yields"
    );

    for &pos in &tiles {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    let coast_val = ai.strategic_wonder_value(&g, 0, cid, &spec, GrandStrategy::Science);
    assert!(
        coast_val > land_val + 400.0,
        "Coast tiles must raise Mausoleum value: {coast_val} vs {land_val}"
    );
}

#[test]
fn ruhr_valley_prices_city_mines_and_quarries() {
    let (mut g, cid) = test_board_with_city();
    let spec = g.rules.wonders["ruhr_valley"].clone();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    let tiles: Vec<Pos> = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .filter(|&pos| pos != g.cities[&cid].pos)
        .take(5)
        .collect();
    for &pos in &tiles {
        g.map.tiles.get_mut(&pos).unwrap().improvement = None;
    }
    let no_mines = ai.strategic_wonder_value(&g, 0, cid, &spec, GrandStrategy::Science);

    for &pos in &tiles {
        let t = g.map.tiles.get_mut(&pos).unwrap();
        t.hills = true;
        t.improvement = Some(crate::name!("mine"));
    }
    let with_mines = ai.strategic_wonder_value(&g, 0, cid, &spec, GrandStrategy::Science);
    assert!(
        with_mines > no_mines + 400.0,
        "Ruhr Valley must price city mines: {with_mines} vs {no_mines}"
    );
}

#[test]
fn pyramids_oracle_and_forbidden_city_price_board_state_and_skip_conquest() {
    let (mut g, cid) = test_board_with_city();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    let pyr = g.rules.wonders["pyramids"].clone();
    g.turn = 30;
    let early_pyr = ai.strategic_wonder_value(&g, 0, cid, &pyr, GrandStrategy::Science);
    g.turn = 230;
    let late_pyr = ai.strategic_wonder_value(&g, 0, cid, &pyr, GrandStrategy::Science);
    assert!(
        early_pyr > late_pyr,
        "Pyramids must be worth more early than late: {early_pyr} vs {late_pyr}"
    );

    let oracle = g.rules.wonders["oracle"].clone();
    let empty_oracle = ai.strategic_wonder_value(&g, 0, cid, &oracle, GrandStrategy::Science);
    let site = g.cities[&cid].owned_tiles[1];
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), site);
    let campus_oracle = ai.strategic_wonder_value(&g, 0, cid, &oracle, GrandStrategy::Science);
    assert!(
        campus_oracle > empty_oracle + 400.0,
        "Oracle must price specialty GPP districts: {campus_oracle} vs {empty_oracle}"
    );

    let fc = g.rules.wonders["forbidden_city"].clone();
    let fc_sci = ai.strategic_wonder_value(&g, 0, cid, &fc, GrandStrategy::Science);
    let fc_conq = ai.strategic_wonder_value(&g, 0, cid, &fc, GrandStrategy::Conquest);
    assert!(fc_sci > 0.0, "Forbidden City must be priced on Science");
    assert_eq!(fc_conq, 0.0, "Forbidden City stays 0.0 on Conquest");
}

#[test]
fn bbg_hagia_sophia_prices_empire_shrines_and_meenakshi_prices_woods_rainforest_faith() {
    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: crate::setup::BaseRuleset::Bbg,
        barbarians: false,
        ..crate::game::GameOptions::new(2, 24, 16, 44_302, 250, 0)
    });
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let c1 = g.found_city_for(0, (6, 6), None);
    let c2 = g.found_city_for(0, (14, 6), None);
    let ai = AdvancedAi::targeting(VictoryTarget::Religion);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    let hagia = g.rules.wonders["hagia_sophia"].clone();
    let hagia_before = ai.strategic_wonder_value(&g, 0, c1, &hagia, GrandStrategy::Science);
    for cid in [c1, c2] {
        crate::game::install_test_district(&mut g, cid, "holy_site");
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("shrine"));
    }
    let hagia_after = ai.strategic_wonder_value(&g, 0, c1, &hagia, GrandStrategy::Science);
    let hagia_frozen = frozen.strategic_wonder_value(&g, 0, c1, &hagia, GrandStrategy::Science);
    assert!(
        hagia_after > hagia_before + 100.0,
        "BBG Hagia Sophia prices +2 Science per Shrine ({hagia_after} vs {hagia_before})"
    );
    assert_eq!(
        hagia_frozen, hagia_before,
        "frozen rival preserves legacy Hagia Sophia valuation"
    );

    let meenakshi = g.rules.wonders["meenakshi_temple"].clone();
    let meenakshi_bare = ai.strategic_wonder_value(&g, 0, c1, &meenakshi, GrandStrategy::Religion);
    let tiles: Vec<Pos> = g.cities[&c1].owned_tiles.iter().copied().take(5).collect();
    for pos in tiles {
        g.map.tiles.get_mut(&pos).unwrap().feature = Some(crate::name!("forest"));
    }
    let meenakshi_woods = ai.strategic_wonder_value(&g, 0, c1, &meenakshi, GrandStrategy::Religion);
    assert!(
        meenakshi_woods > meenakshi_bare + 50.0,
        "BBG Meenakshi Temple prices empire Woods/Rainforest Faith ({meenakshi_woods} vs {meenakshi_bare})"
    );
}

/// EXPERIMENT: by coin, the league's route Wonders are worth what routes pay.
#[test]
fn by_coin_the_leagues_route_wonders_are_priced_by_the_routes() {
    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: crate::setup::BaseRuleset::Bbg,
        barbarians: false,
        ..crate::game::GameOptions::new(2, 24, 16, 44_303, 250, 0)
    });
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let home = g.found_city_for(0, (6, 6), None);
    let other = g.found_city_for(0, (11, 6), None);
    g.routes.push(crate::game::TradeRoute {
        origin: home,
        dest: other,
        owner: 0,
        ends: g.turn + 30,
    });
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let worth = |g: &Game, wonder: &str| {
        let spec = g.rules.wonders[wonder].clone();
        ai.strategic_wonder_value(g, 0, home, &spec, GrandStrategy::Science)
    };
    for wonder in ["great_zimbabwe", "university_of_sankore"] {
        let plain = worth(&g, wonder);
        let mut dealt = g.clone();
        (dealt.players[0].counters).insert("exp_wonders".to_string(), 1);
        let priced = worth(&dealt, wonder);
        assert!(priced > plain + 40.0, "{wonder}: {priced} against {plain}");
    }
}
