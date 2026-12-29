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

/// Series 3 Game 5 p3 Gaul t198 Bibrax: `claim_recovery_breach_defender` queued
/// a 3-turn `crossbowman` (strength 40) while `bombard` (55) was trainable in
/// the same city, so `advanced_production` immediately vetoed the crossbowman
/// at `-2000` and replaced it with a `knight` on the same frame. Skip shooters
/// the governor would immediately veto so the single recovery claim flows to a
/// city whose shooter will stick, while frozen rival and legacy seats keep
/// pre-fix behavior.
#[cfg(any())]
fn recovery_breach_defender_skips_obsolete_shooter_and_routes_to_other_city() {
    let (mut g, target) = board();
    let home = g.player_city_ids(0)[0];
    let other = g.found_city_for(0, at(12, 8), None);
    let recovery = plan(&g, target, GrandStrategy::Recovery);
    g.game_speed = crate::setup::GameSpeed::Quick;
    let crossbowman = Item::Unit {
        unit: name!("crossbowman"),
    };
    let bombard = Item::Unit {
        unit: name!("bombard"),
    };
    g.players[0].techs.insert(name!("machinery"));
    g.players[0].techs.insert(name!("metal_casting"));
    g.players[0]
        .strategic_resources
        .insert(name!("niter"), 40.0);
    g.spawn_test_unit("warrior", 1, at(6, 9));
    g.spawn_test_unit("warrior", 1, at(12, 10));
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    {
        let menu = Arc::make_mut(&mut g.host_buildable);
        let home_menu = menu.entry(home).or_default();
        home_menu.insert(
            Game::production_block_key(&crossbowman),
            crate::game::HostMenuEntry {
                cost: Some(120.0),
                turns: Some(3.0),
            },
        );
        home_menu.insert(
            Game::production_block_key(&bombard),
            crate::game::HostMenuEntry {
                cost: Some(187.0),
                turns: Some(5.0),
            },
        );
        menu.entry(other).or_default().insert(
            Game::production_block_key(&crossbowman),
            crate::game::HostMenuEntry {
                cost: Some(120.0),
                turns: Some(3.0),
            },
        );
    }
    g.board_written();

    assert!(g.can_train(0, home)(name!("bombard")));
    assert!(!g.can_train(0, other)(name!("bombard")));

    let live = ai(true);
    assert_eq!(
        live.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((other, crossbowman.clone())),
        "planning seat skips home's -2000-vetoed crossbowman and routes the claim to other"
    );
    assert!(g.cities[&home].queue.is_empty());
    assert_eq!(g.cities[&other].queue.first(), Some(&crossbowman));

    g.cities.get_mut(&other).unwrap().queue.clear();
    let mut frozen = ai(true);
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((home, crossbowman.clone())),
        "frozen rival chair preserves pre-fix selection"
    );

    g.cities.get_mut(&home).unwrap().queue.clear();
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_recovery_holds_the_muster();
    assert_eq!(
        legacy.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((home, crossbowman)),
        "legacy controller preserves pre-fix selection"
    );
}

/// Series 3 Game 5 p3 Gaul t199 Lutetia: `claim_recovery_breach_defender`
/// queued a 3-turn `crossbowman` even though `Lutetia` had damaged walls and
/// could immediately run 1-turn `repair_outer_defenses` (worth 122), which
/// `advanced_production` overwrote on the same frame. Spare cities needing an
/// urgent defensive repair so the recovery defender claim goes to another
/// threatened city, while frozen rival and legacy seats keep pre-fix parity.
#[cfg(any())]
fn recovery_breach_defender_spares_repair_outer_defenses_and_routes_to_other_city() {
    let (mut g, target) = board();
    let home = g.player_city_ids(0)[0];
    let other = g.found_city_for(0, at(12, 8), None);
    let recovery = plan(&g, target, GrandStrategy::Recovery);
    g.game_speed = crate::setup::GameSpeed::Online;
    let archer = Item::Unit {
        unit: name!("archer"),
    };
    let repair_walls = Item::Project {
        project: name!("repair_outer_defenses"),
    };
    g.players[0].techs.insert(name!("archery"));
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .push(name!("walls"));
    g.cities.get_mut(&home).unwrap().wall_hp = 50;
    g.spawn_test_unit("warrior", 1, at(6, 9));
    g.spawn_test_unit("warrior", 1, at(12, 10));
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    {
        let menu = Arc::make_mut(&mut g.host_buildable);
        let home_menu = menu.entry(home).or_default();
        home_menu.insert(
            Game::production_block_key(&archer),
            crate::game::HostMenuEntry {
                cost: Some(25.0),
                turns: Some(2.0),
            },
        );
        home_menu.insert(
            Game::production_block_key(&repair_walls),
            crate::game::HostMenuEntry {
                cost: Some(0.0),
                turns: Some(1.0),
            },
        );
        menu.entry(other).or_default().insert(
            Game::production_block_key(&archer),
            crate::game::HostMenuEntry {
                cost: Some(25.0),
                turns: Some(2.0),
            },
        );
    }
    g.board_written();

    assert!(g.can_produce(0, home, &repair_walls));

    let live = ai(true);
    assert_eq!(
        live.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((other, archer.clone())),
        "planning seat spares home's damaged walls for repair_outer_defenses and routes to other"
    );
    assert!(g.cities[&home].queue.is_empty());
    assert_eq!(g.cities[&other].queue.first(), Some(&archer));

    g.cities.get_mut(&other).unwrap().queue.clear();
    let mut frozen = ai(true);
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((home, archer.clone())),
        "frozen rival chair preserves pre-fix selection"
    );

    g.cities.get_mut(&home).unwrap().queue.clear();
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_recovery_holds_the_muster();
    assert_eq!(
        legacy.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((home, archer)),
        "legacy controller preserves pre-fix selection"
    );
}

