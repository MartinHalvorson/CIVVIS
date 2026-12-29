use super::*;
use crate::mirror::{LiveMirror, Snapshot, TilesChunk};
use std::sync::Arc;

fn game() -> Game {
    Game::new_full(2, 8, 8, 1, 250, 0, false)
}

fn state(rows: serde_json::Value) -> StateSnapshot {
    serde_json::from_value(serde_json::json!({
        "turn":163, "techs":["TECH_NANOTECHNOLOGY"], "research_tree":rows
    }))
    .unwrap()
}

fn observed() -> StateSnapshot {
    // Native002152 at163/0: Smart Materials is revealed, but Fusion is missing.
    state(serde_json::json!([{
        "t":"TECH_SMART_MATERIALS",
        "requires":["TECH_NANOTECHNOLOGY","TECH_NUCLEAR_FUSION"],
        "can_research":false
    }]))
}

#[cfg(any())]
fn revealed_native_requirements_replace_the_generated_route_and_follow_new_knowledge() {
    let mut g = game();
    install_advanced_ai_branch(&mut g);
    let baseline = g.rules.clone();
    g.players[0].techs.insert(crate::name!("nanotechnology"));
    let mut gaps = Vec::new();
    apply(&mut g, &observed(), &mut gaps);
    assert!(gaps.is_empty());
    assert_eq!(
        g.rules.techs["smart_materials"].requires,
        vec![
            crate::name!("nanotechnology"),
            crate::name!("nuclear_fusion")
        ]
    );
    assert!(!g
        .available_techs(0)
        .contains(&crate::name!("smart_materials")));
    g.players[0].techs.insert(crate::name!("nuclear_fusion"));
    assert!(g
        .available_techs(0)
        .contains(&crate::name!("smart_materials")));
    assert_eq!(
        baseline.techs["smart_materials"].requires,
        vec![crate::name!("advanced_ai")]
    );
    assert_eq!(
        g.rules.techs["offworld_mission"].requires, baseline.techs["offworld_mission"].requires,
        "hidden facts were not inferred"
    );
    assert_eq!(
        g.rules.techs["smart_materials"].cost,
        baseline.techs["smart_materials"].cost
    );
}

#[cfg(any())]
fn absent_empty_and_semantically_unchanged_observations_keep_the_original_rules() {
    let mut g = game();
    let baseline = g.rules.clone();
    let mut gaps = Vec::new();
    for s in [
        StateSnapshot::default(),
        state(serde_json::json!([])),
        state(serde_json::json!([
            {"t":"TECH_THE_WHEEL","requires":["TECH_MINING"]},
            {"t":"TECH_POTTERY","requires":[]}
        ])),
    ] {
        apply(&mut g, &s, &mut gaps);
        assert!(Arc::ptr_eq(&baseline, &g.rules));
        assert!(g.host_research_base_rules.is_none());
    }
    assert!(gaps.is_empty());
}

#[cfg(any())]
fn persistent_and_fresh_mirrors_refresh_and_rewind_without_poisoning_the_template() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 163,
        width: 8,
        height: 8,
        chunk: 1,
        plots: vec![],
    }]);
    let mut s = observed();
    let old = LiveMirror::new(
        &snapshot,
        &StateSnapshot {
            turn: 163,
            ..Default::default()
        },
        2,
        1,
        250,
        0,
    );
    let generated = old.game.rules.techs["smart_materials"].requires.clone();
    let mut live = LiveMirror::new(&snapshot, &s, 2, 1, 250, 0);
    assert_ne!(live.game.rules.techs["smart_materials"].requires, generated);
    s.frame = 1;
    s.research_tree = None;
    live.sync(&snapshot, &s, 0);
    assert_eq!(live.game.rules.techs["smart_materials"].requires, generated);
    s.turn += 1;
    s.research_tree = observed().research_tree;
    live.sync(&snapshot, &s, 0);
    assert_eq!(
        live.game.rules.techs["smart_materials"].requires,
        vec![
            crate::name!("nanotechnology"),
            crate::name!("nuclear_fusion")
        ]
    );
    let fresh = LiveMirror::new(
        &snapshot,
        &StateSnapshot {
            turn: 163,
            ..Default::default()
        },
        2,
        1,
        250,
        0,
    );
    assert_eq!(
        fresh.game.rules.techs["smart_materials"].requires,
        generated
    );
    assert_eq!(old.game.rules.techs["smart_materials"].requires, generated);
}

