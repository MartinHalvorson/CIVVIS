use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::HostResearchQuote;

/// The fixed technologies a late Science seat has not researched in these
/// boards: the three roads behind Nuclear Fusion and Robotics, and the two
/// Information-era technologies that open nothing.
const LATE: [&str; 10] = [
    "advanced_ballistics",
    "combined_arms",
    "nuclear_fission",
    "lasers",
    "nuclear_fusion",
    "computers",
    "guidance_systems",
    "robotics",
    "stealth_technology",
    "telecommunications",
];

/// A Science seat past its Moon Landing that knows every fixed technology
/// but `LATE`, and `future` of the randomized ones.
fn seat(future: &[&str]) -> (Game, AdvancedAi, StrategicPlan) {
    seat_on(21, future)
}

/// `seat` on the future tree the simulator draws for `seed`.
fn seat_on(seed: u64, future: &[&str]) -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new(2, 24, 16, seed, 250, 0);
    g.turn = 163;
    g.world_era = 7;
    g.players[0].techs = g
        .rules
        .techs
        .iter()
        .filter(|(name, spec)| {
            if spec.random_prereqs {
                future.contains(&name.as_str())
            } else {
                !LATE.contains(&name.as_str())
            }
        })
        .map(|(name, _)| *name)
        .collect();
    g.players[0].research = None;
    g.players[0]
        .science_projects
        .insert("launch_moon_landing".into());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_hidden_goal_opens_the_future_tree();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: 163,
    };
    (g, ai, plan)
}

/// What the mod exports: every fixed technology with its own prerequisites,
/// the `revealed` future ones with theirs, and whether each can be researched.
fn show(g: &mut Game, revealed: &[(&str, &[&str])]) {
    if let Err(error) = g.set_host_research_prerequisites(BTreeMap::new()) {
        panic!("{error}");
    }
    let mut tree: BTreeMap<Name, Vec<Name>> = g
        .rules
        .techs
        .iter()
        .filter(|(_, spec)| !spec.random_prereqs)
        .map(|(name, spec)| (*name, spec.requires.clone()))
        .collect();
    for (node, parents) in revealed {
        tree.insert(
            Name::new(node),
            parents.iter().map(|parent| Name::new(parent)).collect(),
        );
    }
    g.set_host_research_prerequisites(tree.clone()).unwrap();
    let known = g.players[0].techs.clone();
    let can = tree
        .iter()
        .map(|(node, parents)| {
            (
                *node,
                !known.contains(node) && parents.iter().all(|parent| known.contains(parent)),
            )
        })
        .collect();
    g.host_research_eligibility = Arc::new(BTreeMap::from([(0, can)]));
}

fn step(
    ai: &AdvancedAi,
    g: &Game,
    goal: &str,
) -> Option<(String, String, HiddenGoalOpening, usize)> {
    ai.hidden_goal_step(g, 0, goal).map(|found| {
        (
            found.step.to_string(),
            found.target.to_string(),
            found.opening,
            found.techs,
        )
    })
}

#[test]
fn hidden_goal_opens_the_future_tree_is_opt_in() {
    opt_in_off_in_both_controllers("hidden-goal-opens-the-future-tree", |ai| {
        ai.hidden_goal_opens_the_future_tree
    });
}

#[test]
fn diplomatic_match_point_opens_hidden_seasteads_on_the_host_tree() {
    let (mut g, _, mut plan) = seat(&[]);
    plan.strategy = GrandStrategy::Recovery;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplo_match_point_beelines_the_points();
    g.players[0].dvp = 19;
    assert_eq!(step(&ai, &g, "seasteads"), None, "simulated tree");
    show(&mut g, &[]);
    assert_eq!(
        step(&ai, &g, "seasteads"),
        Some((
            "advanced_ballistics".into(),
            "nuclear_fusion".into(),
            HiddenGoalOpening::Gateway,
            5
        ))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].research.as_deref(),
        Some("advanced_ballistics")
    );

    // Follow the host's reveals, including the real goal as soon as it opens.
    for (tech, opens) in [("predictive_systems", true), ("seasteads", false)] {
        let (mut g, _, _) = seat(&[]);
        g.players[0].dvp = 16;
        show(&mut g, &[(tech, &["nanotechnology"])]);
        assert_eq!(step(&ai, &g, "seasteads").is_some(), opens);
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].research.as_deref(), Some(tech));
    }
}

