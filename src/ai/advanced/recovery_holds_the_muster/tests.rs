//! `recovery-holds-the-muster`.
use super::*;
use crate::ai::advanced::objective_board::ObjectiveKey;
use crate::ai::advanced::siege_train::Siege;
use crate::name;
use crate::Pos;
use std::collections::BTreeMap;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// Two empires on open grassland, capitals at (6, 8) and (20, 8), at war,
/// every tile explored, turn 100, with an army of ours at home.
fn board() -> (Game, u32) {
    let capitals = [at(6, 8), at(20, 8)];
    let mut g = Game::new_full(2, 36, 22, 4394, 1_000, 0, false);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for (pid, pos) in capitals.iter().enumerate() {
        g.found_city_for(pid, *pos, None);
    }
    for pid in 0..2 {
        g.players[pid].met.insert(1 - pid);
        g.players[pid].explored.extend(g.map.tiles.keys().copied());
    }
    g.at_war.clear();
    g.at_war.insert((0, 1));
    g.turn = 100;
    g.current = 0;
    for (kind, pos) in [
        ("swordsman", at(8, 8)),
        ("swordsman", at(8, 9)),
        ("archer", at(7, 8)),
        ("archer", at(9, 8)),
        ("spearman", at(9, 9)),
        ("catapult", at(7, 9)),
    ] {
        let uid = g.spawn_test_unit(kind, 0, pos);
        let moves = g.unit_max_moves(uid);
        let unit = g.units.get_mut(&uid).unwrap();
        unit.moves_left = moves;
        unit.attacks_left = 1;
    }
    let target = g.city_at(at(20, 8)).expect("their capital");
    (g, target)
}

fn plan(g: &Game, target: u32, strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: Some(g.cities[&target].owner),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    }
}

fn ai(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_objective_board();
    if gene {
        ai.enable_recovery_holds_the_muster();
    }
    ai
}

/// Whether the board raised a Siege row on `target` under `strategy`.
fn siege_row(g: &Game, ai: &mut AdvancedAi, target: u32, strategy: GrandStrategy) -> bool {
    ai.rebuild_force_groups(g, 0, &plan(g, target, strategy));
    ai.objective_board()
        .rows
        .iter()
        .any(|row| row.key == ObjectiveKey::Siege(target))
}

fn siege_at(stage: SiegeStage, turn: u32) -> Siege {
    Siege {
        stage,
        taker: None,
        entered: turn,
        assessed: turn,
        posts: BTreeMap::new(),
        short_since: None,
    }
}

#[cfg(any())]
fn the_gene_ships_off_and_is_registered() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "recovery-holds-the-muster",
        |ai| ai.recovery_holds_the_muster,
    );
}

/// Live `civvis-t8-20261126T122815Z`: "will muster for Siege Brisbane"
/// under "recovery | at war and losing ground at home". With the gene off
/// the Recovery plan still raises the Siege row; with it on the row stands
/// down, and a Conquest plan keeps it.
#[cfg(any())]
fn recovery_stands_the_uninvested_siege_down() {
    let (g, target) = board();
    assert!(siege_row(
        &g,
        &mut ai(false),
        target,
        GrandStrategy::Recovery
    ));
    assert!(!siege_row(
        &g,
        &mut ai(true),
        target,
        GrandStrategy::Recovery
    ));
    assert!(siege_row(
        &g,
        &mut ai(true),
        target,
        GrandStrategy::Conquest
    ));

    let mut on = ai(true);
    assert!(!siege_row(&g, &mut on, target, GrandStrategy::Recovery));
    assert!(on.recovery_holds_the_siege(&g, target));
    assert!(!ai(false).recovery_holds_the_siege(&g, target));
}

