use super::*;
use civvis::mirror::{StateActivationPlot, StateCity, StateDistrict};

fn district(kind: &str, x: i32, y: i32) -> StateDistrict {
    StateDistrict {
        kind: kind.to_string(),
        x,
        y,
        complete: true,
        ..StateDistrict::default()
    }
}

fn plot(x: i32, y: i32, distance: i32, open: bool) -> StateActivationPlot {
    StateActivationPlot {
        x,
        y,
        distance,
        slot_open: Some(open),
    }
}

fn person(id: i64, class: &str, plots: Vec<StateActivationPlot>) -> StateUnit {
    StateUnit {
        id,
        kind: "UNIT_GREAT_ARTIST".to_string(),
        x: 21,
        y: 24,
        moves: 4.0,
        great_person: Some(StateGreatPerson {
            class: Some(class.to_string()),
            can_activate: false,
            activation_plots: plots,
            ..StateGreatPerson::default()
        }),
        ..StateUnit::default()
    }
}

const ARTIST: &str = "GREAT_PERSON_CLASS_ARTIST";
const MUSICIAN: &str = "GREAT_PERSON_CLASS_MUSICIAN";

/// civvis-t11-20261205T091546Z t110-t153: the capital (21, 24) holds the
/// Palace, freed for Vivaldi by `palace-makes-room-for-the-music`; Donatello
/// and Vivaldi both stand on it with the host's plot `slot_open: true` and
/// `can_activate: false` for 44 turns. Its Theater Square is at (22, 23), a
/// Harbor at (20, 25).
fn capital(units: Vec<StateUnit>) -> StateSnapshot {
    StateSnapshot {
        cities: vec![StateCity {
            id: 65536,
            x: 21,
            y: 24,
            buildings: ["BUILDING_PALACE", "BUILDING_AMPHITHEATER"]
                .map(String::from)
                .to_vec(),
            districts: vec![
                district("DISTRICT_CITY_CENTER", 21, 24),
                district("DISTRICT_HARBOR", 20, 25),
                district("DISTRICT_THEATER", 22, 23),
            ],
            ..StateCity::default()
        }],
        units,
        ..StateSnapshot::default()
    }
}

fn wedge() -> StateSnapshot {
    capital(vec![
        person(2686996, ARTIST, vec![plot(21, 24, 0, true)]),
        person(4063236, MUSICIAN, vec![plot(21, 24, 0, true)]),
    ])
}

#[test]
fn the_stock_pass_leaves_both_people_on_the_palace() {
    // The wedge this gene exists for: both read as "on cooldown" and get no
    // order, every turn, while the host refuses each of them.
    let (orders, stall) = super::super::great_person_orders(&wedge());
    assert!(orders.is_empty());
    assert_eq!(stall.on_cooldown, 2);
}

#[test]
fn one_stays_on_the_palace_and_the_other_steps_onto_the_theater() {
    let state = wedge();
    let mut orders = Vec::new();
    assert_eq!(step_apart(&state, &mut orders), 1);
    assert_eq!(orders.len(), 1);
    // Equal alternatives: the Musician keeps the Palace (the Artist has the
    // lower id); never onto the Harbor's water.
    assert_eq!(orders[0].subject, Some(2686996));
    assert_eq!(orders[0].verb.as_deref(), Some("MOVE_TO"));
    assert_eq!(orders[0].pos, Some((22, 23)));
}

#[test]
fn the_person_with_another_open_slot_is_the_one_that_leaves() {
    let state = capital(vec![
        person(
            5,
            ARTIST,
            vec![plot(21, 24, 0, true), plot(14, 31, 8, true)],
        ),
        person(9, MUSICIAN, vec![plot(21, 24, 0, true)]),
    ]);
    let mut orders = Vec::new();
    assert_eq!(step_apart(&state, &mut orders), 1);
    assert_eq!(orders[0].subject, Some(5));
    assert_eq!(orders[0].pos, Some((14, 31)));
}

#[test]
fn a_lone_person_or_one_the_host_accepts_is_left_alone() {
    let alone = capital(vec![person(5, ARTIST, vec![plot(21, 24, 0, true)])]);
    let mut orders = Vec::new();
    assert_eq!(step_apart(&alone, &mut orders), 0);

    let mut accepted = wedge();
    accepted.units[0]
        .great_person
        .as_mut()
        .unwrap()
        .can_activate = true;
    assert_eq!(step_apart(&accepted, &mut orders), 0);
    assert!(orders.is_empty());
}

#[test]
fn a_stack_with_no_open_slot_or_an_ordered_person_is_not_split() {
    let full = capital(vec![
        person(5, ARTIST, vec![plot(21, 24, 0, false)]),
        person(9, MUSICIAN, Vec::new()),
    ]);
    let mut orders = Vec::new();
    assert_eq!(step_apart(&full, &mut orders), 0, "nothing to fill here");

    let state = wedge();
    let mut orders = vec![Order {
        kind: "unit",
        subject: Some(2686996),
        verb: Some("KEEP_GREAT_PERSON".to_string()),
        pos: None,
    }];
    assert_eq!(step_apart(&state, &mut orders), 0);
    assert_eq!(orders.len(), 1, "an ordered person keeps its order");
}

#[test]
fn an_occupied_district_is_no_step() {
    let mut state = wedge();
    state.units.push(StateUnit {
        id: 77,
        kind: "UNIT_BUILDER".to_string(),
        x: 22,
        y: 23,
        ..StateUnit::default()
    });
    let mut orders = Vec::new();
    assert_eq!(step_apart(&state, &mut orders), 0);
}