#[test]
fn hidden_seasteads_needs_a_live_diplomatic_beeline() {
    let (mut g, science, _) = seat(&[]);
    show(&mut g, &[]);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    g.players[0].dvp = 19;
    assert_eq!(step(&ai, &g, "seasteads"), None, "off");
    assert_eq!(step(&science, &g, "seasteads"), None, "Science goal");
    ai.enable_diplo_match_point_beelines_the_points();
    g.players[0].dvp = 15;
    assert_eq!(step(&ai, &g, "seasteads"), None, "too soon");
    g.players[0].dvp = 19;
    g.victory_conditions.diplomatic = false;
    assert_eq!(step(&ai, &g, "seasteads"), None, "victory disabled");
    g.victory_conditions.diplomatic = true;
    ai.lane_lost = true;
    assert_eq!(step(&ai, &g, "seasteads"), None, "lost lane");
}

#[test]
fn the_gateways_are_the_last_fixed_column() {
    let g = Game::new(2, 24, 16, 21, 250, 0);
    let mut gateways: Vec<String> = AdvancedAi::future_tree_gateways(&g)
        .into_iter()
        .map(|tech| tech.to_string())
        .collect();
    gateways.sort();
    assert_eq!(gateways, ["nanotechnology", "nuclear_fusion", "robotics"]);
}

/// civvis-t7-20261124T014442Z, turn 163: Smart Materials in hand, Advanced AI
/// revealed behind it and researchable, Offworld Mission hidden behind
/// Advanced AI. The seat researched five older technologies first.
#[test]
fn a_revealed_second_column_technology_goes_before_older_ones() {
    // What the stock seat walks toward a hidden goal depends on the layout
    // the simulator drew: take the first one that keeps the Fusion road
    // behind Offworld Mission, as the live board's did.
    let (mut g, ai, plan) = (21..60)
        .map(|seed| {
            let (mut g, ai, plan) = seat_on(seed, &["smart_materials"]);
            show(
                &mut g,
                &[
                    ("smart_materials", &["nanotechnology"]),
                    ("advanced_ai", &["smart_materials"]),
                ],
            );
            (g, ai, plan)
        })
        .find(|(g, ai, _)| ai.tech_leads_to(g, "advanced_ballistics", "offworld_mission"))
        .expect("a drawn layout keeps an older technology behind Offworld Mission");
    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("offworld_mission")
    );
    assert_eq!(
        step(&ai, &g, "offworld_mission"),
        Some((
            "advanced_ai".into(),
            "advanced_ai".into(),
            HiddenGoalOpening::SecondColumn,
            1
        ))
    );

    let mut off = g.clone();
    let mut stock = AdvancedAi::targeting(VictoryTarget::Science);
    stock.disable_hidden_goal_opens_the_future_tree();
    stock.advanced_research(&mut off, 0, &plan);
    let chosen = off.players[0].research.clone().expect("research is chosen");
    assert_ne!(chosen, "advanced_ai");
    assert!(
        !off.rules.techs[chosen.as_str()].random_prereqs,
        "the stock seat walks an older technology: {chosen}"
    );

    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("advanced_ai"));
}

