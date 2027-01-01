//! Queue heads that should not be their city's following job.

use civvis::{
    mirror::{host_production_key, StateSnapshot},
    rules::Rules,
};

// Tyre on turn 48 had one route out of two, one travelling Trader, and
// another about to finish. Its next-job hint was a third Trader. The host
// no longer offered one next turn. Travelling Traders appear in both lists.
// Use the larger count as a lower bound and leave an unknown capacity alone.
fn fills_last_slot(rules: &Rules, state: &StateSnapshot) -> bool {
    let Some(capacity) = state.trade_capacity else {
        return false;
    };
    let traders = state
        .units
        .iter()
        .filter(|u| u.kind == "UNIT_TRADER")
        .count();
    if capacity != 1 + traders.max(state.trade_routes.len()) as i64 {
        return false;
    }
    // In Uruk the Market finished alongside the Trader. Leave the choice
    // open if another finishing job could add a slot before the handoff.
    !state.cities.iter().any(|city| {
        if !super::host_production_finishes_this_turn(city) {
            return false;
        }
        let Some(key) = city
            .producing
            .as_deref()
            .and_then(|name| host_production_key(rules, name, None))
        else {
            return false;
        };
        match key.split_once(':') {
            Some(("building", name)) => rules.buildings.get(name).is_some_and(|b| {
                b.trade_route_capacity > 0 || b.effects.contains_key("harbor_trade_route_capacity")
            }),
            Some(("wonder", name)) => rules
                .wonders
                .get(name)
                .is_some_and(|w| w.effects.contains_key("trade_route_capacity")),
            _ => false,
        }
    })
}

