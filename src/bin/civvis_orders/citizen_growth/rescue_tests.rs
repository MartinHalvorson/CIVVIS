//! Native starvation forecasts, guarded Food recovery, and release readback.

use super::*;
use civvis::mirror::{Snapshot, StateSnapshot, TilesChunk};
use serde_json::{json, Value};

fn land(extra: Value) -> Snapshot {
    let mut plot = json!({"x":12,"y":11,"oc":65536,"o":2,"vis":true,"yl":[2,1,0,0,0,0]});
    plot.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let chunk: TilesChunk = serde_json::from_value(json!({
        "turn":142, "width":44, "height":26, "plots":[plot]
    }))
    .unwrap();
    Snapshot::from_chunks(&[chunk])
}

fn deficit() -> StateSnapshot {
    // Olympia's six citizens consumed twelve. A worked zero-Food tile
    // and a visible unworked two-Food tile allow the governor to recover.
    let mut state: StateSnapshot = serde_json::from_value(json!({
        "turn":142,"cities":[{
            "id":65536,"x":13,"y":10,"pop":6,"housing":8,
            "food":0.457031,"food_surplus":-1,"yields":{"food":11},
            "growth_turns":-1,"growth_threshold":33,"overall_growth_mult":1.09766,
            "damage":0,"wall_damage":0,"producing":"DISTRICT_AQUEDUCT",
            "food_favored":false,"food_disfavored":false,"food_focus_managed":false,
            "food_focus_release_blocked":false,"production_focus_managed":false,
            "production_favored":false,"production_disfavored":false,
            "worked":[{"x":13,"y":10,"yields":{"food":2}},
                      {"x":12,"y":10,"yields":{"food":0,"science":2}}]
        }]
    }))
    .unwrap();
    state.seat.local_player = 2;
    state
}

#[test]
fn a_verified_deficit_can_save_a_large_city_even_after_the_growth_window() {
    let board = land(json!({}));
    let state = deficit();
    for widened in [false, true] {
        let result = choices(&board, &state, widened);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].city, 65536);
        assert_eq!(result[0].verb, "FAVOR_FOOD");
    }
}

#[test]
fn only_a_current_alternative_can_rescue_a_city_between_full_map_sweeps() {
    let mut board = land(json!({}));
    let mut state = deficit();
    state.turn += 1;
    let mut delta: TilesChunk = serde_json::from_value(json!({
        "turn":state.turn, "width":44, "height":26, "plots":[
            {"x":13,"y":12,"oc":77,"o":2,"vis":true,"yl":[2,1,0,0,0,0]}
        ]
    }))
    .unwrap();
    board.merge_delta(&delta);
    assert!(
        choices(&board, &state, true).is_empty(),
        "other city's refresh"
    );
    delta.plots[0].oc = Some(65536);
    board.merge_delta(&delta);
    assert!(board.turn < state.turn);
    let choices_now = choices(&board, &state, true);
    assert_eq!(choices_now.len(), 1);
    assert_eq!(choices_now[0].verb, "FAVOR_FOOD");
    state.turn += 1;
    assert!(choices(&board, &state, true).is_empty(), "expired delta");
}

#[test]
fn neither_the_minus_one_sentinel_nor_a_funded_deficit_loses_a_citizen() {
    let board = land(json!({}));
    for change in 0..12 {
        let mut state = deficit();
        let city = &mut state.cities[0];
        match change {
            0 => city.yields = None,
            1 => city.yields.as_mut().unwrap().food = 15.0,
            2 => city.food = -1.0,
            3 => city.food = 1.0,
            4 => city.growth_threshold = -1.0,
            5 => city.growth_turns = 2.0,
            6 => city.food_focus_release_blocked = None,
            7 => city.overall_growth_mult = 0.0,
            8 => city.housing = Some(5.0),
            9 => {
                city.pop = 1;
                city.yields.as_mut().unwrap().food = 1.0;
            }
            10 => state.turn += 1,
            _ => city.food_surplus = f64::NAN,
        }
        assert!(choices(&board, &state, true).is_empty(), "case {change}");
    }
}

#[test]
fn require_one_visible_free_city_plot_that_covers_the_entire_deficit() {
    let mut state = deficit();
    state.cities[0].food_surplus = -2.0;
    state.cities[0].yields.as_mut().unwrap().food = 10.0;
    assert_eq!(choices(&land(json!({})), &state, true).len(), 1);
    for change in [
        json!({"yl":[1,4,0,0,0,0]}),
        json!({"oc":2}),
        json!({"o":1}),
        json!({"vis":false}),
        json!({"w":true}),
        json!({"d":"DISTRICT_HOLY_SITE"}),
        json!({"wo":"BUILDING_PYRAMIDS"}),
        json!({"submerged":true}),
        json!({"flooded":true}),
        json!({"i":true}),
        json!({"p":true}),
        json!({"x":12,"y":10}),
        json!({"x":9,"y":10}),
    ] {
        assert!(
            choices(&land(change.clone()), &state, true).is_empty(),
            "{change}"
        );
    }
}

#[test]
fn a_rescue_respects_priorities_and_never_claims_an_existing_preference() {
    let board = land(json!({}));
    for change in 0..11 {
        let mut state = deficit();
        let city = &mut state.cities[0];
        match change {
            0 => city.damage = 5.0,
            1 => city.wall_damage = 1.0,
            2 => city.producing = Some("UNIT_SETTLER".into()),
            3 => city.producing = Some("PROJECT_LAUNCH_MOON_LANDING".into()),
            4 => city.producing = Some("BUILDING_STATUE_LIBERTY".into()),
            5 => city.production_favored = Some(true),
            6 => city.production_focus_managed = Some(true),
            7 => city.production_disfavored = None,
            8 => city.food_disfavored = Some(true),
            9 => city.food_favored = Some(true),
            _ => city.food_focus_managed = Some(true),
        }
        assert!(choices(&board, &state, true).is_empty(), "case {change}");
    }
}

#[test]
fn rescue_holds_one_turn_then_yields_to_the_guard_even_in_a_small_city() {
    let board = land(json!({}));
    let mut state = deficit();
    state.frame = 2;
    let city = &mut state.cities[0];
    city.food_favored = Some(true);
    city.food_focus_managed = Some(true);
    city.food_focus_rescue_turn = Some(142);
    city.food_surplus = 2.0;
    assert!(choices(&board, &state, true).is_empty());
    state.turn = 98;
    state.cities[0].food_focus_rescue_turn = Some(97);
    state.cities[0].pop = 4;
    assert_eq!(choices(&board, &state, true)[0].verb, "RELEASE_FOOD");
    state.cities[0].food_focus_release_blocked = Some(true);
    assert!(choices(&board, &state, true).is_empty());
    state.cities[0].food_favored = Some(false);
    let release = IssuedOrder {
        kind: "city_focus".into(),
        subject: Some(65536),
        verb: Some("RELEASE_FOOD".into()),
        pos: None,
    };
    assert!(matches!(verify(&release, &state), Verdict::Unverifiable));
    state.cities[0].food_focus_managed = Some(false);
    state.cities[0].food_focus_release_blocked = Some(false);
    state.cities[0].food_focus_rescue_turn = None;
    assert!(matches!(verify(&release, &state), Verdict::Verified));
}
