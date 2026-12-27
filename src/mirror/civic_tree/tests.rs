use super::*;
use crate::ai::AdvancedAi;
use std::sync::Arc;

fn game() -> Game {
    Game::new_full(2, 8, 8, 1, 250, 0, false)
}

fn state(rows: serde_json::Value) -> StateSnapshot {
    serde_json::from_value(serde_json::json!({
        "turn": 15, "civics": ["CIVIC_CODE_OF_LAWS"], "civic_tree": rows
    }))
    .unwrap()
}

#[test]
fn revealed_shuffled_civic_requirements_update_ancestors_and_availability() {
    let mut g = game();
    let baseline = g.rules.clone();
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    // Shuffle Early Empire to require Craftsmanship instead of Foreign Trade.
    let s = state(serde_json::json!([
        {"t": "CIVIC_CODE_OF_LAWS", "requires": [], "can_progress": false},
        {"t": "CIVIC_CRAFTSMANSHIP", "requires": ["CIVIC_CODE_OF_LAWS"], "can_progress": true},
        {"t": "CIVIC_EARLY_EMPIRE", "requires": ["CIVIC_CRAFTSMANSHIP"], "can_progress": false}
    ]));
    let mut gaps = Vec::new();
    apply(&mut g, &s, &mut gaps);
    assert!(gaps.is_empty());
    assert_eq!(
        g.rules.civics["early_empire"].requires,
        vec![crate::name!("craftsmanship")]
    );
    assert!(g.rules.civic_ancestors["early_empire"].contains("craftsmanship"));
    assert!(!g
        .available_civics(0)
        .contains(&crate::name!("early_empire")));
    assert_eq!(
        g.host_can_progress_civic(0, crate::name!("craftsmanship")),
        Some(true)
    );
    assert_eq!(
        g.host_can_progress_civic(0, crate::name!("early_empire")),
        Some(false)
    );
    assert!(g.host_civic_prerequisites_revealed(crate::name!("early_empire")));
    g.players[0].civics.insert(crate::name!("craftsmanship"));
    assert!(g
        .available_civics(0)
        .contains(&crate::name!("early_empire")));
    assert_eq!(
        baseline.civics["early_empire"].requires,
        vec![crate::name!("foreign_trade")]
    );
}

#[test]
fn absent_empty_and_unchanged_civic_observations_keep_original_rules() {
    let mut g = game();
    let baseline = g.rules.clone();
    let mut gaps = Vec::new();
    for s in [
        StateSnapshot::default(),
        state(serde_json::json!([])),
        state(serde_json::json!([
            {"t": "CIVIC_CODE_OF_LAWS", "requires": []},
            {"t": "CIVIC_CRAFTSMANSHIP", "requires": ["CIVIC_CODE_OF_LAWS"]}
        ])),
    ] {
        apply(&mut g, &s, &mut gaps);
        assert!(Arc::ptr_eq(&baseline, &g.rules));
        assert!(g.host_civic_base_rules.is_none());
    }
    assert!(gaps.is_empty());
}

#[test]
fn research_tree_and_civic_tree_overlays_compose_without_clobbering() {
    let mut g = game();
    let baseline = g.rules.clone();
    let both: StateSnapshot = serde_json::from_value(serde_json::json!({
        "turn": 163,
        "techs": ["TECH_MINING"],
        "civics": ["CIVIC_CODE_OF_LAWS"],
        "research_tree": [
            {"t": "TECH_POTTERY", "requires": ["TECH_MINING"], "can_research": true}
        ],
        "civic_tree": [
            {"t": "CIVIC_EARLY_EMPIRE", "requires": ["CIVIC_CRAFTSMANSHIP"], "can_progress": false}
        ]
    }))
    .unwrap();
    let mut gaps = Vec::new();
    crate::mirror::research_tree::apply(&mut g, &both, &mut gaps);
    apply(&mut g, &both, &mut gaps);
    assert!(gaps.is_empty());
    assert_eq!(
        g.rules.techs["pottery"].requires,
        vec![crate::name!("mining")]
    );
    assert_eq!(
        g.rules.civics["early_empire"].requires,
        vec![crate::name!("craftsmanship")]
    );

    // Clearing civic_tree restores civics while preserving the tech overlay.
    let only_tech: StateSnapshot = serde_json::from_value(serde_json::json!({
        "turn": 164,
        "research_tree": [
            {"t": "TECH_POTTERY", "requires": ["TECH_MINING"], "can_research": true}
        ]
    }))
    .unwrap();
    crate::mirror::research_tree::apply(&mut g, &only_tech, &mut gaps);
    apply(&mut g, &only_tech, &mut gaps);
    assert!(gaps.is_empty());
    assert_eq!(
        g.rules.techs["pottery"].requires,
        vec![crate::name!("mining")]
    );
    assert_eq!(
        g.rules.civics["early_empire"].requires,
        baseline.civics["early_empire"].requires
    );

    // Clearing both restores clean baseline requirements.
    let empty = StateSnapshot::default();
    crate::mirror::research_tree::apply(&mut g, &empty, &mut gaps);
    apply(&mut g, &empty, &mut gaps);
    assert_eq!(
        g.rules.techs["pottery"].requires,
        baseline.techs["pottery"].requires
    );
    assert_eq!(
        g.rules.civics["early_empire"].requires,
        baseline.civics["early_empire"].requires
    );
}

#[test]
fn cyclic_civic_prerequisites_fail_cleanly_and_reset() {
    let mut g = game();
    let s = state(serde_json::json!([
        {"t": "CIVIC_CRAFTSMANSHIP", "requires": ["CIVIC_EARLY_EMPIRE"]},
        {"t": "CIVIC_EARLY_EMPIRE", "requires": ["CIVIC_CRAFTSMANSHIP"]}
    ]));
    let mut gaps = Vec::new();
    apply(&mut g, &s, &mut gaps);
    assert_eq!(gaps, vec!["civic_tree:cyclic prerequisites"]);
    assert!(g.host_civic_base_rules.is_none());
}

#[test]
fn host_offers_civic_filters_unoffered_and_hidden_shuffle_civics() {
    let mut g = game();
    g.game_modes.insert("GAMEMODE_TREE_RANDOMIZER".into());
    g.players[0].civics.insert(crate::name!("code_of_laws"));
    let s = state(serde_json::json!([
        {"t": "CIVIC_CODE_OF_LAWS", "requires": [], "can_progress": false},
        {"t": "CIVIC_CRAFTSMANSHIP", "requires": ["CIVIC_CODE_OF_LAWS"], "can_progress": true},
        {"t": "CIVIC_FOREIGN_TRADE", "requires": ["CIVIC_CODE_OF_LAWS"], "can_progress": false}
    ]));
    let mut gaps = Vec::new();
    apply(&mut g, &s, &mut gaps);
    assert!(gaps.is_empty());
    assert!(AdvancedAi::host_offers_civic(
        &g,
        0,
        crate::name!("craftsmanship")
    ));
    assert!(!AdvancedAi::host_offers_civic(
        &g,
        0,
        crate::name!("foreign_trade")
    ));
    // Hidden unexported civic is withheld in Tech & Civic Shuffle mode.
    assert!(!AdvancedAi::host_offers_civic(
        &g,
        0,
        crate::name!("early_empire")
    ));
}