/// civvis-t7-20261125T095636Z, turn 154: Smart Materials in hand and nothing
/// else of the future era shown. The road is to the nearest gateway, and
/// Stealth Technology and Telecommunications are never on it.
#[test]
fn with_nothing_revealed_the_road_is_to_a_gateway_and_skips_dead_ends() {
    let (mut g, ai, _) = seat(&["smart_materials"]);
    show(&mut g, &[("smart_materials", &["nanotechnology"])]);
    assert_eq!(
        step(&ai, &g, "offworld_mission"),
        Some((
            "advanced_ballistics".into(),
            "nuclear_fusion".into(),
            HiddenGoalOpening::Gateway,
            5
        ))
    );

    let mut walked = Vec::new();
    while let Some(found) = ai.hidden_goal_step(&g, 0, "offworld_mission") {
        assert_eq!(found.opening, HiddenGoalOpening::Gateway);
        walked.push(found.step.to_string());
        g.players[0].techs.insert(found.step);
        show(&mut g, &[("smart_materials", &["nanotechnology"])]);
        assert!(walked.len() <= LATE.len());
    }
    assert_eq!(
        walked,
        [
            "advanced_ballistics",
            "combined_arms",
            "nuclear_fission",
            "lasers",
            "nuclear_fusion",
            "computers",
            "guidance_systems",
            "robotics"
        ]
    );
}

/// 095636Z, turn 162: Nuclear Fusion shows two first-column technologies and
/// a locked second-column one. The road is to the second column, through the
/// one prerequisite it still needs.
#[test]
fn a_locked_second_column_technology_is_reached_through_its_prerequisite() {
    let (mut g, ai, _) = seat(&["smart_materials"]);
    for tech in [
        "advanced_ballistics",
        "combined_arms",
        "nuclear_fission",
        "lasers",
        "nuclear_fusion",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    let revealed: [(&str, &[&str]); 4] = [
        ("smart_materials", &["nanotechnology"]),
        ("advanced_power_cells", &["nuclear_fusion"]),
        ("predictive_systems", &["nuclear_fusion"]),
        ("cybernetics", &["advanced_power_cells", "smart_materials"]),
    ];
    show(&mut g, &revealed);
    assert_eq!(
        step(&ai, &g, "offworld_mission"),
        Some((
            "advanced_power_cells".into(),
            "cybernetics".into(),
            HiddenGoalOpening::SecondColumn,
            2
        ))
    );
    // With the second column done, the cheaper of a first-column technology
    // (one step) and the last gateway (three) goes next.
    g.players[0].techs.extend([
        crate::name!("advanced_power_cells"),
        crate::name!("cybernetics"),
    ]);
    show(&mut g, &revealed);
    assert_eq!(
        step(&ai, &g, "offworld_mission"),
        Some((
            "predictive_systems".into(),
            "predictive_systems".into(),
            HiddenGoalOpening::FirstColumn,
            1
        ))
    );
}

/// A hidden Smart Materials is shown by a first-column technology or by a
/// gateway, never by a second-column one.
#[test]
fn a_hidden_launch_technology_is_not_sought_in_the_second_column() {
    let (mut g, ai, plan) = seat(&["advanced_ai"]);
    show(
        &mut g,
        &[
            ("advanced_ai", &["nanotechnology"]),
            ("seasteads", &["advanced_ai"]),
        ],
    );
    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("smart_materials")
    );
    assert_eq!(
        step(&ai, &g, "smart_materials"),
        Some((
            "advanced_ballistics".into(),
            "nuclear_fusion".into(),
            HiddenGoalOpening::Gateway,
            5
        ))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].research.as_deref(),
        Some("advanced_ballistics")
    );

    // A revealed first-column technology is one step; the gateway is five.
    let (mut g, ai, _) = seat(&[]);
    show(&mut g, &[("predictive_systems", &["nanotechnology"])]);
    assert_eq!(
        step(&ai, &g, "smart_materials"),
        Some((
            "predictive_systems".into(),
            "predictive_systems".into(),
            HiddenGoalOpening::FirstColumn,
            1
        ))
    );
}

