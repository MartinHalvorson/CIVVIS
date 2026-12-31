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

#[test]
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

#[test]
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

/// The figures come off the state the way the fit took them off the recordings, and a
/// rival has a reading once it is met.
#[test]
fn game_elo_reads_the_hosts_figures_by_model_seat() {
    let ours = json!({"city_count":7,"production":88});
    let theirs = json!({"city_count":8});
    let (table, state) = read(
        &[
            json!({"kind":"seat","civ":"CIVILIZATION_ROME","players":3,"local_player":2}),
            json!({"kind":"state","turn":100,"score":289,"military":450,"science":53,"culture":37,
                "gold_per_turn":35,"dvp":6,"techs":["TECH_POTTERY","TECH_MINING"],"public_stats":ours,
                "foreign_tourists":5,"culture_tourists_required":50,
                "science_projects":["PROJECT_LAUNCH_EARTH_SATELLITE"],
                "rivals":[{"player":1,"score":610,"military":570,"techs":39,"gold_per_turn":97,
                    "science":136,"culture":153,"dvp":3,"public_stats":theirs,
                    "science_victory_points":19,"science_victory_points_needed":25,
                    "science_victory_points_per_turn":4}]}),
        ],
        "figures",
    );
    assert_eq!(table.figures.keys().copied().collect::<Vec<_>>(), [0, 2]);
    let us = table.figures[&0];
    assert_eq!((us.score, us.cities, us.techs), (289.0, 7.0, 2.0));
    assert_eq!(
        (us.production, us.tourists, us.space),
        (Some(88.0), 0.1, 0.25)
    );
    assert_eq!(table.figures[&2].techs, 39.0);
    // Six light years at four a turn, and no expedition of ours.
    assert_eq!((us.arrives, table.figures[&2].arrives), (None, Some(2.0)));

    let mut game = Game::new_with(crate::game::GameOptions::new(3, 32, 22, 7, 250, 0));
    game.turn = state.turn;
    game.difficulty = "deity".to_string();
    game.human_seats.insert(0);
    let forecast = table.forecast(&game, None).unwrap();
    let ours = forecast[&0].reading.unwrap();
    assert!(!ours.rated && ours.if_lost < ours.elo && ours.elo < ours.if_won);
    assert_eq!(forecast[&2].reading.unwrap().own, 1944.0);
    assert!(forecast[&2].now > 0.8, "its expedition is all but there");
    assert!(forecast[&1].reading.is_none(), "nobody has met it");
    // The odds at the start wait for no contact and no turn.
    let start = table.start(&game, None).unwrap();
    assert!(start[&0] < start[&1] && start[&1] == start[&2], "{start:?}");
    // Our agent plays every rival under our own Workshop item and the seats a worker of
    // ours was launched for, and nobody else's.
    let fixed = table.start(&game, Some(AI_FIX)).unwrap();
    assert!(fixed[&0] < start[&0] && fixed[&1] == fixed[&2], "{fixed:?}");
    assert_eq!(table.start(&game, Some("RHAI v5.222 Beta")).unwrap(), start);
    assert!(table.forecast(&game, Some(AI_FIX)).unwrap()[&0].now < forecast[&0].now);
    let mut hotseat = table.clone();
    hotseat.rows.insert(2, json!({"hotseat_lane": "science"}));
    let seated = hotseat.start(&game, None).unwrap();
    assert!(
        seated[&2] > seated[&1] && seated[&0] < start[&0],
        "{seated:?}"
    );
    // Another turn's board, or another era's, is not this one.
    game.turn += 1;
    assert!(table.forecast(&game, None).is_none());
    assert_eq!(table.start(&game, None).unwrap(), start);
    game.start_era = 1;
    assert!(
        table.start(&game, None).is_none(),
        "nothing was measured there"
    );
}