/// The plan flips between Recovery and its lane while the war lasts: a
/// Recovery reading holds the muster for `HOLD_TURNS` turns, then lifts.
#[cfg(any())]
fn the_hold_outlasts_a_flip_then_lifts() {
    let (mut g, target) = board();
    let mut on = ai(true);
    assert!(!siege_row(&g, &mut on, target, GrandStrategy::Recovery));
    let start = g.turn;
    let mut rows = Vec::new();
    for step in 1..=HOLD_TURNS {
        g.turn = start + step;
        rows.push(siege_row(&g, &mut on, target, GrandStrategy::Science));
    }
    let held = (HOLD_TURNS - 1) as usize;
    assert!(rows[..held].iter().all(|row| !row), "{rows:?}");
    assert!(rows[held], "{rows:?}");
}

/// An invested siege, or a falling city, keeps its row under Recovery.
#[cfg(any())]
fn an_invested_siege_or_a_falling_city_keeps_the_row() {
    let (g, target) = board();
    let mut on = ai(true);
    on.sieges
        .insert(target, siege_at(SiegeStage::Invest, g.turn));
    assert!(!on.recovery_holds_the_siege(&g, target));
    on.sieges
        .insert(target, siege_at(SiegeStage::Stage, g.turn));
    assert!(!siege_row(&g, &mut on, target, GrandStrategy::Recovery));

    let (mut g, target) = board();
    {
        let city = g.cities.get_mut(&target).unwrap();
        city.wall_hp = 0;
        city.hp = 80;
    }
    let mut on = ai(true);
    assert!(siege_row(&g, &mut on, target, GrandStrategy::Recovery));
    assert!(!on.recovery_holds_the_siege(&g, target));
}

#[cfg(any())]
fn a_held_muster_does_not_start_new_breach_equipment() {
    let (mut g, target) = board();
    let home = g.player_city_ids(0)[0];
    let wall = g.cities.get_mut(&target).unwrap();
    wall.buildings.push(name!("walls"));
    wall.wall_hp = 100;
    g.players[0].techs.insert(name!("masonry"));
    let ram = crate::game::Item::Unit {
        unit: name!("battering_ram"),
    };
    let ram_key = Game::production_block_key(&ram);
    assert!(g.can_produce(0, home, &ram));
    let recovery = plan(&g, target, GrandStrategy::Recovery);
    g.replace_blocked_production([(home, ["unchanged-host-refusal".to_owned()].into())].into());
    let previous = g.blocked_production.clone();
    let mut on = ai(true);
    assert!(ai(false)
        .reserve_recovery_breach_production(&mut g, 0, &recovery)
        .is_none());
    let held = on.reserve_recovery_breach_production(&mut g, 0, &recovery);
    assert!(g.blocked_production[&home].contains(&ram_key));
    assert!(!g.can_produce(0, home, &ram));
    assert!(g.cities[&home].queue.is_empty());
    AdvancedAi::restore_recovery_breach_production(&mut g, held);
    assert_eq!(g.blocked_production, previous);
    assert!(g.can_produce(0, home, &ram));
    g.cities.get_mut(&home).unwrap().queue.push(ram.clone());
    let running = on.reserve_recovery_breach_production(&mut g, 0, &recovery);
    assert!(g.can_produce(0, home, &ram));
    assert_eq!(g.cities[&home].queue.first(), Some(&ram));
    AdvancedAi::restore_recovery_breach_production(&mut g, running);
    g.cities.get_mut(&home).unwrap().queue.clear();
    on.sieges
        .insert(target, siege_at(SiegeStage::Invest, g.turn));
    assert!(on
        .reserve_recovery_breach_production(&mut g, 0, &recovery)
        .is_none());
    assert!(g.can_produce(0, home, &ram));
}

