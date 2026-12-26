use super::super::*;

fn frame() -> (Snapshot, StateSnapshot) {
    let plots = (0..8)
        .flat_map(|x| (0..8).map(move |y| (x, y)))
        .map(|(x, y)| {
            serde_json::from_value::<Plot>(
                serde_json::json!({"x": x, "y": y, "t": "TERRAIN_GRASS"}),
            )
            .expect("a plot parses")
        })
        .collect();
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 8,
        width: 8,
        height: 8,
        chunk: 1,
        plots,
    }]);
    let state = state_from_json(
        &serde_json::json!({
            "kind": "state", "turn": 8, "gold": 10, "faith": 0,
            "science": 9.0, "culture": 9.0, "faith_per_turn": 9.0, "units": [], "rivals": [],
            "trade_capacity": 9,
            "cities": [{
                "id": 7, "name": "Rome", "x": 3, "y": 3, "pop": 3, "loyalty": 100.0,
                "housing": 40, "amenities": 30, "amenities_needed": 2,
                "amenities_luxuries": 4, "amenities_war_weariness": 3,
                "amenities_bankruptcy": 2,
                "defense": 90, "growth_threshold": 24.0,
                "yields": {"food": 4.0, "production": 5.0, "gold": 6.0,
                           "science": 2.0, "culture": 2.0, "faith": 1.0},
                "buildable": [
                    {"t": "UNIT_WARRIOR", "c": 77, "n": 9},
                    {"t": "UNIT_BUILDER", "c": 78, "n": 9},
                    {"t": "BUILDING_MONUMENT", "c": 79, "n": 9}
                ]
            }],
        })
        .to_string(),
    )
    .expect("the frame parses");
    (snapshot, state)
}

/// Each of these is a figure the live board copies from the game. Read back
/// from that board it would always agree.
#[cfg(any())]
fn a_number_is_ours_and_not_the_one_the_game_reported() {
    let (snapshot, state) = frame();
    let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let rows = board_numbers(&state, &mirror);
    let row = |name: &str, key: &str| {
        rows.iter()
            .find(|row| row.name == name && row.key == key)
            .unwrap_or_else(|| panic!("no {name} for {key} in {rows:#?}"))
    };
    for (name, key, live) in [
        ("board_housing", "Rome", 40.0),
        ("board_amenities", "Rome", 30.0),
        ("board_amenities_without_luxuries", "Rome", 28.0),
        ("board_city_strength", "Rome", 90.0),
        ("board_trade_capacity", "seat", 9.0),
        ("board_empire_science", "seat", 9.0),
        ("board_empire_culture", "seat", 9.0),
        ("board_empire_faith", "seat", 9.0),
        ("board_item_cost", "unit:warrior", 77.0),
        ("board_item_cost", "building:monument", 79.0),
    ] {
        let row = row(name, key);
        assert_eq!(row.live, live, "{name} {key}");
        assert!(row.ours < live - 1.0, "{name} {key}: {}", row.ours);
    }
    let needed = row("board_amenities_needed", "Rome");
    assert_eq!((needed.live, needed.ours), (2.0, 2.0));
    assert!(
        !rows.iter().any(|row| row.key == "unit:builder"),
        "the board cannot know how many Builders came before"
    );

    let cid = mirror.cid_of[&7];
    let told = &mirror.game;
    assert_eq!(told.city_housing(&told.cities[&cid]), 40.0);
    assert_eq!(told.city_banner_strength(cid), 90.0);
    assert_eq!(told.war_weariness_amenity_loss(0), 3);
    assert_eq!(told.players[0].bankruptcy_amenity_penalty, 2);
    assert_eq!(told.city_amenities(&told.cities[&cid]) - 2, 30);
}

/// Silk by a deal: the row compares the copies on our own land, and the
/// Amenities are worked out with the ones the game says we hold.
#[cfg(any())]
fn luxury_copies_are_compared_without_the_games_own_count() {
    let (snapshot, mut state) = frame();
    state.luxury_counts = Some([("RESOURCE_SILK".to_string(), 1.0)].into());
    let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let rows = board_numbers(&state, &mirror);
    let row = |name: &str| rows.iter().find(|row| row.name == name).unwrap();
    let silk = row("board_luxury_copies");
    assert_eq!(
        (silk.key.as_str(), silk.live, silk.ours),
        ("silk", 1.0, 0.0)
    );
    state.luxury_counts = Some(Default::default());
    let without = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let without = board_numbers(&state, &without);
    let without = without.iter().find(|row| row.name == "board_amenities");
    assert_eq!(row("board_amenities").ours, without.unwrap().ours + 1.0);
}

#[cfg(any())]
fn every_row_is_described_for_the_report() {
    let (snapshot, state) = frame();
    let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    for row in board_numbers(&state, &mirror) {
        assert!(
            BOARD_NUMBERS.iter().any(|(name, _, _)| *name == row.name),
            "{} has no row in BOARD_NUMBERS",
            row.name
        );
    }
}
