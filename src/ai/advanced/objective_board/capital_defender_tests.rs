//! `capital-keeps-its-defender`: the capital's Defend row ranks first.

use super::tests::{at, conquest, flat_board, on};
use super::*;

fn row(kind: ObjectiveKind, key: ObjectiveKey, value: f64, deadline: Option<u32>) -> Objective {
    Objective {
        kind,
        key,
        at: (0, 0),
        value,
        requirement: ForceNeed::default(),
        deadline,
        state: RowState::Open,
        depends_on: None,
        land: true,
        sea: false,
        label: format!("{key:?}"),
        urgent: false,
    }
}

/// Our capital and a second city, each with a Defend row; the second under
/// fire (urgent, ranked first by `city_under_fire_first`), an Escort above
/// the capital by score, and the capital's Relieve behind its Defend.
fn board() -> (Game, u32, u32, Vec<Objective>) {
    let g = flat_board(17, &[at(6, 8), at(30, 8)], true);
    let capital = g.city_at(at(6, 8)).expect("our capital");
    assert!(g.cities[&capital].is_capital && g.cities[&capital].owner == 0);
    // Any other city id stands in for the secondary city: the gene keys on
    // the capital, not on the other row's city.
    let second = capital + 1_000;
    let mut under_fire = row(
        ObjectiveKind::Defend,
        ObjectiveKey::Defend(second),
        40.0,
        Some(1),
    );
    under_fire.urgent = true;
    let escort = row(
        ObjectiveKind::Escort,
        ObjectiveKey::Escort(77),
        280.0,
        Some(1),
    );
    let defend = row(
        ObjectiveKind::Defend,
        ObjectiveKey::Defend(capital),
        60.0,
        Some(2),
    );
    let mut relieve = row(
        ObjectiveKind::Relieve,
        ObjectiveKey::Relieve(capital),
        60.0,
        Some(2),
    );
    relieve.depends_on = Some(ObjectiveKey::Defend(capital));
    (
        g,
        capital,
        second,
        vec![under_fire, escort, defend, relieve],
    )
}

/// Our capital and three more founded cities: the first three by id are the
/// early cities, the fourth is not.
fn four_cities() -> (Game, [u32; 4]) {
    let mut g = flat_board(17, &[at(6, 8), at(30, 8)], true);
    let capital = g.city_at(at(6, 8)).expect("our capital");
    let second = g.found_city_for(0, at(6, 20), None);
    let third = g.found_city_for(0, at(12, 4), None);
    let fourth = g.found_city_for(0, at(14, 12), None);
    (g, [capital, second, third, fourth])
}

#[test]
fn the_early_cities_are_the_first_three_we_founded() {
    let (g, [capital, second, third, fourth]) = four_cities();
    let early = early_cities(&g, 0);
    assert_eq!(early, vec![capital, second, third]);
    assert!(!early.contains(&fourth));
}
