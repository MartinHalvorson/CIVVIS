//! An idle city runs the project that feeds the seat's goal.
use super::*;
use crate::game::install_test_district;

/// The first spare project of a loyal city that holds all three districts.
fn first(goal: Option<&'static str>) -> String {
    let mut g = Game::new_full(2, 40, 24, 140_811, 250, 0, false);
    g.current = 0;
    let city = g.found_city_for(0, (12, 12), None);
    for (district, building) in [
        ("campus", "library"),
        ("theater_square", "amphitheater"),
        ("holy_site", "shrine"),
    ] {
        install_test_district(&mut g, city, district);
        let held = g.cities.get_mut(&city).unwrap();
        held.buildings.push(Name::new(building));
    }
    let mut ai = BasicAi::new();
    ai.goal_project = goal;
    match ai.fallback_projects(&g, 0, city).into_iter().next() {
        Some(Item::Project { project }) => project.to_string(),
        other => panic!("not a project: {other:?}"),
    }
}

#[test]
fn a_seat_runs_the_project_its_goal_lends() {
    assert_eq!(first(None), "campus_research_grants");
    for goal in ["theater_square_festival", "holy_site_prayers"] {
        assert_eq!(first(Some(goal)), goal);
    }
}

#[test]
fn fallback_projects_skip_send_aid_when_diplo_off_and_prefer_goal_over_cheaper_projects() {
    let mut g = Game::new_full(2, 40, 24, 140_812, 250, 0, false);
    g.current = 0;
    g.victory_conditions.diplomatic = false;
    let city = g.found_city_for(0, (12, 12), None);
    install_test_district(&mut g, city, "campus");
    install_test_district(&mut g, city, "industrial_zone");
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    g.players[0]
        .civics
        .insert(crate::name!("global_warming_mitigation"));
    g.replace_host_competitions(vec![crate::game::HostCompetition {
        kind: "EMERGENCY_SEND_AID".to_string(),
        ends: g.turn + 20,
        ours: 0.0,
        leader: 200.0,
        rival: None,
    }]);
    let mut ai = BasicAi::new();
    ai.goal_project = Some("campus_research_grants");
    let projects: Vec<String> = ai
        .fallback_projects(&g, 0, city)
        .into_iter()
        .map(|item| match item {
            Item::Project { project } => project.to_string(),
            other => panic!("not a project: {other:?}"),
        })
        .collect();
    assert_eq!(
        projects.first().map(String::as_str),
        Some("campus_research_grants"),
        "goal project leads fallback_projects"
    );
    assert!(
        !projects.iter().any(|p| p == "send_aid"),
        "send_aid must be excluded from fallback_projects when Diplomatic Victory is off"
    );
    assert!(
        !projects.iter().any(|p| p == "carbon_recapture"),
        "carbon_recapture must be excluded from fallback_projects when Diplomatic Victory is off"
    );
}

