//! Unit tests for planning-seat Settler-Guard pin-breaking (`siege_response.rs`
//! and `settling.rs`).

use super::{tests::open_ring, tests::siege_board, *};
use crate::ai::advanced::VictoryTarget;

#[test]
fn planning_field_melee_guard_chips_pinning_slinger_without_uncovering_settler() {
    let (mut game, _cid, home) = siege_board(90_301);
    let barb = game.barb_pid.expect("a barbarian seat");
    let field = open_ring(&game, home, 2)[0];
    let settler = game.spawn_test_unit("settler", 0, field);
    let guard = game.spawn_test_unit("warrior", 0, field);
    let beside = open_ring(&game, field, 1)
        .into_iter()
        .find(|pos| game.city_at(*pos).is_none())
        .expect("open ground beside the pair");
    let slinger = game.spawn_test_unit("slinger", barb, beside);

    // Frozen/legacy seat without the opt-in gene stays passive.
    let mut legacy = AdvancedAi::legacy();
    legacy.settler_guards.insert(settler, guard);
    let mut frozen = game.clone();
    assert_eq!(
        legacy.stacked_guard_step(&mut frozen, 0, guard),
        Some(false)
    );
    assert_eq!(frozen.units[&slinger].hp, 100);

    // Planning seat breaks the pin even with the opt-in gene off: the initial
    // strike is safely non-lethal (`dealt * 1.25 < 100`) so the Warrior stays
    // stacked on top of the Settler while wounding the pinning Slinger.
    let mut planning = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!planning.guard_breaks_the_pin);
    planning.settler_guards.insert(settler, guard);
    assert_eq!(planning.stacked_guard_step(&mut game, 0, guard), Some(true));
    assert!(
        game.units.get(&slinger).is_some_and(|unit| unit.hp < 100),
        "the pinning Slinger should be wounded without a premature advance"
    );
    assert_eq!(
        game.units[&guard].pos, field,
        "a guaranteed non-lethal melee chip must keep the guard stacked on the Settler"
    );
    assert_eq!(game.units[&settler].pos, field);
}

#[test]
fn planning_field_melee_guard_holds_back_potential_lethal_advance_when_second_raider_covers() {
    let (mut game, _cid, home) = siege_board(90_302);
    let barb = game.barb_pid.expect("a barbarian seat");
    let field = open_ring(&game, home, 2)[0];
    let settler = game.spawn_test_unit("settler", 0, field);
    let guard = game.spawn_test_unit("warrior", 0, field);
    let ring = open_ring(&game, field, 1);
    let mut raiders = ring
        .into_iter()
        .filter(|pos| game.city_at(*pos).is_none())
        .take(2);
    let first_pos = raiders.next().expect("first adjacent raider tile");
    let second_pos = raiders.next().expect("second adjacent raider tile");
    let wounded = game.spawn_test_unit("slinger", barb, first_pos);
    game.units.get_mut(&wounded).unwrap().hp = 35;
    let _second = game.spawn_test_unit("warrior", barb, second_pos);

    let mut planning = AdvancedAi::targeting(VictoryTarget::Culture);
    planning.settler_guards.insert(settler, guard);
    assert_eq!(
        planning.stacked_guard_step(&mut game, 0, guard),
        Some(false),
        "must not risk advancing off the Settler while a second raider can capture it"
    );
    assert_eq!(game.units[&guard].pos, field);
    assert_eq!(game.units[&wounded].hp, 35);
}

#[test]
fn planning_native_linked_ranged_escort_shoots_pinning_raider_when_stalled() {
    let (mut game, _cid, home) = siege_board(90_303);
    let barb = game.barb_pid.expect("a barbarian seat");
    let field = open_ring(&game, home, 2)[0];
    let settler = game.spawn_test_unit("settler", 0, field);
    let escort = game.spawn_test_unit("archer", 0, field);
    game.units.get_mut(&settler).unwrap().linked_to = Some(escort);
    game.units.get_mut(&escort).unwrap().linked_to = Some(settler);

    // Surround the formation with barbarian Warriors so every step is blocked
    // and the native linked escort would otherwise stall and fortify.
    let ring = open_ring(&game, field, 1);
    let mut spawned = Vec::new();
    for pos in ring {
        spawned.push(game.spawn_test_unit("warrior", barb, pos));
    }
    assert!(!spawned.is_empty());

    let mut planning = AdvancedAi::targeting(VictoryTarget::Science);
    planning.settlement_safety = true;
    // Target is across the blocked ring so safe-step cannot advance.
    let far = open_ring(&game, home, 4)[0];
    planning.settler_targets.insert(settler, far);
    let plan = crate::ai::advanced::StrategicPlan {
        strategy: crate::ai::advanced::GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
    };

    assert_eq!(
        planning.settler_escort_step(&mut game, 0, escort, &plan),
        Some(true)
    );
    assert!(
        spawned
            .iter()
            .any(|uid| game.units.get(uid).is_none_or(|u| u.hp < 100)),
        "linked ranged escort must fire at a pinning raider instead of fortifying"
    );
    assert_eq!(game.units[&escort].pos, field);
    assert_eq!(game.units[&escort].linked_to, Some(settler));
}
