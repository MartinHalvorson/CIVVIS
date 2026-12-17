use super::super::*;

/// Three players on open grassland: player 0 holds a city at (5, 4) and a
/// Builder at (5, 5); player 1 is a major at war with us whose Warrior
/// stands at (12, 5); player 2 is the barbarians, whose Warrior stands at
/// (5, 12). A Scout of ours stands beside each, so both are in sight (the
/// reach counts only seen units and their remembered sightings). The seat runs the live lessons with
/// `builders-work-through-raiders`, as the live genome does.
fn fronts() -> (Game, AdvancedAi, u32, Pos, Pos) {
    let mut game = Game::new_full(3, 24, 18, 43_252_000, 150, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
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
    game.spawn_test_unit("warrior", 2, raider);
    game.spawn_test_unit("scout", 0, (12, 3));
    game.spawn_test_unit("scout", 0, (5, 14));
    let builder = game.spawn_test_unit("builder", 0, (5, 5));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_live_bridge();
    ai.enable_builders_work_through_raiders();
    assert!(
        ai.live_settler_capture_lessons,
        "the live bridge carries the lessons"
    );
    (game, ai, builder, major, raider)
}

#[test]
fn builders_dodge_the_war_reach_is_opt_in() {
    let bare = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(
        !bare.builders_dodge_the_war_reach,
        "the gene stays opt-in off the default genome"
    );
    // Each batch publication can move the gene in or out of the default
    // genome (in at #8048, out at the 2026-12-17 batch), so the live seat is
    // held to the generated genome rather than to one of its states.
    let (_, mut ai, _, _, _) = fronts();
    assert_eq!(
        ai.builders_dodge_the_war_reach,
        crate::ai::advanced::gene_ledger::deployment_default_on("builders-dodge-the-war-reach"),
        "the live seat carries the gene exactly when the default genome does"
    );
    ai.builders_dodge_the_war_reach = false;
    assert!(
        !ai.builder_reach_safety_on(),
        "off, the live Builder answers no reach (builders-work-through-raiders)"
    );
}

/// On, the Builder's reach holds the major at war and leaves the raider out;
/// the Settler's reach still holds both.
#[test]
fn the_builder_reach_holds_the_war_and_leaves_the_raiders() {
    let (game, mut ai, _, major, raider) = fronts();
    ai.enable_builders_dodge_the_war_reach();
    assert!(ai.builder_reach_safety_on());
    assert!(ai.builder_reach_is_war_only());
    let builder_reach = |at: Pos| ai.builder_reach(&game, 0, at, 10);
    assert!(
        builder_reach(major).covers(&game, major),
        "the major's warrior is in it"
    );
    assert!(
        !builder_reach(raider).covers(&game, raider),
        "the barbarian raider is not: builders-work-through-raiders stands"
    );
    let settler_reach = |at: Pos| ai.barbarian_reach(&game, 0, at, 10);
    assert!(settler_reach(major).covers(&game, major));
    assert!(
        settler_reach(raider).covers(&game, raider),
        "the Settler keeps every lesson"
    );
}

/// At peace with the major the Builder's reach is empty.
#[test]
fn at_peace_the_builder_reach_is_empty() {
    let (mut game, mut ai, _, _, _) = fronts();
    ai.enable_builders_dodge_the_war_reach();
    game.at_war.remove(&(0, 1));
    game.at_war.remove(&(1, 0));
    assert!(ai.builder_reach(&game, 0, (12, 5), 10).is_empty());
}

/// Where another switch already gives the Builder the full reach, the gene
/// does not narrow it.
#[test]
fn the_full_reach_is_never_narrowed() {
    let (game, mut ai, _, _, raider) = fronts();
    ai.enable_builders_dodge_the_war_reach();
    ai.enable_civilian_out_of_reach();
    assert!(!ai.builder_reach_is_war_only());
    assert!(ai.builder_reach(&game, 0, raider, 10).covers(&game, raider));
}

/// A Builder standing inside the major's reach leaves it before it takes a
/// job, to a tile the major cannot reach next turn. Off, the live seat never
/// runs this flee for a Builder (`builder_reach_safety_on` is false).
#[test]
fn a_builder_inside_the_war_reach_leaves_it_first() {
    let (mut game, mut ai, builder, _, _) = fronts();
    let start = (10, 5);
    game.remove_unit(builder);
    let builder = game.spawn_test_unit("builder", 0, start);
    ai.enable_builders_dodge_the_war_reach();
    assert!(
        ai.builder_reach(&game, 0, start, 10).covers(&game, start),
        "fixture: the Builder stands in the major's reach"
    );
    assert_eq!(ai.civilian_flee_step(&mut game, 0, builder), Some(true));
    let after = game.units[&builder].pos;
    assert_ne!(after, start);
    assert!(
        !ai.builder_reach(&game, 0, after, 10).covers(&game, after),
        "it stops out of the major's reach"
    );
}

/// A Builder beside a barbarian raider keeps working:
/// `builders-work-through-raiders` stands under the gene.
#[test]
fn a_builder_beside_a_raider_stays() {
    let (mut game, mut ai, builder, _, raider) = fronts();
    let start = (5, 10);
    game.remove_unit(builder);
    let builder = game.spawn_test_unit("builder", 0, start);
    ai.enable_builders_dodge_the_war_reach();
    assert!(
        ai.barbarian_reach(&game, 0, start, 10).covers(&game, start),
        "fixture: the raider could take this Builder"
    );
    let _ = raider;
    assert_eq!(ai.civilian_flee_step(&mut game, 0, builder), None);
    assert_eq!(game.units[&builder].pos, start);
}
