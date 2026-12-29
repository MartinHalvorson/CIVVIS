use super::super::*;
use super::{names, places, through};
use std::path::Path;

/// A run nothing came before.
const RUN: &str = "runs/civvis-t12-20261222T123730Z/events.jsonl";

const EINSTEIN: &str = "albert_einstein";

fn activation(turn: u32, action: &str, individual: &str) -> String {
    format!(
        r#"{{"kind":"gp","turn":{turn},"unit":3735576,"action":"{action}","individual":"GREAT_PERSON_INDIVIDUAL_{individual}"}}"#
    )
}

#[cfg(any())]
fn an_activation_is_read_once_and_only_from_before_the_frame() {
    let state = r#"{"kind":"state","turn":110}"#;
    let raw = [
        activation(108, "moving", "ISAAC_NEWTON"),
        activation(109, "activated_by_civvis", "ALBERT_EINSTEIN"),
        activation(109, "activated", "ALBERT_EINSTEIN"),
        r#"{"kind":"gp","turn":109,"action":"activated"}"#.to_string(),
        r#"{"kind":"note","gp":1,"action":"activated","individual":"GREAT_PERSON_INDIVIDUAL_HYPATIA"}"#
            .to_string(),
        state.to_string(),
        activation(110, "activated", "CHARLES_DARWIN"),
    ]
    .join("\n");
    let used = |end| names(&through(Path::new(RUN), &raw, end).used);
    let then = used(raw.find(state).unwrap());
    assert_eq!(then.into_iter().collect::<Vec<_>>(), [EINSTEIN]);
    assert_eq!(used(raw.len()).len(), 2);
}

/// `live_divergence` reads a log row by row and must put the same people on
/// each turn's board as the planner, which searches the log from that turn.
#[cfg(any())]
fn a_log_read_row_by_row_names_the_same_people() {
    let rows = [
        r#"{"kind":"state","turn":134}"#.to_string(),
        r#"{"kind":"gp","turn":135,"action":"activated","individual":"GREAT_PERSON_INDIVIDUAL_NIKOLA_TESLA","x":34,"y":13}"#
            .to_string(),
        r#"{"kind":"state","turn":136}"#.to_string(),
        activation(150, "activated", "ALBERT_EINSTEIN"),
        r#"{"kind":"state","turn":151}"#.to_string(),
    ];
    let raw = rows.join("\n");
    let mut reader = UsedGreatPeople::before(Path::new(RUN), &raw);
    let mut people = Vec::new();
    for (row, line) in rows.iter().enumerate() {
        reader.observe(line);
        if !line.contains("state") {
            continue;
        }
        let mut by_row = state_from_json(&rows[row]).unwrap();
        let mut by_search = by_row.clone();
        reader.record_on(&mut by_row);
        through(Path::new(RUN), &raw, raw.find(&rows[row]).unwrap()).record_on(&mut by_search);
        assert_eq!(by_row.great_people_used, by_search.great_people_used);
        assert_eq!(by_row.great_people_used_at, by_search.great_people_used_at);
        people.push(by_row.great_people_used.len());
    }
    assert_eq!(people, [0, 1, 2]);
}

/// A Campus with all three buildings at (1, 1), and who has been used.
fn state(turn: u32, used: &[&str]) -> StateSnapshot {
    let mut state = state_from_json(&format!(
        r#"{{"turn":{turn},"cities":[{{"id":65536,"name":"Kerma","x":1,"y":1,"pop":2,
        "districts":[{{"type":"DISTRICT_CITY_CENTER","x":1,"y":1,"complete":true}},
          {{"type":"DISTRICT_CAMPUS","x":2,"y":1,"complete":true}}],
        "buildings":["BUILDING_LIBRARY","BUILDING_UNIVERSITY","BUILDING_RESEARCH_LAB"]}}]}}"#
    ))
    .unwrap();
    state.great_people_used = used.iter().map(|name| name.to_string()).collect();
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
fn a_used_scientist_pays_every_turn_on_rebuild_and_on_sync() {
    let science = |mirror: &LiveMirror| {
        let id = mirror
            .game
            .city_at(crate::hex::offset_to_axial(1, 1))
            .unwrap();
        mirror.game.city_yields(id).science
    };
    let nobody = LiveMirror::new(&ground(110), &state(110, &[]), 2, 0, 250, 0);
    let mut mirror = LiveMirror::new(&ground(110), &state(110, &[EINSTEIN]), 2, 0, 250, 0);
    assert_eq!(science(&mirror) - science(&nobody), 4.0, "Einstein's Labs");

    // Told again each turn, he is still one man; Newton joins him.
    mirror.sync(&ground(111), &state(111, &[EINSTEIN]), 0);
    assert_eq!(science(&mirror) - science(&nobody), 4.0);
    mirror.sync(&ground(112), &state(112, &[EINSTEIN, "isaac_newton"]), 0);
    assert_eq!(science(&mirror) - science(&nobody), 6.0);

    // Someone our data does not have, and someone with no lasting bonus.
    mirror.sync(&ground(113), &state(113, &["james_watt", "euclid"]), 0);
    assert_eq!(science(&mirror), science(&nobody));
}