#[test]
fn the_native_randomized_price_can_rule_out_a_sibling_column() {
    // 072211Z advanced power cells and 205911Z seasteads were ready but
    // could not reveal first-column Smart Materials. 044706Z really had
    // second-column Smart Materials, so Seasteads remained a legal opener.
    for (opener, endcap_price, goal_price, expected) in [
        ("seasteads", 1500.0, Some(1320.0), "advanced_ballistics"),
        (
            "advanced_power_cells",
            1250.0,
            Some(1100.0),
            "advanced_ballistics",
        ),
        ("seasteads", 1500.0, Some(1380.0), "seasteads"),
        ("seasteads", 1500.0, Some(1366.0), "seasteads"),
        ("seasteads", 1500.0, None, "seasteads"),
    ] {
        let (mut g, ai, plan) = seat(&[]);
        show(&mut g, &[(opener, &["nanotechnology"])]);
        let quote = |cost, progress| HostResearchQuote {
            cost,
            progress: Some(progress),
        };
        g.host_research_quotes = Arc::new(BTreeMap::from([(
            0,
            BTreeMap::from([
                (
                    crate::name!("offworld_mission"),
                    quote(Some(endcap_price), 0.0),
                ),
                (crate::name!("smart_materials"), quote(goal_price, 41.0)),
                (Name::new(opener), quote(Some(endcap_price * 0.88), 500.0)),
            ]),
        )]));
        assert_eq!(
            step(&ai, &g, "smart_materials").map(|found| found.0),
            Some(expected.into()),
            "{opener}, {goal_price:?}"
        );
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].research.as_deref(), Some(expected));
    }
}

/// civvis-t11-20261207T083934Z. Nanotechnology had exposed two
/// technologies at the higher price. All six shared that column.
#[test]
fn one_occupied_column_at_the_higher_price() {
    use HiddenGoalOpening::{FirstColumn, Gateway};
    for (known, last_price, opening) in [
        (false, Some(1380.0), Gateway),
        (true, Some(1380.0), Gateway),
        (false, Some(1320.0), FirstColumn),
        (false, Some(1350.0), FirstColumn),
        (false, None, FirstColumn),
    ] {
        let (mut g, ai, plan) = seat(if known { &["advanced_ai"] } else { &[] });
        show(
            &mut g,
            &[
                ("advanced_ai", &["nanotechnology"]),
                ("predictive_systems", &["nanotechnology"]),
            ],
        );
        let quote = |cost| HostResearchQuote {
            cost,
            progress: Some(0.0),
        };
        let mut quotes = BTreeMap::from([(crate::name!("offworld_mission"), quote(Some(1500.0)))]);
        for (tech, node) in g.rules.techs.iter() {
            if node.random_costs.len() == 2 && !g.players[0].techs.contains(tech) {
                let cost = if *tech == crate::name!("seasteads") {
                    last_price
                } else {
                    Some(1380.0)
                };
                quotes.insert(*tech, quote(cost));
            }
        }
        g.host_research_quotes = Arc::new(BTreeMap::from([(0, quotes)]));
        let (choice, _, kind, _) = step(&ai, &g, "smart_materials").unwrap();
        assert_eq!(kind, opening, "{known} {last_price:?}");
        if kind == Gateway {
            assert_eq!(choice, "advanced_ballistics");
        }
        // Those same ready siblings can still reveal Offworld Mission.
        assert_eq!(step(&ai, &g, "offworld_mission").unwrap().2, FirstColumn);
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].research.as_deref(), Some(choice.as_str()));
    }
}

/// The host's remaining cost orders the roads, so a boost in hand counts.
#[test]
fn the_cheaper_road_by_the_hosts_quote_wins() {
    let (mut g, ai, _) = seat(&[]);
    show(
        &mut g,
        &[
            ("advanced_ai", &["nanotechnology"]),
            ("predictive_systems", &["nanotechnology"]),
        ],
    );
    let quote = |progress: f64| HostResearchQuote {
        cost: Some(1320.0),
        progress: Some(progress),
    };
    g.host_research_quotes = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([
            (crate::name!("advanced_ai"), quote(0.0)),
            (crate::name!("predictive_systems"), quote(528.0)),
        ]),
    )]));
    assert_eq!(
        step(&ai, &g, "smart_materials").map(|found| found.0),
        Some("predictive_systems".into())
    );
    g.host_research_quotes = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([
            (crate::name!("advanced_ai"), quote(528.0)),
            (crate::name!("predictive_systems"), quote(0.0)),
        ]),
    )]));
    assert_eq!(
        step(&ai, &g, "smart_materials").map(|found| found.0),
        Some("advanced_ai".into())
    );
}

