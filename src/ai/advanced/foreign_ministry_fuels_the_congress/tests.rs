use super::*;

#[test]
fn foreign_ministry_fuels_the_congress_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "foreign-ministry-fuels-the-congress",
        |ai| ai.foreign_ministry_fuels_the_congress,
    );
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_foreign_ministry_fuels_the_congress();
    frozen.set_rival_rules_frozen();
    let game = Game::new_full(3, 24, 16, 42_134, 300, 0, false);
    assert!(!frozen.foreign_ministry_plaza_active(&game, 0));
}

fn plaza_ready_board(diplo_on: bool) -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(3, 24, 16, 42_134, 300, 0, false);
    g.victory_conditions.diplomatic = diplo_on;
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .expect("settler");
        g.found_city_for(pid, g.units[&settler].pos, None);
        g.remove_unit(settler);
    }
    let cap = g.player_city_ids(0)[0];
    // Give Tier-2 government + standing Government Plaza + Ancestral Hall so
    // Tier-2 Plaza buildings are legally producible.
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    g.players[0].government = Some("merchant_republic".to_string());
    g.players[0]
        .past_governments
        .insert("merchant_republic".to_string());
    let site = g.cities[&cap]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| {
            let tile = &g.map.tiles[pos];
            *pos != g.cities[&cap].pos
                && tile.district.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .expect("plaza site");
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("government_plaza"));
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("government_plaza"), site);
    g.cities
        .get_mut(&cap)
        .unwrap()
        .buildings
        .push(crate::name!("ancestral_hall"));
    g.cities.get_mut(&cap).unwrap().queue.clear();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 80,
    };
    (g, cap, plan)
}

#[test]
fn science_and_culture_claim_foreign_ministry_when_diplomatic_victory_is_on() {
    for target in [
        VictoryTarget::Science,
        VictoryTarget::Culture,
        VictoryTarget::Score,
    ] {
        let (mut g_off, cap, plan) = plaza_ready_board(true);
        let mut off = AdvancedAi::targeting(target);
        off.enable_plaza_serves_the_scientist_3();
        off.claim_queue_for_the_plaza_tier(&mut g_off, 0, &plan);
        assert_ne!(
            g_off.cities[&cap].queue.first(),
            Some(&Item::Building {
                building: crate::name!("foreign_ministry"),
            }),
            "{target:?} keeps its stock Tier-2 when gene is off"
        );

        let (mut g_on, cap, plan) = plaza_ready_board(true);
        let mut on = AdvancedAi::targeting(target);
        on.enable_plaza_serves_the_scientist_3();
        on.enable_foreign_ministry_fuels_the_congress();
        on.claim_queue_for_the_plaza_tier(&mut g_on, 0, &plan);
        assert_eq!(
            g_on.cities[&cap].queue.first(),
            Some(&Item::Building {
                building: crate::name!("foreign_ministry"),
            }),
            "{target:?} claims foreign_ministry when gene is on and Diplomatic Victory is enabled"
        );
    }
}

#[test]
fn science_only_shape_and_wartime_faith_emergency_keep_stock_tier() {
    // Diplomatic Victory OFF: Science keeps intelligence_agency.
    let (mut g_sci, cap, plan) = plaza_ready_board(false);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_plaza_serves_the_scientist_3();
    ai.enable_foreign_ministry_fuels_the_congress();
    ai.claim_queue_for_the_plaza_tier(&mut g_sci, 0, &plan);
    assert_eq!(
        g_sci.cities[&cap].queue.first(),
        Some(&Item::Building {
            building: crate::name!("intelligence_agency"),
        })
    );

    // Wartime with >= 600 Faith: Culture keeps grand_masters_chapel.
    let (mut g_war, cap, plan) = plaza_ready_board(true);
    g_war.at_war.insert((0, 1));
    g_war.players[0].faith = 750.0;
    let mut cul = AdvancedAi::targeting(VictoryTarget::Culture);
    cul.enable_plaza_serves_the_scientist_3();
    cul.enable_foreign_ministry_fuels_the_congress();
    cul.claim_queue_for_the_plaza_tier(&mut g_war, 0, &plan);
    assert_eq!(
        g_war.cities[&cap].queue.first(),
        Some(&Item::Building {
            building: crate::name!("grand_masters_chapel"),
        })
    );
}
