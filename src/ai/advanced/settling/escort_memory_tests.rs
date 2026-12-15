use super::*;
use crate::game::HostUnitFacts;

const HERE: Pos = (4, 6);
const LAST_SEEN: Pos = (6, 6);
const HOSTILE: i64 = 1_769_491;

fn foggy_march() -> (Game, AdvancedAi, u32, u32) {
    let mut game = Game::new_full(2, 24, 18, 9143285, 250, 0, false);
    game.current = 0;
    game.turn = 34;
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    game.clear_mirror_cities();
    game.barb_camps.clear();
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.owner_city = None;
        tile.river_edges = [false; 6];
    }
    let settler = game.spawn_test_unit("settler", 0, HERE);
    let guard = game.spawn_test_unit("archer", 0, HERE);
    Arc::make_mut(&mut game.host_unit_facts).insert(
        settler,
        HostUnitFacts {
            civ6_id: Some(655364),
            ..Default::default()
        },
    );
    let mut ai = AdvancedAi::new();
    ai.enable_live_formationless_settler_shadow();
    ai.enable_live_settler_capture_lessons();
    ai.enable_hostile_memory_3();
    ai.bind_settler_guard(&game, settler, guard);
    ai.hostile_last_seen.insert(
        HOSTILE,
        RememberedHostile {
            pos: LAST_SEEN,
            when: game.turn - 2,
            owner: 1,
            kind: crate::name!("horseman"),
        },
    );
    (game, ai, settler, guard)
}

#[cfg(any())]
fn a_recent_raider_keeps_the_guard_until_the_extra_look_expires() {
    let (mut game, mut ai, settler, guard) = foggy_march();
    assert!(ai.settler_needs_its_recent_guard(&game, 0, settler));
    ai.stacked_escort_pace(&mut game, 0, settler);
    assert_eq!(ai.settler_guards.get(&settler), Some(&guard));
    game.turn += 1;
    assert!(ai
        .barbarian_reach(&game, 0, HERE, SETTLER_ESCORT_THREAT_RADIUS)
        .covers(&game, HERE));
    assert!(!ai.settler_needs_its_recent_guard(&game, 0, settler));
    ai.stacked_escort_pace(&mut game, 0, settler);
    assert!(!ai.settler_guards.contains_key(&settler));
}

#[cfg(any())]
fn a_fresh_sighting_supersedes_its_own_projection() {
    let (mut game, ai, settler, _) = foggy_march();
    let horse = game.spawn_test_unit("horseman", 1, (5, 6));
    Arc::make_mut(&mut game.host_unit_facts).insert(
        horse,
        HostUnitFacts {
            civ6_id: Some(HOSTILE),
            ..Default::default()
        },
    );
    let reach = ai.barbarian_reach(&game, 0, HERE, SETTLER_ESCORT_THREAT_RADIUS);
    assert!(reach.covers(&game, HERE));
    assert!(!reach.covers_from_fog(&game, HERE));
    assert!(!ai.settler_needs_its_recent_guard(&game, 0, settler));
}

#[cfg(any())]
fn the_guard_can_follow_a_single_step_before_the_host_refreshes() {
    let (mut game, mut ai, settler, guard) = foggy_march();
    game.units.get_mut(&guard).unwrap().moves_left = 2.0;
    game.units.get_mut(&settler).unwrap().moves_left = 2.0;
    let next = (5, 6);
    game.apply(
        0,
        &Action::Move {
            unit: settler,
            to: next,
        },
    )
    .unwrap();
    assert!(game.units[&settler].moved);
    assert!(game.units[&settler].moves_left > 0.0);
    assert!(ai.settler_needs_its_recent_guard(&game, 0, settler));
    // A spent guard on the previous tile has no step to coordinate.
    game.units.get_mut(&guard).unwrap().moves_left = 0.0;
    assert!(!ai.settler_needs_its_recent_guard(&game, 0, settler));
    game.units.get_mut(&guard).unwrap().moves_left = 2.0;
    assert_eq!(ai.stacked_guard_step(&mut game, 0, guard), Some(true));
    assert_eq!(game.units[&guard].pos, next);
    ai.settler_guards.clear();
    assert!(!ai.settler_needs_its_recent_guard(&game, 0, settler));
}

#[cfg(any())]
fn no_extra_wait_for_a_missing_or_distant_guard_or_an_evaluator_board() {
    let (mut game, mut ai, settler, guard) = foggy_march();
    game.relocate(guard, (2, 6));
    assert!(!ai.settler_needs_its_recent_guard(&game, 0, settler));
    game.relocate(guard, HERE);
    ai.disable_live_settler_capture_lessons();
    assert!(!ai.settler_needs_its_recent_guard(&game, 0, settler));
    ai.enable_live_settler_capture_lessons();
    assert!(ai.settler_needs_its_recent_guard(&game, 0, settler));
    Arc::make_mut(&mut game.host_unit_facts).clear();
    assert!(!ai.settler_needs_its_recent_guard(&game, 0, settler));
}