#[test]
fn an_incomplete_launch_parent_needs_a_gateway_over_an_available_sibling() {
    let (mut g, mut ai, plan) = seat(&["smart_materials"]);
    for tech in [
        "combined_arms",
        "advanced_ballistics",
        "lasers",
        "nuclear_fission",
        "nuclear_fusion",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    // 093707Z turn 215. Advanced Power Cells was itself revealed, so it
    // could be named. One of its own parents still was not.
    show(
        &mut g,
        &[
            ("smart_materials", &["nuclear_fusion"]),
            ("cybernetics", &["nuclear_fusion"]),
            ("seasteads", &["nanotechnology"]),
            ("predictive_systems", &["cybernetics"]),
            ("offworld_mission", &["advanced_power_cells"]),
        ],
    );
    let goal = "offworld_mission";
    let opening = ai.hidden_goal_step(&g, 0, goal).unwrap();
    assert_eq!(
        opening.incomplete,
        Some(crate::name!("advanced_power_cells"))
    );
    assert_eq!(opening.target, crate::name!("robotics"));
    assert!(matches!(
        opening.step.as_str(),
        "computers" | "guidance_systems"
    ));
    assert!(AdvancedAi::hidden_goal_reason(goal, &opening)
        .contains("offworld mission requires advanced power cells"));
    let mut picked = g.clone();
    ai.advanced_research(&mut picked, 0, &plan);
    assert_eq!(
        picked.players[0].research.as_deref(),
        Some(opening.step.as_str())
    );
    ai.disable_hidden_goal_opens_the_future_tree();
    assert_eq!(ai.hidden_goal_step(&g, 0, goal), None);
}

#[test]
fn a_visible_step_to_a_partly_revealed_goal_comes_before_exploration() {
    let (mut g, ai, _) = seat(&["smart_materials"]);
    for tech in [
        "combined_arms",
        "advanced_ballistics",
        "lasers",
        "nuclear_fission",
        "nuclear_fusion",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    show(
        &mut g,
        &[
            ("smart_materials", &["nanotechnology"]),
            ("cybernetics", &["smart_materials"]),
            ("offworld_mission", &["advanced_ai", "cybernetics"]),
            ("predictive_systems", &["nanotechnology"]),
        ],
    );
    assert_eq!(
        g.host_can_research(0, crate::name!("cybernetics")),
        Some(true)
    );
    assert_eq!(ai.hidden_goal_step(&g, 0, "offworld_mission"), None);
}

#[test]
fn an_incomplete_parent_does_not_choose_between_two_unknown_gateways() {
    let (mut g, ai, _) = seat(&["smart_materials"]);
    show(
        &mut g,
        &[
            ("smart_materials", &["nanotechnology"]),
            ("offworld_mission", &["advanced_power_cells"]),
        ],
    );
    assert_eq!(ai.hidden_goal_step(&g, 0, "offworld_mission"), None);
}

#[test]
fn off_revealed_simulated_and_unanswered_boards_keep_the_stock_walk() {
    let revealed: [(&str, &[&str]); 2] = [
        ("smart_materials", &["nanotechnology"]),
        ("advanced_ai", &["smart_materials"]),
    ];
    // Off.
    let (mut g, mut ai, _) = seat(&["smart_materials"]);
    show(&mut g, &revealed);
    ai.disable_hidden_goal_opens_the_future_tree();
    assert_eq!(ai.hidden_goal_step(&g, 0, "offworld_mission"), None);

    // The goal is on the tree: its real prerequisites are walked.
    let (mut g, ai, plan) = seat(&["smart_materials"]);
    show(
        &mut g,
        &[
            ("smart_materials", &["nanotechnology"]),
            ("advanced_ai", &["smart_materials"]),
            ("offworld_mission", &["advanced_ai"]),
        ],
    );
    assert_eq!(ai.hidden_goal_step(&g, 0, "offworld_mission"), None);
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("advanced_ai"));

    // A simulated game: no host tree, the drawn layout is the real one.
    let (g, ai, _) = seat(&["smart_materials"]);
    assert_eq!(ai.hidden_goal_step(&g, 0, "offworld_mission"), None);

    // A host that did not say what can be researched.
    let (mut g, ai, _) = seat(&["smart_materials"]);
    show(&mut g, &revealed);
    g.host_research_eligibility = Arc::new(BTreeMap::new());
    assert_eq!(ai.hidden_goal_step(&g, 0, "offworld_mission"), None);

    // Any other goal, and a goal already known.
    let (mut g, ai, _) = seat(&["smart_materials"]);
    show(&mut g, &revealed);
    assert_eq!(ai.hidden_goal_step(&g, 0, "nuclear_fusion"), None);
    assert_eq!(ai.hidden_goal_step(&g, 0, "seasteads"), None);
    assert_eq!(ai.hidden_goal_step(&g, 0, "smart_materials"), None);
}

#[test]
fn diplomacy_plan_opens_hidden_seasteads_when_guessed_branch_finishes_below_match_point() {
    let (mut g, _, mut plan) = seat(&[]);
    // Turn past phase_specialization_active so GrandStrategy::Diplomacy selects
    // forced_goal = Some("seasteads") on its own below match point.
    g.turn = g.max_turns * 3 / 4;
    plan.strategy = GrandStrategy::Diplomacy;
    // Simulator drew Seasteads behind Nanotechnology alone (already known in `seat`),
    // while the host has not revealed Seasteads yet.
    {
        let rules = g.edit_rules();
        rules
            .techs
            .get_mut("seasteads")
            .unwrap()
            .requires
            .retain(|p| p.as_str() == "nanotechnology");
        if rules.techs["seasteads"].requires.is_empty() {
            rules.techs.get_mut("seasteads").unwrap().requires =
                vec![crate::name!("nanotechnology")];
        }
        rules.tech_ancestors = crate::rules::ancestry(&rules.techs);
    }
    show(
        &mut g,
        &[(
            "advanced_ai",
            &["nanotechnology", "nuclear_fusion", "robotics"],
        )],
    );
    g.players[0].dvp = 11;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplo_match_point_beelines_the_points();
    // Below match point with Statue still open: `hidden_goal_step` stays off,
    // but the fallback opens the real host Future tree rather than picking filler.
    assert_eq!(step(&ai, &g, "seasteads"), None);
    assert!(ai.hidden_seasteads_fallback_step(&g, 0).is_some());
    let expected = ai.hidden_seasteads_fallback_step(&g, 0).unwrap().step;
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some(expected.as_str()));
}

