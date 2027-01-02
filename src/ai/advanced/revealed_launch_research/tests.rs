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
    };
    (g, ai, plan)
}

#[test]
fn treatment_ships_off_in_both_controllers() {
    opt_in_off_in_both_controllers("revealed-launch-tech-takes-the-slot", |ai| {
        ai.revealed_launch_tech_takes_the_slot
    });
}

#[test]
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

#[test]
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

#[test]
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

#[test]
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
    for case in 0..5 {
        let (mut g, ai, plan) = last_branch(&[cells]);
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
            _ => unreachable!(),
        }
        assert_eq!(ai.revealed_launch_research_switch(&g, 0), None, "{case}");
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(
            g.players[0].research.as_deref(),
            Some("advanced_ai"),
            "{case}"
        );
    }
}

fn stopped_flight() -> (Game, AdvancedAi, StrategicPlan) {
    let cells = crate::name!("advanced_power_cells");
    let sea = crate::name!("seasteads");
    let stealth = crate::name!("stealth_technology");
    let (mut g, mut ai, plan) = last_branch(&[cells, sea]);
    ai.enable_beeline_orders_by_value();
    let player = &mut g.players[0];
    player.techs.insert(crate::name!("advanced_ai"));
    player.techs.remove(&sea);
    player.techs.remove(&stealth);
    player.research = Some(stealth.to_string());
    player.research_progress = 245.0;
    player
        .science_projects
        .insert("exoplanet_expedition".into());
    let observed = Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(0)
        .or_default();
    observed.science_victory_points = Some(2.0);
    observed.science_victory_points_per_turn = Some(0.0);
    observed.science_victory_points_needed = Some(25.0);
    let delta = 231.0 - AdvancedAi::seat_science_per_turn(&g, 0);
    Arc::make_mut(&mut g.observed_yield_adjustments)
        .entry(0)
        .or_default()
        .science += delta;
    let quotes = Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap();
    for (tech, progress) in [(sea, 0.0), (stealth, 245.0)] {
        quotes.insert(
            tech,
            HostResearchQuote {
                cost: Some(1262.0),
                progress: Some(progress),
            },
        );
    }
    Arc::make_mut(&mut g.host_research_eligibility)
        .get_mut(&0)
        .unwrap()
        .extend([(stealth, true), (sea, true)]);
    (g, ai, plan)
}

#[test]
fn a_stopped_flight_takes_the_same_required_step_as_an_idle_slot() {
    let (mut g, ai, plan) = stopped_flight();
    let mut idle = g.clone();
    idle.players[0].research = None;
    idle.players[0].research_progress = 0.0;
    ai.advanced_research(&mut idle, 0, &plan);
    let chosen = idle.players[0].research.as_deref().unwrap();
    assert!(matches!(chosen, "seasteads" | "advanced_power_cells"));
    assert_eq!(
        ai.revealed_launch_research_switch(&g, 0),
        Some(("offworld_mission", Name::new(chosen)))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some(chosen));
    assert_eq!(
        g.host_research_quotes[&0][&crate::name!("stealth_technology")].progress,
        Some(245.0)
    );
    assert_eq!(ai.revealed_launch_research_switch(&g, 0), None);
}

/// Series 5 Game 18, turn 140: the expedition flew on at one light-year a turn,
/// Robotics finished early and the host gave the slot to Stealth Technology. A
/// technology the road does not need (Future Tech here) was on offer as well.
#[test]
fn the_hosts_own_choice_gives_way_while_the_flight_goes_on() {
    let (mut g, ai, plan) = stopped_flight();
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&0)
        .unwrap()
        .science_victory_points_per_turn = Some(1.0);
    Arc::make_mut(&mut g.host_research_eligibility)
        .get_mut(&0)
        .unwrap()
        .insert(crate::name!("future_tech"), true);
    ai.advanced_research(&mut g, 0, &plan);
    let chosen = g.players[0].research.clone().unwrap();
    assert!(
        matches!(chosen.as_str(), "seasteads" | "advanced_power_cells"),
        "{chosen}"
    );
    assert_eq!(
        g.host_research_quotes[&0][&crate::name!("stealth_technology")].progress,
        Some(245.0)
    );
}

#[test]
fn a_detour_stays_without_a_shown_road_or_when_it_is_nearly_done() {
    let sea = crate::name!("seasteads");
    let stealth = crate::name!("stealth_technology");
    for case in 0..5 {
        let (mut g, mut ai, plan) = stopped_flight();
        match case {
            0 => {
                Arc::make_mut(&mut g.host_research_quotes)
                    .get_mut(&0)
                    .unwrap()
                    .remove(&stealth);
            }
            1 => {
                Arc::make_mut(&mut g.host_revealed_research).remove(&sea);
            }
            2 => {
                g.players[0].research_progress = 1200.0;
                Arc::make_mut(&mut g.host_research_quotes)
                    .get_mut(&0)
                    .unwrap()
                    .get_mut(&stealth)
                    .unwrap()
                    .progress = Some(1200.0);
            }
            3 => {
                Arc::make_mut(&mut g.host_research_eligibility)
                    .get_mut(&0)
                    .unwrap()
                    .insert(stealth, false);
            }
            4 => ai.disable_revealed_launch_tech_takes_the_slot(),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.revealed_launch_research_switch(&g, 0),
            None,
            "case {case}"
        );
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(
            g.players[0].research.as_deref(),
            Some("stealth_technology"),
            "case {case}"
        );
    }
}
