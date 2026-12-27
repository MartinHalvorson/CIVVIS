use super::super::*;

/// Open grassland fixture matching `builders_dodge_the_war_reach/tests.rs`:
/// player 0 has a city at (5, 4) and a Builder at (5, 5); player 1 is a major
/// at war with a Warrior at (12, 5); player 2 is barbarians with a Warrior at
/// (5, 12). Scouts give visibility over both hostiles.
fn barbarian_fronts() -> (Game, AdvancedAi, u32, Pos, Pos, u32, u32) {
    let mut game = Game::new_full(3, 24, 18, 43_252_127, 150, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    game.current = 0;
    let founder = game.spawn_test_unit("settler", 0, (5, 4));
    game.apply(0, &Action::FoundCity { unit: founder }).unwrap();
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.players[2].is_barbarian = true;
    game.barb_pid = Some(2);
    game.record_contact(0, 1);
    for pair in [(0, 1), (1, 0), (0, 2), (2, 0)] {
        game.at_war.insert(pair);
    }
    let major = (12, 5);
    let raider = (5, 12);
    game.spawn_test_unit("warrior", 1, major);
    let barb_uid = game.spawn_test_unit("warrior", 2, raider);
    game.spawn_test_unit("scout", 0, (12, 3));
    let barb_scout = game.spawn_test_unit("scout", 0, (5, 14));
    let builder = game.spawn_test_unit("builder", 0, (5, 5));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_live_bridge();
    ai.enable_builders_work_through_raiders();
    ai.enable_builders_dodge_the_war_reach();
    (game, ai, builder, major, raider, barb_uid, barb_scout)
}

#[test]
fn off_by_default_and_legacy_and_frozen_rival_are_unchanged() {
    let (game, ai, _, major, raider, _, _) = barbarian_fronts();
    assert!(!ai.builders_dodge_visible_barbarians);
    assert!(!ai.builder_dodges_visible_barbarians());
    assert!(ai.builder_reach(&game, 0, major, 10).covers(&game, major));
    assert!(
        !ai.builder_reach(&game, 0, raider, 10).covers(&game, raider),
        "off by default: barbarian raiders stay out of builder_reach"
    );

    let legacy = AdvancedAi::legacy();
    assert!(!legacy.builder_dodges_visible_barbarians());

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_builders_dodge_visible_barbarians();
    frozen.set_rival_rules_frozen();
    assert!(!frozen.builder_dodges_visible_barbarians());
}

#[test]
fn visible_barbarian_enters_builder_reach_while_fogged_or_remembered_barbarian_does_not() {
    let (mut game, mut ai, _, major, raider, barb_uid, barb_scout) = barbarian_fronts();
    ai.enable_builders_dodge_visible_barbarians();
    assert!(ai.builder_reach_safety_on());

    // Both the visible major and visible barbarian warrior are in reach.
    assert!(
        ai.builder_reach(&game, 0, major, 10).covers(&game, major),
        "at-war major stays in builder_reach"
    );
    assert!(
        ai.builder_reach(&game, 0, raider, 10).covers(&game, raider),
        "currently visible barbarian enters builder_reach"
    );

    // Record the barbarian in hostile_last_seen, then remove our spotter so
    // the barbarian drops into fog. Remembered barbarian sightings must NOT
    // re-enter builder_reach (zero fog-memory paralysis).
    ai.observe_turn_start_hostiles(&game, 0);
    assert!(
        !ai.hostile_last_seen.is_empty(),
        "fixture: hostile memory recorded the visible hostiles"
    );
    game.remove_unit(barb_scout);
    let visible = ai.battlefront_visibility(&game, 0);
    assert!(
        !game.sees(&visible, raider),
        "fixture: barbarian tile is now in fog"
    );
    assert!(
        !ai.builder_reach(&game, 0, raider, 10).covers(&game, raider),
        "fogged/remembered barbarian must stay out of builder_reach"
    );
    // Even if the barbarian left g.units (live host mirror drops fogged units),
    // hostile_last_seen must not re-add it.
    game.remove_unit(barb_uid);
    assert!(
        !ai.builder_reach(&game, 0, raider, 10).covers(&game, raider),
        "remembered-only barbarian must never paralyze Builders"
    );
    // At-war major remains covered.
    assert!(ai.builder_reach(&game, 0, major, 10).covers(&game, major));
}

#[test]
fn builder_standing_in_visible_barbarian_reach_flees_to_safety() {
    let (mut game, mut ai, builder, _, raider, _, _) = barbarian_fronts();
    let start = (5, 10);
    game.remove_unit(builder);
    let builder = game.spawn_test_unit("builder", 0, start);
    ai.enable_builders_dodge_visible_barbarians();

    assert!(
        ai.builder_reach(&game, 0, start, 10).covers(&game, start),
        "fixture: Builder at {start:?} is in capture reach of visible raider at {raider:?}"
    );
    assert_eq!(
        ai.builder_flee_or_spend_last_charge(&mut game, 0, builder, GrandStrategy::Science),
        Some(true)
    );
    let after = game.units[&builder].pos;
    assert_ne!(after, start);
    assert!(
        !ai.builder_reach(&game, 0, after, 10).covers(&game, after),
        "Builder escaped outside the visible barbarian's capture reach"
    );
}

#[test]
fn exposed_last_charge_builder_on_target_tile_finishes_improvement_instead_of_abandoning() {
    let (mut game, mut ai, builder, _, _, _, _) = barbarian_fronts();
    let city_id = game.player_city_ids(0)[0];
    let target = (5, 5);
    assert!(game.cities[&city_id].owned_tiles.contains(&target));
    // Place a visible barbarian warrior within capture reach of (5, 5).
    game.spawn_test_unit("warrior", 2, (5, 7));
    game.units.get_mut(&builder).unwrap().charges = 1;
    ai.enable_builders_dodge_visible_barbarians();
    ai.builder_targets.insert(builder, target);

    assert!(
        ai.builder_reach(&game, 0, target, 10).covers(&game, target),
        "fixture: Builder on {target:?} is inside visible barbarian reach"
    );
    assert_eq!(
        ai.builder_flee_or_spend_last_charge(&mut game, 0, builder, GrandStrategy::Science),
        Some(true)
    );
    assert!(
        !game.units.contains_key(&builder),
        "last charge was consumed so the Builder cannot be captured"
    );
    assert!(
        game.map.tiles[&target].improvement.is_some(),
        "tile gained its permanent improvement from the final charge"
    );
}

#[test]
fn standalone_mode_without_war_reach_still_dodges_visible_barbarians_only() {
    let (mut game, mut ai, _, major, raider, _, barb_scout) = barbarian_fronts();
    ai.disable_builders_dodge_the_war_reach();
    ai.enable_builders_dodge_visible_barbarians();
    assert!(ai.builder_reach_safety_on());
    assert!(
        ai.builder_reach(&game, 0, raider, 10).covers(&game, raider),
        "visible barbarian is dodged even if builders-dodge-the-war-reach is off"
    );
    assert!(
        !ai.builder_reach(&game, 0, major, 10).covers(&game, major),
        "without war-reach gene, standalone mode stays scoped to visible barbarians"
    );
    game.remove_unit(barb_scout);
    assert!(
        !ai.builder_reach(&game, 0, raider, 10).covers(&game, raider),
        "fogged barbarian is ignored in standalone mode too"
    );
}