#[test]
fn post_statue_diplomacy_at_fifteen_points_opens_hidden_seasteads_even_under_recovery() {
    let (mut g, _, mut plan) = seat(&[]);
    plan.strategy = GrandStrategy::Recovery;
    show(&mut g, &[]);
    g.players[0].dvp = 15;
    Arc::make_mut(&mut g.host_unavailable_wonders).insert(crate::name!("statue_of_liberty"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplo_match_point_beelines_the_points();
    let found = step(&ai, &g, "seasteads").expect("post-Statue 15 DVP opens the tree");
    assert_eq!(found.0, "advanced_ballistics");
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].research.as_deref(),
        Some("advanced_ballistics")
    );
}

/// `seat` in a League game: Better Balanced Game's prices, and `unknown` still to
/// learn of the fixed technologies.
fn league_seat(unknown: &[&str], future: &[&str]) -> (Game, AdvancedAi, StrategicPlan) {
    let (_, ai, plan) = seat(&[]);
    let mut options = crate::game::GameOptions::new(2, 24, 16, 21, 250, 0);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    let mut g = Game::new_with(options);
    g.turn = 130;
    g.world_era = 7;
    g.players[0].techs = g
        .rules
        .techs
        .iter()
        .filter(|(name, spec)| {
            if spec.random_prereqs {
                future.contains(&name.as_str())
            } else {
                !unknown.contains(&name.as_str())
            }
        })
        .map(|(name, _)| *name)
        .collect();
    g.players[0].research = None;
    g.players[0]
        .science_projects
        .insert("launch_moon_landing".into());
    (g, ai, plan)
}

