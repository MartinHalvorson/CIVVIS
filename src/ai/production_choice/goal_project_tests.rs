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
        BasicAi::fallback_wonder_for_goal(&g, 0, city, None),
        Some(Item::Wonder { wonder, .. }) if wonder.as_str() == "stonehenge"
    ));

    // With Science goal project, dead Stonehenge is skipped in favor of a Science wonder (Great Library).
    let picked = BasicAi::fallback_wonder_for_goal(&g, 0, city, Some("campus_research_grants"));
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
