use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::HostResearchQuote;

fn fixture() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    g.turn = 179;
    g.world_era = 8;
    g.players[0].techs = g
        .rules
        .techs
        .keys()
        .copied()
        .filter(|t| !["advanced_ai", "smart_materials", "offworld_mission"].contains(&t.as_str()))
        .collect();
    g.players[0].research = Some("advanced_ai".into());
    g.players[0].research_progress = 383.773;
    g.players[0]
        .science_projects
        .insert("launch_moon_landing".into());
    g.set_host_research_prerequisites(BTreeMap::from([(
        crate::name!("smart_materials"),
        vec![crate::name!("seasteads")],
    )]))
    .unwrap();
    g.host_research_quotes = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([
            (
                crate::name!("advanced_ai"),
                HostResearchQuote {
                    cost: Some(1150.0),
                    progress: Some(383.773),
                },
            ),
            (
                crate::name!("smart_materials"),
                HostResearchQuote {
                    cost: Some(1150.0),
                    progress: Some(0.0),
                },
            ),
        ]),
    )]));
    g.host_research_eligibility = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([(crate::name!("smart_materials"), true)]),
    )]));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_revealed_launch_tech_takes_the_slot();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: 179,
        rush: false,
    };
    (g, ai, plan)
}

#[cfg(any())]
fn treatment_ships_off_in_both_controllers() {
    opt_in_off_in_both_controllers("revealed-launch-tech-takes-the-slot", |ai| {
        ai.revealed_launch_tech_takes_the_slot
    });
}

#[cfg(any())]
fn native_queue_yields_to_the_revealed_milestone_and_replans_do_not_repeat_it() {
    let (mut g, ai, plan) = fixture();
    let start = g.log.len();
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("smart_materials"));
    assert_eq!(g.players[0].research_progress, 0.0);
    assert_eq!(
        g.host_research_quotes[&0][&crate::name!("advanced_ai")].progress,
        Some(383.773)
    );
    ai.advanced_research(&mut g, 0, &plan);
    let research: Vec<_> = g
        .log
        .since(start)
        .filter(|(_, a)| matches!(a, Action::Research { .. }))
        .collect();
    assert_eq!(research.len(), 1);
}

#[cfg(any())]
fn off_missing_hidden_and_prerequisite_cases_keep_the_incumbent() {
    for case in 0..7 {
        let (mut g, mut ai, plan) = fixture();
        match case {
            0 => ai.disable_revealed_launch_tech_takes_the_slot(),
            1 => g.set_host_research_prerequisites(BTreeMap::new()).unwrap(),
            2 => g.host_research_quotes = Arc::new(BTreeMap::new()),
            3 => g
                .set_host_research_prerequisites(BTreeMap::from([(
                    crate::name!("smart_materials"),
                    vec![crate::name!("advanced_ai")],
                )]))
                .unwrap(),
            4 => {
                g.players[0].science_projects.clear();
            }
            5 => {
                g.host_research_eligibility = Arc::new(BTreeMap::new());
            }
            _ => {
                g.host_research_eligibility = Arc::new(BTreeMap::from([(
                    0,
                    BTreeMap::from([(crate::name!("smart_materials"), false)]),
                )]));
            }
        }
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(
            g.players[0].research.as_deref(),
            Some("advanced_ai"),
            "case {case}"
        );
        assert_eq!(g.players[0].research_progress, 383.773);
    }
}

#[cfg(any())]
fn earlier_research_priorities_cannot_turn_the_reconsideration_into_another_switch() {
    let (mut g, ai, mut plan) = fixture();
    g.players[0].techs.remove(&crate::name!("horseback_riding"));
    plan.rush = true;
    assert_eq!(
        ai.revealed_launch_research_switch(&g, 0),
        Some(("smart_materials", crate::name!("smart_materials")))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("advanced_ai"));
    assert_eq!(g.players[0].research_progress, 383.773);
}