#[cfg(any())]
fn the_space_race_people_we_used_speed_up_a_rebuilt_boards_projects() {
    let rate = |used: &[&str]| {
        let mirror = LiveMirror::new(&ground(210), &state(210, used), 2, 0, 250, 0);
        let city = mirror
            .game
            .city_at(crate::hex::offset_to_axial(1, 1))
            .unwrap();
        let project = crate::game::Item::Project {
            project: crate::name!("launch_mars_colony"),
        };
        mirror.game.item_prod_mult(0, city, Some(&project))
    };
    let gained = rate(&["wernher_von_braun", "robert_goddard"]) - rate(&[]);
    assert!((gained - 1.2).abs() < 1e-9, "+100% and +20%, got {gained}");
}

/// The host says how many routes we may have. Asked without that, as the replay
/// does, the board counts the people who gave one.
#[cfg(any())]
fn people_who_gave_a_trade_route_are_counted_and_only_once() {
    let routes = |mirror: &LiveMirror| {
        let mut game = mirror.game.clone();
        let player = &mut game.players[0];
        player.civics.insert(crate::name!("foreign_trade"));
        game.trade_capacity(0)
    };
    let used = ["zhang_qian", "marco_polo", "hypatia"];
    let nobody = LiveMirror::new(&ground(100), &state(100, &[]), 2, 0, 250, 0);
    let mut mirror = LiveMirror::new(&ground(100), &state(100, &used), 2, 0, 250, 0);
    assert_eq!(routes(&mirror) - routes(&nobody), 2);
    mirror.sync(&ground(101), &state(101, &used), 0);
    assert_eq!(routes(&mirror) - routes(&nobody), 2);
}

/// The host does not say how many people we have recruited.
#[cfg(any())]
fn the_board_knows_everybody_we_have_recruited() {
    let row = on_the_map(100, &[("EUCLID", 1), ("NOBODY_WE_KNOW", 1)]);
    let mut now = state_from_json(&row).unwrap();
    now.great_people_used = ["hypatia", "euclid"].map(String::from).into();
    let mirror = LiveMirror::new(&ground(100), &now, 2, 0, 250, 0);
    assert_eq!(mirror.game.players[0].great_people, ["euclid", "hypatia"]);
}

#[cfg(any())]
fn a_charge_is_counted_once_for_each_place_and_turn() {
    let row = |turn: u32, action: &str, who: &str, x: i32, y: i32| {
        format!(
            r#"{{"kind":"gp","turn":{turn},"action":"{action}","individual":"GREAT_PERSON_INDIVIDUAL_{who}","x":{x},"y":{y}}}"#
        )
    };
    let raw = [
        row(146, "activated_by_civvis", "NIKOLA_TESLA", 18, 30),
        row(146, "activated", "NIKOLA_TESLA", 18, 30),
        row(150, "moving", "JOHN_A_ROEBLING", 20, 25),
        row(151, "activated", "JOHN_A_ROEBLING", 19, 29),
        row(152, "activated", "JOHN_A_ROEBLING", 19, 29),
    ]
    .join("\n");
    let at = crate::hex::offset_to_axial;
    assert_eq!(
        places(&through(Path::new(RUN), &raw, raw.len()).used),
        [
            ("nikola_tesla".to_string(), at(18, 30)),
            ("john_a_roebling".to_string(), at(19, 29)),
            ("john_a_roebling".to_string(), at(19, 29)),
        ]
    );
}

