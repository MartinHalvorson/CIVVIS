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

#[cfg(any())]
fn a_seat_runs_the_project_its_goal_lends() {
    assert_eq!(first(None), "campus_research_grants");
    for goal in ["theater_square_festival", "holy_site_prayers"] {
        assert_eq!(first(Some(goal)), goal);
    }
}

#[cfg(any())]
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