#[test]
fn science_goal_fallback_wonder_skips_spent_stonehenge_and_off_lane_wonders_while_keeping_science_wonders(
) {
    let mut g = Game::new_full(8, 84, 54, 140_819, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let city = g.found_city_for(0, (10, 10), None);
    // Give flat stone next to city so Stonehenge is legal, and a Campus + Library
    // so Great Library is legal once Writing is known.
    let stone_pos = (11, 10);
    g.map.tiles.get_mut(&stone_pos).unwrap().resource = Some(crate::name!("stone"));
    for pos in g.wdisk((10, 10), 2) {
        if pos != (10, 10) {
            let owned = &mut g.cities.get_mut(&city).unwrap().owned_tiles;
            if !owned.contains(&pos) {
                owned.push(pos);
            }
            if let Some(t) = g.map.tiles.get_mut(&pos) {
                t.owner_city = Some(city);
            }
        }
    }
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].techs.insert(crate::name!("masonry"));
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].civics.insert(crate::name!("recorded_history"));
    install_test_district(&mut g, city, "campus");
    let c = g.cities.get_mut(&city).unwrap();
    c.buildings.push(crate::name!("library"));
    c.buildings.push(crate::name!("granary"));
    c.buildings.push(crate::name!("monument"));
    // Exhaust all Great Prophets so Stonehenge is dead.
    let max_rel = g.max_religions();
    for pid in 1..=max_rel.min(g.players.len() - 1) {
        g.players[pid].religion = Some(format!("faith_{pid}"));
    }
    g.board_written();

    let stonehenge_legal = BasicAi::available_wonders(&g, 0, city)
        .iter()
        .any(|item| matches!(item, Item::Wonder { wonder, .. } if wonder.as_str() == "stonehenge"));
    assert!(stonehenge_legal, "fixture: Stonehenge is legally buildable");

    // Without a goal project (legacy/smaller-board parity), cheapest fallback picks Stonehenge.
    assert!(matches!(
        BasicAi::fallback_wonder_for_goal(&g, 0, city, None, false),
        Some(Item::Wonder { wonder, .. }) if wonder.as_str() == "stonehenge"
    ));

    // With Science goal project, dead Stonehenge is skipped in favor of a Science wonder (Great Library).
    let picked =
        BasicAi::fallback_wonder_for_goal(&g, 0, city, Some("campus_research_grants"), false);
    assert!(
        !matches!(picked, Some(Item::Wonder { wonder, .. }) if wonder.as_str() == "stonehenge"),
        "Science goal must never build spent Stonehenge; got {picked:?}"
    );
    assert!(
        matches!(picked, Some(Item::Wonder { wonder, .. }) if wonder.as_str() == "great_library"),
        "Science goal keeps genuine Science wonders like Great Library; got {picked:?}"
    );

    // On a large No-Barbarians planning board, AdvancedAi::goal_project lends
    // `campus_research_grants` to Science seats, while Barbarian-active boards stay None.
    let sci_ai = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    assert_eq!(
        sci_ai.goal_project_for_test(&g, 0),
        Some("campus_research_grants")
    );
    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(8);
    assert_eq!(sci_ai.goal_project_for_test(&with_barbs, 0), None);
}

