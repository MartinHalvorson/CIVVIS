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
