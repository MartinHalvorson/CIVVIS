use super::super::{state_from_json, LiveMirror, Snapshot, StateSnapshot, TilesChunk};
use super::*;

fn reading(free: f64, temporary: f64, fully: bool, by_project: bool) -> StateCityPower {
    StateCityPower {
        free: Some(free),
        temporary: Some(temporary),
        required: Some(5.0),
        fully_powered: Some(fully),
        fully_powered_by_active_project: Some(by_project),
    }
}

#[cfg(any())]
fn the_hosts_verdict_decides_and_the_delivery_is_kept() {
    assert_eq!(supply(&reading(0.0, 5.0, true, false), 5.0), Some(5.0));
    assert_eq!(supply(&reading(4.0, 8.0, true, false), 5.0), Some(12.0));
    // Our demand is above the host's: the host still says it is powered.
    assert_eq!(supply(&reading(0.0, 5.0, true, false), 8.0), Some(8.0));
    assert_eq!(supply(&reading(4.0, 0.0, false, false), 5.0), Some(4.0));
    // Our demand is below it: the host still says it is not.
    assert_eq!(supply(&reading(4.0, 0.0, false, false), 3.0), Some(2.0));
    assert_eq!(supply(&reading(0.0, 0.0, false, false), 0.0), Some(0.0));
    // The project's Power goes when the project does.
    assert_eq!(supply(&reading(2.0, 0.0, true, true), 5.0), Some(2.0));
}

#[cfg(any())]
fn an_export_without_the_reading_changes_nothing() {
    let whole = reading(0.0, 5.0, true, false);
    let without: [fn(&mut StateCityPower); 4] = [
        |power| power.free = None,
        |power| power.temporary = None,
        |power| power.fully_powered = None,
        |power| power.temporary = Some(-1.0),
    ];
    for change in without {
        let mut power = whole.clone();
        change(&mut power);
        assert_eq!(supply(&power, 5.0), None, "{power:?}");
    }
}

/// A Factory and its Workshop at (1, 1), drawing Power from a plant elsewhere.
fn state(turn: u32, power: &str) -> StateSnapshot {
    let state = state_from_json(&format!(
        r#"{{"turn":{turn},"cities":[{{"id":65536,"name":"Lisbon","x":1,"y":1,"pop":2,
        "districts":[{{"type":"DISTRICT_CITY_CENTER","x":1,"y":1,"complete":true}},
          {{"type":"DISTRICT_INDUSTRIAL_ZONE","x":2,"y":1,"complete":true}}],
        "buildings":["BUILDING_WORKSHOP","BUILDING_FACTORY"]{power}}}],
        "rivals":[{{"player":1,"civ":"CIVILIZATION_ROME",
          "cities":[{{"id":65536,"name":"Rome","x":8,"y":8,"pop":5}}]}}]}}"#
    ))
    .unwrap();
    assert!(state.schema_gaps.is_empty(), "{:?}", state.schema_gaps);
    state
}

fn ground(turn: u32) -> Snapshot {
    let plots = (0..10)
        .flat_map(|x| (0..10).map(move |y| (x, y)))
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS"})).unwrap()
        })
        .collect();
    Snapshot::from_chunks(&[TilesChunk {
        turn,
        width: 20,
        height: 20,
        chunk: 1,
        plots,
    }])
}

#[cfg(any())]
fn a_city_fed_by_a_plant_is_powered_on_rebuild_and_on_sync() {
    const LIT: &str = r#","power":{"free":0,"temporary":2,"required":2,"fully_powered":true,
        "fully_powered_by_active_project":false}"#;
    const DARK: &str = r#","power":{"free":0,"temporary":0,"required":2,"fully_powered":false,
        "fully_powered_by_active_project":false}"#;
    let powered = |mirror: &LiveMirror| {
        let id = mirror
            .game
            .city_at(crate::hex::offset_to_axial(1, 1))
            .unwrap();
        let city = &mirror.game.cities[&id];
        assert_eq!(mirror.game.city_power_demand(city), 2.0, "the Factory");
        // Unhappy citizens would take their share of the powered half too.
        assert!(
            mirror.game.city_amenity_surplus(city) >= 0,
            "a content city"
        );
        mirror.game.city_is_powered(city)
    };
    let factory = |mirror: &LiveMirror| {
        let id = mirror
            .game
            .city_at(crate::hex::offset_to_axial(1, 1))
            .unwrap();
        mirror.game.city_yields(id).production
    };

    let mut mirror = LiveMirror::new(&ground(170), &state(170, LIT), 2, 1, 250, 0);
    assert!(powered(&mirror));
    let lit = factory(&mirror);
    // The same native id names Rome too, and Rome is told nothing.
    assert_eq!(mirror.game.players[0].city_power.len(), 1);

    mirror.sync(&ground(171), &state(171, DARK), 0);
    assert!(!powered(&mirror));
    assert_eq!(lit - factory(&mirror), 3.0, "the powered half of a Factory");

    mirror.sync(&ground(172), &state(172, LIT), 0);
    assert!(powered(&mirror));

    // An export that lost the reading must not keep the last one.
    mirror.sync(&ground(173), &state(173, ""), 0);
    assert!(mirror.game.players[0].city_power.is_empty());
    assert!(!powered(&mirror));
}
