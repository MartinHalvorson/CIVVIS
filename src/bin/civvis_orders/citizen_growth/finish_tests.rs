//! Food focus on the last turn before a citizen or a build arrives.

use super::*;
use civvis::mirror::{Snapshot, StateSnapshot, TilesChunk};
use serde_json::json;

fn opening() -> (Snapshot, StateSnapshot) {
    // civvis-t11-20261211T210830Z, turn 36. The governor replaced the
    // 1F/2P plot with 2F/1P. The Campus went from 38/44 to 43/44.
    let chunk: TilesChunk = serde_json::from_value(json!({
        "turn":36, "width":74, "height":46, "plots":[
            {"x":18,"y":38,"oc":131073,"o":0,"vis":true,"yl":[2,1,0,0,0,0]},
            {"x":16,"y":38,"oc":131073,"o":0,"vis":true,"yl":[2,1,1,0,0,0]}
        ]
    }))
    .unwrap();
    let state = serde_json::from_value(json!({
        "turn":36,"cities":[{
            "id":131073,"x":17,"y":38,"pop":3,"housing":5,"growth_turns":5,
            "food_surplus":2,"overall_growth_mult":1.09766,"producing":"DISTRICT_CAMPUS",
            "production":6,"production_progress":38,"production_cost":44,
            "production_turns":1,"damage":0,"wall_damage":0,
            "food_favored":false,"food_disfavored":false,"food_focus_managed":false,
            "worked":[
                {"x":17,"y":38,"yields":{"food":2,"production":2}},
                {"x":18,"y":40,"yields":{"food":3,"production":1}},
                {"x":18,"y":37,"yields":{"food":1,"production":2,"science":2,"faith":2}},
                {"x":17,"y":37,"yields":{"food":2,"production":1,"science":1,"faith":1}}
            ]
        }]
    }))
    .unwrap();
    (Snapshot::from_chunks(&[chunk]), state)
}

#[test]
fn keep_the_campus_on_schedule_unless_the_city_can_afford_the_trade() {
    let (board, mut state) = opening();
    assert!(choices(&board, &state, true).is_empty());
    state.cities[0].production_progress += 1.0;
    assert_eq!(choices(&board, &state, true)[0].verb, "FAVOR_FOOD");
    assert!(choices(&board, &state, false).is_empty());
}

#[test]
fn a_citizen_due_this_turn_still_allows_a_production_neutral_swap() {
    let (board, mut state) = opening();
    state.cities[0].growth_turns = 1.0;
    state.cities[0].production_turns = 3.0;
    state.cities[0].production_progress = 30.0;
    assert!(choices(&board, &state, true).is_empty());
    // The center's free yields cannot be exchanged. A second one-Food
    // worker with less Production can actually make the trade.
    let worked = state.cities[0].worked.as_mut().unwrap();
    worked[0].yields.as_mut().unwrap().food = 0.0;
    worked[0].yields.as_mut().unwrap().production = 0.0;
    assert!(choices(&board, &state, true).is_empty());
    state.cities[0].worked.as_mut().unwrap()[3]
        .yields
        .as_mut()
        .unwrap()
        .food = 1.0;
    assert_eq!(choices(&board, &state, true)[0].verb, "FAVOR_FOOD");
}

#[test]
fn a_one_turn_quote_can_include_a_production_modifier() {
    let (board, mut state) = opening();
    // The city makes six before its modifier and needs nine. Do not
    // assume any part of the modifier will survive the reassignment.
    state.cities[0].production_progress = 35.0;
    assert!(choices(&board, &state, true).is_empty());
    // No usable progress quote on an older export.
    state.cities[0].production_progress = -1.0;
    assert_eq!(choices(&board, &state, true)[0].verb, "FAVOR_FOOD");
}

#[test]
fn ordinary_growth_and_a_stalled_city_still_request_food() {
    let (board, mut state) = opening();
    state.cities[0].production_turns = 2.0;
    assert_eq!(choices(&board, &state, true)[0].verb, "FAVOR_FOOD");
    state.cities[0].production_turns = 1.0;
    state.cities[0].food_surplus = 0.0;
    for widened in [true, false] {
        assert_eq!(choices(&board, &state, widened)[0].verb, "FAVOR_FOOD");
    }
}