#[cfg(any())]
fn malformed_duplicate_unknown_and_cyclic_snapshots_restore_the_baseline() {
    for rows in [
        serde_json::json!([{"t":"TECH_WRITING"}]),
        serde_json::json!([{"t":"TECH_MISSING","requires":[]}]),
        serde_json::json!([{"t":"TECH_WRITING","requires":["TECH_MISSING"]}]),
        serde_json::json!([
            {"t":"TECH_WRITING","requires":[]},
            {"t":"TECH_WRITING","requires":["TECH_POTTERY"]}
        ]),
        serde_json::json!([{"t":"TECH_WRITING","requires":["TECH_WRITING"]}]),
        serde_json::json!([{"t":"TECH_POTTERY","requires":["TECH_WRITING"]}]),
    ] {
        let mut g = game();
        let baseline = g.rules.clone();
        apply(&mut g, &observed(), &mut Vec::new());
        let mut gaps = Vec::new();
        apply(&mut g, &state(rows), &mut gaps);
        assert!(Arc::ptr_eq(&baseline, &g.rules));
        assert_eq!(
            g.rules.techs["writing"].requires,
            vec![crate::name!("pottery")]
        );
        assert!(!gaps.is_empty());
    }
}

/// Another mod's technologies (Harmony in Diversity, Extended Eras) stand
/// between ours. The rest of the tree is the host's all the same.
#[cfg(any())]
fn technologies_of_another_mod_do_not_cost_the_rest_of_the_tree() {
    let mut g = game();
    let baseline = g.rules.clone();
    let mut shown = state(serde_json::json!([
        {"t":"TECH_ELSEWHERE","requires":["TECH_MINING"],"can_research":true},
        {"t":"TECH_MINING","requires":[],"can_research":false},
        {"t":"TECH_POTTERY","requires":[],"can_research":true},
        {"t":"TECH_WHEEL","requires":["TECH_ELSEWHERE"],"can_research":false},
        {"t":"TECH_WRITING","requires":["TECH_ELSEWHERE","TECH_POTTERY"],"can_research":false}
    ]));
    shown.techs = vec!["TECH_MINING".into()];
    let mut gaps = Vec::new();
    apply(&mut g, &shown, &mut gaps);
    assert_eq!(gaps, ["research_tree:unknown_node:TECH_ELSEWHERE"]);
    let [mining, pottery] = [crate::name!("mining"), crate::name!("pottery")];
    assert_eq!(g.rules.techs["writing"].requires, vec![mining, pottery]);
    assert_eq!(g.rules.techs["wheel"].requires, vec![mining]);
    let can = |g: &Game, tech: &str| g.host_can_research(0, Name::new(tech));
    assert_eq!(can(&g, "wheel"), Some(true), "by way of the other one");
    assert_eq!(can(&g, "writing"), Some(false), "Pottery is missing too");
    assert_eq!(can(&g, "pottery"), Some(true));

    // The next board shows the same tree and shares its rules.
    let mut next = Game::new_full(2, 8, 8, 1, 250, 0, false);
    next.rules = baseline.clone();
    apply(&mut next, &shown, &mut Vec::new());
    assert!(Arc::ptr_eq(&next.rules, &g.rules));
    assert_eq!(can(&next, "wheel"), Some(true));

    // An ordinary tree after it is laid over the original rules.
    apply(&mut g, &state(serde_json::json!([])), &mut Vec::new());
    assert!(Arc::ptr_eq(&baseline, &g.rules));
}

#[cfg(any())]
fn native_graph_round_trip_keeps_a_valid_generated_layout_and_observed_differences() {
    let mut g = game();
    let generated = g.rules.future_tree_layout();
    let ordinary = serde_json::to_value(&g).unwrap();
    assert!(ordinary.get("host_research_prerequisites").is_none());
    apply(&mut g, &observed(), &mut Vec::new());
    let saved = serde_json::to_value(&g).unwrap();
    assert_eq!(
        saved["future_tree_layout"],
        serde_json::to_value(&generated).unwrap()
    );
    assert_eq!(
        saved["host_research_prerequisites"]["smart_materials"],
        serde_json::json!(["nanotechnology", "nuclear_fusion"])
    );
    let mut loaded: Game = serde_json::from_value(saved).unwrap();
    assert_eq!(
        loaded.rules.techs["smart_materials"].requires,
        g.rules.techs["smart_materials"].requires
    );
    loaded
        .set_host_research_prerequisites(BTreeMap::new())
        .unwrap();
    assert_eq!(loaded.rules.future_tree_layout(), generated);
    assert_ne!(
        loaded.rules.techs["smart_materials"].requires,
        g.rules.techs["smart_materials"].requires
    );
}

