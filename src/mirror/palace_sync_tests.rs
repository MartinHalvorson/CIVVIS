use super::*;

#[cfg(any())]
fn founding_and_refreshing_keep_one_palace_in_the_policy_forecast() {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 20,
        height: 20,
        chunk: 1,
        plots: vec![serde_json::from_value(serde_json::json!({
            "x": 5, "y": 5, "t": "TERRAIN_GRASS", "o": 0
        }))
        .unwrap()],
    }]);
    let mut state = StateSnapshot {
        turn: 1,
        ..Default::default()
    };
    let mut live = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let reported = crate::rules::Yields {
        food: 4.0,
        production: 5.0,
        gold: 5.0,
        science: 2.5,
        culture: 2.25,
        faith: 0.0,
    };
    state.cities.push(StateCity {
        id: 1,
        name: "Home".into(),
        x: 5,
        y: 5,
        pop: 1,
        loyalty: 100.0,
        capital: true,
        original_capital: Some(true),
        buildings: vec!["BUILDING_PALACE".into()],
        yields: Some(reported),
        ..Default::default()
    });
    // The host reports its new capital on the first replan, then again
    // on the next turn. A real building completed later must still arrive.
    for (turn, frame) in [(1, 1), (2, 0), (3, 0)] {
        state.turn = turn;
        state.frame = frame;
        if turn == 3 {
            state.cities[0].buildings.push("BUILDING_MONUMENT".into());
        }
        live.sync(&snapshot, &state, 0);
        let fresh = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        let read = |game: &crate::game::Game| {
            let cid = game.player_city_ids(0)[0];
            let city = &game.cities[&cid];
            assert_eq!(game.city_yields(cid), reported);
            assert!(game.city_has_palace(city));
            assert_eq!(
                city.buildings.contains(&crate::name!("monument")),
                turn == 3
            );
            let forecast = game.empire_reading(0);
            assert!(forecast.science > 0.0 && forecast.production > 0.0);
            (
                forecast.production,
                forecast.gold,
                forecast.science,
                forecast.culture,
            )
        };
        assert_eq!(read(&live.game), read(&fresh.game));
        let cid = live.game.player_city_ids(0)[0];
        assert!(!live.game.cities[&cid]
            .buildings
            .contains(&crate::name!("palace")));
    }
}
