use super::*;
use civvis::mirror::{StateMinor, StateRival, StateSnapshot, StateUnit};

const ID: i64 = 589830;
const TARGET: (i32, i32) = (11, 19);

fn unit(kind: &str, x: i32) -> StateUnit {
    serde_json::from_value(serde_json::json!({
        "kind":kind,"id":ID,"hp":100,"x":x,"y":19
    }))
    .unwrap()
}

fn battle() -> StateSnapshot {
    let mut state = StateSnapshot {
        turn: 46,
        minors: vec![
            StateMinor {
                player: 4,
                units: vec![unit("UNIT_HEAVY_CHARIOT", 13)],
                ..StateMinor::default()
            },
            StateMinor {
                player: 5,
                units: vec![unit("UNIT_ARCHER", 11)],
                ..StateMinor::default()
            },
        ],
        ..StateSnapshot::default()
    };
    state.seat.local_player = 3;
    state
}

#[test]
fn the_archer_and_another_city_states_chariot_have_the_same_number() {
    // Turn 46. A Knight took 84 HP off the Archer. A Scout finished it.
    let before = battle();
    assert_eq!(before.minors[1].units[0].player, -1);
    let mut next = before.clone();
    next.minors[1].units[0].hp = 16.0;
    assert!(target_harmed(&before, &next, TARGET));
    assert!(!target_harmed(&before, &next, (13, 19)));
    next.minors.reverse();
    assert!(target_harmed(&before, &next, TARGET));
    assert!(!target_harmed(&before, &next, (13, 19)));
    let mut end = next.clone();
    end.minors[0].units.clear();
    assert!(target_harmed(&next, &end, TARGET));
}

#[test]
fn another_armys_damage_cannot_verify_this_shot() {
    let mut before = battle();
    before.rivals.push(StateRival {
        player: 1,
        units: vec![unit("UNIT_ARCHER", 14)],
        ..StateRival::default()
    });
    let mut after = before.clone();
    after.rivals[0].units[0].hp = 12.0;
    assert!(!target_harmed(&before, &after, TARGET));
    assert!(target_harmed(&before, &after, (14, 19)));
    let mut hostile = before.rivals[0].units.remove(0);
    hostile.player = 1;
    before.hostiles.push(hostile);
    assert!(target_harmed(&before, &after, (14, 19)));
    assert!(!target_harmed(&before, &after, TARGET));
}

#[test]
fn a_retreat_is_about_the_same_owners_civilian() {
    let mut before = battle();
    before.minors[1].units[0].kind = "UNIT_ROCK_BAND".into();
    let mut after = before.clone();
    after.frame = 1;
    let displaced =
        |now: &StateSnapshot| retreating_civilian_displaced(&before, 46, TARGET, &[], now);
    assert!(!displaced(&after));
    after.minors[1].units[0].x = 9;
    assert!(displaced(&after));
}

#[test]
fn a_reported_kill_cannot_excuse_a_shot_while_the_defender_is_still_there() {
    let before = battle();
    let mut after = before.clone();
    let killed = |now: &StateSnapshot| {
        sibling_killed_target_at(
            &[
                serde_json::json!({"kind":"combat","turn":46,"attacker":{"id":100,"player":3},
            "defender":{"id":ID,"player":5,"x":11,"y":19},"defender_killed":true}),
            ],
            46,
            &before,
            now,
            101,
            Some(TARGET),
        )
    };
    assert!(!killed(&after));
    after.minors[1].units.clear();
    assert!(killed(&after));
}
