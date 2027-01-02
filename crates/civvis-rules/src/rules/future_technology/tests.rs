use super::*;

fn captured(rows: &[(&str, f64, &[&str])]) -> FutureTreeLayout {
    let mut layout = FutureTreeLayout::generate(&Rules::embedded(), 2026).unwrap();
    layout.techs.clear();
    for &(tech, cost, prereqs) in rows {
        let mut requires: Vec<_> = prereqs.iter().map(|p| Name::new(p)).collect();
        requires.sort();
        layout
            .techs
            .insert(Name::new(tech), TreeLayoutEntry { cost, requires });
    }
    layout.techs.insert(
        crate::name!("future_tech"),
        TreeLayoutEntry {
            cost: 2600.0,
            requires: vec![crate::name!("offworld_mission")],
        },
    );
    layout
}

fn round_trip(layout: &FutureTreeLayout) -> Arc<Rules> {
    let restored = Rules::for_game(
        9876,
        Some(layout),
        crate::setup::BaseRuleset::Civ6,
        crate::setup::FutureEra::Classic,
    );
    assert_eq!(restored.future_tree_layout(), *layout);
    restored
}

fn branching() -> FutureTreeLayout {
    // civvis-t11-20261206T060847Z. Four expensive nodes. Only one is
    // required for Offworld Mission, and Smart Materials is its sibling.
    captured(&[
        ("cybernetics", 2200.0, &["nanotechnology", "nuclear_fusion"]),
        ("predictive_systems", 2200.0, &["robotics"]),
        ("advanced_ai", 2300.0, &["cybernetics"]),
        ("advanced_power_cells", 2300.0, &["cybernetics"]),
        ("seasteads", 2300.0, &["predictive_systems"]),
        ("smart_materials", 2300.0, &["cybernetics"]),
        ("offworld_mission", 2500.0, &["advanced_power_cells"]),
    ])
}

#[test]
fn the_two_launch_goals_need_only_their_own_branches() {
    let g = round_trip(&branching());
    let offworld = &g.tech_ancestors["offworld_mission"];
    for required in [
        "cybernetics",
        "nanotechnology",
        "nuclear_fusion",
        "advanced_power_cells",
    ] {
        assert!(offworld.contains(required));
    }
    for skipped in [
        "smart_materials",
        "predictive_systems",
        "robotics",
        "advanced_ai",
        "seasteads",
    ] {
        assert!(!offworld.contains(skipped), "{skipped}");
    }
    assert!(!g.tech_ancestors["smart_materials"].contains("advanced_power_cells"));
}

#[test]
fn either_cost_can_fill_the_only_occupied_column() {
    // civvis-t11-20261207T083934Z. The Online quote at turn 1 was
    // 1,380 for every one of the six, and 1,500 for Offworld Mission.
    round_trip(&captured(&[
        ("advanced_ai", 2300.0, &["nanotechnology"]),
        ("advanced_power_cells", 2300.0, &["robotics"]),
        ("cybernetics", 2300.0, &["nuclear_fusion"]),
        ("predictive_systems", 2300.0, &["nanotechnology"]),
        ("seasteads", 2300.0, &["nuclear_fusion"]),
        ("smart_materials", 2300.0, &["nuclear_fusion"]),
        ("offworld_mission", 2500.0, &["advanced_ai", "seasteads"]),
    ]));
    // civvis-t11-20261208T185951Z. All six at the cheaper price.
    round_trip(&captured(&[
        ("advanced_ai", 2200.0, &["nuclear_fusion"]),
        ("advanced_power_cells", 2200.0, &["nanotechnology"]),
        ("cybernetics", 2200.0, &["robotics"]),
        ("predictive_systems", 2200.0, &["nuclear_fusion"]),
        ("seasteads", 2200.0, &["robotics"]),
        ("smart_materials", 2200.0, &["robotics"]),
        ("offworld_mission", 2500.0, &["seasteads"]),
    ]));
}

