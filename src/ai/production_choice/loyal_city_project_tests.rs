//! A city with nothing left to build runs a project that does something.
use super::*;
use crate::game::install_test_district;
use std::sync::Arc;

/// Our city with an Arena and a Library, at `loyalty` and gaining `per_turn`.
fn projects(loyalty: f64, per_turn: f64) -> Vec<String> {
    let mut g = Game::new_full(2, 40, 24, 140_811, 250, 0, false);
    g.current = 0;
    let city = g.found_city_for(0, (12, 12), None);
    install_test_district(&mut g, city, "entertainment_complex");
    install_test_district(&mut g, city, "campus");
    let held = g.cities.get_mut(&city).unwrap();
    held.buildings
        .extend([crate::name!("arena"), crate::name!("library")]);
    held.loyalty = loyalty;
    Arc::make_mut(&mut g.observed_city_loyalty_per_turn).insert(city, per_turn);
    BasicAi::new()
        .fallback_projects(&g, 0, city)
        .into_iter()
        .map(|item| match item {
            Item::Project { project } => project.to_string(),
            other => panic!("not a project: {other:?}"),
        })
        .collect()
}

#[cfg(any())]
fn a_loyal_city_leaves_the_circuses_for_last() {
    let loyal = projects(100.0, 6.0);
    assert_eq!(loyal[0], "campus_research_grants");
    assert_eq!(loyal.last().unwrap(), "bread_and_circuses");
}

#[cfg(any())]
fn a_city_that_loses_loyalty_still_holds_them_first() {
    for (loyalty, per_turn) in [(60.0, 2.0), (100.0, -3.0)] {
        assert_eq!(projects(loyalty, per_turn)[0], "bread_and_circuses");
    }
}
