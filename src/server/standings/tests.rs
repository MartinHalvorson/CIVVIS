use super::*;
use std::fs;

fn read(events: &[Value], name: &str) -> (Standings, StateSnapshot) {
    let path = std::env::temp_dir().join(format!("standings-{}-{name}.jsonl", std::process::id()));
    let text = events
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&path, text).unwrap();
    let state = crate::mirror::state_from_events(&path, None).unwrap();
    let table = Standings::from_events(&path, &state, 3);
    fs::remove_file(path).unwrap();
    (table, state)
}

#[cfg(any())]
fn full_standings_follow_host_ids_and_leave_the_decision_board_alone() {
    let (table, state) = read(
        &[
            json!({"kind":"seat","civ":"CIVILIZATION_ROME", "players":3, "local_player":2}),
            json!({"kind":"mirror_standings", "turn":30, "frame":1, "local_player":2, "rows":[
                {"player":2,"alive":true,"production":0,"food":0,"cities":0},
                {"player":1,"alive":true,"production":161.688,"food":262,"cities":10,
                 "population":85,"military":190,"unit_count":35,"military_unit_count":16,"civvis_opening":"holy",
                 "avg_food_surplus":9.2,"gold_yield":97,"gold_per_turn":-13,"p10_amenity_surplus":-1.1},
                {"player":0,"alive":true,"civ":"CIVILIZATION_EGYPT","science":75,"production":84}
            ]}),
            json!({"kind":"agent_error","turn":30}),
            json!({"kind":"state","turn":30,"frame":1,"rivals":[
                {"player":1,"public_stats":{"city_count":10},"cities":[{"x":5,"y":1,"id":4,"pop":6}]}
            ]}),
            json!({"kind":"turn","turn":30,"local_player":2,"major_production":{"1":157}}),
        ],
        "rotated",
    );
    assert_eq!(state.rivals.len(), 1);
    assert_eq!(state.rivals[0].cities.len(), 1);
    assert!(state.rivals[0].public_stats.production.is_none());
    assert!(state.rivals[0].public_stats.unit_count.is_none());
    assert_eq!(table.rows[&2]["civvis_opening"], "holy");
    assert!(table.rows[&1]["civvis_opening"].is_null());
    let mut us = json!({"id":0});
    table.apply(30, &mut us);
    assert_eq!(us["yields"]["production"], 0.0);
    let mut rival = json!({"id":2,"yields":{"production":25}});
    table.apply(30, &mut rival);
    assert!(rival["civvis_opening"].is_null());
    assert_eq!(rival["yields"]["production"], 161.7);
    assert_eq!(rival["cities"], 10);
    assert_eq!(rival["unit_count"], 35);
    assert_eq!(rival["yields"]["gold"], 97.0);
    assert_eq!(rival["gold_per_turn"], -13.0);
    assert_eq!(rival["avg_food_surplus"], 9.2);
    assert_eq!(rival["p10_amenity_surplus"], -1.1);
    let mut unmet = json!({"id":1,"met":false});
    table.apply(30, &mut unmet);
    assert_eq!(unmet["met"], false);
    assert_eq!(unmet["civ"], "Egypt");
    assert_eq!(unmet["yields"]["science"], 75.0);
    assert_eq!(unmet["mirror_standing"], true);
}

#[cfg(any())]
fn old_recordings_prefer_exact_totals_then_same_turn_production_or_a_gap() {
    let (table, _) = read(
        &[
            json!({"kind":"seat","civ":"CIVILIZATION_ROME","players":3,"local_player":0}),
            json!({"kind":"turn","turn":29,"local_player":0,"major_production":{"2":999}}),
            json!({"kind":"turn","turn":30,"local_player":0,"major_production":{"1":150}}),
            json!({"kind":"mirror_standings","turn":30,"frame":0,"local_player":0,
               "rows":[{"player":2,"production":99}]}),
            json!({"kind":"state","turn":30,"frame":1,"rivals":[
                {"player":1,"public_stats":{"city_count":10}},
                {"player":2,"public_stats":{"city_count":2}}
            ]}),
        ],
        "legacy",
    );
    let mut rival = json!({"id":1,"yields":{"production":25,"food":10}});
    table.apply(30, &mut rival);
    assert_eq!(rival["yields"]["production"], 150.0);
    assert!(rival["yields"]["food"].is_null());
    assert!(rival["avg_food_surplus"].is_null());
    let mut other = json!({"id":2,"yields":{"production":25}});
    table.apply(30, &mut other);
    assert!(other["yields"]["production"].is_null());
    let (table, _) = read(
        &[
            json!({"kind":"seat","civ":"CIVILIZATION_ROME","players":3,"local_player":0}),
            json!({"kind":"turn","turn":30,"local_player":0,"major_production":{"1":150}}),
            json!({"kind":"state","turn":30,"rivals":[
                {"player":1,"public_stats":{"city_count":10,"production":161.688,"food":262,"population":85}}
            ]}),
        ],
        "exact",
    );
    table.apply(30, &mut rival);
    assert_eq!(rival["yields"]["production"], 161.7);
    assert_eq!(rival["avg_food_surplus"], 9.2);
}
