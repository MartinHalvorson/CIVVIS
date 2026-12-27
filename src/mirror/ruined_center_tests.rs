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
