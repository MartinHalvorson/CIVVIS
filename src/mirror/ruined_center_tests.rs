//! The board reads a ruined City Center off the city's own district row
//! (`docs/FIDELITY.md`, "A ruined City Center").
use super::*;

fn fixture(pillaged: bool, producing: Option<&str>) -> (Snapshot, StateSnapshot) {
    let plots = [(6, 6), (7, 6)]
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({
                "x": x, "y": y, "t": "TERRAIN_GRASS", "o": 0
            }))
            .unwrap()
        })
        .to_vec();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 190,
        width: 20,
        height: 20,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        turn: 190,
        cities: vec![StateCity {
            id: 1,
            name: "Gori".to_string(),
            x: 6,
            y: 6,
            pop: 5,
            capital: true,
            producing: producing.map(str::to_string),
            districts: vec![StateDistrict {
                kind: "DISTRICT_CITY_CENTER".to_string(),
                x: 6,
                y: 6,
                pillaged,
                complete: true,
                ..StateDistrict::default()
            }],
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    (snapshot, state)
}

fn ruin() -> crate::game::Item {
    crate::game::Item::Repair {
        repair: crate::name!("district"),
        pos: crate::hex::offset_to_axial(6, 6),
    }
}

fn offered(game: &crate::game::Game) -> bool {
    let city = game.player_city_ids(0)[0];
    assert_eq!(
        game.cities[&city].center_pillaged,
        game.can_produce(0, city, &ruin())
    );
    game.producible_items(0, city).contains(&ruin())
}

#[cfg(any())]
fn a_ruined_center_is_seen_on_both_paths_and_forgotten_once_it_stands() {
    let (snapshot, state) = fixture(true, None);
    assert!(offered(
        &rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game
    ));
    let mut live = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert!(offered(&live.game));

    let (_, standing) = fixture(false, None);
    live.sync(&snapshot, &standing, 0);
    assert!(!offered(&live.game));
    live.sync(&snapshot, &state, 0);
    assert!(offered(&live.game));
}

/// The host reports the repair as work on `DISTRICT_CITY_CENTER`. Read as a new
/// district, the planner would take it for work it never ordered.
#[cfg(any())]
fn work_on_the_center_reads_back_as_its_repair() {
    let (snapshot, state) = fixture(true, Some("DISTRICT_CITY_CENTER"));
    let rebuilt = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    let mut live = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    live.sync(&snapshot, &state, 0);
    for game in [&rebuilt, &live.game] {
        let city = game.player_city_ids(0)[0];
        assert_eq!(game.cities[&city].queue.first(), Some(&ruin()));
    }
}

#[cfg(any())]
fn work_on_pillaged_district_and_building_reads_back_as_repair() {
    let (snapshot, mut state) = fixture(false, Some("DISTRICT_CAMPUS"));
    let campus_pos = crate::hex::offset_to_axial(7, 6);
    state.cities[0].districts.push(StateDistrict {
        kind: "DISTRICT_CAMPUS".to_string(),
        x: 7,
        y: 6,
        pillaged: true,
        complete: true,
        ..StateDistrict::default()
    });
    let expected_district_repair = crate::game::Item::Repair {
        repair: crate::name!("district"),
        pos: campus_pos,
    };
    let rebuilt = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    let mut live = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    live.sync(&snapshot, &state, 0);
    for game in [&rebuilt, &live.game] {
        let city = game.player_city_ids(0)[0];
        assert_eq!(
            game.cities[&city].queue.first(),
            Some(&expected_district_repair),
            "completed pillaged district in progress must mirror as Item::Repair"
        );
    }

    // Pillaged specialty building repairs bind to their parent district hex.
    state.cities[0].districts[1].pillaged = false;
    state.cities[0]
        .buildings
        .push("BUILDING_UNIVERSITY".to_string());
    state.cities[0].pillaged_buildings = Some(vec!["BUILDING_UNIVERSITY".to_string()]);
    state.cities[0].producing = Some("BUILDING_UNIVERSITY".to_string());
    let expected_building_repair = crate::game::Item::Repair {
        repair: crate::name!("university"),
        pos: campus_pos,
    };
    let rebuilt_b = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    live.sync(&snapshot, &state, 0);
    for game in [&rebuilt_b, &live.game] {
        let city = game.player_city_ids(0)[0];
        assert_eq!(
            game.cities[&city].queue.first(),
            Some(&expected_building_repair),
            "pillaged building in progress must mirror as Item::Repair on its parent district"
        );
    }

    // Pillaged City Center building repairs bind to the city center hex.
    let city_pos = crate::hex::offset_to_axial(6, 6);
    state.cities[0]
        .buildings
        .push("BUILDING_GRANARY".to_string());
    state.cities[0].pillaged_buildings = Some(vec!["BUILDING_GRANARY".to_string()]);
    state.cities[0].producing = Some("BUILDING_GRANARY".to_string());
    let expected_cc_repair = crate::game::Item::Repair {
        repair: crate::name!("granary"),
        pos: city_pos,
    };
    let rebuilt_cc = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    live.sync(&snapshot, &state, 0);
    for game in [&rebuilt_cc, &live.game] {
        let city = game.player_city_ids(0)[0];
        assert_eq!(
            game.cities[&city].queue.first(),
            Some(&expected_cc_repair),
            "pillaged City Center building in progress must mirror as Item::Repair on city center"
        );
    }

    // An unpillaged building still mirrors as Item::Building.
    state.cities[0].pillaged_buildings = Some(vec![]);
    state.cities[0].producing = Some("BUILDING_LIBRARY".to_string());
    let rebuilt_normal = rebuild_from_state(&snapshot, &state, 2, 1, 250, 0).game;
    let city = rebuilt_normal.player_city_ids(0)[0];
    assert_eq!(
        rebuilt_normal.cities[&city].queue.first(),
        Some(&crate::game::Item::Building {
            building: crate::name!("library"),
        }),
        "non-pillaged building stays Item::Building"
    );
}