#[test]
fn league_prices_put_the_gateways_between_the_columns() {
    let (g, ..) = league_seat(&[], &[]);
    let mut early: Vec<String> = AdvancedAi::early_gateways(&g)
        .into_iter()
        .map(|tech| tech.to_string())
        .collect();
    early.sort();
    assert_eq!(
        early,
        [
            "composites",
            "guidance_systems",
            "lasers",
            "satellites",
            "stealth_technology",
            "telecommunications"
        ]
    );
    assert!(AdvancedAi::early_gateways(&seat(&[]).0).is_empty());
}

/// Series 5 Game 18, Japan. On turn 130 Cybernetics stood open behind Satellites
/// and Predictive Systems behind Nanotechnology. Cybernetics was taken first and
/// cost two turns. Offworld Mission came to hang off Advanced Power Cells, behind
/// Nuclear Fusion and Robotics.
#[test]
fn in_a_league_game_a_first_column_technology_opens_nothing() {
    let late = [
        "computers",
        "lasers",
        "nuclear_fusion",
        "robotics",
        "stealth_technology",
        "telecommunications",
    ];
    let (mut g, ai, plan) = league_seat(&late, &["smart_materials"]);
    let smart: (&str, &[&str]) = ("smart_materials", &["guidance_systems", "satellites"]);
    let cyber: (&str, &[&str]) = ("cybernetics", &["satellites"]);
    let predictive: (&str, &[&str]) = ("predictive_systems", &["nanotechnology"]);
    show(&mut g, &[smart, cyber, predictive]);
    assert_eq!(
        step(&ai, &g, "offworld_mission"),
        Some((
            "predictive_systems".into(),
            "predictive_systems".into(),
            HiddenGoalOpening::SecondColumn,
            1
        ))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("predictive_systems"));

    // With only Cybernetics open the road is to the next gateway.
    show(&mut g, &[smart, cyber]);
    let road = step(&ai, &g, "offworld_mission").expect("a road to a gateway");
    assert_eq!(road.0, "lasers");
    assert_eq!(road.1, "nuclear_fusion");
    assert_eq!(road.2, HiddenGoalOpening::Gateway);
}

/// Smart Materials hung off the tier before the gateways in most League games of
/// Series 5 and off a gateway in the others. Lasers lies on the road to both
/// gateways left.
#[test]
fn in_a_league_game_hidden_smart_materials_is_sought_at_both_tiers() {
    let (mut g, ai, _) = league_seat(
        &["lasers", "nuclear_fusion", "robotics", "stealth_technology"],
        &[],
    );
    let cyber: (&str, &[&str]) = ("cybernetics", &["satellites"]);
    show(&mut g, &[cyber]);
    let mut walked = Vec::new();
    while let Some(found) = ai.hidden_goal_step(&g, 0, "smart_materials") {
        walked.push(found.step.to_string());
        g.players[0].techs.insert(found.step);
        show(&mut g, &[cyber]);
        assert!(walked.len() <= 4);
    }
    assert_eq!(
        walked,
        ["lasers", "nuclear_fusion", "robotics", "stealth_technology"]
    );
}