fn last_branch(parents: &[Name]) -> (Game, AdvancedAi, StrategicPlan) {
    let (mut g, ai, plan) = fixture();
    let cells = crate::name!("advanced_power_cells");
    let goal = crate::name!("offworld_mission");
    let cyber = crate::name!("cybernetics");
    g.players[0].techs.insert(crate::name!("smart_materials"));
    g.players[0].techs.remove(&cells);
    g.players[0].techs.remove(&crate::name!("future_tech"));
    g.set_host_research_prerequisites(BTreeMap::from([
        (goal, parents.to_vec()),
        (cells, vec![cyber]),
        (crate::name!("seasteads"), vec![cyber]),
        (crate::name!("advanced_ai"), vec![cyber]),
        (
            cyber,
            vec![
                crate::name!("nanotechnology"),
                crate::name!("nuclear_fusion"),
            ],
        ),
    ]))
    .unwrap();
    let bank = |cost, progress| HostResearchQuote {
        cost: Some(cost),
        progress: Some(progress),
    };
    Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .extend([(goal, bank(1250.0, 0.0)), (cells, bank(1150.0, 200.0))]);
    g.host_research_eligibility = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([(goal, false), (cells, true)]),
    )]));
    (g, ai, plan)
}

#[cfg(any())]
fn selection_can_reveal_a_different_branch_in_the_same_turn() {
    let cells = crate::name!("advanced_power_cells");
    let (mut g, ai, plan) = last_branch(&[cells]);
    assert_eq!(
        ai.revealed_launch_research_switch(&g, 0),
        Some(("offworld_mission", cells))
    );
    let start = g.log.len();
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].research.as_deref(),
        Some("advanced_power_cells")
    );
    assert_eq!(g.players[0].research_progress, 200.0);
    assert_eq!(
        g.host_research_quotes[&0][&crate::name!("advanced_ai")].progress,
        Some(383.773)
    );
    assert_eq!(ai.revealed_launch_research_switch(&g, 0), None);
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(
        g.log
            .since(start)
            .filter(|(_, a)| matches!(a, Action::Research { .. }))
            .count(),
        1
    );
}

#[cfg(any())]
fn a_revealed_branch_needs_one_missing_parent_and_both_permission_and_progress() {
    let cells = crate::name!("advanced_power_cells");
    let extra = crate::name!("seasteads");
    let (mut g, ai, plan) = last_branch(&[cells, extra]);
    // A completed prerequisite leaves one unambiguous step.
    assert_eq!(
        ai.revealed_launch_research_switch(&g, 0),
        Some(("offworld_mission", cells))
    );
    g.players[0].techs.remove(&extra);
    assert_eq!(ai.revealed_launch_research_switch(&g, 0), None);
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("advanced_ai"));
    for case in 0..6 {
        let (mut g, ai, mut plan) = last_branch(&[cells]);
        match case {
            0 => {
                Arc::make_mut(&mut g.host_research_eligibility)
                    .get_mut(&0)
                    .unwrap()
                    .remove(&cells);
            }
            1 => {
                Arc::make_mut(&mut g.host_research_eligibility)
                    .get_mut(&0)
                    .unwrap()
                    .insert(cells, false);
            }
            2 => {
                Arc::make_mut(&mut g.host_research_quotes)
                    .get_mut(&0)
                    .unwrap()
                    .remove(&cells);
            }
            3 => {
                g.players[0].techs.remove(&crate::name!("cybernetics"));
            }
            4 => {
                Arc::make_mut(&mut g.host_revealed_research).remove(&cells);
            }
            _ => {
                g.players[0].techs.remove(&crate::name!("horseback_riding"));
                plan.rush = true;
            }
        }
        if !plan.rush {
            assert_eq!(ai.revealed_launch_research_switch(&g, 0), None, "{case}");
        }
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(
            g.players[0].research.as_deref(),
            Some("advanced_ai"),
            "{case}"
        );
    }
}