#[test]
fn no_free_gateway_skipped_layer_cycle_or_bypass_of_offworld_mission() {
    let rules = Rules::embedded();
    for (key, bad) in [
        ("offworld_mission", vec![]),
        ("offworld_mission", vec!["cybernetics"]),
        ("advanced_power_cells", vec!["nuclear_fusion"]),
        ("seasteads", vec!["advanced_ai"]),
        ("smart_materials", vec!["offworld_mission"]),
        ("future_tech", vec!["advanced_power_cells"]),
        ("advanced_ai", vec![]),
    ] {
        let mut layout = branching();
        layout.techs.get_mut(&Name::new(key)).unwrap().requires =
            bad.iter().map(|s| Name::new(s)).collect();
        let mut techs = rules.techs.clone();
        assert!(
            apply_tree_layout("technology", &mut techs, &layout.techs).is_err(),
            "{key}: {bad:?}"
        );
        assert!(techs["advanced_ai"].requires.is_empty());
    }
}

#[test]
fn independent_draws_can_reach_every_split_and_both_short_and_full_paths() {
    let rules = Rules::embedded();
    let mut counts = [0; 7];
    let mut direct = BTreeSet::new();
    for seed in 0..2048 {
        let layout = random_tree_layout("technology", &rules.techs, &mut Rng::new(seed)).unwrap();
        counts[layout.values().filter(|t| t.cost == 2200.0).count()] += 1;
        let off = layout[&crate::name!("offworld_mission")].requires.len();
        direct.insert(off);
    }
    assert!(counts.into_iter().all(|n| n > 0), "{counts:?}");
    assert!(direct.contains(&1) && direct.contains(&4));
}

/// The ten League games of Series 5 whose trees were seen: see [`column_before`].
#[test]
fn better_balanced_games_prices_put_the_gateways_between_the_columns() {
    let rules = Rules::base(crate::setup::BaseRuleset::Bbg);
    let early = [
        "composites",
        "guidance_systems",
        "lasers",
        "satellites",
        "stealth_technology",
        "telecommunications",
    ];
    let gateways = ["nanotechnology", "nuclear_fusion", "robotics"];
    let mut directly = 0;
    for seed in 0..512 {
        let layout = FutureTreeLayout::generate(&rules, seed).unwrap();
        let of = |name: &Name| &layout.techs[name];
        let offworld = &of(&crate::name!("offworld_mission")).requires;
        for (name, node) in &layout.techs {
            let parents = || node.requires.iter().map(|parent| parent.as_str());
            assert!(parents().count() > 0, "{name}");
            if node.cost == 2200.0 {
                assert!(parents().all(|parent| early.contains(&parent)), "{name}");
                assert!(!offworld.contains(name), "{name} opens nothing");
            } else if node.cost == 2300.0 {
                assert!(parents().all(|parent| gateways.contains(&parent)), "{name}");
            }
        }
        if offworld
            .iter()
            .all(|parent| gateways.contains(&parent.as_str()))
        {
            directly += 1;
            assert!(layout.techs.values().all(|node| node.cost != 2300.0));
        } else {
            assert!(offworld.iter().all(|parent| of(parent).cost == 2300.0));
        }
        let saved = Rules::for_game(
            seed,
            Some(&layout),
            crate::setup::BaseRuleset::Bbg,
            crate::setup::FutureEra::Classic,
        );
        assert_eq!(saved.future_tree_layout(), layout);
    }
    assert!(directly > 0, "an empty second column");
}

/// A League game saved before 2027-01-02 keeps the tree it was played on.
#[test]
fn an_older_league_save_still_loads() {
    let mut saved = branching();
    for (tech, cost) in [("offworld_mission", 2625.0), ("future_tech", 2730.0)] {
        saved.techs.get_mut(&Name::new(tech)).unwrap().cost = cost;
    }
    let restored = Rules::for_game(
        9876,
        Some(&saved),
        crate::setup::BaseRuleset::Bbg,
        crate::setup::FutureEra::Classic,
    );
    assert!(restored.tech_ancestors["offworld_mission"].contains("cybernetics"));
}