/// Series 3 Game 6 p2 Khmer t122 Angkor Wat: `claim_recovery_breach_defender`
/// queued a 3-turn `crossbowman` even though `Angkor Wat` stood at full health
/// with no imminent attack and a 1-turn paused `aqueduct` (`53/73` banked), so
/// `claim_paused_district_finishes` switched to the `aqueduct` and
/// `reapply_confirmed_defense_queue` immediately reverted it back to
/// `crossbowman` on the same turn. Spare cities eligible for
/// `paused-district-finishes` and route the recovery defender to another
/// threatened city, keeping frozen rival and legacy seats bit-identical.
#[cfg(any())]
fn recovery_breach_defender_spares_paused_district_finish_and_preserves_parity() {
    let (mut g, target) = board();
    let home = g.player_city_ids(0)[0];
    let other = g.found_city_for(0, at(12, 8), None);
    let recovery = plan(&g, target, GrandStrategy::Recovery);
    g.game_speed = crate::setup::GameSpeed::Online;
    let archer = Item::Unit {
        unit: name!("archer"),
    };
    g.players[0]
        .techs
        .extend([name!("archery"), name!("writing")]);
    let site = g
        .district_sites(home, name!("campus"))
        .into_iter()
        .next()
        .expect("fixture: home has a Campus site");
    let campus = Item::District {
        district: name!("campus"),
        pos: site,
    };
    g.apply(
        0,
        &Action::Produce {
            city: home,
            item: campus.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&home).unwrap().queue.clear();
    g.spawn_test_unit("scout", 0, at(5, 8));
    g.spawn_test_unit("scout", 0, at(13, 8));
    g.spawn_test_unit("warrior", 1, at(3, 8));
    g.spawn_test_unit("warrior", 1, at(15, 8));
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    {
        let menu = Arc::make_mut(&mut g.host_buildable);
        let home_menu = menu.entry(home).or_default();
        home_menu.insert(
            Game::production_block_key(&campus),
            crate::game::HostMenuEntry {
                cost: Some(80.0),
                turns: Some(1.0),
            },
        );
        home_menu.insert(
            Game::production_block_key(&archer),
            crate::game::HostMenuEntry {
                cost: Some(25.0),
                turns: Some(2.0),
            },
        );
        menu.entry(other).or_default().insert(
            Game::production_block_key(&archer),
            crate::game::HostMenuEntry {
                cost: Some(25.0),
                turns: Some(2.0),
            },
        );
    }
    g.board_written();

    let mut live = ai(true);
    live.enable_paused_district_finishes();
    assert!(
        live.paused_district_finish_item(&g, 0, home).is_some(),
        "fixture: undamaged home with no imminent attack qualifies for paused-district-finishes"
    );
    let claim = live.claim_recovery_breach_defender(&mut g, 0, &recovery, None);
    assert_eq!(
        claim,
        Some((other, archer.clone())),
        "planning seat spares home for paused-district-finishes and routes defender to other"
    );
    live.claim_paused_district_finishes(&mut g, 0);
    live.reapply_confirmed_defense_queue(&mut g, 0, claim.as_ref());
    assert_eq!(g.cities[&home].queue.first(), Some(&campus));
    assert_eq!(g.cities[&other].queue.first(), Some(&archer));

    g.cities.get_mut(&home).unwrap().queue.clear();
    g.cities.get_mut(&other).unwrap().queue.clear();
    let mut frozen = ai(true);
    frozen.enable_paused_district_finishes();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((home, archer.clone())),
        "frozen rival chair preserves pre-fix selection"
    );

    g.cities.get_mut(&home).unwrap().queue.clear();
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_recovery_holds_the_muster();
    legacy.enable_paused_district_finishes();
    assert!(!legacy.plays_planning_rules());
    assert_eq!(
        legacy.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((home, archer)),
        "legacy controller preserves pre-fix selection"
    );
}

