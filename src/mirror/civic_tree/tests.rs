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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

/// Both trees, over runs of boards that show other trees, the same ones, broken
/// ones and none: what is kept of the last tree gives every board what the
/// board would work out alone. The boards of a run are new ones, as the live
/// seat's are, or one that goes on.
#[cfg(any())]
fn a_tree_that_was_kept_is_the_one_a_board_works_out_alone() {
    let trees: Vec<StateSnapshot> = [
        serde_json::json!({}),
        serde_json::json!({"research_tree": [], "civic_tree": []}),
        // What the rules say already, first offered and then not.
        serde_json::json!({
            "research_tree": [{"t": "TECH_THE_WHEEL", "requires": ["TECH_MINING"], "can_research": true}],
            "civic_tree": [{"t": "CIVIC_CRAFTSMANSHIP", "requires": ["CIVIC_CODE_OF_LAWS"], "can_progress": true}]
        }),
        serde_json::json!({
            "research_tree": [{"t": "TECH_THE_WHEEL", "requires": ["TECH_MINING"], "can_research": false}],
            "civic_tree": [{"t": "CIVIC_CRAFTSMANSHIP", "requires": ["CIVIC_CODE_OF_LAWS"]}]
        }),
        // Another order.
        serde_json::json!({
            "research_tree": [{"t": "TECH_POTTERY", "requires": ["TECH_MINING"], "can_research": true}],
            "civic_tree": [{"t": "CIVIC_EARLY_EMPIRE", "requires": ["CIVIC_CRAFTSMANSHIP"], "can_progress": false}]
        }),
        serde_json::json!({
            "research_tree": [{"t": "TECH_POTTERY", "requires": ["TECH_MINING"]}],
            "civic_tree": [{"t": "CIVIC_EARLY_EMPIRE", "requires": ["CIVIC_CRAFTSMANSHIP"], "can_progress": true}]
        }),
        serde_json::json!({
            "research_tree": [
                {"t": "TECH_POTTERY", "requires": ["TECH_MINING"]},
                {"t": "TECH_WRITING", "requires": ["TECH_ANIMAL_HUSBANDRY"]}
            ],
            "civic_tree": [
                {"t": "CIVIC_EARLY_EMPIRE", "requires": ["CIVIC_CRAFTSMANSHIP"]},
                {"t": "CIVIC_MYSTICISM", "requires": ["CIVIC_CRAFTSMANSHIP"]}
            ]
        }),
        serde_json::json!({
            "research_tree": [{"t": "TECH_POTTERY"}],
            "civic_tree": [{"t": "CIVIC_NO_SUCH", "requires": []}]
        }),
        serde_json::json!({
            "research_tree": [{"t": "TECH_POTTERY", "requires": ["TECH_WRITING"]}],
            "civic_tree": [{"t": "CIVIC_CODE_OF_LAWS", "requires": ["CIVIC_EARLY_EMPIRE"]}]
        }),
    ]
    .into_iter()
    .map(|mut state| {
        state["turn"] = 40.into();
        serde_json::from_value(state).unwrap()
    })
    .collect();
    let template = game();
    let said = |g: &Game| {
        let techs = g
            .rules
            .techs
            .iter()
            .map(|(name, spec)| (*name, spec.requires.clone()));
        let civics = g
            .rules
            .civics
            .iter()
            .map(|(name, spec)| (*name, spec.requires.clone()));
        (
            techs.chain(civics).collect::<Vec<_>>(),
            (
                g.rules.tech_ancestors.clone(),
                g.rules.civic_ancestors.clone(),
            ),
            (
                g.host_research_base_rules.is_some(),
                g.host_civic_base_rules.is_some(),
            ),
            (
                g.host_revealed_research.clone(),
                g.host_revealed_civics.clone(),
            ),
            (
                g.host_research_eligibility.clone(),
                g.host_civic_eligibility.clone(),
            ),
        )
    };
    let lay_both = |g: &mut Game, state: &StateSnapshot| {
        let mut gaps = Vec::new();
        crate::mirror::research_tree::apply(g, state, &mut gaps);
        apply(g, state, &mut gaps);
        gaps
    };
    let n = trees.len();
    for run in 0..n * n * 2 {
        let (first, second, one_board) = (run / 2 % n, run / 2 / n, run % 2 == 1);
        let play = |keep: bool| {
            let mut g = template.clone();
            let mut heard = Vec::new();
            for tree in [first, second, first] {
                if !keep {
                    crate::mirror::research_tree::forget();
                    SHOWN_CIVICS.set(None);
                }
                if !one_board {
                    g = template.clone();
                }
                let gaps = lay_both(&mut g, &trees[tree]);
                heard.push((gaps, said(&g)));
            }
            heard
        };
        let alone = play(false);
        crate::mirror::research_tree::forget();
        SHOWN_CIVICS.set(None);
        assert_eq!(
            play(true),
            alone,
            "{first} {second} on one board: {one_board}"
        );
        // And once more, over what that run left behind.
        assert_eq!(play(true), alone, "{first} {second} again: {one_board}");
    }
}

