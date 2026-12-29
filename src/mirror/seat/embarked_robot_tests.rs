//! Combat and movement of a Giant Death Robot and a transported Catapult on the live board.

use super::*;
use crate::game::Action;

fn coast() -> Snapshot {
    Snapshot::from_chunks(&[serde_json::from_str::<TilesChunk>(
        r#"{
        "turn":181, "width":12, "height":12, "plots":[
            {"x":4,"y":5,"t":"TERRAIN_GRASS","vis":true},
            {"x":5,"y":5,"t":"TERRAIN_COAST","vis":true,"w":true},
            {"x":6,"y":5,"t":"TERRAIN_COAST","vis":true,"w":true},
            {"x":5,"y":6,"t":"TERRAIN_GRASS","vis":true},
            {"x":6,"y":6,"t":"TERRAIN_GRASS","vis":true}
        ]}"#,
    )
    .unwrap()])
}

fn unit(id: i64, kind: &str, x: i32, y: i32) -> StateUnit {
    StateUnit {
        id,
        kind: kind.into(),
        x,
        y,
        hp: 100.0,
        moves: 5.0,
        attacks_remaining: Some(1),
        ..Default::default()
    }
}

#[cfg(any())]
fn the_same_robot_keeps_its_melee_ranged_and_air_defense_on_a_fresh_and_synced_board() {
    let snapshot = coast();
    let robot = StateUnit {
        embarked: Some(true),
        ..unit(77, "UNIT_GIANT_DEATH_ROBOT", 5, 5)
    };
    let mut state = StateSnapshot {
        turn: 181,
        units: vec![
            unit(1, "UNIT_BOMBER", 4, 5),
            unit(2, "UNIT_MACHINE_GUN", 5, 6),
            unit(3, "UNIT_WARRIOR", 6, 6),
        ],
        rivals: vec![StateRival {
            player: 1,
            at_war: true,
            units: vec![robot],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let defenses = |m: &LiveMirror| {
        let game = &m.game;
        let id = m.foreign_uid_of[&77];
        let pos = game.units[&id].pos;
        let ranged = |attacker| {
            game.ranged_strike_strengths(m.uid_of[&attacker], id, pos)
                .unwrap()
                .1
        };
        let melee = game.melee_exchange_strengths(m.uid_of[&3], id).unwrap().1;
        [ranged(1), ranged(2), melee]
    };
    // Expansion2_Units.xml:41. With no alliance or wounds, the Robot's
    // 90 anti-air and 130 combat are also what a legacy board derives.
    let full = defenses(&mirror);
    assert_eq!(full, [90.0, 130.0, 130.0]);
    for (flag, pin) in [(None, None), (Some(false), Some(false)), (Some(true), None)] {
        state.frame += 1;
        state.rivals[0].units[0].embarked = flag;
        mirror.sync(&snapshot, &state, 0);
        let robot = &mirror.game.units[&mirror.foreign_uid_of[&77]];
        assert_eq!(robot.host_embarked, pin.map(|f| (robot.pos, f)));
        assert_eq!(defenses(&mirror), full);
    }
}

#[cfg(any())]
fn a_robot_fires_from_water_and_a_transported_catapult_stays_embarked() {
    let snapshot = coast();
    let mut state = StateSnapshot {
        turn: 181,
        units: vec![
            StateUnit {
                embarked: Some(true),
                ..unit(1, "UNIT_GIANT_DEATH_ROBOT", 5, 5)
            },
            StateUnit {
                embarked: Some(true),
                ..unit(2, "UNIT_CATAPULT", 6, 5)
            },
        ],
        rivals: vec![StateRival {
            player: 1,
            at_war: true,
            units: vec![unit(3, "UNIT_WARRIOR", 5, 6)],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut mirror = LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let fire = |m: &mut LiveMirror, id| {
        let target = m.game.units[&m.foreign_uid_of[&3]].pos;
        m.game.apply(
            0,
            &Action::Ranged {
                unit: m.uid_of[&id],
                target,
            },
        )
    };
    assert_eq!(
        fire(&mut mirror, 2).unwrap_err(),
        "cannot attack while embarked"
    );
    fire(&mut mirror, 1).unwrap();
    state.frame += 1;
    state.units[1].embarked = Some(false);
    mirror.sync(&snapshot, &state, 0);
    for id in [1, 2] {
        assert!(!mirror
            .game
            .is_embarked(&mirror.game.units[&mirror.uid_of[&id]]));
    }
}