/// Recovery does not call off a siege whose train has invested the city, so
/// its Rams and its guns stay on offer. With no such siege they do not.
#[cfg(any())]
fn a_siege_that_goes_on_is_still_supplied() {
    let (mut g, target) = board();
    let city = g.cities.get_mut(&target).unwrap();
    city.buildings = vec![name!("walls")];
    city.wall_hp = 100;
    g.board_written();
    let home = g.city_at(at(6, 8)).expect("our capital");
    let recovery = plan(&g, target, GrandStrategy::Recovery);
    let mut ai = AdvancedAi::targeting(super::super::VictoryTarget::Science);
    let counts = ai.counts(&g, 0);
    let on_offer = |ai: &AdvancedAi| {
        let goes_on = ai.a_siege_goes_on(&g, 0);
        let ram = ai.support_unit_value(&g, 0, home, "battering_ram", &recovery, &counts);
        let no_gun =
            AdvancedAi::land_siege_production_vetoed(&recovery, &counts, 1, false, false, goes_on);
        (ram > 0.0, !no_gun)
    };

    assert_eq!(on_offer(&ai), (false, false));
    ai.sieges.insert(target, siege_at(SiegeStage::Stage, 100));
    assert_eq!(on_offer(&ai), (false, false), "a muster is held");
    for stage in [SiegeStage::Invest, SiegeStage::Reduce, SiegeStage::Take] {
        ai.sieges.insert(target, siege_at(stage, 100));
        assert_eq!(on_offer(&ai), (true, true), "{stage:?}");
    }

    // Peace leaves nothing to supply.
    g.at_war.clear();
    assert!(!ai.a_siege_goes_on(&g, 0));
}

#[cfg(any())]
fn recovery_breach_defender_stops_spamming_shooters_when_saturated_unless_damaged_or_outgunned() {
    let (mut g, target) = board();
    let home = g.player_city_ids(0)[0];
    let other = g.found_city_for(0, at(13, 8), None);
    let recovery = plan(&g, target, GrandStrategy::Recovery);
    g.game_speed = crate::setup::GameSpeed::Online;
    let archer = Item::Unit {
        unit: name!("archer"),
    };
    g.players[0].techs.insert(name!("archery"));
    // Add a 3rd Archer beside `home` (board() already placed 2 Archers near home),
    // with only one enemy Warrior near each city.
    g.spawn_test_unit("archer", 0, at(6, 7));
    g.spawn_test_unit("warrior", 1, at(6, 10));
    g.spawn_test_unit("warrior", 1, at(13, 10));
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    {
        let menu = Arc::make_mut(&mut g.host_buildable);
        for cid in [home, other] {
            menu.entry(cid).or_default().insert(
                Game::production_block_key(&archer),
                crate::game::HostMenuEntry {
                    cost: Some(25.0),
                    turns: Some(2.0),
                },
            );
        }
    }
    g.board_written();

    let live = ai(true);
    assert_eq!(
        live.claim_recovery_breach_defender(&mut g, 0, &recovery, None),
        Some((other, archer.clone())),
        "saturated undamaged home (3 local shooters outgunning 1 Warrior) yields claim to undefended other"
    );
    assert!(g.cities[&home].queue.is_empty());

    // Damaged home overrides local saturation and immediately queues a defender.
    let mut damaged = g.clone();
    damaged.cities.get_mut(&other).unwrap().queue.clear();
    damaged.cities.get_mut(&home).unwrap().hp = 120;
    assert_eq!(
        live.claim_recovery_breach_defender(&mut damaged, 0, &recovery, Some(home)),
        Some((home, archer.clone())),
        "damaged city still receives an emergency shooter"
    );

    // Empire-wide saturation: 6+ shooters on a 2-city empire stops queueing on
    // an undamaged city that already holds local strength parity.
    let mut saturated = g.clone();
    saturated.cities.get_mut(&other).unwrap().queue.clear();
    for pos in [at(5, 7), at(5, 8), at(5, 9), at(13, 7)] {
        saturated.spawn_test_unit("archer", 0, pos);
    }
    assert_eq!(
        live.claim_recovery_breach_defender(&mut saturated, 0, &recovery, None),
        None,
        "empire at 7 shooters with local parity stops queueing additional recovery shooters"
    );

    // Frozen rival chair preserves legacy uncapped selection.
    let mut frozen = ai(true);
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.claim_recovery_breach_defender(&mut saturated, 0, &recovery, None),
        Some((home, archer)),
        "frozen rival chair preserves pre-fix selection"
    );
}