#[test]
fn religion_goal_fallback_wonder_filter_skips_off_lane_wonders_for_prayers_with_parity() {
    let mut g = Game::new_full(8, 84, 54, 140_823, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let city = g.found_city_for(0, (10, 10), None);
    for pos in g.wdisk((10, 10), 2) {
        if pos != (10, 10) {
            let owned = &mut g.cities.get_mut(&city).unwrap().owned_tiles;
            if !owned.contains(&pos) {
                owned.push(pos);
            }
            if let Some(t) = g.map.tiles.get_mut(&pos) {
                t.owner_city = Some(city);
            }
        }
    }
    // Give Campus + Library (so Great Library is an off-lane legal wonder)
    // and Holy Site + Shrine + Temple (so Mahabodhi Temple is a genuine Religion wonder).
    install_test_district(&mut g, city, "campus");
    let hs_pos = install_test_district(&mut g, city, "holy_site");
    let c = g.cities.get_mut(&city).unwrap();
    c.buildings.push(crate::name!("library"));
    c.buildings.push(crate::name!("shrine"));
    c.buildings.push(crate::name!("temple"));
    c.buildings.push(crate::name!("granary"));
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].civics.insert(crate::name!("recorded_history"));
    g.players[0].civics.insert(crate::name!("theology"));
    g.players[0].religion = Some("TestFaith".into());
    // Place a forest tile adjacent to Holy Site so Mahabodhi Temple is buildable.
    let woods_pos = g
        .nbrs(hs_pos)
        .into_iter()
        .find(|p| {
            *p != g.cities[&city].pos
                && g.map
                    .tiles
                    .get(p)
                    .is_some_and(|t| t.owner_city == Some(city))
        })
        .expect("adjacent owned tile for Mahabodhi Temple");
    g.map.tiles.get_mut(&woods_pos).unwrap().feature = Some(crate::name!("forest"));
    g.world_era = 4;
    g.board_written();

    let available: Vec<String> = BasicAi::available_wonders(&g, 0, city)
        .into_iter()
        .filter_map(|item| match item {
            Item::Wonder { wonder, .. } => Some(wonder.to_string()),
            _ => None,
        })
        .collect();
    assert!(
        available.iter().any(|w| w == "great_library"),
        "fixture: Great Library is legally buildable; got {available:?}"
    );
    assert!(
        available.iter().any(|w| w == "mahabodhi_temple"),
        "fixture: Mahabodhi Temple is legally buildable; got {available:?}"
    );

    // Parity (filter_religion_wonders = false): cheapest available wonder (Great Library) is chosen.
    assert!(matches!(
        BasicAi::fallback_wonder_for_goal(&g, 0, city, Some("holy_site_prayers"), false),
        Some(Item::Wonder { wonder, .. }) if wonder.as_str() == "great_library"
    ));

    // Filtered Religion seat: skips off-lane Great Library and picks Mahabodhi Temple (+2 Apostles).
    assert!(matches!(
        BasicAi::fallback_wonder_for_goal(&g, 0, city, Some("holy_site_prayers"), true),
        Some(Item::Wonder { wonder, .. }) if wonder.as_str() == "mahabodhi_temple"
    ));

    // Once Mahabodhi Temple is already built, Industrial+ filtered Religion
    // seat returns None instead of building Great Library or other off-lane
    // wonders, letting NextBuild fall through to `holy_site_prayers`.
    let mut after = g.clone();
    after
        .cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("mahabodhi_temple"), woods_pos);
    after.board_written();
    assert_eq!(
        BasicAi::fallback_wonder_for_goal(&after, 0, city, Some("holy_site_prayers"), true),
        None
    );
    assert!(matches!(
        BasicAi::fallback_wonder_for_goal(&after, 0, city, Some("holy_site_prayers"), false),
        Some(Item::Wonder { wonder, .. }) if wonder.as_str() == "great_library"
    ));
}

// Niani on turn 122 had four turns of Manhattan Project or a single
// turn of Campus Research Grants. Tawdenni saw the same choice with
// Operation Ivy after the expedition was in flight.
fn delegated_pick(
    g: &Game,
    city: u32,
    goal: Option<&'static str>,
    offered: &[&str],
) -> Option<Item> {
    delegated_menu(g, city, goal, offered, &[])
}

fn delegated_menu(
    g: &Game,
    city: u32,
    goal: Option<&'static str>,
    offered: &[&str],
    turns: &[f64],
) -> Option<Item> {
    let mut g = g.clone();
    // The test seat can found its capital with a free Monument.
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .retain(|b| b.as_str() != "monument");
    let menu = offered
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let item = project(name);
            (
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    turns: turns.get(i).copied(),
                    ..Default::default()
                },
            )
        })
        .chain([(
            Game::production_block_key(&monument()),
            crate::game::HostMenuEntry::default(),
        )])
        .collect();
    std::sync::Arc::make_mut(&mut g.host_buildable).insert(city, menu);
    assert!(
        g.can_produce(0, city, &monument()),
        "ordinary build available"
    );
    for name in offered {
        assert!(g.can_produce(0, city, &project(name)), "{name}");
    }
    let mut ai = BasicAi::new();
    ai.goal_project = goal;
    ai.pick_item(&g, 0, city, 3, 3, 6, 4, 2, 10, 5, 5)
}

fn monument() -> Item {
    Item::Building {
        building: crate::name!("monument"),
    }
}

fn project(name: &str) -> Item {
    Item::Project {
        project: Name::new(name),
    }
}

