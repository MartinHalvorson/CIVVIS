use super::*;

fn setup_frontier_game() -> (Game, u32, Pos, Pos, StrategicPlan) {
    let mut g = Game::new_full(2, 24, 16, 912_202, 250, 0, false);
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
    g.turn = 90;
    g.players[0].techs.insert(crate::name!("bronze_working"));
    g.players[0].techs.insert(crate::name!("iron_working"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);

    let our_city = g.found_city_for(0, (5, 6), Some("BorderCity".into()));
    let rival_city = g.found_city_for(1, (13, 6), Some("RivalCity".into()));
    let rival_pos = g.cities[&rival_city].pos;
    g.players[0].explored.insert(rival_pos);

    // Give our border city its first Campus so it is eligible for a 2nd district.
    let campus_pos = (5, 7);
    g.cities
        .get_mut(&our_city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.cities.get_mut(&our_city).unwrap().pop = 5;

    let forward_tile = (6, 6);
    let rear_tile = (4, 6);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, our_city, forward_tile, rear_tile, plan)
}

#[test]
fn off_by_default_and_frozen_parity() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "encampments-anchor-threatened-frontiers",
        |ai| ai.encampments_anchor_threatened_frontiers,
    );
    let (g, cid, forward, _, plan) = setup_frontier_game();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    assert_eq!(
        off.frontier_encampment_anchor_bonus(&g, 0, cid, &plan, "encampment", forward),
        0.0
    );

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_encampments_anchor_threatened_frontiers();
    assert_eq!(
        frozen.frontier_encampment_anchor_bonus(&g, 0, cid, &plan, "encampment", forward),
        0.0
    );
}

#[test]
fn values_frontier_encampment_and_prefers_forward_screening_tile() {
    let (mut g, cid, forward, rear, plan) = setup_frontier_game();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_encampments_anchor_threatened_frontiers();

    let forward_bonus =
        ai.frontier_encampment_anchor_bonus(&g, 0, cid, &plan, "encampment", forward);
    let rear_bonus = ai.frontier_encampment_anchor_bonus(&g, 0, cid, &plan, "encampment", rear);
    assert!(
        forward_bonus >= 200.0,
        "expected strong frontier Encampment bonus, got {forward_bonus}"
    );
    assert!(
        forward_bonus > rear_bonus,
        "expected forward screening tile ({forward_bonus}) to beat rear tile ({rear_bonus})"
    );

    // Unexplored rival cities must not leak information across fog of war.
    g.players[0].explored.clear();
    assert_eq!(
        ai.frontier_encampment_anchor_bonus(&g, 0, cid, &plan, "encampment", forward),
        0.0
    );
}