/// A state row with one city and these people, `(name, charges)`, on the map.
fn on_the_map(turn: u32, people: &[(&str, i64)]) -> String {
    let units: Vec<String> = people
        .iter()
        .map(|(who, charges)| {
            format!(
                r#"{{"id":1,"kind":"UNIT_GREAT_ENGINEER","x":1,"y":1,"great_person":{{"individual":"GREAT_PERSON_INDIVIDUAL_{who}","charges":{charges}}}}}"#
            )
        })
        .collect();
    format!(
        r#"{{"kind":"state","turn":{turn},"cities":[{{"id":65536,"name":"Kerma","x":1,"y":1,"original_owner":0}}],"units":[{}]}}"#,
        units.join(",")
    )
}

/// Both readers on every state row of `rows`: who is used by then, and where.
fn used_at_each_state(rows: &[String]) -> Vec<Vec<(String, crate::Pos)>> {
    let raw = rows.join("\n");
    let mut reader = UsedGreatPeople::before(Path::new(RUN), &raw);
    let mut start = 0;
    let mut found = Vec::new();
    for line in rows {
        reader.observe(line);
        if line.contains("state") {
            let mut by_row = state_from_json(line).unwrap();
            let mut by_search = by_row.clone();
            reader.record_on(&mut by_row);
            through(Path::new(RUN), &raw, start).record_on(&mut by_search);
            assert_eq!(by_row.great_people_used, by_search.great_people_used);
            assert_eq!(by_row.great_people_used_at, by_search.great_people_used_at);
            let placed = by_row.great_people_used_at.iter().map(|(who, _)| who);
            assert_eq!(by_row.great_people_used, placed.cloned().collect());
            found.push(by_row.great_people_used_at);
        }
        start += line.len() + 1;
    }
    found
}

/// An order for `who` at (`x`, `y`).
fn row(turn: u32, who: &str, x: i32, y: i32) -> String {
    format!(
        r#"{{"kind":"gp","turn":{turn},"action":"activated","individual":"GREAT_PERSON_INDIVIDUAL_{who}","x":{x},"y":{y}}}"#
    )
}

/// Suleiman's Jane Drew: ordered at (31, 15) on turn 164 and, still there,
/// again in Ankara, at (30, 11). Ankara alone had her 4 Housing.
#[cfg(any())]
fn of_two_orders_on_one_turn_the_last_one_counts() {
    let at = crate::hex::offset_to_axial;
    let drew = |x: i32, y: i32| ("jane_drew".to_string(), at(x, y));
    let rows = [
        on_the_map(164, &[("JANE_DREW", 1)]),
        row(164, "JANE_DREW", 31, 15),
        row(164, "JANE_DREW", 31, 15),
        row(164, "JANE_DREW", 30, 11),
        row(164, "JANE_DREW", 30, 11),
        on_the_map(165, &[]),
        on_the_map(166, &[]),
    ];
    let used = [drew(30, 11)];
    let none: &[(String, crate::Pos)] = &[];
    assert_eq!(used_at_each_state(&rows), [none, &used, &used]);

    // Two charges gone with two orders: both counted. One gone: the last.
    let roebling = |x: i32| ("john_a_roebling".to_string(), at(x, 5));
    for (left, used) in [
        (&[][..], vec![roebling(4), roebling(9)]),
        (&[("JOHN_A_ROEBLING", 1)][..], vec![roebling(9)]),
    ] {
        let rows = [
            on_the_map(150, &[("JOHN_A_ROEBLING", 2)]),
            row(150, "JOHN_A_ROEBLING", 4, 5),
            row(150, "JOHN_A_ROEBLING", 9, 5),
            on_the_map(151, left),
        ];
        assert_eq!(used_at_each_state(&rows)[1], used);
    }
}

