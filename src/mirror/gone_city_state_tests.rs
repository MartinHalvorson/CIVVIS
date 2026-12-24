use super::*;

/// A seat with three configured city-states, one of them met and alive, and
/// `gone` met city-states since destroyed.
fn fixture(gone: usize) -> (Snapshot, StateSnapshot) {
    let mut state = state_from_json(&format!(
        r#"{{"turn":160,"city_states_gone":{gone},
        "cities":[{{"id":1,"name":"Bogota","x":1,"y":1,"pop":5,"capital":true}}],
        "minors":[{{"player":42,"civ":"CIVILIZATION_ANTANANARIVO","at_war":false,
          "envoys":1,"most_envoys":1,"suzerain":-1,
          "cities":[{{"id":2,"name":"Antananarivo","x":5,"y":5,"pop":5,"capital":true}}]}}]}}"#
    ))
    .unwrap();
    assert!(state.schema_gaps.is_empty(), "{:?}", state.schema_gaps);
    state.seat.city_states = 3;
    let plots = [(1, 1), (5, 5)]
        .into_iter()
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({
                "x":x,"y":y,"t":"TERRAIN_GRASS"
            }))
            .unwrap()
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: state.turn,
        // Room for three generated city-state seats.
        width: 24,
        height: 24,
        chunk: 1,
        plots,
    }]);
    (snapshot, state)
}

/// City-state seats on the board: (alive and unmet, dead, alive and met).
fn city_state_seats(game: &crate::game::Game) -> (usize, usize, usize) {
    game.players
        .iter()
        .filter(|player| player.is_minor && !player.is_barbarian && !player.is_free_city)
        .fold((0, 0, 0), |(unmet, dead, met), player| {
            if !player.alive {
                (unmet, dead + 1, met)
            } else if game.has_met(0, player.id) {
                (unmet, dead, met + 1)
            } else {
                (unmet + 1, dead, met)
            }
        })
}

#[cfg(any())]
fn an_older_mod_keeps_every_unexported_city_state_seat_alive_and_unmet() {
    let (snapshot, state) = fixture(0);
    assert_eq!(state.city_states_gone, 0);
    let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(city_state_seats(&mirror.game), (2, 0, 1));
}

#[cfg(any())]
fn a_destroyed_city_state_we_met_retires_one_open_seat() {
    let (snapshot, state) = fixture(1);
    let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(
        city_state_seats(&mirror.game),
        (1, 1, 1),
        "one met city-state is gone: one seat retires, one stays unmet, the met one stays"
    );
    let met = mirror
        .game
        .players
        .iter()
        .find(|player| player.civ == "Antananarivo")
        .expect("the exported city-state keeps its seat");
    assert!(met.alive && mirror.game.has_met(0, met.id));
}

#[cfg(any())]
fn every_gone_city_state_closes_the_unmet_seats_and_never_the_met_one() {
    let (snapshot, state) = fixture(2);
    let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(city_state_seats(&mirror.game), (0, 2, 1));
    // A count beyond the open seats retires only the open seats.
    let (snapshot, state) = fixture(5);
    let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(city_state_seats(&mirror.game), (0, 2, 1));
}

#[cfg(any())]
fn a_same_turn_sync_follows_the_count_both_ways() {
    let (snapshot, mut state) = fixture(0);
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    assert_eq!(city_state_seats(&mirror.game), (2, 0, 1));
    state.city_states_gone = 1;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(city_state_seats(&mirror.game), (1, 1, 1));
    state.city_states_gone = 0;
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(
        city_state_seats(&mirror.game),
        (2, 0, 1),
        "a seat the count no longer covers is alive again"
    );
}
