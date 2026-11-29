use super::*;
use civvis::mirror::{
    StateActivationPlot, StateCity, StateDistrict, StateGreatPerson, StateGreatWork, StateUnit,
};

fn work(kind: &str, object: &str, building: &str, slot: i32) -> StateGreatWork {
    StateGreatWork {
        kind: kind.to_string(),
        object: object.to_string(),
        building: building.to_string(),
        slot,
        ..StateGreatWork::default()
    }
}

fn person(id: i64, class: &str, x: i32, y: i32, gp: StateGreatPerson) -> StateUnit {
    StateUnit {
        id,
        x,
        y,
        great_person: Some(StateGreatPerson {
            class: Some(class.to_string()),
            ..gp
        }),
        ..StateUnit::default()
    }
}

/// Beethoven's board in live civvis-t7-20261128T111318Z t118: the capital
/// (id 1, (24, 37)) holds Rumi's Writing in its Palace and two Machiavelli
/// works in its full Amphitheater; city 2's Amphitheater is empty; the
/// Musician reads `empty_slots: 0` with no activation plot.
fn beethoven_t118() -> StateSnapshot {
    StateSnapshot {
        turn: 118,
        cities: vec![
            StateCity {
                id: 1,
                x: 24,
                y: 37,
                buildings: ["BUILDING_PALACE", "BUILDING_AMPHITHEATER"]
                    .map(String::from)
                    .to_vec(),
                districts: vec![StateDistrict {
                    kind: "DISTRICT_CITY_CENTER".to_string(),
                    x: 24,
                    y: 37,
                    ..StateDistrict::default()
                }],
                great_works: Some(vec![
                    work(
                        "GREATWORK_BABYLON_RUMI_1",
                        "GREATWORKOBJECT_WRITING",
                        "BUILDING_PALACE",
                        0,
                    ),
                    work(
                        "GREATWORK_MACHIAVELLI_1",
                        "GREATWORKOBJECT_WRITING",
                        "BUILDING_AMPHITHEATER",
                        0,
                    ),
                    work(
                        "GREATWORK_MACHIAVELLI_2",
                        "GREATWORKOBJECT_WRITING",
                        "BUILDING_AMPHITHEATER",
                        1,
                    ),
                ]),
                ..StateCity::default()
            },
            StateCity {
                id: 2,
                x: 30,
                y: 35,
                buildings: ["BUILDING_AMPHITHEATER"].map(String::from).to_vec(),
                great_works: Some(Vec::new()),
                ..StateCity::default()
            },
        ],
        units: vec![person(
            9,
            "GREAT_PERSON_CLASS_MUSICIAN",
            20,
            37,
            StateGreatPerson {
                empty_slots: Some(0),
                ..StateGreatPerson::default()
            },
        )],
        ..StateSnapshot::default()
    }
}

#[test]
fn the_palace_writing_moves_to_the_empty_amphitheater_for_beethoven() {
    let order = rehang(&beethoven_t118()).expect("a rehang");
    assert_eq!(order.kind, "palace_rehang");
    assert_eq!(order.subject, Some(1));
    assert_eq!(order.verb.as_deref(), Some("GREATWORK_BABYLON_RUMI_1"));
    assert_eq!(order.pos, Some((2, 0)));
}

#[test]
fn no_rehang_without_a_waiting_musician() {
    let mut state = beethoven_t118();
    state.units[0].great_person.as_mut().unwrap().empty_slots = Some(1);
    assert!(rehang(&state).is_none());
    state.units[0].great_person.as_mut().unwrap().class =
        Some("GREAT_PERSON_CLASS_WRITER".to_string());
    state.units[0].great_person.as_mut().unwrap().empty_slots = Some(0);
    assert!(rehang(&state).is_none(), "only a Musician needs the Palace");
}