#[cfg(any())]
fn a_paused_breach_can_fund_a_quick_native_shooter_only_in_local_danger() {
    let (mut g, target) = board();
    let home = g.player_city_ids(0)[0];
    let recovery = plan(&g, target, GrandStrategy::Recovery);
    g.game_speed = crate::setup::GameSpeed::Online;
    let archer = Item::Unit {
        unit: name!("archer"),
    };
    g.players[0].techs.insert(name!("archery"));
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    Arc::make_mut(&mut g.host_buildable)
        .entry(home)
        .or_default()
        .insert(
            Game::production_block_key(&archer),
            crate::game::HostMenuEntry {
                cost: Some(25.0),
                turns: Some(2.0),
            },
        );
    let on = ai(true);
    assert!(on
        .claim_recovery_breach_defender(&mut g, 0, &recovery, None)
        .is_none());
    assert!(g.cities[&home].queue.is_empty());

    g.spawn_test_unit("warrior", 1, at(6, 10));
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&home)
        .unwrap()
        .get_mut(&Game::production_block_key(&archer))
        .unwrap()
        .turns = Some(3.0);
    assert!(on
        .claim_recovery_breach_defender(&mut g, 0, &recovery, None)
        .is_none());
    assert!(g.cities[&home].queue.is_empty());

    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&home)
        .unwrap()
        .get_mut(&Game::production_block_key(&archer))
        .unwrap()
        .turns = Some(2.0);
    let current = Item::Building {
        building: name!("walls"),
    };
    g.cities.get_mut(&home).unwrap().queue.push(current.clone());
    assert!(on
        .claim_recovery_breach_defender(&mut g, 0, &recovery, None)
        .is_none());
    assert_eq!(g.cities[&home].queue.first(), Some(&current));
    g.cities.get_mut(&home).unwrap().queue.clear();
    assert_eq!(
        on.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((home, archer.clone()))
    );
    assert_eq!(g.cities[&home].queue.first(), Some(&archer));
}

/// Athens had paid 25 of 45 for its Crossbowman and the host quoted one
/// turn. A fresh economy pass replaced it with a six-turn Industrial Zone.
#[cfg(any())]
fn a_paid_one_turn_native_shooter_keeps_the_confirmed_defensive_queue() {
    let (mut g, target) = board();
    let home = g.player_city_ids(0)[0];
    let recovery = plan(&g, target, GrandStrategy::Recovery);
    let archer = Item::Unit {
        unit: name!("archer"),
    };
    let builder = Item::Unit {
        unit: name!("builder"),
    };
    g.players[0].techs.insert(name!("archery"));
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    let attacker = g.spawn_test_unit("warrior", 1, at(6, 10));
    let key = Game::production_block_key(&archer);
    let quote = |g: &mut Game, turns| {
        Arc::make_mut(&mut g.host_buildable)
            .entry(home)
            .or_default()
            .insert(
                key.clone(),
                crate::game::HostMenuEntry {
                    cost: Some(25.0),
                    turns,
                },
            );
    };
    quote(&mut g, Some(1.0));
    let city = g.cities.get_mut(&home).unwrap();
    city.queue.push(archer.clone());
    let on = ai(true);
    let claim = |g: &mut Game| on.claim_recovery_breach_defender(g, 0, &recovery, Some(home));
    assert!(claim(&mut g).is_none(), "unpaid is ordinary work");
    g.cities.get_mut(&home).unwrap().production = 15.0;
    quote(&mut g, None);
    assert!(claim(&mut g).is_none(), "unquoted work is not protected");
    quote(&mut g, Some(2.0));
    assert!(
        claim(&mut g).is_none(),
        "the paid exception is one turn only"
    );
    quote(&mut g, Some(1.0));
    let confirmation = claim(&mut g);
    assert_eq!(confirmation, Some((home, archer.clone())));
    assert_eq!(g.item_invested_production(home, &archer), 15.0);
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&home)
        .unwrap()
        .insert(
            Game::production_block_key(&builder),
            crate::game::HostMenuEntry {
                cost: Some(25.0),
                turns: Some(2.0),
            },
        );
    g.apply(
        0,
        &Action::Produce {
            city: home,
            item: builder.clone(),
        },
    )
    .unwrap();
    assert_eq!(g.cities[&home].queue.first(), Some(&builder));
    on.reapply_confirmed_defense_queue(&mut g, 0, confirmation.as_ref());
    assert_eq!(g.cities[&home].queue.first(), Some(&archer));
    assert_eq!(g.item_invested_production(home, &archer), 15.0);
    g.remove_unit(attacker);
    assert!(claim(&mut g).is_none(), "a safe queue is free to change");
}

