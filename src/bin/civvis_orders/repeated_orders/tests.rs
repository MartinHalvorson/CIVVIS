use super::*;

// Series 5 Game 5, turn 124. The planner predicted the same kill twice.
fn after_first_attack(
    civilian: &str,
    still_there: bool,
    replacement: bool,
    enabled: bool,
) -> (Vec<Order>, Vec<String>) {
    let mut ai = civvis::ai::AdvancedAi::new();
    if enabled {
        ai.enable_attack_goes_once_a_turn();
    }
    let mut state = mirror::StateSnapshot {
        turn: 124,
        ..Default::default()
    };
    state.seat.no_barbarians = Some(true);
    state.units.push(mirror::StateUnit {
        id: 5505032,
        kind: civilian.into(),
        ..Default::default()
    });
    let order = |id, verb: &str, pos| Order {
        kind: "unit",
        subject: Some(id),
        verb: Some(verb.into()),
        pos: Some(pos),
    };
    let raid = (30, 27);
    let mut first = vec![order(4980736, "ATTACK", raid)];
    let mut refusals = HostMoveRefusals::default();
    let mut notes = Vec::new();
    drop_repeated_orders(&ai, &state, &mut refusals, &mut first, &mut notes);
    assert_eq!(first.len(), 1);
    state.frame = 1;
    state.hostiles.push(mirror::StateUnit {
        kind: "UNIT_PIKE_AND_SHOT".into(),
        player: 63,
        combat: 59.0,
        hp: 57.0,
        x: if still_there { 30 } else { 28 },
        y: 27,
        ..Default::default()
    });
    let mut orders = first;
    if replacement {
        orders.push(order(200, "ATTACK", raid));
    }
    orders.push(order(5505032, "MOVE_TO", raid));
    let followup = match civilian {
        "UNIT_SETTLER" => "FOUND_CITY",
        "UNIT_BUILDER" => "REPAIR",
        _ => "PILLAGE",
    };
    orders.push(order(5505032, followup, raid));
    orders.push(order(2359309, "MOVE_TO", (32, 27)));
    drop_repeated_orders(&ai, &state, &mut refusals, &mut orders, &mut notes);
    (orders, notes)
}

#[test]
fn a_withheld_attack_cannot_clear_a_visible_raider_for_the_builder() {
    for kind in ["UNIT_BUILDER", "UNIT_SETTLER"] {
        let (orders, notes) = after_first_attack(kind, true, false, true);
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].subject, Some(2359309));
        assert!(notes
            .iter()
            .any(|s| s == "civilian_waits_for_clear=1 [5505032]"));
    }
}

#[test]
fn an_open_tile_or_a_new_attack_keeps_the_civilians_orders() {
    assert_eq!(
        after_first_attack("UNIT_BUILDER", false, false, true)
            .0
            .len(),
        3
    );
    assert_eq!(
        after_first_attack("UNIT_BUILDER", true, true, true).0.len(),
        4
    );
    assert_eq!(
        after_first_attack("UNIT_BUILDER", true, false, false)
            .0
            .len(),
        4
    );
    assert_eq!(
        after_first_attack("UNIT_WARRIOR", true, false, true)
            .0
            .len(),
        3
    );
}