#[test]
fn a_science_spaceport_with_a_campus_keeps_working_towards_the_launch() {
    let mut g = Game::new_full(8, 84, 54, 140_821, 250, 0, false);
    let city = g.found_city_for(0, (12, 12), None);
    install_test_district(&mut g, city, "campus");
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    g.players[0].techs.insert(crate::name!("nuclear_fission"));
    let grants = "campus_research_grants";
    let project_name = "manhattan_project";
    let menu = [project_name, grants];
    let science = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    let goal = science.goal_project_for_test(&g, 0);
    assert_eq!(goal, Some(grants));
    let first = Some(project(project_name));
    assert_eq!(delegated_pick(&g, city, goal, &menu), first, "no Spaceport");
    // When Niani ran grants, Timbuktu could start the same project
    // in nine turns. Both cities had already seen the Moon Landing.
    let moon = "launch_moon_landing".to_string();
    g.players[0].science_projects.insert(moon.clone());
    assert_eq!(
        delegated_menu(&g, city, goal, &menu, &[9.0, 2.0]),
        Some(project(grants))
    );
    g.players[0].science_projects.remove(&moon);
    install_test_district(&mut g, city, "spaceport");
    assert_eq!(delegated_pick(&g, city, goal, &menu), Some(project(grants)));
    assert_eq!(
        delegated_menu(&g, city, goal, &menu, &[1.0, 1.0]),
        first,
        "no time saved"
    );
    assert_eq!(delegated_menu(&g, city, goal, &menu, &[2.0, 3.0]), first);
    assert_eq!(delegated_pick(&g, city, None, &menu), first);
    assert_eq!(
        delegated_pick(&g, city, Some("holy_site_prayers"), &menu),
        first
    );
    assert_eq!(delegated_pick(&g, city, goal, &[project_name]), first);
    g.victory_conditions.science = false;
    assert_eq!(delegated_pick(&g, city, goal, &menu), first);
    g.victory_conditions.science = true;
    // The host can have a paused project even with an empty simulator queue.
    let key = Game::production_block_key(&project(project_name));
    g.replace_host_saved_work([(city, [(key, 496.0)].into())].into());
    assert_eq!(
        delegated_menu(&g, city, goal, &menu, &[3.0, 1.0]),
        first,
        "paid work reported only on the native menu"
    );
    g.replace_host_saved_work(Default::default());
    // Manhattan is unique. Giving all four idle cities grants instead
    // would also displace three unrelated builds in the same sweep.
    let other = g.found_city_for(0, (24, 12), None);
    g.cities.get_mut(&other).unwrap().queue = vec![project(grants)];
    assert_eq!(delegated_pick(&g, city, goal, &menu), Some(monument()));
    g.cities.get_mut(&other).unwrap().production = 90.0;
    assert_eq!(delegated_pick(&g, city, goal, &menu), Some(project(grants)));
    g.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&project(project_name)), 496.0);
    assert_eq!(delegated_pick(&g, city, goal, &menu), first, "paid work");
}

#[test]
fn an_expedition_in_flight_also_protects_research_away_from_the_spaceport() {
    let mut g = Game::new_full(8, 84, 54, 140_822, 250, 0, false);
    let city = g.found_city_for(0, (12, 12), None);
    install_test_district(&mut g, city, "campus");
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    g.players[0].techs.insert(crate::name!("nuclear_fusion"));
    g.players[0]
        .science_projects
        .insert("manhattan_project".to_string());
    let grants = "campus_research_grants";
    let menu = ["operation_ivy", grants];
    let science = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Science);
    let goal = science.goal_project_for_test(&g, 0);
    assert_eq!(
        delegated_pick(&g, city, goal, &menu),
        Some(project("operation_ivy"))
    );
    for stage in ["launch_mars_colony", "exoplanet_expedition"] {
        g.players[0].science_projects.insert(stage.to_string());
        assert_eq!(delegated_pick(&g, city, goal, &menu), Some(project(grants)));
        // Yerevan already knew how to build laser stations.
        g.players[0].techs.insert(crate::name!("offworld_mission"));
        assert_eq!(
            delegated_pick(&g, city, goal, &menu),
            Some(project("operation_ivy"))
        );
        g.players[0].techs.remove(&crate::name!("offworld_mission"));
        g.players[0].science_projects.remove(stage);
    }
}