/// Jane Drew again, had her first order been the only one that turn.
#[cfg(any())]
fn a_person_who_still_stands_there_was_not_used() {
    let at = crate::hex::offset_to_axial;
    let drew = |x: i32, y: i32| ("jane_drew".to_string(), at(x, y));
    let here = [("JANE_DREW", 1)];
    let rows = [
        on_the_map(164, &here),
        row(164, "JANE_DREW", 31, 15),
        on_the_map(164, &here),
        on_the_map(165, &here),
        row(168, "JANE_DREW", 30, 11),
        // This row can be written before she goes; the next turn's settles it.
        on_the_map(168, &here),
        on_the_map(169, &[]),
        on_the_map(170, &[]),
    ];
    let used = [drew(30, 11)];
    let none: &[(String, crate::Pos)] = &[];
    assert_eq!(
        used_at_each_state(&rows),
        [none, none, none, none, &used, &used]
    );

    // One charge of two is gone: used. Nobody is there to say: believed.
    let roebling = |x: i32| ("john_a_roebling".to_string(), at(x, 5));
    let rows = [
        on_the_map(150, &[("JOHN_A_ROEBLING", 2)]),
        row(150, "JOHN_A_ROEBLING", 4, 5),
        on_the_map(151, &[("JOHN_A_ROEBLING", 1)]),
        row(152, "JOHN_A_ROEBLING", 7, 5),
        on_the_map(153, &[("JOHN_A_ROEBLING", 1)]),
        row(154, "JOHN_A_ROEBLING", 9, 5),
        on_the_map(155, &[]),
    ];
    let (first, both) = ([roebling(4)], [roebling(4), roebling(9)]);
    assert_eq!(used_at_each_state(&rows), [none, &first, &first, &both]);
}

/// The break came right after the order, and the resumed game still shows her.
#[cfg(any())]
fn the_resumed_game_says_whether_the_last_order_was_carried_out() {
    let runs = std::env::temp_dir().join(format!("civvis-last-order-{}", std::process::id()));
    let log = runs.join("game").join("events.jsonl");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    let first = [
        on_the_map(54, &[("HYPATIA", 1), ("EUCLID", 1)]),
        activation(54, "activated", "HYPATIA"),
        activation(54, "activated", "EUCLID"),
    ];
    std::fs::write(&log, first.join("\n")).unwrap();
    let raw = on_the_map(55, &[("HYPATIA", 1)]);
    let mut state = state_from_json(&raw).unwrap();
    let resumed = runs.join("game-cont1").join("events.jsonl");
    through(&resumed, &raw, 0).record_on(&mut state);
    let used: Vec<_> = state.great_people_used.into_iter().collect();
    assert_eq!(used, ["euclid"]);
    std::fs::remove_dir_all(&runs).unwrap();
}

#[cfg(any())]
fn what_a_person_left_in_a_city_is_on_the_board_and_stays_one_gift() {
    let told = |turn: u32, used: &[(&str, i32, i32)]| {
        let mut told = state(turn, &[]);
        told.great_people_used_at = used
            .iter()
            .map(|(name, x, y)| (name.to_string(), crate::hex::offset_to_axial(*x, *y)))
            .collect();
        told
    };
    let keeps = |mirror: &LiveMirror| {
        let city = mirror
            .game
            .city_at(crate::hex::offset_to_axial(1, 1))
            .unwrap();
        mirror.game.cities[&city].keepsakes
    };
    let drew = [("jane_drew", 1, 1)];
    let mut mirror = LiveMirror::new(&ground(110), &told(110, &drew), 2, 0, 250, 0);
    assert_eq!((keeps(&mirror).housing, keeps(&mirror).amenities), (4, 3));
    mirror.sync(&ground(111), &told(111, &drew), 0);
    assert_eq!((keeps(&mirror).housing, keeps(&mirror).amenities), (4, 3));
    // Somewhere that is nobody's any more, and somebody who leaves nothing.
    mirror.sync(
        &ground(112),
        &told(112, &[("jane_drew", 9, 9), ("albert_einstein", 1, 1)]),
        0,
    );
    assert!(keeps(&mirror).is_empty());
}

