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

#[cfg(any())]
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
#[cfg(any())]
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
    assert!(!off_board.units[&archer].acted);

    let (mut on_board, mut on, archer, raider) = guard_and_raider(100, 100);
    on.enable_free_shot_is_taken();
    assert!(on.credited_military_step(&mut on_board, 0, archer, &plan, false));
    assert!(on_board.units[&raider].hp < 100, "gene on: the shot lands");
    assert!(on_board.units[&archer].acted);
    assert_eq!(
        on.last_order_step(archer),
        Some(OrderStep::TacticalAttack),
        "the shot is credited to a named step"
    );
}

#[cfg(any())]
fn a_resting_wounded_guard_keeps_its_heal_unless_the_shot_kills() {
    let (mut g, mut ai, archer, raider) = guard_and_raider(30, 100);
    let plan = peace_plan(&g);
    ai.enable_free_shot_is_taken();
    assert_eq!(ai.free_shot_step(&mut g, 0, archer, &plan, false), None);
    assert_eq!(
        g.units[&raider].hp, 100,
        "a wounded shooter at rest heals instead"
    );
    assert!(!g.units[&archer].acted);

    let (mut g, mut ai, archer, raider) = guard_and_raider(30, 1);
    ai.enable_free_shot_is_taken();
    assert_eq!(
        ai.free_shot_step(&mut g, 0, archer, &plan, false),
        Some(true)
    );
    assert!(
        !g.units.contains_key(&raider),
        "a kill is taken at any health"
    );
}

/// With the gene off the step is not read at all.
#[cfg(any())]
fn the_step_is_silent_with_the_gene_off() {
    let (mut g, mut ai, archer, raider) = guard_and_raider(100, 1);
    let plan = peace_plan(&g);
    assert_eq!(ai.free_shot_step(&mut g, 0, archer, &plan, false), None);
    assert!(g.units.contains_key(&raider));
    assert!(!g.units[&archer].acted);
}

/// A shooter the ladder fires with on its own is left to the ladder: the
/// step answers `None` and touches nothing. Where the ladder would not have
/// fired in this position, the step takes the kill instead.
#[cfg(any())]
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
    for _ in 0..8 {
        if off_board.units[&archer].moves_left <= 0.0
            || !off.credited_military_step(&mut off_board, 0, archer, &plan, false)
        {
            break;
        }
    }
    let ladder_fired = off_board.units[&archer].acted;

    let (mut on_board, mut on, archer, raider_on) = build();
    assert_eq!(raider, raider_on);
    on.enable_free_shot_is_taken();
    let step = on.free_shot_step(&mut on_board, 0, archer, &plan, false);
    if ladder_fired {
        assert_eq!(step, None, "the ladder's own blow is not the gene's");
        assert!(on_board.units.contains_key(&raider));
        assert!(!on_board.units[&archer].acted);
    } else {
        assert_eq!(step, Some(true));
        assert!(!on_board.units.contains_key(&raider));
    }
}

#[cfg(any())]
fn the_verdict_reads_the_three_cases() {
    let base = Standing {
        kills: false,
        survives: true,
        holds: false,
        hp: 100,
        rested: true,
        bound: false,
        damage: 30,
    };
    // A kill the shooter survives is always taken.
    assert!(free_shot_verdict(Standing {
        kills: true,
        hp: 10,
        bound: true,
        ..base
    }));
    // A kill that gets a walking shooter killed is not.
    assert!(!free_shot_verdict(Standing {
        kills: true,
        survives: false,
        ..base
    }));
    // Holding here anyway: the shot is free whatever the reply or its size.
    assert!(free_shot_verdict(Standing {
        holds: true,
        survives: false,
        damage: 1,
        ..base
    }));
    assert!(free_shot_verdict(Standing {
        holds: true,
        bound: true,
        ..base
    }));
    // ...unless the unit is resting under the line.
    assert!(!free_shot_verdict(Standing {
        holds: true,
        hp: FREE_SHOT_RESTING_HP - 1,
        ..base
    }));
    assert!(free_shot_verdict(Standing {
        holds: true,
        hp: FREE_SHOT_RESTING_HP - 1,
        rested: false,
        ..base
    }));
    assert!(free_shot_verdict(Standing {
        holds: true,
        hp: FREE_SHOT_RESTING_HP - 1,
        kills: true,
        survives: false,
        ..base
    }));
    // In place of a walk: healthy, safe, a real blow, and a walk a shot may
    // replace.
    assert!(free_shot_verdict(base));
    assert!(!free_shot_verdict(Standing {
        survives: false,
        ..base
    }));
    assert!(!free_shot_verdict(Standing {
        hp: FREE_SHOT_RESTING_HP - 1,
        ..base
    }));
    assert!(!free_shot_verdict(Standing {
        bound: true,
        ..base
    }));
    assert!(!free_shot_verdict(Standing {
        damage: FREE_SHOT_WALK_DAMAGE - 1,
        ..base
    }));
    assert!(free_shot_verdict(Standing {
        damage: FREE_SHOT_WALK_DAMAGE,
        ..base
    }));
}

#[cfg(any())]
fn best_free_shot_prioritizes_siege_engine_pressing_our_walled_city() {
    let (mut g, front, refuge, barbarian) = field();
    let cid = g.city_at(refuge).expect("our city");
    g.cities.get_mut(&cid).unwrap().wall_hp = 100;
    let archer = g.spawn_test_unit("archer", 0, front);
    // Place an enemy Warrior and an enemy Catapult both within range 2 of the
    // Archer and within 3 tiles of our walled city. Neither dies in one shot.
    let mut ring2: Vec<Pos> = g
        .wring(front, 2)
        .into_iter()
        .filter(|pos| {
            *pos != refuge && g.wdist(*pos, refuge) <= 3 && g.line_of_sight_from(front, *pos)
        })
        .collect();
    ring2.sort();
    assert!(ring2.len() >= 2);
    let _warrior = g.spawn_test_unit("warrior", barbarian, ring2[0]);
    let catapult = g.spawn_test_unit("catapult", barbarian, ring2[1]);
    let shots = AdvancedAi::free_shots_on_offer(&g, 0, archer);
    let best = AdvancedAi::best_free_shot(&g, 0, shots).expect("best free shot");
    assert_eq!(
        best.target, g.units[&catapult].pos,
        "free shot should prioritize enemy siege engine threatening our walled city"
    );
}

#[cfg(any())]
fn incoming_damage_from_accounts_for_river_crossing_defense() {
    let (mut g, front, _, barbarian) = field();
    let defender = g.spawn_test_unit("warrior", 0, front);
    let adj = g.nbrs(front)[0];
    let attacker = g.spawn_test_unit("warrior", barbarian, adj);
    let open_damage =
        crate::ai::BasicAi::incoming_damage_from(&g, 0, defender, front, std::iter::once(attacker))
            .total;
    let _ = g.map.set_river_edge(adj, front, true);
    let river_damage =
        crate::ai::BasicAi::incoming_damage_from(&g, 0, defender, front, std::iter::once(attacker))
            .total;
    assert!(
        river_damage < open_damage - 2.0,
        "melee threat across a river edge should be priced lower than open ground: open={open_damage:.1}, river={river_damage:.1}"
    );
}
