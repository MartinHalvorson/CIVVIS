use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn test_plan(g: &Game, strategy: GrandStrategy, desired_cities: usize) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities,
        assessed_turn: g.turn,
    }
}

#[test]
fn golden_dedications_price_board_payoffs_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("golden-dedications-price-board-payoffs", |ai| {
        ai.golden_dedications_price_board_payoffs
    });
}

#[test]
fn golden_age_non_religious_seat_skips_alphabetical_exodus_for_monumentality_or_free_inquiry() {
    let mut g = Game::new_full(2, 24, 16, 7201, 200, 1, false);
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("settler");
    let _cid = g.found_city_for(0, settler, None);
    g.world_era = 1;
    g.players[0].civ = "Rome".to_string();
    g.players[0].age = "golden".to_string();
    g.players[0].dedication_choices = 1;
    g.players[0].religion = None;
    g.players[0].faith = 450.0;
    let plan = test_plan(&g, GrandStrategy::Science, 6);

    // Off / frozen must leave dedications untouched.
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_golden_dedications_price_board_payoffs();
    frozen.rival_rules_frozen = true;
    assert!(!frozen.choose_golden_dedications_by_board(&mut g, 0, &plan));
    assert_eq!(g.players[0].dedication_choices, 1);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_golden_dedications_price_board_payoffs();
    assert!(ai.choose_golden_dedications_by_board(&mut g, 0, &plan));
    assert_eq!(g.players[0].dedication_choices, 0);
    assert!(
        g.players[0].dedications.contains("monumentality"),
        "Faith-rich expanding Golden Age seat must pick monumentality over alphabetical exodus: {:?}",
        g.players[0].dedications
    );
    assert!(!g.players[0]
        .dedications
        .contains("exodus_of_the_evangelists"));
}

#[test]
fn heartbeat_of_steam_outranks_to_arms_for_peaceful_high_adjacency_campuses() {
    let mut g = Game::new_full(2, 24, 16, 7202, 200, 4, false);
    g.world_era = 4;
    let settler = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "settler")
        .map(|u| u.pos)
        .expect("settler");
    let cid = g.found_city_for(0, settler, None);
    let cpos = g.cities[&cid].pos;
    let nbrs: Vec<_> = g.nbrs(cpos).into_iter().collect();
    let campus_pos = nbrs[0];
    // Surround campus_pos with mountains so its Science adjacency is huge.
    for nb in g.nbrs(campus_pos) {
        if nb != cpos {
            if let Some(tile) = g.map.tiles.get_mut(&nb) {
                tile.terrain = crate::name!("mountain");
                tile.hills = false;
                tile.feature = None;
            }
        }
    }
    if let Some(tile) = g.map.tiles.get_mut(&campus_pos) {
        tile.terrain = crate::name!("grassland");
        tile.district = Some(crate::name!("campus"));
        tile.pillaged = false;
        tile.submerged = false;
    }
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    let plan = test_plan(&g, GrandStrategy::Science, 4);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_golden_dedications_price_board_payoffs();
    let steam = ai.golden_dedication_board_value(&g, 0, "heartbeat_of_steam", &plan);
    let arms = ai.golden_dedication_board_value(&g, 0, "to_arms", &plan);
    assert!(
        steam > arms + 40.0,
        "peaceful Science seat with high-adjacency Campus must prefer heartbeat_of_steam ({steam}) over to_arms ({arms})"
    );
}
