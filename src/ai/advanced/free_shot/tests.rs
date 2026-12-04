//! `free-shot-is-taken`.
use super::*;
use crate::ai::advanced::civilian_coordination::BuilderSupport;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::name;

/// A flat plain with our city, barbarians at war with us, and no units. The
/// tile `front` has a full three-ring disk; the city stands two tiles off.
fn field() -> (Game, Pos, Pos, usize) {
    let mut g = Game::new_full(2, 20, 14, 91_633, 80, 0, true);
    let barbarian = g.barb_pid.expect("a barbarian seat");
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.hills = false;
        tile.road = 0;
    }
    g.at_war.insert((0, barbarian));
    g.at_war.insert((barbarian, 0));
    g.current = 0;
    let front = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| g.wdisk(*position, 3).len() == 37)
        .expect("an inland tile");
    let refuge = g
        .wdisk(front, 2)
        .into_iter()
        .find(|position| g.wdist(*position, front) == 2)
        .expect("a tile two off");
    g.found_city_for(0, refuge, Some("Refuge".to_string()));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    (g, front, refuge, barbarian)
}

/// A tile at exactly `distance` from `front`, as far from the city as the
/// ring allows.
fn ring(g: &Game, front: Pos, refuge: Pos, distance: i32) -> Pos {
    g.wdisk(front, distance)
        .into_iter()
        .filter(|position| g.wdist(*position, front) == distance)
        .max_by_key(|position| (g.wdist(*position, refuge), *position))
        .expect("a tile on the ring")
}

fn peace_plan(g: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    }
}

/// An Archer of ours on `front`, reserved as a Builder's guard so the ladder
/// only holds it, and a barbarian Warrior two tiles off.
fn guard_and_raider(hp: i32, raider_hp: i32) -> (Game, AdvancedAi, u32, u32) {
    let (mut g, front, refuge, barbarian) = field();
    let archer = g.spawn_test_unit("archer", 0, front);
    let raider = g.spawn_test_unit("warrior", barbarian, ring(&g, front, refuge, 2));
    g.units.get_mut(&archer).unwrap().hp = hp;
    g.units.get_mut(&raider).unwrap().hp = raider_hp;
    // The host exports a spent enemy; it refreshes before its reply.
    g.units.get_mut(&raider).unwrap().moves_left = 0.0;
    let mut ai = AdvancedAi::new();
    ai.builder_support
        .insert(archer, BuilderSupport::posed(archer, front));
    ai.open_unit_orders(&g, 0);
    (g, ai, archer, raider)
}

#[test]
fn the_gene_ships_off_and_is_registered() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.free_shot_is_taken);
    let gene = super::super::GENES
        .iter()
        .find(|gene| gene.tag == "free-shot-is-taken")
        .expect("the gene is registered");
    (gene.enable)(&mut ai);
    assert!(ai.free_shot_is_taken);
    (gene.disable)(&mut ai);
    assert!(!ai.free_shot_is_taken);
}

/// The defect: a shooter a non-tactical branch claims only holds, with a
/// legal shot two tiles off. This test fails without the gene's step.
#[test]
fn a_guard_that_would_only_hold_fires_first() {
    let (mut off_board, mut off, archer, raider) = guard_and_raider(100, 100);
    let plan = peace_plan(&off_board);
    assert!(
        !AdvancedAi::free_shots_on_offer(&off_board, 0, archer).is_empty(),
        "the fixture offers a legal shot"
    );
    off.credited_military_step(&mut off_board, 0, archer, &plan, false);
    assert_eq!(
        off_board.units[&raider].hp, 100,
        "gene off: the guard holds its fire"
    );
    assert_eq!(off_board.units[&archer].attacks_left, 1);

    let (mut on_board, mut on, archer, raider) = guard_and_raider(100, 100);
    on.enable_free_shot_is_taken();
    assert!(on.credited_military_step(&mut on_board, 0, archer, &plan, false));
    assert!(on_board.units[&raider].hp < 100, "gene on: the shot lands");
    assert_eq!(on_board.units[&archer].attacks_left, 0);
    assert_eq!(
        on_board.players[0].counters.get("free_shot:fired"),
        Some(&1)
    );
    assert_eq!(on_board.players[0].counters.get("free_shot:kills"), None);
    assert_eq!(
        on.last_order_step(archer),
        Some(OrderStep::TacticalAttack),
        "the shot is credited to a named step"
    );
}

