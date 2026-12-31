use super::*;
use serde_json::{json, Value};

fn opening() -> Value {
    json!({
        "turn":184, "gold":747, "gold_per_turn":103.883,
        "science_projects":[EXPEDITION],
        "science_victory_points":8, "science_victory_points_needed":25,
        "science_victory_points_per_turn":2,
        "strategic_resources":{"RESOURCE_COAL":0},
        "strategic_resource_income":{"RESOURCE_COAL":3},
        "rivals":[{"player":1,"at_war":false,"tradeable_strategics":{"RESOURCE_COAL":175}}],
        "cities":[{
            "id":131073,"name":"Debrecen","x":12,"y":10,
            "buildings":["BUILDING_COAL_POWER_PLANT"], "pillaged_buildings":[],
            "districts":[
                {"type":"DISTRICT_INDUSTRIAL_ZONE","complete":true,"x":11,"y":10},
                {"type":"DISTRICT_SPACEPORT","complete":true,"x":13,"y":10}
            ],
            "producing":TERRESTRIAL,"production_progress":278,"production_turns":1,
            "power":{"required":5,"free":0,"temporary":4,"fully_powered":false,
                     "fully_powered_by_active_project":false}
        }]
    })
}

fn game() -> Game {
    let mut game = Game::new_full(2, 40, 24, 184, 250, 0, false);
    // Civilization VI shows the seat some of the map.
    std::sync::Arc::make_mut(&mut game.host_observed).insert((4, 4));
    game.players[0].gold = 747.0;
    game
}

#[test]
fn paid_laser_with_a_known_blackout_requests_coal_despite_positive_income() {
    let state = serde_json::from_value(opening()).unwrap();
    let game = game();
    let (city, quote) = fuel_want(&state, &game).unwrap();
    assert_eq!(
        (city, quote.resource.as_str(), quote.amount),
        (131073, COAL, 9)
    );

    let mut orders = vec![
        Order {
            kind: "sell",
            subject: Some(2),
            verb: Some("RESOURCE_COAL=4".into()),
            pos: None,
        },
        Order {
            kind: "sell",
            subject: Some(2),
            verb: Some("RESOURCE_IRON=4".into()),
            pos: None,
        },
    ];
    let mut notes = Vec::new();
    support(&AdvancedAi::new(), &game, &state, &mut orders, &mut notes);
    assert_eq!(orders.len(), 2, "{notes:?}");
    assert_eq!(orders[0].verb.as_deref(), Some("RESOURCE_IRON=4"));
    assert_eq!(orders[1].kind, "buy");
    assert_eq!(orders[1].subject, Some(1));
    assert_eq!(orders[1].verb.as_deref(), Some("RESOURCE_COAL=9"));
    assert!(orders[1]
        .pos
        .is_some_and(|(gold, _)| gold <= ORDER_GOLD_CAP as i32 && gold > 0));
    assert_eq!(notes, ["native_laser_power_buy=9 city=131073"]);
}

#[test]
fn omits_unproven_or_too_late_restoration() {
    let game = game();
    for (field, value) in [
        ("/cities/0/power", Value::Null),
        ("/cities/0/power/fully_powered", json!(true)),
        ("/cities/0/power/temporary", json!(5)),
        (
            "/cities/0/power/fully_powered_by_active_project",
            json!(true),
        ),
        ("/cities/0/production_progress", json!(0)),
        ("/cities/0/production_turns", json!(4)),
        ("/cities/0/producing", json!("PROJECT_ORBITAL_LASER")),
        (
            "/cities/0/pillaged_buildings",
            json!(["BUILDING_COAL_POWER_PLANT"]),
        ),
        ("/cities/0/districts/0/complete", json!(false)),
        ("/cities/0/districts/0/x", json!(24)),
        ("/strategic_resources/RESOURCE_COAL", json!(9)),
        ("/strategic_resources", Value::Null),
        ("/science_projects", json!([])),
        ("/science_victory_points", json!(22)),
    ] {
        let mut board = opening();
        *board.pointer_mut(field).unwrap() = value;
        let state = serde_json::from_value(board).unwrap();
        assert!(fuel_want(&state, &game).is_none(), "{field}");
    }
}

#[test]
fn cannot_use_expected_income_or_interrupt_a_pending_purchase() {
    let state = serde_json::from_value(opening()).unwrap();
    let ai = AdvancedAi::new();
    let mut game = game();
    game.players[0].gold = 99.0;
    let mut orders = Vec::new();
    let mut notes = Vec::new();
    support(&ai, &game, &state, &mut orders, &mut notes);
    assert!(orders.is_empty());

    game.players[0].gold = 747.0;
    orders.push(Order {
        kind: "buy",
        subject: Some(1),
        verb: Some("RESOURCE_OIL=3".into()),
        pos: None,
    });
    support(&ai, &game, &state, &mut orders, &mut notes);
    assert_eq!(orders.len(), 1);
    assert!(notes.is_empty());
}

#[test]
fn holds_the_quote_when_a_rival_will_finish_before_the_laser_can_help() {
    let mut board = opening();
    let rival = &mut board["rivals"][0];
    rival["science_projects"] = json!([EXPEDITION]);
    rival["science_victory_points"] = json!(19);
    rival["science_victory_points_needed"] = json!(25);
    rival["science_victory_points_per_turn"] = json!(4);
    let game = game();
    let state = serde_json::from_value(board.clone()).unwrap();
    assert!(fuel_want(&state, &game).is_none());
    board["rivals"][0]["science_victory_points"] = json!(15);
    let state = serde_json::from_value(board).unwrap();
    assert!(fuel_want(&state, &game).is_some());
}