#[cfg(any())]
fn speculative_clone_can_clear_observations_without_changing_the_observed_board() {
    let mut g = game();
    apply(&mut g, &observed(), &mut Vec::new());
    let observed_rules = g.rules.clone();
    let mut branch = g.clone();
    branch
        .set_host_research_prerequisites(BTreeMap::new())
        .unwrap();
    assert!(Arc::ptr_eq(&g.rules, &observed_rules));
    assert_ne!(
        branch.rules.techs["smart_materials"].requires,
        g.rules.techs["smart_materials"].requires
    );
}

/// One technology more than [`observed`] shows.
fn observed_later() -> StateSnapshot {
    state(serde_json::json!([
        {"t":"TECH_SMART_MATERIALS","requires":["TECH_NANOTECHNOLOGY","TECH_NUCLEAR_FUSION"],"can_research":false},
        {"t":"TECH_CYBERNETICS","requires":["TECH_LASERS"],"can_research":true}
    ]))
}

#[cfg(any())]
fn boards_that_show_the_same_tree_share_its_rules_and_a_new_one_gets_its_own() {
    let mut template = game();
    install_advanced_ai_branch(&mut template);
    let smart = crate::name!("smart_materials");
    let laid_on = |own: &Game, state: &StateSnapshot| {
        let mut g = own.clone();
        let mut gaps = Vec::new();
        apply(&mut g, state, &mut gaps);
        assert!(gaps.is_empty(), "{gaps:?}");
        let own_rules = g.host_research_base_rules.as_ref();
        assert!(Arc::ptr_eq(own_rules.unwrap(), &own.rules));
        g
    };
    let first = laid_on(&template, &observed());
    let mut offered = observed();
    offered.research_tree.as_mut().unwrap()[0].can_research = Some(true);
    let second = laid_on(&template, &offered);
    assert!(Arc::ptr_eq(&first.rules, &second.rules));
    assert_eq!(first.host_revealed_research, second.host_revealed_research);
    assert_eq!(first.host_can_research(0, smart), Some(false));
    assert_eq!(second.host_can_research(0, smart), Some(true));

    // Rules laid anew say the same as those a run arrives at board by board.
    let later = laid_on(&template, &observed_later());
    assert!(!Arc::ptr_eq(&later.rules, &second.rules));
    SHOWN.set(None);
    let alone = laid_on(&template, &observed_later());
    assert!(!Arc::ptr_eq(&later.rules, &alone.rules));
    assert_eq!(later.host_revealed_research, alone.host_revealed_research);
    assert_eq!(later.rules.tech_ancestors, alone.rules.tech_ancestors);
    for (tech, spec) in &alone.rules.techs {
        assert_eq!(later.rules.techs[tech].requires, spec.requires, "{tech}");
    }

    // The same tree over the rules of another game is that game's.
    let mut other = template.clone();
    other.edit_rules();
    let elsewhere = laid_on(&other, &observed_later());
    assert!(!Arc::ptr_eq(&elsewhere.rules, &alone.rules));
}

/// From the first Future technology on, a run's memory grew by a whole ruleset
/// and its tables on every board, up to the room of the stores that held them.
#[cfg(any())]
fn what_a_plan_keeps_for_the_next_board_holds_no_rules() {
    let mut template = Game::new_full(2, 20, 14, 1, 250, 0, false);
    install_advanced_ai_branch(&mut template);
    let plan_on = |state: &StateSnapshot| {
        let mut g = template.clone();
        apply(&mut g, state, &mut Vec::new());
        let mut ai = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
        crate::ai::player::plan_frame(&mut ai, &mut g, 0, &BTreeMap::new());
        Arc::downgrade(&g.rules)
    };
    let first = plan_on(&observed());
    assert!(first.upgrade().is_some(), "for a board that shows the same");
    plan_on(&observed_later());
    assert_eq!(first.strong_count(), 0, "something still holds old rules");
}