/// Another mod's civic stands between two of ours.
#[cfg(any())]
fn civics_of_another_mod_do_not_cost_the_rest_of_the_tree() {
    let mut g = game();
    let mut gaps = Vec::new();
    let shown = state(serde_json::json!([
        {"t": "CIVIC_CODE_OF_LAWS", "requires": [], "can_progress": false},
        {"t": "CIVIC_ELSEWHERE", "requires": ["CIVIC_CODE_OF_LAWS"], "can_progress": true},
        {"t": "CIVIC_CRAFTSMANSHIP", "requires": ["CIVIC_ELSEWHERE"], "can_progress": false},
        {"t": "CIVIC_FOREIGN_TRADE", "requires": ["CIVIC_CODE_OF_LAWS"], "can_progress": true},
        {"t": "CIVIC_EARLY_EMPIRE", "requires": ["CIVIC_ELSEWHERE", "CIVIC_FOREIGN_TRADE"], "can_progress": false}
    ]));
    apply(&mut g, &shown, &mut gaps);
    assert_eq!(gaps, ["civic_tree:unknown_node:CIVIC_ELSEWHERE"]);
    let [laws, trade] = [crate::name!("code_of_laws"), crate::name!("foreign_trade")];
    assert_eq!(g.rules.civics["craftsmanship"].requires, vec![laws]);
    assert_eq!(g.rules.civics["early_empire"].requires, vec![laws, trade]);
    let offers = |civic| AdvancedAi::host_offers_civic(&g, 0, civic);
    assert!(
        offers(crate::name!("craftsmanship")),
        "by way of the other one"
    );
    assert!(offers(trade));
    assert!(!offers(crate::name!("early_empire")), "Foreign Trade first");
}

/// Real Era Stop deletes the civics after the last era of the game too.
#[cfg(any())]
fn a_civic_the_host_does_not_have_is_not_ordered() {
    let mut g = game();
    let [laws, craft] = [crate::name!("code_of_laws"), crate::name!("craftsmanship")];
    let mut rows = serde_json::json!([
        {"t": "CIVIC_CODE_OF_LAWS", "requires": [], "can_progress": false},
        {"t": "CIVIC_FOREIGN_TRADE", "requires": ["CIVIC_CODE_OF_LAWS"], "can_progress": true}
    ]);
    apply(&mut g, &state(rows.clone()), &mut Vec::new());
    assert!(
        AdvancedAi::host_offers_civic(&g, 0, craft),
        "Code of Laws is missing"
    );
    g.players[0].civics.insert(laws);
    assert!(
        !AdvancedAi::host_offers_civic(&g, 0, craft),
        "the host would list it by now"
    );
    rows.as_array_mut().unwrap().push(serde_json::json!(
        {"t": "CIVIC_CRAFTSMANSHIP", "requires": ["CIVIC_CODE_OF_LAWS"], "can_progress": true}
    ));
    apply(&mut g, &state(rows), &mut Vec::new());
    assert!(AdvancedAi::host_offers_civic(&g, 0, craft));
}
