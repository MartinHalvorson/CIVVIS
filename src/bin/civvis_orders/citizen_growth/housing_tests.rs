//! A concrete worker swap, stale observations and native verification.
use super::*;
use civvis::mirror::{Snapshot, StateSnapshot, TilesChunk};
use serde_json::json;

fn wall() -> (TilesChunk, StateSnapshot) {
    // civvis-20261223T170821Z t68, Kty. The walls have 29 left at 5 a turn.
    // The idle hill pays 1 Food and 2 Production against a worker's 2 and 0.
    let chunk = serde_json::from_value(json!({
        "turn":68,"width":74,"height":46,"plots":[
            {"x":43,"y":38,"o":0,"oc":393216,"vis":true,"yl":[1,2,0,0,0,0]}
        ]
    }))
    .unwrap();
    let mut state: StateSnapshot = serde_json::from_value(json!({
        "turn":68,"cities":[{
            "id":393216,"x":42,"y":37,"pop":2,"housing":3,"food_surplus":3,
            "growth_turns":6,"production":5,"producing":"BUILDING_WALLS",
            "production_progress":11,"production_cost":40,"production_turns":6,
            "food_favored":false,"food_disfavored":false,"food_focus_managed":false,
            "production_favored":false,"production_disfavored":false,"production_focus_managed":false,
            "worked":[
                {"x":42,"y":37,"yields":{"food":2,"production":2}},
                {"x":43,"y":39,"yields":{"food":3,"production":2}},
                {"x":43,"y":37,"yields":{"food":2,"production":0}}
            ]
        }]
    })).unwrap();
    state.seat.local_player = 0;
    (chunk, state)
}

fn request(chunk: TilesChunk, state: &StateSnapshot) -> Option<&'static str> {
    let snapshot = Snapshot::from_chunks(&[chunk]);
    let leans = ProductionLeans {
        capped_city: true,
        ..ProductionLeans::default()
    };
    production_focus_choices(&snapshot, state, leans)
        .first()
        .map(|choice| choice.verb)
}

#[test]
fn one_tile_can_finish_the_walls_early_and_only_the_live_rule_asks() {
    let (chunk, mut state) = wall();
    let board = Snapshot::from_chunks(std::slice::from_ref(&chunk));
    assert!(production_focus_choices(&board, &state, ProductionLeans::default()).is_empty());
    for head in housing::BUILDS {
        state.cities[0].producing = Some(head.into());
        assert_eq!(
            request(chunk.clone(), &state),
            Some("FAVOR_PRODUCTION_FINISH")
        );
    }
    state.cities[0].producing = Some("BUILDING_MONUMENT".into());
    assert_eq!(request(chunk, &state), None);
}

#[test]
fn the_swap_needs_a_free_current_plot_in_this_city() {
    let (chunk, mut state) = wall();
    for case in 0..11 {
        let mut bad = chunk.clone();
        let p = &mut bad.plots[0];
        match case {
            0 => p.oc = Some(44),
            1 => p.o = 1,
            2 => p.vis = false,
            3 => p.p = true,
            4 => p.i = true,
            5 => p.yl = None,
            6 => p.y = 37, // already worked
            7 => p.y = 42, // out of reach
            8 => p.flooded = Some(true),
            9 => p.submerged = Some(true),
            _ => bad.turn -= 1,
        }
        assert_eq!(request(bad, &state), None, "case {case}");
    }
    state.seat.local_player = -1;
    assert_eq!(request(chunk, &state), None);
}

#[test]
fn no_switch_without_food_headroom_and_a_shorter_credible_schedule() {
    let (chunk, state) = wall();
    for case in 0..13 {
        let mut bad = state.clone();
        let c = &mut bad.cities[0];
        match case {
            0 => c.food_surplus = 2.99,
            1 => c.production_turns = 1.0,
            2 => c.growth_turns = 1.0,
            3 => c.housing = Some(4.0),
            4 => c.housing = None,
            5 => c.food_favored = Some(true),
            6 => c.production_disfavored = Some(true),
            7 => c.production_focus_managed = None,
            8 => c.production_cost = 100.0, // no longer matches the displayed six turns
            9 => c.production_progress = 15.0, // already within five turns
            10 => c.production = f64::NAN,
            11 => c.worked = None,
            _ => {
                // Twenty due in two turns at ten per turn. Two extra will not save a turn.
                c.production = 10.0;
                c.production_progress = 20.0;
                c.production_turns = 2.0;
            }
        }
        assert_eq!(request(chunk.clone(), &bad), None, "case {case}");
    }
}

#[test]
fn one_citizen_must_cover_both_yields_and_the_centre_is_free() {
    let (chunk, mut state) = wall();
    let w = state.cities[0].worked.as_mut().unwrap();
    w[0].yields.as_mut().unwrap().production = 0.0;
    w[2].yields.as_mut().unwrap().food = 4.0;
    // The first plot is the centre. The other two cost either the production
    // gain or the last spare Food if moved to the 1/2 plot.
    assert_eq!(request(chunk, &state), None);
}

#[test]
fn the_production_pair_must_confirm_our_request() {
    let (_, mut state) = wall();
    let order = IssuedOrder {
        kind: "city_focus".into(),
        subject: Some(393216),
        verb: Some("FAVOR_PRODUCTION_FINISH".into()),
        pos: None,
    };
    state.cities[0].production_favored = Some(true);
    assert_eq!(
        verify(&order, &state),
        Verdict::Failed("production_focus_unchanged".into())
    );
    state.cities[0].production_focus_managed = Some(true);
    assert_eq!(verify(&order, &state), Verdict::Verified);
    let lua = include_str!("../../../../tools/civ6_control/mod/CivvisControlAgent.lua");
    assert!(lua.contains("verb == \"FAVOR_PRODUCTION_FINISH\""));
    for name in housing::BUILDS {
        assert!(lua.contains(&format!("\"{name}\"")));
    }
}