/// Install an explicit generated Future technology tree: each column node's
/// column (0 or 1) and prerequisites. In this layout Offworld Mission
/// requires every technology of the second column.
fn install_generated_future_tree(g: &mut Game, columns: &[(&str, usize, &[&str])]) {
    let mut layout = g.rules.future_tree_layout();
    for (tech, column, requires) in columns {
        let cost = g.rules.techs[*tech].random_costs[*column];
        let entry = layout.techs.get_mut(&Name::new(tech)).unwrap();
        entry.cost = cost;
        entry.requires = requires.iter().map(|parent| Name::new(parent)).collect();
    }
    layout
        .techs
        .get_mut(&Name::new("offworld_mission"))
        .unwrap()
        .requires = columns
        .iter()
        .filter(|(_, column, _)| *column == 1)
        .map(|(tech, _, _)| Name::new(tech))
        .collect();
    let rules = g.edit_rules();
    crate::rules::apply_tree_layout("technology", &mut rules.techs, &layout.techs).unwrap();
    rules.tech_ancestors = crate::rules::ancestry(&rules.techs);
}

/// Advanced AI hangs from Nanotechnology. Only the observed branch to
/// Smart Materials passes through Nuclear Fusion.
fn install_advanced_ai_branch(g: &mut Game) {
    install_generated_future_tree(
        g,
        &[
            ("advanced_ai", 0, &["nanotechnology"]),
            ("seasteads", 0, &["nuclear_fusion"]),
            ("cybernetics", 0, &["robotics"]),
            ("smart_materials", 1, &["advanced_ai"]),
            ("advanced_power_cells", 1, &["seasteads"]),
            ("predictive_systems", 1, &["cybernetics"]),
        ],
    );
}

#[cfg(any())]
fn a_hidden_generated_reverse_edge_cannot_erase_a_valid_host_menu() {
    let mut g = game();
    install_advanced_ai_branch(&mut g);
    let original = g.rules.clone();
    let smart = crate::name!("smart_materials");
    let ai = crate::name!("advanced_ai");
    let fusion = crate::name!("nuclear_fusion");
    assert_eq!(original.techs[smart].requires, vec![ai]);
    // The host reveals Advanced AI through Seasteads. Its second
    // prerequisite is still hidden and happens to be a child in our draw.
    let s = state(serde_json::json!([
        {"t":"TECH_SEASTEADS","requires":["TECH_NANOTECHNOLOGY"],"can_research":false},
        {"t":"TECH_ADVANCED_AI","requires":["TECH_SEASTEADS","TECH_SMART_MATERIALS"],"can_research":false},
        {"t":"TECH_CYBERNETICS","requires":["TECH_ROBOTICS"],"can_research":true},
        {"t":"TECH_NUCLEAR_FUSION","requires":["TECH_LASERS"],"can_research":true}
    ]));
    let mut gaps = Vec::new();
    apply(&mut g, &s, &mut gaps);
    assert!(gaps.is_empty(), "{gaps:?}");
    assert_eq!(g.host_can_research(0, ai), Some(false));
    assert_eq!(g.host_can_research(0, fusion), Some(true));
    assert_eq!(g.host_can_research(0, smart), None);
    assert!(g.host_research_prerequisites_revealed(ai));
    assert!(!g.host_research_prerequisites_revealed(smart));
    assert!(g.rules.tech_ancestors["advanced_ai"].contains("smart_materials"));
    assert!(!g.rules.tech_ancestors["smart_materials"].contains("advanced_ai"));
    assert_eq!(
        g.rules.techs["predictive_systems"].requires,
        original.techs["predictive_systems"].requires
    );

    let saved = serde_json::to_value(&g).unwrap();
    assert!(saved["host_research_prerequisites"]
        .get("smart_materials")
        .is_none());
    let loaded: Game = serde_json::from_value(saved).unwrap();
    assert!(loaded.host_research_prerequisites_revealed(ai));
    // A host observation agreeing with the generated draw is still a reveal.
    assert!(loaded.host_research_prerequisites_revealed(crate::name!("cybernetics")));
    assert!(!loaded.host_research_prerequisites_revealed(smart));
    assert_eq!(loaded.rules.techs[ai].requires, g.rules.techs[ai].requires);
    assert_eq!(
        loaded.rules.techs[smart].requires,
        g.rules.techs[smart].requires
    );

    apply(&mut g, &StateSnapshot::default(), &mut gaps);
    assert!(Arc::ptr_eq(&original, &g.rules));
    assert_eq!(g.host_can_research(0, fusion), None);
    assert_eq!(g.rules.techs[smart].requires, vec![ai]);
}