#[test]
fn a_resting_wounded_guard_keeps_its_heal_unless_the_shot_kills() {
    let (mut g, mut ai, archer, raider) = guard_and_raider(30, 100);
    let plan = peace_plan(&g);
    ai.enable_free_shot_is_taken();
    ai.credited_military_step(&mut g, 0, archer, &plan, false);
    assert_eq!(
        g.units[&raider].hp, 100,
        "a wounded shooter at rest heals instead"
    );
    assert_eq!(g.players[0].counters.get("free_shot:fired"), None);

    let (mut g, mut ai, archer, raider) = guard_and_raider(30, 1);
    ai.enable_free_shot_is_taken();
    ai.credited_military_step(&mut g, 0, archer, &plan, false);
    assert!(
        !g.units.contains_key(&raider),
        "a kill is taken at any health"
    );
    assert_eq!(g.players[0].counters.get("free_shot:kills"), Some(&1));
}

/// A shooter the ladder already fires with is left to the ladder: the two
/// boards end the same and the gene counts nothing.
#[test]
fn a_shot_the_ladder_takes_itself_is_left_to_the_ladder() {
    let build = || {
        let (mut g, front, refuge, barbarian) = field();
        let archer = g.spawn_test_unit("archer", 0, front);
        let raider = g.spawn_test_unit("warrior", barbarian, ring(&g, front, refuge, 2));
        g.units.get_mut(&raider).unwrap().hp = 1;
        g.units.get_mut(&raider).unwrap().moves_left = 0.0;
        let mut ai = AdvancedAi::new();
        ai.open_unit_orders(&g, 0);
        (g, ai, archer, raider)
    };
    let (mut off_board, mut off, archer, raider) = build();
    let plan = peace_plan(&off_board);
    off.credited_military_step(&mut off_board, 0, archer, &plan, false);
    if off_board.units.contains_key(&raider) {
        // The ladder did not take this kill on its own, so there is nothing
        // to leave to it: the gene must take it instead.
        let (mut on_board, mut on, archer, raider) = build();
        on.enable_free_shot_is_taken();
        on.credited_military_step(&mut on_board, 0, archer, &plan, false);
        assert!(!on_board.units.contains_key(&raider));
        assert_eq!(
            on_board.players[0].counters.get("free_shot:kills"),
            Some(&1)
        );
        return;
    }
    let (mut on_board, mut on, archer, raider) = build();
    on.enable_free_shot_is_taken();
    on.credited_military_step(&mut on_board, 0, archer, &plan, false);
    assert!(!on_board.units.contains_key(&raider));
    assert_eq!(
        on_board.players[0].counters.get("free_shot:fired"),
        None,
        "the ladder's own blow is not the gene's"
    );
    assert_eq!(on_board.units[&archer].pos, off_board.units[&archer].pos);
}

#[test]
fn the_verdict_reads_the_three_cases() {
    let base = Standing {
        kills: false,
        survives: true,
        holds: false,
        hp: 100,
        rested: true,
        guard: false,
    };
    // A kill the shooter survives is always taken.
    assert!(free_shot_verdict(Standing {
        kills: true,
        hp: 10,
        guard: true,
        ..base
    }));
    // A kill that gets a walking shooter killed is not.
    assert!(!free_shot_verdict(Standing {
        kills: true,
        survives: false,
        ..base
    }));
    // Holding here anyway: the shot is free whatever the reply.
    assert!(free_shot_verdict(Standing {
        holds: true,
        survives: false,
        ..base
    }));
    assert!(free_shot_verdict(Standing {
        holds: true,
        guard: true,
        ..base
    }));
    // ...unless the unit is resting under the line.
    assert!(!free_shot_verdict(Standing {
        holds: true,
        hp: 49,
        ..base
    }));
    assert!(free_shot_verdict(Standing {
        holds: true,
        hp: 49,
        rested: false,
        ..base
    }));
    assert!(free_shot_verdict(Standing {
        holds: true,
        hp: 49,
        kills: true,
        survives: false,
        ..base
    }));
    // Before a walk: healthy, safe and not a bound guard.
    assert!(free_shot_verdict(base));
    assert!(!free_shot_verdict(Standing {
        survives: false,
        ..base
    }));
    assert!(!free_shot_verdict(Standing { hp: 49, ..base }));
    assert!(!free_shot_verdict(Standing {
        guard: true,
        ..base
    }));
}
