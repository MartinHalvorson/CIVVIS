//! What the host says of a city-state we are Suzerain of (its levy, and whether
//! it shares its sight) must reach both mirror paths with mapped seats.

use super::*;

#[cfg(any())]
fn original_city_state_and_countdown_survive_rebuild_and_sync() {
    let mut state = state_from_json(
        r#"{"turn":102,"cities":[{"id":1,"name":"Bogota","x":1,"y":1,"pop":5}],
        "minors":[{"player":42,"civ":"CIVILIZATION_KANDY","envoys":11,"suzerain":0,
          "cities":[{"id":2,"name":"Kandy","x":5,"y":5,"pop":5}]}],
        "units":[{"id":5046303,"kind":"UNIT_MUSKETMAN","x":4,"y":5,"hp":100,
        "levy":{"from":42,"turns_left":8}}]}"#,
    )
    .unwrap();
    assert!(state.schema_gaps.is_empty(), "{:?}", state.schema_gaps);
    let plots = [(1, 1), (4, 5), (5, 5)]
        .into_iter()
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS"})).unwrap()
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: state.turn,
        width: 20,
        height: 20,
        chunk: 1,
        plots,
    }]);
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let kandy = mirror
        .game
        .players
        .iter()
        .find(|player| player.civ == "Kandy")
        .unwrap()
        .id;
    let id = mirror.uid_of[&5046303];
    assert_ne!(kandy, 42, "the source must be the modeled city-state seat");
    assert_eq!(mirror.game.units[&id].levied_from, Some(kandy));
    assert_eq!(mirror.game.units[&id].levied_until, 110);

    state.turn = 103;
    state.units[0].levy.as_mut().unwrap().turns_left = 0;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.units[&id].levied_from, Some(kandy));
    assert_eq!(mirror.game.units[&id].levied_until, 103);

    state.units[0].levy.as_mut().unwrap().from = 1;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.units[&id].levied_from, None);
    assert_eq!(mirror.game.units[&id].levied_until, 0);

    state.units[0].levy.as_mut().unwrap().from = 42;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.units[&id].levied_from, Some(kandy));
    state.units[0].levy = None;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.units[&id].levied_from, None);
    assert_eq!(mirror.game.units[&id].levied_until, 0);
}

#[cfg(any())]
fn the_hosts_levy_answer_reaches_both_mirror_paths() {
    let mut state = state_from_json(
        r#"{"turn":120,"cities":[{"id":1,"name":"Bogota","x":1,"y":1,"pop":5}],
        "minors":[{"player":42,"civ":"CIVILIZATION_KANDY","envoys":11,"suzerain":0,
          "can_levy":true,"levy_cost":610,
          "units":[{"id":77,"kind":"UNIT_WARRIOR","x":4,"y":5,"hp":100}],
          "cities":[{"id":2,"name":"Kandy","x":5,"y":5,"pop":5}]}]}"#,
    )
    .unwrap();
    assert!(state.schema_gaps.is_empty(), "{:?}", state.schema_gaps);
    let plots = [(1, 1), (4, 5), (5, 5)]
        .into_iter()
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS"})).unwrap()
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: state.turn,
        width: 20,
        height: 20,
        chunk: 1,
        plots,
    }]);
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let kandy = mirror
        .game
        .players
        .iter()
        .find(|player| player.civ == "Kandy")
        .unwrap()
        .id;
    assert_eq!(mirror.game.levy_cost(0, kandy), Some(610.0));
    state.minors[0].can_levy = Some(false);
    state.minors[0].levy_cost = None;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(mirror.game.levy_cost(0, kandy), None);
    state.minors[0].can_levy = None;
    mirror.sync(&snapshot, &state, 0);
    assert!(mirror.game.host_levy_quotes.is_empty());
    assert!(mirror
        .game
        .levy_cost(0, kandy)
        .is_some_and(|cost| cost < 610.0));
}

/// The host shows a Suzerain its city-state, except one it first met at war
/// with it. The export has no such date; the centre in sight or not tells.
#[cfg(any())]
fn a_city_state_out_of_sight_under_our_suzerainty_shares_no_sight() {
    let state = state_from_json(
        r#"{"turn":102,"cities":[{"id":1,"name":"Bogota","x":1,"y":1,"pop":5}],
        "minors":[{"player":42,"civ":"CIVILIZATION_KANDY","envoys":11,"suzerain":0,
          "cities":[{"id":2,"name":"Kandy","x":12,"y":12,"pop":5}]}]}"#,
    )
    .unwrap();
    // (the centre is in sight, our own land is in sight) and what follows.
    for (centre, home, shares) in [
        (true, true, true),
        (false, true, false),
        (false, false, true),
    ] {
        let plots = [(1, 1, home), (12, 12, centre), (12, 13, centre)]
            .into_iter()
            .map(|(x, y, vis)| {
                serde_json::from_value(
                    serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS","o":if x == 1 { 0 } else { 42 },"vis":vis}),
                )
                .unwrap()
            })
            .collect();
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: state.turn,
            width: 20,
            height: 20,
            chunk: 1,
            plots,
        }]);
        let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        for pass in ["rebuild", "sync"] {
            let game = &mirror.game;
            let kandy = game.players.iter().find(|p| p.civ == "Kandy").unwrap().id;
            assert_eq!(game.suzerain_of(kandy), Some(0));
            let at = crate::hex::offset_to_axial(12, 12);
            assert_eq!(game.player_can_see(0, at), shares, "{pass} {centre} {home}");
            mirror.sync(&snapshot, &state, 0);
        }
    }
}