#[cfg(any())]
fn a_cycle_between_two_reported_future_nodes_is_still_rejected() {
    let mut g = game();
    install_advanced_ai_branch(&mut g);
    let original = g.rules.clone();
    let s = state(serde_json::json!([
        {"t":"TECH_ADVANCED_AI","requires":["TECH_SMART_MATERIALS"],"can_research":false},
        {"t":"TECH_SMART_MATERIALS","requires":["TECH_ADVANCED_AI"],"can_research":false}
    ]));
    let mut gaps = Vec::new();
    apply(&mut g, &s, &mut gaps);
    assert_eq!(gaps, vec!["research_tree:cyclic prerequisites"]);
    assert!(Arc::ptr_eq(&original, &g.rules));
    assert_eq!(g.host_can_research(0, crate::name!("advanced_ai")), None);
}

#[cfg(any())]
fn actual_planner_uses_the_observed_ancestor_instead_of_the_generated_branch() {
    let mut legacy = game();
    for tile in legacy.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    legacy.found_city_for(0, (2, 2), None);
    install_advanced_ai_branch(&mut legacy);
    legacy.turn = 163;
    legacy.world_era = 7;
    legacy.players[0].techs = legacy
        .rules
        .techs
        .iter()
        .filter(|(tech, spec)| spec.era < 8 && **tech != "nuclear_fusion")
        .map(|(tech, _)| *tech)
        .collect();
    legacy.players[0].science_projects.extend([
        "launch_earth_satellite".to_string(),
        "launch_moon_landing".to_string(),
    ]);
    legacy.players[0].research = None;
    let mut observed_board = legacy.clone();
    apply(&mut observed_board, &observed(), &mut Vec::new());
    assert!(observed_board.rules.tech_ancestors["smart_materials"].contains("nuclear_fusion"));
    assert!(!observed_board.rules.tech_ancestors["smart_materials"].contains("advanced_ai"));
    assert!(!legacy.rules.tech_ancestors["smart_materials"].contains("nuclear_fusion"));
    let mut old_ai = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    let mut observed_ai = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    old_ai.plan_observed_turn(&mut legacy, 0);
    observed_ai.plan_observed_turn(&mut observed_board, 0);
    assert_eq!(legacy.players[0].research.as_deref(), Some("advanced_ai"));
    assert_eq!(
        observed_board.players[0].research.as_deref(),
        Some("nuclear_fusion")
    );
}

#[cfg(any())]
fn revealed_identity_is_retained_even_when_the_generated_list_matches_and_cleared_on_bad_or_old_exports(
) {
    let mut g = game();
    let node = crate::name!("smart_materials");
    let parents: Vec<String> = g.rules.techs[&node]
        .requires
        .iter()
        .map(|n| format!("TECH_{}", n.to_uppercase()))
        .collect();
    let baseline = g.rules.clone();
    let mut gaps = Vec::new();
    apply(
        &mut g,
        &state(
            serde_json::json!([{"t":"TECH_SMART_MATERIALS", "requires":parents, "can_research":true}]),
        ),
        &mut gaps,
    );
    assert!(g.host_research_prerequisites_revealed(node));
    assert_eq!(g.host_can_research(0, node), Some(true));
    assert_eq!(g.host_can_research(1, node), None);
    assert!(Arc::ptr_eq(&baseline, &g.rules));
    let copy = g.clone();
    apply(
        &mut g,
        &state(serde_json::json!([{"t":"TECH_SMART_MATERIALS"}])),
        &mut gaps,
    );
    assert!(!g.host_research_prerequisites_revealed(node));
    assert_eq!(g.host_can_research(0, node), None);
    assert_eq!(copy.host_can_research(0, node), Some(true));
    assert!(copy.host_research_prerequisites_revealed(node));
    apply(&mut g, &observed(), &mut gaps);
    assert!(g.host_research_prerequisites_revealed(node));
    assert_eq!(g.host_can_research(0, node), Some(false));
    apply(&mut g, &StateSnapshot::default(), &mut gaps);
    assert!(!g.host_research_prerequisites_revealed(node));
}
