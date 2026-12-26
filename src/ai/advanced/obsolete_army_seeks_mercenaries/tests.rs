use super::*;

fn fixture(target: Option<VictoryTarget>, on: bool) -> (Game, AdvancedAi, StrategicPlan, [u32; 2]) {
    let mut g = Game::new_full(2, 32, 20, 366_701, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.owner_city = None;
    }
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (22, 13), None);
    g.current = 0;
    g.turn = 60;
    g.players[0].techs.insert(crate::name!("archery"));
    g.players[0].techs.insert(crate::name!("machinery"));
    g.players[0].civics.extend(
        [
            "code_of_laws",
            "craftsmanship",
            "foreign_trade",
            "early_empire",
            "state_workforce",
            "political_philosophy",
            "military_tradition",
            "games_recreation",
            "defensive_tactics",
            "feudalism",
        ]
        .into_iter()
        .map(Name::new),
    );
    g.players[0].civic = None;
    g.players[0].gold = 400.0;
    g.players[0].gold_per_turn = 30.0;
    let archers = [
        g.spawn_test_unit("archer", 0, (4, 4)),
        g.spawn_test_unit("archer", 0, (9, 4)),
    ];
    let mut ai = match target {
        Some(lane) => AdvancedAi::targeting(lane),
        None => AdvancedAi::new(),
    };
    if on {
        ai.enable_obsolete_army_seeks_mercenaries();
    }
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, ai, plan, archers)
}

#[test]
fn off_by_default_and_legacy_and_frozen_rival_do_not_fire() {
    let (mut g, mut off, plan, archers) = fixture(Some(VictoryTarget::Science), false);
    assert!(off.all_lane_upgrade_civic_goal(&g, 0).is_none());
    assert!(off
        .all_lane_upgrade_return_step(&mut g, 0, archers[1], &plan)
        .is_none());

    let mut legacy = AdvancedAi::legacy();
    assert!(legacy.all_lane_upgrade_civic_goal(&g, 0).is_none());
    assert!(legacy
        .all_lane_upgrade_return_step(&mut g, 0, archers[1], &plan)
        .is_none());

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_obsolete_army_seeks_mercenaries();
    frozen.set_rival_rules_frozen();
    assert!(frozen.all_lane_upgrade_civic_goal(&g, 0).is_none());
    assert!(frozen
        .all_lane_upgrade_return_step(&mut g, 0, archers[1], &plan)
        .is_none());
}

#[test]
fn science_and_adaptive_seats_route_to_mercenaries_with_two_obsolete_units() {
    for target in [Some(VictoryTarget::Science), None] {
        let (mut g, ai, plan, _) = fixture(target, true);
        assert_eq!(ai.all_lane_upgrade_civic_goal(&g, 0), Some("mercenaries"));
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].civic.as_deref(), Some("military_training"));

        g.players[0]
            .civics
            .insert(crate::name!("military_training"));
        g.players[0].civic = None;
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].civic.as_deref(), Some("mercenaries"));

        g.players[0].civics.insert(crate::name!("mercenaries"));
        assert!(ai.all_lane_upgrade_civic_goal(&g, 0).is_none());
    }
}

#[test]
fn skips_domination_one_unit_missing_iron_and_keeps_religion_theology_first() {
    let (mut g, dom, _, _) = fixture(Some(VictoryTarget::Domination), true);
    assert!(dom.all_lane_upgrade_civic_goal(&g, 0).is_none());

    // Single obsolete unit does not divert the civic path.
    let (mut g1, sci, _, archers) = fixture(Some(VictoryTarget::Science), true);
    g1.units.remove(&archers[1]);
    assert!(sci.all_lane_upgrade_civic_goal(&g1, 0).is_none());

    // Warriors lacking Iron do not divert to Mercenaries.
    g.units.clear();
    g.players[0].techs.clear();
    g.players[0].techs.insert(crate::name!("iron_working"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 0.0);
    g.spawn_test_unit("warrior", 0, (4, 4));
    g.spawn_test_unit("warrior", 0, (5, 4));
    assert!(sci.all_lane_upgrade_civic_goal(&g, 0).is_none());
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 20.0);
    assert_eq!(sci.all_lane_upgrade_civic_goal(&g, 0), Some("mercenaries"));

    // Religion founder finishes Theology ahead of Mercenaries.
    let (mut gr, mut rel, _, _) = fixture(Some(VictoryTarget::Religion), true);
    rel.enable_religion_seat_fields_apostles();
    gr.players[0].religion = Some(crate::name!("buddhism"));
    gr.players[0].civics.insert(crate::name!("mysticism"));
    gr.players[0].civics.insert(crate::name!("drama_poetry"));
    gr.players[0].civic = None;
    let rel_plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: gr.turn,
    };
    rel.advanced_research(&mut gr, 0, &rel_plan);
    assert_eq!(
        gr.players[0].civic.as_deref(),
        Some("theology"),
        "Religion founder must finish Theology ahead of Mercenaries"
    );
}

#[test]
fn non_domination_obsolete_archer_walks_home_to_friendly_territory() {
    let (mut g, mut ai, plan, archers) = fixture(Some(VictoryTarget::Science), true);
    let outside = archers[1];
    let start_pos = g.units[&outside].pos;
    assert!(matches!(
        g.unit_gold_upgrade_detail(0, outside),
        Err("neutral territory" | "foreign territory")
    ));
    let acted = ai.all_lane_upgrade_return_step(&mut g, 0, outside, &plan);
    assert_eq!(acted, Some(true));
    assert!(
        g.wdist(g.units[&outside].pos, (4, 4)) < g.wdist(start_pos, (4, 4)),
        "obsolete Archer should step closer to friendly upgrade ground"
    );
}

#[test]
fn upgrade_return_yields_to_visible_hostile_but_ignores_fogged_hostile() {
    // Enemy warrior 4 tiles east of our archer at (9, 4): inside the 6-tile
    // combat radius but outside the archer's 2-tile sight.
    let (mut g, mut ai, plan, archers) = fixture(Some(VictoryTarget::Science), true);
    let outside = archers[1];
    g.at_war.insert((0, 1));
    g.spawn_test_unit("warrior", 1, (13, 4));
    assert_eq!(
        ai.all_lane_upgrade_return_step(&mut g, 0, outside, &plan),
        Some(true),
        "fogged hostile must not block upgrade return"
    );

    // Once spotted by a friendly scout, the visible hostile blocks upgrade return.
    let (mut g, mut ai, plan, archers) = fixture(Some(VictoryTarget::Science), true);
    let outside = archers[1];
    g.at_war.insert((0, 1));
    g.spawn_test_unit("warrior", 1, (13, 4));
    g.spawn_test_unit("scout", 0, (12, 4));
    assert!(
        ai.all_lane_upgrade_return_step(&mut g, 0, outside, &plan)
            .is_none(),
        "visible hostile within 6 tiles must keep unit on combat duty"
    );
}