/// For native Alexander t100, Amphipolis already held 95 of 97 Production
/// in its Industrial Zone, one turn from done. The preview cleared its
/// queue but still found the 95 banked work, and chose the same foundation
/// three times. Suppress that head only on the private post-finish preview.
/// Never change the host's real head or claim the project already completed.
pub(super) fn finishing_key(rules: &Rules, state: &StateSnapshot, head: &str) -> Option<String> {
    let key = host_production_key(rules, head, None)?;
    match key.split_once(':')? {
        ("unit", "trader") if fills_last_slot(rules, state) => Some(key),
        ("building" | "wonder", _) => Some(key),
        ("district", name) => rules
            .districts
            .get(name)
            .is_some_and(|spec| spec.max_per_city == Some(1) || spec.max_per_empire == Some(1))
            .then_some(key),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_one_offs_stay_excluded_with_no_capacity_reading() {
        let rules = Rules::embedded();
        let state = StateSnapshot::default();
        for (native, normalized) in [
            ("DISTRICT_INDUSTRIAL_ZONE", "district:industrial_zone"),
            ("BUILDING_LIBRARY", "building:library"),
        ] {
            assert_eq!(
                finishing_key(&rules, &state, native).as_deref(),
                Some(normalized)
            );
        }
        for native in [
            "DISTRICT_DAM",
            "DISTRICT_NEIGHBORHOOD",
            "UNIT_BUILDER",
            "UNIT_TRADER",
            "PROJECT_CAMPUS_RESEARCH_GRANTS",
            "DISTRICT_UNKNOWN_IN_THIS_RULESET",
        ] {
            assert_eq!(finishing_key(&rules, &state, native), None, "{native}");
        }
    }

    #[test]
    fn a_route_and_its_trader_occupy_one_slot() {
        use civvis::mirror::{StateTradeRoute, StateUnit};
        let rules = Rules::embedded();
        let mut state = StateSnapshot {
            trade_capacity: Some(3),
            trade_routes: vec![StateTradeRoute {
                trader: 7,
                ..Default::default()
            }],
            units: vec![StateUnit {
                id: 7,
                kind: "UNIT_TRADER".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(finishing_key(&rules, &state, "UNIT_TRADER"), None);
        state.trade_capacity = Some(2);
        let held = |s: &StateSnapshot| {
            finishing_key(&rules, s, "UNIT_TRADER").as_deref() == Some("unit:trader")
        };
        assert!(held(&state));
        assert_eq!(finishing_key(&rules, &state, "UNIT_BUILDER"), None);
        state.trade_routes.clear();
        assert!(held(&state));
        state.units.clear();
        assert!(!held(&state));
        state.trade_routes.push(StateTradeRoute {
            trader: 8,
            ..Default::default()
        });
        assert!(held(&state));
    }

    #[test]
    fn a_finishing_market_or_lighthouse_can_open_the_next_slot() {
        use civvis::mirror::StateCity;
        let rules = Rules::embedded();
        let mut state = StateSnapshot {
            trade_capacity: Some(1),
            cities: vec![StateCity {
                production_turns: 1.0,
                production_progress: 38.0,
                production_cost: 40.0,
                production: 2.0,
                ..Default::default()
            }],
            ..Default::default()
        };
        for name in [
            "BUILDING_MARKET",
            "BUILDING_LIGHTHOUSE",
            "BUILDING_SUKIENNICE",
            "BUILDING_GREAT_ZIMBABWE",
        ] {
            state.cities[0].producing = Some(name.into());
            assert_eq!(finishing_key(&rules, &state, "UNIT_TRADER"), None, "{name}");
        }
        state.cities[0].producing = Some("BUILDING_MARKET".into());
        state.cities[0].production_turns = 2.0;
        state.cities[0].production_progress = 36.0;
        assert!(fills_last_slot(&rules, &state));
    }

    #[test]
    fn a_finishing_one_off_cannot_win_its_own_hint_again() {
        check_handoff("BUILDING_MONUMENT", None);
    }

    #[test]
    fn the_last_trader_leaves_a_different_build_for_the_next_turn() {
        check_handoff("UNIT_TRADER", Some(1));
    }

    fn check_handoff(head: &str, trade_capacity: Option<i64>) {
        use super::super::append_next_production_hints;
        use civvis::{
            ai::{AdvancedAi, Ai},
            mirror::{LiveMirror, Plot, Snapshot, StateCity, StateSnapshot, TilesChunk},
        };
        use std::collections::BTreeMap;

        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: 75,
            width: 20,
            height: 20,
            chunk: 1,
            plots: (0..8)
                .flat_map(|x| (0..8).map(move |y| (x, y)))
                .map(|(x, y)| {
                    serde_json::from_value::<Plot>(serde_json::json!({
                        "x": x, "y": y, "t": "TERRAIN_GRASS"
                    }))
                    .unwrap()
                })
                .collect(),
        }]);
        let state = StateSnapshot {
            turn: 75,
            trade_capacity,
            techs: vec!["TECH_POTTERY".into()],
            cities: vec![StateCity {
                id: 7,
                name: "Amphipolis".into(),
                x: 4,
                y: 4,
                pop: 4,
                production: 10.0,
                production_cost: 40.0,
                production_progress: 39.0,
                production_turns: 1.0,
                producing: Some(head.into()),
                buildable: Some(
                    serde_json::from_value(serde_json::json!([
                        {"t":head, "c":40, "p":1, "pr":39},
                        {"t":"BUILDING_GRANARY", "c":65, "p":7, "pr":0},
                    ]))
                    .unwrap(),
                ),
                ..StateCity::default()
            }],
            ..StateSnapshot::default()
        };
        let mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
        let mut ai = AdvancedAi::new();
        ai.enable_live_bridge();
        let mut turn = mirror.game.clone();
        ai.take_turn(&mut turn, 0);
        // The native queue head remains in the model after the producing seat
        // has advanced. Its host forecast still says one turn, as at t100.
        let mut planned = mirror.game.clone();
        planned.current = turn.current;
        let cid = mirror.cid_of[&7];
        let original_head = planned.cities[&cid].queue.clone();
        let original_blocks = planned.blocked_production.clone();
        let mut hints = Vec::new();
        let mut owners = BTreeMap::new();
        assert_eq!(
            append_next_production_hints(
                &ai,
                &planned,
                &mirror,
                &state,
                &mut hints,
                &mut owners,
                None
            ),
            1
        );
        assert_eq!(hints[0].kind, "produce_next");
        assert_eq!(hints[0].subject, Some(7));
        assert_eq!(hints[0].verb.as_deref(), Some("BUILDING_GRANARY"));
        assert_eq!(planned.cities[&cid].queue, original_head);
        assert_eq!(planned.blocked_production, original_blocks);
    }
}