#[test]
fn no_rehang_without_a_free_slot_or_with_music_in_the_palace() {
    let mut state = beethoven_t118();
    state.cities[1].great_works = Some(vec![
        work("W_A", "GREATWORKOBJECT_WRITING", "BUILDING_AMPHITHEATER", 0),
        work("W_B", "GREATWORKOBJECT_WRITING", "BUILDING_AMPHITHEATER", 1),
    ]);
    assert!(rehang(&state).is_none(), "every Amphitheater full");
    let mut state = beethoven_t118();
    state.cities[1].great_works = None;
    assert!(
        rehang(&state).is_none(),
        "unknown inventory is no destination"
    );
    let mut state = beethoven_t118();
    state.cities[1].pillaged_buildings = Some(vec!["BUILDING_AMPHITHEATER".to_string()]);
    assert!(
        rehang(&state).is_none(),
        "a pillaged Amphitheater holds nothing"
    );
    let mut state = beethoven_t118();
    state.cities[0].great_works.as_mut().unwrap()[0] = work(
        "GREATWORK_BACH_1",
        "GREATWORKOBJECT_MUSIC",
        "BUILDING_PALACE",
        0,
    );
    assert!(rehang(&state).is_none(), "Music stays in the Palace");
}

#[test]
fn palace_art_goes_to_the_art_museum_after_its_lock() {
    // civvis-t7-20261129T011813Z: El Greco's religious work in the Palace,
    // empty Art Museum slots elsewhere.
    let mut state = beethoven_t118();
    state.cities[0].great_works.as_mut().unwrap()[0] = work(
        "GREATWORK_EL_GRECO_1",
        "GREATWORKOBJECT_RELIGIOUS",
        "BUILDING_PALACE",
        0,
    );
    state.cities[1]
        .buildings
        .push("BUILDING_MUSEUM_ART".to_string());
    state.cities[1].great_works = Some(vec![work(
        "GREATWORK_BOSCH_1",
        "GREATWORKOBJECT_LANDSCAPE",
        "BUILDING_MUSEUM_ART",
        0,
    )]);
    state.cities[0].great_work_turns = Some(
        [("GREATWORK_EL_GRECO_1".to_string(), 112_i64)]
            .into_iter()
            .collect(),
    );
    assert!(rehang(&state).is_none(), "inside the ten-turn art lock");
    state.cities[0].great_work_turns = Some(
        [("GREATWORK_EL_GRECO_1".to_string(), 107_i64)]
            .into_iter()
            .collect(),
    );
    let order = rehang(&state).expect("a rehang");
    assert_eq!(order.verb.as_deref(), Some("GREATWORK_EL_GRECO_1"));
    assert_eq!(order.pos, Some((2, 1)));
}

fn plot(x: i32, y: i32, distance: i32, open: bool) -> StateActivationPlot {
    StateActivationPlot {
        x,
        y,
        distance,
        slot_open: Some(open),
    }
}

#[test]
fn an_artist_leaves_the_freed_palace_to_the_musician() {
    let mut state = beethoven_t118();
    // The rehang landed: the Palace is open and offered to the Musician.
    state.cities[0].great_works.as_mut().unwrap().remove(0);
    state.units[0].great_person = Some(StateGreatPerson {
        class: Some("GREAT_PERSON_CLASS_MUSICIAN".to_string()),
        activation_plots: vec![plot(24, 37, 4, true)],
        ..StateGreatPerson::default()
    });
    state.units.push(person(
        11,
        "GREAT_PERSON_CLASS_ARTIST",
        24,
        37,
        StateGreatPerson {
            can_activate: true,
            activation_plots: vec![plot(24, 37, 0, true), plot(27, 36, 3, true)],
            ..StateGreatPerson::default()
        },
    ));
    let mut orders = vec![Order {
        kind: "unit",
        subject: Some(11),
        verb: Some("ACTIVATE_GREAT_PERSON".to_string()),
        pos: None,
    }];
    assert_eq!(keep_the_palace(&state, &mut orders), 1);
    assert_eq!(orders[0].verb.as_deref(), Some("MOVE_TO"));
    assert_eq!(orders[0].pos, Some((27, 36)));
    // With no Musician offered the Palace, the Artist's order stands.
    state.units.remove(0);
    let mut orders = vec![Order {
        kind: "unit",
        subject: Some(11),
        verb: Some("ACTIVATE_GREAT_PERSON".to_string()),
        pos: None,
    }];
    assert_eq!(keep_the_palace(&state, &mut orders), 0);
    assert_eq!(orders[0].verb.as_deref(), Some("ACTIVATE_GREAT_PERSON"));
}
