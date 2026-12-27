use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn point_blank_barbarian_dodge_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("point-blank-barbarian-dodge-saves-builders", |ai| {
        ai.point_blank_barbarian_dodge_saves_builders
    });
}

fn dodge_board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 78_303, 250, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let _cap = g.found_city_for(0, (6, 6), None);
    let builder = g.spawn_test_unit("builder", 0, (7, 6));
    let barb_pid = g.barb_pid.expect("barbarian seat");
    let _raider = g.spawn_test_unit("warrior", barb_pid, (8, 6));
    (g, builder, (6, 6))
}

#[test]
fn adjacent_barbarian_triggers_immediate_retreat_into_city_and_frozen_stays_unchanged() {
    let (mut g, builder, city_pos) = dodge_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_point_blank_barbarian_dodge_saves_builders();

    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.builder_point_blank_barbarian_dodge(&mut frozen_g, 0, builder),
        None
    );
    assert_eq!(frozen_g.units[&builder].pos, (7, 6));

    assert_eq!(
        ai.builder_point_blank_barbarian_dodge(&mut g, 0, builder),
        Some(true)
    );
    assert_eq!(
        g.units[&builder].pos, city_pos,
        "Builder should step back into the safe City Center"
    );
}

#[test]
fn distant_barbarian_does_not_freeze_builder() {
    let mut g = Game::new_full(2, 24, 16, 78_304, 250, 0, true);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let _cap = g.found_city_for(0, (6, 6), None);
    let builder = g.spawn_test_unit("builder", 0, (7, 6));
    let barb_pid = g.barb_pid.expect("barbarian seat");
    // 3 tiles away: must NOT trigger point-blank dodge.
    let _raider = g.spawn_test_unit("warrior", barb_pid, (10, 6));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_point_blank_barbarian_dodge_saves_builders();
    assert_eq!(
        ai.builder_point_blank_barbarian_dodge(&mut g, 0, builder),
        None
    );
}
