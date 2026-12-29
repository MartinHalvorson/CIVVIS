use super::*;
use crate::ai::advanced::{
    test_support::opt_in_off_in_both_controllers, GrandStrategy, StrategicPlan,
};
use crate::ai::BasicAi;

/// Only the known-tech set and era come from native Indonesia215700Z129/0.
/// The rest is a model fixture, not a reconstructed native board or outcome.
fn board() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 20, 14, 76_129, 300, 0, false);
    g.turn = 129;
    g.world_era = 5;
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    g.players[0].techs = [
        "animal_husbandry",
        "apprenticeship",
        "archery",
        "astrology",
        "astronomy",
        "banking",
        "bronze_working",
        "buttress",
        "cartography",
        "celestial_navigation",
        "construction",
        "currency",
        "economics",
        "education",
        "engineering",
        "gunpowder",
        "horseback_riding",
        "industrialization",
        "iron_working",
        "irrigation",
        "masonry",
        "mass_production",
        "mathematics",
        "metal_casting",
        "military_engineering",
        "military_tactics",
        "mining",
        "pottery",
        "sailing",
        "sanitation",
        "scientific_theory",
        "shipbuilding",
        "square_rigging",
        "steam_power",
        "stirrups",
        "wheel",
        "writing",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    g.players[0].research = None;
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (g, ai, plan)
}

#[test]
fn ships_off() {
    opt_in_off_in_both_controllers("science-chain-crosses-window", |ai| {
        ai.science_chain_crosses_window
    });
}

#[test]
fn chooser_crosses_the_window_only_for_the_enabled_science_chain() {
    let (mut g, mut ai, plan) = board();
    let initial = BasicAi::era_window_techs(&g, 0);
    assert!(!initial.is_empty());
    assert!(initial.iter().all(|t| !ai.tech_leads_to(&g, t, "rocketry")));
    for tag in ["flight", "replaceable_parts"] {
        let tech = Name::new(tag);
        assert!(g.available_techs(0).contains(&tech));
        assert!(!initial.contains(&tech));
        assert!(ai.tech_leads_to(&g, tag, "rocketry"));
    }
    ai.advanced_research(&mut g, 0, &plan);
    let off = g.players[0].research.as_deref().unwrap();
    assert!(initial.contains(&Name::new(off)));
    assert!(!ai.tech_leads_to(&g, off, "rocketry"));

    g.players[0].research = None;
    ai.enable_science_chain_crosses_window();
    ai.advanced_research(&mut g, 0, &plan);
    let on = g.players[0].research.as_deref().unwrap();
    assert!(g.available_techs(0).contains(&Name::new(on)));
    assert!(!initial.contains(&Name::new(on)));
    assert!(ai.tech_leads_to(&g, on, "rocketry"));
}

#[test]
fn an_adaptive_science_plan_recovers_its_missing_rocketry_route() {
    let (mut g, mut ai, mut plan) = board();
    g.turn = 150;
    plan.assessed_turn = g.turn;
    ai.victory_target = None;
    g.victory_conditions.diplomatic = false;
    g.victory_conditions.religious = false;
    let window = BasicAi::era_window_techs(&g, 0);
    assert!(window.iter().all(|t| !ai.tech_leads_to(&g, t, "rocketry")));
    ai.advanced_research(&mut g, 0, &plan);
    assert!(window.contains(&Name::new(g.players[0].research.as_deref().unwrap())));

    g.players[0].research = None;
    ai.enable_science_chain_crosses_window();
    let mut unhurried = window.clone();
    ai.admit_science_chain_steps(&g, 0, Some("rocketry"), Some("rocketry"), &mut unhurried);
    assert_eq!(unhurried, window);
    g.record_contact(0, 1);
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    ai.advanced_research(&mut g, 0, &plan);
    let step = g.players[0].research.as_deref().unwrap();
    assert!(g.available_techs(0).contains(&Name::new(step)));
    assert!(ai.tech_leads_to(&g, step, "rocketry"));
    assert_eq!(ai.victory_target, None);
}

#[test]
fn adaptive_admission_keeps_the_selected_goal_and_usable_window() {
    let (mut g, mut ai, _) = board();
    ai.enable_science_chain_crosses_window();
    ai.victory_target = None;
    g.record_contact(0, 1);
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    let initial = BasicAi::era_window_techs(&g, 0);
    for (diplomatic, religious, selected) in [
        (true, false, "rocketry"),
        (false, true, "rocketry"),
        (false, false, "machinery"),
    ] {
        g.victory_conditions.diplomatic = diplomatic;
        g.victory_conditions.religious = religious;
        let mut candidates = initial.clone();
        ai.admit_science_chain_steps(&g, 0, Some("rocketry"), Some(selected), &mut candidates);
        assert_eq!(candidates, initial);
    }
    let mut candidates = initial;
    candidates.push(crate::name!("flight"));
    let in_window = candidates.clone();
    ai.admit_science_chain_steps(&g, 0, Some("rocketry"), Some("rocketry"), &mut candidates);
    assert_eq!(candidates, in_window);
}