/// At Angkor Thom t93 the host had an empty queue, a three-turn defender
/// and 195 center/25 wall HP after losing 35 in one turn. The preceding
/// damage remained observable while an enemy stood within two tiles.
#[cfg(any())]
fn a_three_turn_native_capital_defender_needs_measured_runway() {
    let (mut g, target) = board();
    let home = g.player_city_ids(0)[0];
    let mut recovery = plan(&g, target, GrandStrategy::Recovery);
    recovery.threatened_city = Some(home);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(home, 100);
    g.players[0].techs.insert(name!("archery"));
    let archer = Item::Unit {
        unit: name!("archer"),
    };
    let key = Game::production_block_key(&archer);
    let quote = |g: &mut Game, turns| {
        Arc::make_mut(&mut g.host_buildable)
            .entry(home)
            .or_default()
            .insert(
                key.clone(),
                crate::game::HostMenuEntry {
                    cost: Some(25.0),
                    turns: Some(turns),
                },
            );
    };
    let city = g.cities.get_mut(&home).unwrap();
    city.hp = 200;
    city.wall_hp = 55;
    city.buildings.push(name!("walls"));
    let attacker = g.spawn_test_unit("warrior", 1, at(6, 10));
    let second = g.found_city_for(0, at(13, 10), None);
    g.spawn_test_unit("warrior", 1, at(13, 12));
    let rear = g.cities.get_mut(&second).unwrap();
    rear.queue.push(archer.clone());
    rear.production = 15.0;
    Arc::make_mut(&mut g.host_buildable)
        .entry(second)
        .or_default()
        .insert(
            key.clone(),
            crate::game::HostMenuEntry {
                cost: Some(25.0),
                turns: Some(1.0),
            },
        );
    let mut on = ai(true);
    on.enable_city_under_fire_ranks_first();
    on.rebuild_force_groups(&g, 0, &recovery);
    let claim = |on: &AdvancedAi, g: &mut Game| {
        on.claim_recovery_breach_defender(g, 0, &recovery, Some(home))
    };
    quote(&mut g, 3.0);
    assert!(
        claim(&on, &mut g).is_none(),
        "same-turn snapshot is not history"
    );
    g.turn += 1;
    assert!(
        claim(&on, &mut g).is_none(),
        "a quiet city gets no extension"
    );
    {
        let mut breached = g.speculative_clone();
        let city = breached.cities.get_mut(&home).unwrap();
        city.hp = 90;
        city.wall_hp = 0;
        assert!(claim(&on, &mut breached).is_none(), "too late to start");
    }
    let city = g.cities.get_mut(&home).unwrap();
    city.hp = 195;
    city.wall_hp = 25;
    quote(&mut g, 4.0);
    assert!(claim(&on, &mut g).is_none(), "admit at most one extra turn");
    quote(&mut g, 3.0);
    let paid = on.claim_recovery_breach_defender(&mut g, 0, &recovery, None);
    assert_eq!(paid, Some((second, archer.clone())));
    let confirmation =
        on.claim_recovery_capital_beside_a_defender(&mut g, 0, &recovery, paid.as_ref());
    assert_eq!(confirmation, Some((home, archer.clone())));
    assert_eq!(g.cities[&second].queue.first(), Some(&archer));

    let repair = Item::Project {
        project: name!("repair_outer_defenses"),
    };
    g.cities.get_mut(&home).unwrap().queue[0] = repair.clone();
    on.reapply_confirmed_defense_queue(&mut g, 0, confirmation.as_ref());
    assert_eq!(g.cities[&home].queue.first(), Some(&repair), "repairs stay");

    let city = g.cities.get_mut(&home).unwrap();
    city.queue[0] = archer.clone();
    city.production = 10.0;
    on.rebuild_force_groups(&g, 0, &recovery);
    g.turn += 1;
    let city = g.cities.get_mut(&home).unwrap();
    city.hp = 173;
    city.wall_hp = 0;
    quote(&mut g, 2.0);
    assert_eq!(claim(&on, &mut g), Some((home, archer)));
    g.remove_unit(attacker);
    assert!(
        claim(&on, &mut g).is_none(),
        "local contact must still be real"
    );
}
