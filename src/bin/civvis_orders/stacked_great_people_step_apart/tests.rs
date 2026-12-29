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
    assert_eq!(step_apart(&state, &Snapshot::default(), &mut orders), 1);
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
    assert_eq!(step_apart(&state, &Snapshot::default(), &mut orders), 1);
    assert_eq!(orders[0].subject, Some(5));
    assert_eq!(orders[0].pos, Some((14, 31)));
}

#[test]
fn a_lone_person_or_one_the_host_accepts_is_left_alone() {
    let alone = capital(vec![person(5, ARTIST, vec![plot(21, 24, 0, true)])]);
    let mut orders = Vec::new();
    assert_eq!(step_apart(&alone, &Snapshot::default(), &mut orders), 0);

    let mut accepted = wedge();
    accepted.units[0]
        .great_person
        .as_mut()
        .unwrap()
        .can_activate = true;
    assert_eq!(step_apart(&accepted, &Snapshot::default(), &mut orders), 0);
    assert!(orders.is_empty());
}

#[test]
fn a_stack_with_no_open_slot_or_an_ordered_person_is_not_split() {
    let full = capital(vec![
        person(5, ARTIST, vec![plot(21, 24, 0, false)]),
        person(9, MUSICIAN, Vec::new()),
    ]);
    let mut orders = Vec::new();
    assert_eq!(
        step_apart(&full, &Snapshot::default(), &mut orders),
        0,
        "nothing to fill here"
    );

    let state = wedge();
    let mut orders = vec![Order {
        kind: "unit",
        subject: Some(2686996),
        verb: Some("KEEP_GREAT_PERSON".to_string()),
        pos: None,
    }];
    assert_eq!(step_apart(&state, &Snapshot::default(), &mut orders), 0);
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
    assert_eq!(step_apart(&state, &Snapshot::default(), &mut orders), 0);
}

const WRITER: &str = "GREAT_PERSON_CLASS_WRITER";

fn at(mut unit: StateUnit, x: i32, y: i32) -> StateUnit {
    (unit.x, unit.y) = (x, y);
    unit
}

fn walk(id: i64, x: i32, y: i32) -> Order {
    Order {
        kind: "unit",
        subject: Some(id),
        verb: Some("MOVE_TO".to_string()),
        pos: Some((x, y)),
    }
}

/// rhai5-match-20261219T094320Z t130-t167: a Writer with every Writing slot
/// full on the Theater Square, and an Artist on the way to its empty Art slots.
fn a_writer_in_the_way(here: Vec<StateActivationPlot>) -> StateSnapshot {
    capital(vec![
        at(person(5, WRITER, here), 22, 23),
        at(person(9, ARTIST, vec![plot(22, 23, 5, true)]), 27, 23),
    ])
}

#[test]
fn a_prophet_clears_the_palace_without_climbing_machu_picchu() {
    let mut prophet = at(person(5, "GREAT_PERSON_CLASS_PROPHET", Vec::new()), 13, 13);
    prophet.kind = "UNIT_GREAT_PROPHET".into();
    let mut state = capital(vec![
        prophet,
        at(person(9, MUSICIAN, vec![plot(13, 13, 3, true)]), 11, 12),
    ]);
    state.cities[0].districts = vec![
        district("DISTRICT_CITY_CENTER", 13, 13),
        district("DISTRICT_WONDER", 14, 14),
        district("DISTRICT_THEATER", 15, 12),
    ];
    let board = |visible, blocked| {
        Snapshot::from_chunks(&[serde_json::from_value(serde_json::json!({
            "turn": 140, "width": 32, "height": 28, "plots": [{
                "x": 14, "y": 14, "t": "TERRAIN_GRASS_MOUNTAIN",
                "d": "DISTRICT_WONDER", "wo": "BUILDING_MACHU_PICCHU",
                "vis": visible, "i": blocked
            }]
        }))
        .unwrap()])
    };
    for (map, target) in [
        (board(true, true), (15, 12)),
        (board(false, true), (14, 14)),
        (board(true, false), (14, 14)),
    ] {
        let mut orders = vec![walk(9, 13, 13)];
        assert_eq!(free_the_slot(&state, &map, &mut orders), 1);
        assert_eq!(orders[1].subject, Some(5));
        assert_eq!(orders[1].pos, Some(target));
    }
    state.cities[0].districts.pop();
    let mut orders = vec![walk(9, 13, 13)];
    assert_eq!(free_the_slot(&state, &board(true, true), &mut orders), 0);
    assert_eq!(orders.len(), 1);
}

#[test]
fn a_person_with_no_slot_steps_off_the_tile_another_needs() {
    for here in [Vec::new(), vec![plot(22, 23, 0, false)]] {
        let state = a_writer_in_the_way(here);
        let (stock, _) = super::super::great_person_orders(&state);
        assert_eq!(stock.len(), 1, "the Artist alone has an order");
        assert_eq!(
            super::super::defer_great_person_plot_conflicts(stock, &state).1,
            1,
            "and it is dropped, every turn"
        );

        let mut orders = vec![walk(9, 22, 23)];
        assert_eq!(free_the_slot(&state, &Snapshot::default(), &mut orders), 1);
        assert_eq!(orders[1].subject, Some(5));
        assert_eq!(orders[1].pos, Some((21, 24)), "never onto the Harbor");
    }
}

#[test]
fn a_person_that_may_serve_or_is_in_nobodys_way_stays() {
    // Its own slot is open here, or the host does not say.
    let mut unknown = plot(22, 23, 0, true);
    unknown.slot_open = None;
    for here in [plot(22, 23, 0, true), unknown] {
        let state = a_writer_in_the_way(vec![here]);
        assert_eq!(
            free_the_slot(&state, &Snapshot::default(), &mut vec![walk(9, 22, 23)]),
            0
        );
    }
    let state = a_writer_in_the_way(Vec::new());
    assert_eq!(
        free_the_slot(&state, &Snapshot::default(), &mut Vec::new()),
        0,
        "nobody comes"
    );
    assert_eq!(
        free_the_slot(&state, &Snapshot::default(), &mut vec![walk(77, 22, 23)]),
        0,
        "a unit that is no Great Person"
    );
    let mut ordered = vec![walk(9, 22, 23), walk(5, 14, 31)];
    assert_eq!(
        free_the_slot(&state, &Snapshot::default(), &mut ordered),
        0,
        "already leaving"
    );
}

#[test]
fn a_person_steps_off_onto_no_other_open_slot() {
    let mut state = a_writer_in_the_way(Vec::new());
    state.units.push(at(
        person(11, MUSICIAN, vec![plot(21, 24, 6, true)]),
        27,
        24,
    ));
    let mut orders = vec![walk(9, 22, 23)];
    assert_eq!(
        free_the_slot(&state, &Snapshot::default(), &mut orders),
        0,
        "only the Palace is left"
    );
}