#[test]
fn admission_keeps_legal_steps_unique_and_excludes_unrelated_branches() {
    let (g, mut ai, _) = board();
    ai.enable_science_chain_crosses_window();
    let initial = BasicAi::era_window_techs(&g, 0);
    let mut candidates = initial.clone();
    ai.admit_science_chain_steps(&g, 0, Some("rocketry"), Some("rocketry"), &mut candidates);
    let added: Vec<_> = candidates
        .iter()
        .filter(|t| !initial.contains(t))
        .copied()
        .collect();
    assert_eq!(added.len(), 2);
    assert!(added.contains(&crate::name!("flight")));
    assert!(added.contains(&crate::name!("replaceable_parts")));
    let once = candidates.clone();
    ai.admit_science_chain_steps(&g, 0, Some("rocketry"), Some("rocketry"), &mut candidates);
    assert_eq!(candidates, once);
    assert!(candidates.iter().all(|t| g.available_techs(0).contains(t)));
}

#[test]
fn another_selected_goal_and_other_target_contracts_keep_the_window() {
    let (mut g, mut ai, _) = board();
    ai.enable_science_chain_crosses_window();
    let initial = BasicAi::era_window_techs(&g, 0);
    for selected in [None, Some("machinery")] {
        let mut candidates = initial.clone();
        ai.admit_science_chain_steps(&g, 0, Some("rocketry"), selected, &mut candidates);
        assert_eq!(candidates, initial);
    }
    for target in [
        None,
        Some(VictoryTarget::Culture),
        Some(VictoryTarget::Domination),
    ] {
        ai.victory_target = target;
        let mut candidates = initial.clone();
        ai.admit_science_chain_steps(&g, 0, Some("rocketry"), Some("rocketry"), &mut candidates);
        assert_eq!(candidates, initial);
    }
    ai.victory_target = Some(VictoryTarget::Science);
    g.victory_conditions.science = false;
    let mut candidates = initial.clone();
    ai.admit_science_chain_steps(&g, 0, Some("rocketry"), Some("rocketry"), &mut candidates);
    assert_eq!(candidates, initial);
}

#[test]
fn wartime_modernization_still_owns_the_research_slot() {
    let (mut g, mut ai, plan) = board();
    ai.enable_science_chain_crosses_window();
    let home = g.units[&g.player_unit_ids(1)[0]].pos;
    for _ in 0..2 {
        g.spawn_test_unit("archer", 0, home);
    }
    g.at_war.insert((0, 1));
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0),
        Some(crate::name!("machinery"))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("machinery"));
}

#[test]
fn existing_research_is_not_cancelled() {
    let (mut g, mut ai, plan) = board();
    ai.enable_science_chain_crosses_window();
    g.players[0].research = Some("machinery".to_string());
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("machinery"));
}

#[test]
fn large_no_barbarians_board_arms_science_chain_crosses_window_with_religious_on_and_parity() {
    let mut g = Game::new_full(6, 74, 46, 811_101, 250, 0, false);
    assert!(g.barb_pid.is_none());
    g.turn = 150;
    g.world_era = 5;
    g.victory_conditions.diplomatic = false;
    g.victory_conditions.religious = true;
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    let (_, base_ai, _) = board();
    let (sample_g, _, _) = board();
    g.players[0].techs = sample_g.players[0].techs.clone();
    g.players[0].research = None;
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".into());
    g.record_contact(0, 1);

    let window = BasicAi::era_window_techs(&g, 0);
    assert!(window
        .iter()
        .all(|t| !base_ai.tech_leads_to(&g, t, "rocketry")));

    // Explicit Science seat crosses the window without the opt-in flag.
    let sci = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!sci.science_chain_crosses_window);
    let mut sci_candidates = window.clone();
    sci.admit_science_chain_steps(
        &g,
        0,
        Some("rocketry"),
        Some("rocketry"),
        &mut sci_candidates,
    );
    assert!(
        sci_candidates
            .iter()
            .any(|t| sci.tech_leads_to(&g, t, "rocketry")),
        "large No-Barbarians Science seat crosses rolling window"
    );

    // Adaptive seat crosses the window even with Religious Victory enabled.
    let adaptive = AdvancedAi::new();
    let mut adaptive_candidates = window.clone();
    adaptive.admit_science_chain_steps(
        &g,
        0,
        Some("rocketry"),
        Some("rocketry"),
        &mut adaptive_candidates,
    );
    assert!(
        adaptive_candidates
            .iter()
            .any(|t| adaptive.tech_leads_to(&g, t, "rocketry")),
        "large No-Barbarians Adaptive seat crosses rolling window with Religious Victory on"
    );

    // Frozen rival and Barbarian-active boards preserve explicit opt-in gating.
    let mut frozen = sci.clone();
    frozen.set_rival_rules_frozen();
    let mut frozen_candidates = window.clone();
    frozen.admit_science_chain_steps(
        &g,
        0,
        Some("rocketry"),
        Some("rocketry"),
        &mut frozen_candidates,
    );
    assert_eq!(frozen_candidates, window);

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    let mut barb_candidates = window.clone();
    sci.admit_science_chain_steps(
        &with_barbs,
        0,
        Some("rocketry"),
        Some("rocketry"),
        &mut barb_candidates,
    );
    assert_eq!(barb_candidates, window);
}