/// `civvis-t12-20261220T220542Z`: Zhang Qian retired in Cairo's Commercial Hub on
/// turn 71, and its ledger had 8 Gold "from Incoming Trade Routes" with four
/// foreign ones on turn 112. The board counts those it cannot place as well.
#[cfg(any())]
fn zhang_qians_gold_is_paid_for_every_foreign_route_the_host_counts() {
    let gold = |turn: u32, used: &[(&str, i32, i32)], foreign: i64| {
        let mut told = state(turn, &[]);
        told.great_people_used_at = used
            .iter()
            .map(|(name, x, y)| (name.to_string(), crate::hex::offset_to_axial(*x, *y)))
            .collect();
        let mut mirror = LiveMirror::new(&ground(turn), &told, 2, 0, 250, 0);
        let city = mirror
            .game
            .city_at(crate::hex::offset_to_axial(1, 1))
            .unwrap();
        std::sync::Arc::make_mut(&mut mirror.game.observed_incoming_route_deltas)
            .insert(city, (foreign, 0));
        mirror.game.city_yields(city).gold
    };
    let zhang = [("zhang_qian", 1, 1)];
    assert_eq!(gold(112, &zhang, 0), gold(112, &[], 0));
    for foreign in [2, 3, 4] {
        assert_eq!(
            gold(112, &zhang, foreign) - gold(112, &[], foreign),
            2.0 * foreign as f64
        );
    }
}

