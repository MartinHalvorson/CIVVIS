//! One-off native queue heads that cannot be their city's following job.

use civvis::{mirror::host_production_key, rules::Rules};

/// For native Alexander t100, Amphipolis already held 95 of 97 Production
/// in its Industrial Zone, one turn from done. The preview cleared its
/// queue but still found the 95 banked work, and chose the same foundation
/// three times. Suppress that head only on the private post-finish preview.
/// Never change the host's real head or claim the project already completed.
pub(super) fn finishing_one_off_key(rules: &Rules, head: &str) -> Option<String> {
    let key = host_production_key(rules, head, None)?;
    match key.split_once(':')? {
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
    fn only_known_one_off_finishing_heads_are_excluded() {
        let rules = Rules::embedded();
        for (native, normalized) in [
            ("DISTRICT_INDUSTRIAL_ZONE", "district:industrial_zone"),
            ("BUILDING_LIBRARY", "building:library"),
        ] {
            assert_eq!(
                finishing_one_off_key(&rules, native).as_deref(),
                Some(normalized)
            );
        }
        for native in [
            "DISTRICT_DAM",
            "DISTRICT_NEIGHBORHOOD",
            "UNIT_BUILDER",
            "PROJECT_CAMPUS_RESEARCH_GRANTS",
            "DISTRICT_UNKNOWN_IN_THIS_RULESET",
        ] {
            assert_eq!(finishing_one_off_key(&rules, native), None, "{native}");
        }
    }

    #[test]
    fn a_finishing_one_off_cannot_win_its_own_hint_again() {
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
                producing: Some("BUILDING_MONUMENT".into()),
                buildable: Some(
                    serde_json::from_value(serde_json::json!([
                        {"t":"BUILDING_MONUMENT", "c":40, "p":1, "pr":39},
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
            append_next_production_hints(&ai, &planned, &mirror, &state, &mut hints, &mut owners),
            1
        );
        assert_eq!(hints[0].kind, "produce_next");
        assert_eq!(hints[0].subject, Some(7));
        assert_eq!(hints[0].verb.as_deref(), Some("BUILDING_GRANARY"));
        assert_eq!(planned.cities[&cid].queue, original_head);
        assert_eq!(planned.blocked_production, original_blocks);
    }
}
