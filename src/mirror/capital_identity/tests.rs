use super::*;
use crate::game::{Action, Game};

fn city(id: i64, name: &str, x: i32, original: bool, current: bool, founder: i64) -> StateCity {
    StateCity {
        id,
        name: name.into(),
        x,
        y: 8,
        pop: 8,
        loyalty: 100.0,
        loyalty_per_turn: 0.0,
        capital: current,
        original_capital: Some(original),
        original_owner: Some(founder),
        ..Default::default()
    }
}

fn fixture() -> (Snapshot, StateSnapshot) {
    let plots = (0..26)
        .flat_map(|x| {
            (0..18).map(move |y| {
                serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS","o":-1}))
                    .unwrap()
            })
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 120,
        width: 26,
        height: 18,
        chunk: 1,
        plots,
    }]);
    let state = StateSnapshot {
        turn: 120,
        seat: Seat {
            players: 3,
            local_player: 0,
            ..Default::default()
        },
        cities: vec![
            city(1, "Home", 3, true, true, 0),
            city(2, "London", 8, true, false, 1),
        ],
        rivals: vec![
            StateRival {
                player: 1,
                cities: vec![city(3, "Plymouth", 13, false, true, 1)],
                ..Default::default()
            },
            StateRival {
                player: 2,
                cities: vec![city(4, "Next", 21, true, true, 2)],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    (snapshot, state)
}

fn named(game: &Game, name: &str) -> u32 {
    game.cities
        .values()
        .find(|city| city.name == name)
        .unwrap()
        .id
}

#[cfg(any())]
fn captured_original_capital_counts_without_an_extra_palace_or_raze_option() {
    let (snapshot, mut state) = fixture();
    state.cities[1].captured_from = Some(1);
    let game = rebuild_from_state(&snapshot, &state, 3, 364000, 500, 0).game;
    let london = named(&game, "London");
    let plymouth = named(&game, "Plymouth");
    assert!(game.cities[&london].is_capital);
    assert_eq!(game.cities[&london].original_owner, 1);
    assert!(!game.city_has_palace(&game.cities[&london]));
    assert!(!game.cities[&plymouth].is_capital);
    assert!(game.city_has_palace(&game.cities[&plymouth]));
    assert_eq!(game.victory_races(0, 0).controlled_capitals, 2);
    let actions = game.legal_city_disposition_actions(0);
    assert!(actions.contains(&Action::KeepCity { city: london }));
    assert!(!actions.contains(&Action::RazeCity { city: london }));
}

#[cfg(any())]
fn rival_occupier_keeps_the_original_founder_and_sync_tracks_recapture() {
    let (snapshot, mut state) = fixture();
    let london = state.cities.pop().unwrap();
    state.rivals[1].cities.push(london);
    let mut mirror = LiveMirror::new(&snapshot, &state, 3, 364001, 500, 0);
    let id = named(&mirror.game, "London");
    assert_eq!(
        (
            mirror.game.cities[&id].owner,
            mirror.game.cities[&id].original_owner
        ),
        (2, 1)
    );
    assert!(mirror.game.cities[&id].is_capital);
    assert!(!mirror.game.city_has_palace(&mirror.game.cities[&id]));
    assert_eq!(mirror.game.victory_races(0, 0).controlled_capitals, 1);
    // Native Palace need not move back when the founder regains London.
    let london = state.rivals[1].cities.pop().unwrap();
    state.rivals[0].cities.push(london);
    mirror.sync(&snapshot, &state, 0);
    let id = named(&mirror.game, "London");
    assert_eq!(
        (
            mirror.game.cities[&id].owner,
            mirror.game.cities[&id].original_owner
        ),
        (1, 1)
    );
    assert!(mirror.game.cities[&id].is_capital);
    assert!(!mirror.game.city_has_palace(&mirror.game.cities[&id]));
    assert!(mirror
        .game
        .city_has_palace(&mirror.game.cities[&named(&mirror.game, "Plymouth")]));
}

/// The host's word that London is still occupied brings its garrison's Loyalty to the
/// board, and the peace that cedes the city ends it.
#[cfg(any())]
fn a_garrison_holds_a_city_the_host_calls_occupied() {
    let (snapshot, mut state) = fixture();
    state.units.push(
        serde_json::from_value(serde_json::json!({
            "id": 70, "kind": "UNIT_WARRIOR", "x": 8, "y": 8, "hp": 100, "moves": 2
        }))
        .unwrap(),
    );
    let mut mirror = LiveMirror::new(&snapshot, &state, 3, 364003, 500, 0);
    let read = |mirror: &LiveMirror| {
        let id = named(&mirror.game, "London");
        let city = &mirror.game.cities[&id];
        // What our rules make of it, not the host's own figure.
        let mut ours = mirror.game.clone();
        std::sync::Arc::make_mut(&mut ours.observed_city_loyalty_per_turn).clear();
        (city.occupied_from, ours.city_loyalty_per_turn(city))
    };
    let (nobody, plain) = read(&mirror);
    assert_eq!(nobody, None);
    state.cities[1].occupied_from = Some(1);
    mirror.sync(&snapshot, &state, 0);
    let (former, held) = read(&mirror);
    assert_eq!(former, Some(1));
    assert!((held - plain - 8.0).abs() < 1e-9, "{plain} {held}");
    // Our own city taken back is nobody's conquest.
    state.cities[1].occupied_from = Some(0);
    mirror.sync(&snapshot, &state, 0);
    assert_eq!(read(&mirror), (None, plain));
}

#[cfg(any())]
fn current_capital_alone_does_not_complete_domination() {
    let (snapshot, mut state) = fixture();
    let london = state.cities.pop().unwrap();
    let mut plymouth = state.rivals[0].cities.pop().unwrap();
    plymouth.capital = false;
    state.cities.push(plymouth);
    state.rivals[0].cities.push(london);
    let game = rebuild_from_state(&snapshot, &state, 3, 364002, 500, 0).game;
    assert_eq!(game.victory_races(0, 0).controlled_capitals, 1);
    assert!(!game.cities[&named(&game, "Plymouth")].is_capital);
}

/// "One more turn" after a Domination victory: the winner still holds every original
/// Capital, so the first unit lost on the board crowned it again and the rest of the
/// turn's orders were refused ("game over").
#[cfg(any())]
fn a_game_played_on_after_a_domination_victory_takes_every_order() {
    let (snapshot, mut state) = fixture();
    let london = state.cities.pop().unwrap();
    let home = state.cities.pop().unwrap();
    let next = state.rivals[1].cities.pop().unwrap();
    let plymouth = state.rivals[0].cities.pop().unwrap();
    state.rivals[0].cities = vec![home, london, next];
    state.rivals[1].cities = vec![city(5, "Last", 24, false, true, 2)];
    state.cities = vec![plymouth];
    state.units = [(7, 12), (8, 14)]
        .map(|(id, x)| StateUnit {
            id,
            kind: "UNIT_WARRIOR".into(),
            x,
            y: 8,
            hp: 100.0,
            moves: 2.0,
            ..Default::default()
        })
        .to_vec();
    let disband_both = |state: &StateSnapshot| {
        let mut game = rebuild_from_state(&snapshot, state, 3, 364020, 500, 0).game;
        let units = game.player_unit_ids(0);
        let taken: Vec<bool> = units
            .iter()
            .map(|unit| game.apply(0, &Action::DisbandUnit { unit: *unit }).is_ok())
            .collect();
        (taken, game.winner, game.turn_limit())
    };
    // The Capitals alone end a game that is still to be won.
    assert_eq!(
        disband_both(&state),
        (vec![true, false], Some(1), Some(500))
    );
    state.played_on = Some(true);
    assert_eq!(disband_both(&state), (vec![true, true], None, None));
}

#[cfg(any())]
fn nonzero_host_seat_maps_founders_and_unknown_founder_gets_no_foreign_credit() {
    let (snapshot, mut state) = fixture();
    state.seat.local_player = 2;
    state.cities[0].original_owner = Some(2);
    state.rivals[1].player = 0;
    state.rivals[1].cities[0].original_owner = Some(0);
    let game = rebuild_from_state(&snapshot, &state, 3, 364003, 500, 0).game;
    assert_eq!(game.cities[&named(&game, "Home")].original_owner, 0);
    assert_eq!(game.cities[&named(&game, "London")].original_owner, 2);
    assert_eq!(game.cities[&named(&game, "Next")].original_owner, 1);
    state.cities[1].original_owner = Some(999);
    let game = rebuild_from_state(&snapshot, &state, 3, 364003, 500, 0).game;
    assert!(game.cities[&named(&game, "London")].is_capital);
    let founder = game.cities[&named(&game, "London")].original_owner;
    assert!(
        game.players[founder].is_barbarian,
        "an unmapped founder is nobody's seat, not the holder's: {founder}"
    );
    assert_eq!(
        game.victory_races(0, 0).controlled_capitals,
        1,
        "an unmapped founder must not invent credit for a foreign capital"
    );
}

#[cfg(any())]
fn legacy_exports_and_saves_keep_their_fallback_and_do_not_retain_stale_palaces() {
    let (snapshot, mut state) = fixture();
    let mut mirror = LiveMirror::new(&snapshot, &state, 3, 364004, 500, 0);
    let decoded: Game =
        serde_json::from_str(&serde_json::to_string(&mirror.game).unwrap()).unwrap();
    assert!(!decoded.city_has_palace(&decoded.cities[&named(&decoded, "London")]));
    let mut legacy = serde_json::to_value(&decoded).unwrap();
    legacy
        .as_object_mut()
        .unwrap()
        .remove("observed_city_palaces");
    let decoded: Game = serde_json::from_value(legacy).unwrap();
    assert!(decoded.observed_city_palaces.is_empty());
    for city in state.cities.iter_mut().chain(
        state
            .rivals
            .iter_mut()
            .flat_map(|rival| rival.cities.iter_mut()),
    ) {
        city.original_capital = None;
    }
    mirror.sync(&snapshot, &state, 0);
    assert!(mirror.game.observed_city_palaces.is_empty());
    assert!(!mirror.game.cities[&named(&mirror.game, "London")].is_capital);
    assert!(mirror.game.cities[&named(&mirror.game, "Plymouth")].is_capital);
}

#[cfg(any())]
fn a_hypothetical_liberation_leaves_the_palace_where_it_had_moved() {
    let (snapshot, mut state) = fixture();
    state.cities[1].captured_from = Some(2);
    let mut game = rebuild_from_state(&snapshot, &state, 3, 364005, 500, 0).game;
    let london = named(&game, "London");
    game.apply(0, &Action::LiberateCity { city: london })
        .unwrap();
    assert_eq!(game.cities[&london].owner, 1);
    assert!(!game.city_has_palace(&game.cities[&london]));
    assert!(game.city_has_palace(&game.cities[&named(&game, "Plymouth")]));
    assert_eq!(
        game.observed_city_palaces.get(&named(&game, "Next")),
        Some(&true)
    );
}

#[cfg(any())]
fn palace_yields_and_loyalty_pressure_match_the_legacy_current_capital_board() {
    let (snapshot, mut state) = fixture();
    let mut modern = rebuild_from_state(&snapshot, &state, 3, 364007, 500, 0).game;
    for city in state.cities.iter_mut().chain(
        state
            .rivals
            .iter_mut()
            .flat_map(|rival| rival.cities.iter_mut()),
    ) {
        city.original_capital = None;
    }
    let mut legacy = rebuild_from_state(&snapshot, &state, 3, 364007, 500, 0).game;
    // Test the model itself rather than equality forced by host corrections.
    for game in [&mut modern, &mut legacy] {
        Arc::make_mut(&mut game.observed_city_loyalty_per_turn).clear();
        Arc::make_mut(&mut game.observed_city_yield_adjustments).clear();
        Arc::make_mut(&mut game.observed_yield_adjustments).clear();
    }
    for name in ["Home", "London", "Plymouth", "Next"] {
        let m = named(&modern, name);
        let l = named(&legacy, name);
        assert_eq!(
            modern.city_yields(m),
            legacy.city_yields(l),
            "{name} yields"
        );
        assert_eq!(
            modern.city_loyalty_per_turn(&modern.cities[&m]),
            legacy.city_loyalty_per_turn(&legacy.cities[&l]),
            "{name} loyalty pressure"
        );
    }
}

/// Live King civvis-20261004T160213Z (game 65): Germany held Fez, a dead
/// city-state's original capital, and the board credited Fez to Germany as
/// its own original capital, so "does Germany still hold its capital" turned
/// on which city a churning id order listed first.
#[cfg(any())]
fn a_dead_city_states_capital_is_never_its_holders_original_capital() {
    let (snapshot, mut state) = fixture();
    // We hold London, rival 1's original capital; rival 1 holds "Fez", an
    // original capital whose founder (host 7) is on no seat.
    state.rivals[0]
        .cities
        .push(city(5, "Fez", 17, true, false, 7));
    for seed in [364010_u64, 364011, 364012, 364013] {
        let game = rebuild_from_state(&snapshot, &state, 3, seed, 500, 0).game;
        let fez = &game.cities[&named(&game, "Fez")];
        assert!(fez.is_capital, "Fez stays an original capital: no Raze");
        assert_ne!(fez.original_owner, 1, "never rival 1's own capital");
        assert!(game.players[fez.original_owner].is_barbarian);
        let london = &game.cities[&named(&game, "London")];
        assert_eq!((london.original_owner, london.owner), (1, 0));
        assert!(
            !game
                .cities
                .values()
                .any(|c| c.is_capital && c.original_owner == 1 && c.owner == 1),
            "rival 1 holds no original capital of its own"
        );
    }
}

/// `unseen-capital-is-unseen`: rival 1's original capital is not in the
/// export, only Plymouth. The rebuild plants Plymouth through
/// `found_city_for`, which crowns a player's first city; the host's flag
/// corrects the board, but the seat's memory was taken before it and keeps
/// the crown. Live Emperor 10-08: `find-the-capital` read every such rival's
/// capital as seen, and the planning board drew the fogged crowned city as
/// that rival's capital.
fn unseen_capital_fixture() -> (Snapshot, StateSnapshot) {
    let (snapshot, mut state) = fixture();
    state.cities.truncate(1);
    state.rivals[0].cities = vec![city(3, "Plymouth", 13, false, false, 1)];
    (snapshot, state)
}

#[cfg(any())]
fn the_rebuilt_memory_keeps_the_plantings_crown_until_refreshed() {
    let (snapshot, state) = unseen_capital_fixture();
    let mut game = rebuild_from_state(&snapshot, &state, 3, 364000, 500, 0).game;
    let plymouth = named(&game, "Plymouth");
    assert!(
        !game.cities[&plymouth].is_capital,
        "the host's flag on the board"
    );
    assert!(
        game.players[0].remembered_cities[&plymouth].is_capital,
        "the planting's crown in the seat's memory"
    );
    refresh_city_memory(&mut game);
    assert!(!game.players[0].remembered_cities[&plymouth].is_capital);
    // The host's own original capital stays one.
    let next = named(&game, "Next");
    assert!(game.players[0].remembered_cities[&next].is_capital);
}

#[cfg(any())]
fn a_refreshed_memory_lets_find_the_capital_price_the_passage() {
    let (snapshot, state) = unseen_capital_fixture();
    let mut game = rebuild_from_state(&snapshot, &state, 3, 364000, 500, 0).game;
    let mut ai = crate::ai::AdvancedAi::targeting(crate::ai::VictoryTarget::Domination);
    ai.enable_find_the_capital();
    assert!(!game.is_at_war(0, 1));
    assert_eq!(
        ai.find_the_capital_passage_gold(&game, 0, 1),
        None,
        "the crown hides it"
    );
    refresh_city_memory(&mut game);
    assert_eq!(
        ai.find_the_capital_passage_gold(&game, 0, 1),
        Some(150.0),
        "FIND_CAPITAL_PASSAGE_GOLD"
    );
    // Rival 2's capital is in the export: no passage for it.
    assert_eq!(ai.find_the_capital_passage_gold(&game, 0, 2), None);
}