/// Turns as in civvis-t12-20261222T123730Z: the first run went on to turn 122
/// and used da Vinci on 118, and the second took the game up from turn 116.
#[cfg(any())]
fn a_resumed_game_remembers_who_was_used_before_the_break() {
    let runs = std::env::temp_dir().join(format!("civvis-great-people-{}", std::process::id()));
    let row = |turn: u32, who: &str| {
        format!(
            r#"{{"kind":"gp","turn":{turn},"action":"activated","individual":"GREAT_PERSON_INDIVIDUAL_{who}","x":1,"y":1}}"#
        )
    };
    let state = |turn: u32| format!(r#"{{"kind":"state","turn":{turn}}}"#);
    let write = |run: &str, rows: &[String]| {
        let log = runs.join(run).join("events.jsonl");
        std::fs::create_dir_all(log.parent().unwrap()).unwrap();
        std::fs::write(&log, rows.join("\n")).unwrap();
        log
    };
    let first = [state(1), row(55, "HYPATIA"), row(118, "LEONARDO_DA_VINCI")];
    write("game", &first);
    let second = [state(116), row(138, "ALBERT_EINSTEIN"), row(150, "EUCLID")];
    let second_log = write("game-cont1", &second);
    let third = [state(140), row(141, "JAMES_YOUNG")];
    let third_log = write("game-cont2", &third);
    let known = |log: &Path, rows: &[String]| {
        let raw = rows.join("\n");
        let used = names(&through(log, &raw, raw.len()).used);
        used.into_iter().collect::<Vec<_>>()
    };
    assert_eq!(
        known(&second_log, &second),
        ["albert_einstein", "euclid", "hypatia"]
    );
    assert_eq!(
        known(&third_log, &third),
        ["albert_einstein", "hypatia", "james_young"]
    );
    // The earlier log may be gone, and a log need not be a run's at all.
    assert_eq!(
        known(&runs.join("lost-cont1/events.jsonl"), &third),
        ["james_young"]
    );
    assert_eq!(known(Path::new("events.jsonl"), &third), ["james_young"]);
    std::fs::remove_dir_all(&runs).unwrap();
}

/// `civvis-t12-20261222T085007Z`: Newton was used on turn 107, Amphipolis taken
/// from Macedon on 110, and its University paid 6 Science beside the others' 8.
/// Natal, in `civvis-t12-20261222T070017Z`, was lost and back a turn later.
#[cfg(any())]
fn a_city_taken_after_newton_was_used_misses_him() {
    let city = |id: i64, name: &str, x: i32, founder: i64| {
        format!(r#"{{"id":{id},"name":"{name}","x":{x},"y":1,"original_owner":{founder}}}"#)
    };
    let row = |turn: u32, cities: &[String]| {
        let cities = cities.join(",");
        format!(r#"{{"kind":"state","turn":{turn},"cities":[{cities}]}}"#)
    };
    let seville = city(131_073, "Seville", 3, 4);
    let gdansk = city(65_536, "Gdansk", 1, 0);
    let then = [
        gdansk.clone(),
        seville.clone(),
        city(196_610, "Natal", 5, 0),
    ];
    let now = [
        gdansk,
        seville,
        city(262_147, "Natal", 5, 0),
        city(327_684, "Amphipolis", 7, 3),
        city(393_221, "Warsaw", 9, 0),
    ];
    let rows = [
        row(107, &then),
        activation(107, "activated", "ISAAC_NEWTON"),
        activation(110, "activated", "ISAMBARD_KINGDOM_BRUNEL"),
        row(130, &now),
        activation(131, "activated", "HYPATIA"),
        row(132, &now),
    ];
    let raw = rows.join("\n");
    let at = |x: i32| crate::hex::offset_to_axial(x, 1);
    let newton = || std::collections::BTreeSet::from(["isaac_newton".to_string()]);
    let mut reader = UsedGreatPeople::before(Path::new(RUN), &raw);
    for line in &rows {
        reader.observe(line);
        if !line.contains("state") {
            continue;
        }
        let mut by_row = state_from_json(line).unwrap();
        let mut by_search = by_row.clone();
        reader.record_on(&mut by_row);
        through(Path::new(RUN), &raw, raw.find(line).unwrap()).record_on(&mut by_search);
        assert_eq!(by_row.great_people_missed, by_search.great_people_missed);
        let missed: &[(crate::Pos, _)] = match by_row.turn {
            107 => &[],
            _ => &[(at(5), newton()), (at(7), newton())],
        };
        assert_eq!(by_row.great_people_missed, missed, "{}", by_row.turn);
    }
}

#[cfg(any())]
fn a_live_city_that_came_too_late_is_not_paid_for_newton() {
    let science = |missed: bool| {
        let mut told = state(110, &[EINSTEIN, "isaac_newton"]);
        if missed {
            let newton = std::collections::BTreeSet::from(["isaac_newton".to_string()]);
            told.great_people_missed = vec![(crate::hex::offset_to_axial(1, 1), newton)];
        }
        let mut mirror = LiveMirror::new(&ground(110), &told, 2, 0, 250, 0);
        mirror.sync(&ground(110), &told, 0);
        let city = mirror.game.city_at(crate::hex::offset_to_axial(1, 1));
        mirror.game.city_yields(city.unwrap()).science
    };
    assert_eq!(science(false) - science(true), 2.0);
}

/// The names this module knows are those the rules give a building bonus.
#[cfg(any())]
fn everybody_who_gives_every_building_something_is_known() {
    let rules = crate::rules::Rules::shared();
    let gives = [
        "libraries_science",
        "universities_science",
        "research_labs_science",
        "workshops_culture",
        "factories_production",
    ];
    let mut names: Vec<&str> = (rules.great_people.iter())
        .filter(|(_, person)| gives.iter().any(|gift| person.effects.contains_key(*gift)))
        .map(|(name, _)| name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, super::GIVE_BUILDINGS);
}

/// `civvis-t12-20261214T213210Z`: Kenzo Tange used both charges in Ancyra, on turns
/// 182 and 183, and its Holy Site was finished on turn 184. It paid 5 Faith, 5 Culture
/// and 5 Production there, and never any Tourism.
#[cfg(any())]
fn the_board_is_told_which_districts_kenzo_tange_reached() {
    let row = |turn: u32, hub: bool, charges: Option<u32>| {
        let units = charges.map_or(String::new(), |charges| {
            format!(
                r#"{{"great_person":{{"individual":"GREAT_PERSON_INDIVIDUAL_KENZO_TANGE","charges":{charges}}}}}"#
            )
        });
        format!(
            r#"{{"kind":"state","turn":{turn},"cities":[{{"id":7,"name":"Ancyra","original_owner":0,"districts":[{{"x":3,"y":3,"complete":true}},{{"x":4,"y":3,"complete":{hub}}},{{"x":3,"y":5,"complete":false}}]}}],"units":[{units}]}}"#
        )
    };
    let act = |turn: u32| {
        format!(
            r#"{{"kind":"gp","turn":{turn},"action":"activated","individual":"GREAT_PERSON_INDIVIDUAL_KENZO_TANGE","x":3,"y":3}}"#
        )
    };
    let rows = [
        row(182, false, Some(2)),
        act(182),
        row(183, true, Some(1)),
        act(183),
        row(184, true, None),
    ];
    let mut reader = UsedGreatPeople::default();
    for line in &rows {
        reader.observe(line);
    }
    let at = crate::hex::offset_to_axial;
    let told = super::tourist_districts(&reader.used);
    assert_eq!(
        told,
        [
            (at(3, 3), [at(3, 3)].into()),
            (at(3, 3), [at(3, 3), at(4, 3)].into())
        ]
    );
}
