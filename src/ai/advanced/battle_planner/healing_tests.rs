use super::*;

fn embarked_siege() -> (Game, u32, Pos) {
    let mut g = crate::doctrine::build(
        crate::doctrine::position("the_reserve").expect("fixture"),
        3,
    )
    .expect("buildable");
    g.tactics.heal = true;
    for pid in 0..2 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    let sea = crate::hex::offset_to_axial(10, 8);
    let tile = g.map.tiles.get_mut(&sea).unwrap();
    tile.terrain = crate::name!("coast");
    tile.owner_city = None;
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    let uid = g.spawn_unit("trebuchet", 0, sea);
    g.units.get_mut(&uid).unwrap().hp = 22;
    (g, uid, sea)
}

#[cfg(any())]
fn wounded_embarked_siege_recovers_on_land_instead_of_waiting_at_sea() {
    let (mut g, uid, sea) = embarked_siege();
    assert!(g.is_embarked(&g.units[&uid]));
    assert_eq!(g.unit_heal_rate(uid), 0);
    let mut ai = AdvancedAi::new();
    ai.enable_battle_planner_2();
    let mut field = DangerField::new(&g, 0);
    ai.rotate_wounded(&mut g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    assert_ne!(
        g.units[&uid].pos, sea,
        "neutral water cannot heal this unit"
    );
    assert!(!g.is_embarked(&g.units[&uid]));
    assert!(g.unit_heal_rate(uid) > 0);
    assert!(ai.battle_planner_claims(uid));
}

#[cfg(any())]
fn projected_healing_uses_destination_without_mutating_the_unit() {
    let (mut g, uid, sea) = embarked_siege();
    let shore = crate::hex::offset_to_axial(11, 8);
    let tile = g.map.tiles.get_mut(&shore).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.owner_city = None;
    assert_eq!(g.unit_heal_rate_at(uid, sea), 0);
    assert_eq!(g.unit_heal_rate_at(uid, shore), 10);
    assert_eq!(g.units[&uid].pos, sea);
    assert_eq!(g.units[&uid].hp, 22);
    assert_eq!(g.unit_heal_rate(uid), 0);
    g.map.tiles.get_mut(&shore).unwrap().fallout_until = g.turn + 5;
    assert_eq!(g.unit_heal_rate_at(uid, shore), 0);
}

/// Friendly water heals a land unit 15 a turn and its city 20, so the gun
/// beside its city goes in.
#[cfg(any())]
fn a_wounded_unit_at_sea_beside_its_city_recovers_in_it() {
    let (mut g, uid, sea) = embarked_siege();
    let center = crate::hex::offset_to_axial(11, 8);
    let city = g.found_city_for(0, center, None);
    g.map.tiles.get_mut(&sea).unwrap().owner_city = Some(city);
    assert_eq!(g.unit_heal_rate(uid), 15);
    let mut ai = AdvancedAi::new();
    ai.enable_battle_planner_2();
    let mut field = DangerField::new(&g, 0);
    ai.rotate_wounded(&mut g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    assert_eq!(g.units[&uid].pos, center);
    assert!(ai.battle_planner_claims(uid));
}

/// A full-health explorer standing in summed danger keeps exploring; the
/// rotation still takes it once it is wounded.
#[cfg(any())]
fn a_healthy_explorer_is_not_rotated_out_of_summed_danger() {
    let board = |hp: i32| {
        let mut g = Game::new_full(2, 24, 16, 71_032, 120, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.current = 0;
        g.at_war.insert((0, 1));
        let at = (8, 8);
        for pos in g.wdisk(at, 4) {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("plains");
                tile.feature = None;
                tile.hills = false;
            }
        }
        let scout = g.spawn_test_unit("skirmisher", 0, at);
        g.units.get_mut(&scout).unwrap().hp = hp;
        for pos in g.wring(at, 2).into_iter().take(4) {
            g.spawn_test_unit("archer", 1, pos);
        }
        (g, scout, at)
    };
    let rotate = |explore_commit: bool, hp: i32| {
        let (mut g, scout, at) = board(hp);
        let mut ai = AdvancedAi::new();
        ai.enable_battle_planner_2();
        ai.base.explore_commit = explore_commit;
        let mut field = DangerField::new(&g, 0);
        assert!(
            field.rotation_danger(at, scout) > f64::from(hp - ROTATE_DANGER_MARGIN),
            "the fixture must stand the explorer in summed danger"
        );
        ai.rotate_wounded(&mut g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
        g.units[&scout].pos != at
    };
    assert!(
        rotate(false, 100),
        "without an exploration commitment it rotates"
    );
    assert!(!rotate(true, 100), "a healthy explorer keeps its route");
    assert!(
        rotate(true, ROTATE_HP - 10),
        "a wounded explorer still comes out"
    );
}

fn recovery_pillage_board() -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 24, 16, 71_032, 120, 0, false);
    for unit_id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit_id);
    }
    let position = (8, 8);
    for tile_position in game.wdisk(position, 6) {
        if let Some(tile) = game.map.tiles.get_mut(&tile_position) {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
        }
    }
    game.current = 0;
    game.at_war.insert((0, 1));
    game.found_city_for(0, (6, 8), None);
    let enemy_city = game.found_city_for(1, (13, 8), None);
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.owner_city = Some(enemy_city);
    tile.improvement = Some(crate::name!("farm"));
    tile.pillaged = false;
    let unit_id = game.spawn_test_unit("warrior", 0, position);
    game.units.get_mut(&unit_id).unwrap().hp = 40;
    assert!(game.pillageable_at(0, position));
    assert_eq!(game.unit_heal_rate(unit_id), 5);
    (game, unit_id, position)
}

fn rotate_recovery_pillager(game: &mut Game, unit_id: u32) -> AdvancedAi {
    let mut controller = AdvancedAi::new();
    controller.enable_battle_planner_2();
    let mut field = DangerField::new(game, 0);
    assert!(field.rotation_danger(game.units[&unit_id].pos, unit_id) <= NO_DANGER);
    controller.rotate_wounded(game, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    controller
}

#[cfg(any())]
fn a_wounded_unit_pillages_a_safe_healing_tile_before_leaving_the_line() {
    let (mut game, unit_id, position) = recovery_pillage_board();
    let controller = rotate_recovery_pillager(&mut game, unit_id);
    assert_eq!(game.units[&unit_id].hp, 90);
    assert_eq!(game.units[&unit_id].pos, position);
    assert!(game.map.tiles[&position].pillaged);
    assert!(controller.battle_planner_claims(unit_id));
    assert_eq!(game.units[&unit_id].moves_left, 0.0);
}

#[cfg(any())]
fn a_healing_pillage_caps_health_instead_of_wasting_a_recovery_turn() {
    let (mut game, unit_id, position) = recovery_pillage_board();
    game.units.get_mut(&unit_id).unwrap().hp = 75;
    let mut controller = AdvancedAi::new();
    controller.enable_battle_planner_2();
    controller.battle_planner_recovering.insert(unit_id);
    let mut field = DangerField::new(&game, 0);
    controller.rotate_wounded(&mut game, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    assert_eq!(game.units[&unit_id].hp, 100);
    assert_eq!(game.units[&unit_id].pos, position);
    assert!(game.map.tiles[&position].pillaged);
    assert!(controller.battle_planner_claims(unit_id));
}

#[cfg(any())]
fn recovery_does_not_pillage_a_non_healing_improvement() {
    let (mut game, unit_id, position) = recovery_pillage_board();
    game.map.tiles.get_mut(&position).unwrap().improvement = Some(crate::name!("mine"));
    rotate_recovery_pillager(&mut game, unit_id);
    assert_eq!(game.units[&unit_id].hp, 40);
    assert!(!game.map.tiles[&position].pillaged);
}

#[cfg(any())]
fn recovery_does_not_pillage_friendly_peaceful_or_already_pillaged_farms() {
    for refusal in ["friendly", "peace", "pillaged"] {
        let (mut game, unit_id, position) = recovery_pillage_board();
        match refusal {
            "friendly" => {
                game.map.tiles.get_mut(&position).unwrap().owner_city =
                    game.player_city_ids(0).first().copied();
            }
            "peace" => game.at_war.clear(),
            "pillaged" => game.map.tiles.get_mut(&position).unwrap().pillaged = true,
            _ => unreachable!(),
        }
        assert!(!game.pillageable_at(0, position), "{refusal}");
        rotate_recovery_pillager(&mut game, unit_id);
        assert_eq!(game.units[&unit_id].hp, 40, "{refusal}");
        assert_eq!(game.map.tiles[&position].pillaged, refusal == "pillaged");
    }
}

#[cfg(any())]
fn a_healthy_or_exhausted_unit_does_not_consume_a_recovery_pillage() {
    for exhausted in [false, true] {
        let (mut game, unit_id, position) = recovery_pillage_board();
        let unit = game.units.get_mut(&unit_id).unwrap();
        if exhausted {
            unit.moves_left = 0.0;
        } else {
            unit.hp = 100;
        }
        rotate_recovery_pillager(&mut game, unit_id);
        assert!(!game.map.tiles[&position].pillaged);
        assert_eq!(game.units[&unit_id].hp, if exhausted { 40 } else { 100 });
    }
}

#[cfg(any())]
fn a_healing_pillage_does_not_replace_an_escape_from_hostile_fire() {
    let (mut game, unit_id, position) = recovery_pillage_board();
    game.spawn_test_unit("archer", 1, (10, 8));
    let mut controller = AdvancedAi::new();
    controller.enable_battle_planner_2();
    let mut field = DangerField::new(&game, 0);
    assert!(field.rotation_danger(position, unit_id) > NO_DANGER);
    controller.rotate_wounded(&mut game, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    assert!(!game.map.tiles[&position].pillaged);
    assert_eq!(game.units[&unit_id].hp, 40);
    assert_ne!(game.units[&unit_id].pos, position);
}

#[cfg(any())]
fn a_healing_pillage_keeps_the_support_formation_claimed() {
    let (mut game, unit_id, position) = recovery_pillage_board();
    let support_id = game.spawn_test_unit("battering_ram", 0, position);
    game.apply(
        0,
        &Action::LinkUnits {
            unit: unit_id,
            with: support_id,
        },
    )
    .unwrap();
    let controller = rotate_recovery_pillager(&mut game, unit_id);
    assert_eq!(game.units[&unit_id].hp, 90);
    assert_eq!(game.units[&unit_id].linked_to, Some(support_id));
    assert_eq!(game.units[&support_id].linked_to, Some(unit_id));
    assert_eq!(game.units[&support_id].pos, position);
    assert!(controller.battle_planner_claims(unit_id));
    assert!(controller.battle_planner_claims(support_id));
}

#[cfg(any())]
fn a_striker_keeps_its_turn_instead_of_being_assigned_a_healing_pillage() {
    let (mut game, unit_id, position) = recovery_pillage_board();
    let mut controller = AdvancedAi::new();
    controller.enable_battle_planner_2();
    let mut field = DangerField::new(&game, 0);
    controller.rotate_wounded(
        &mut game,
        0,
        &mut field,
        &BTreeSet::from([unit_id]),
        &BTreeSet::new(),
    );
    assert!(!game.map.tiles[&position].pillaged);
    assert_eq!(game.units[&unit_id].hp, 40);
    assert!(!controller.battle_planner_claims(unit_id));
}

#[cfg(any())]
fn a_non_healing_arena_does_not_assign_a_recovery_pillage() {
    let (mut game, unit_id, position) = recovery_pillage_board();
    game.map_script = crate::setup::MapScript::Battlefield;
    game.tactics.heal = false;
    assert!(game.is_arena());
    rotate_recovery_pillager(&mut game, unit_id);
    assert!(!game.map.tiles[&position].pillaged);
    assert_eq!(game.units[&unit_id].hp, 40);
}

#[cfg(any())]
fn trapped_wounded_unit_pillages_farm_under_fire_to_survive() {
    let (mut game, unit_id, position) = recovery_pillage_board();
    for nbr in game.nbrs(position) {
        if let Some(tile) = game.map.tiles.get_mut(&nbr) {
            tile.terrain = crate::name!("ocean");
        }
    }
    game.spawn_test_unit("archer", 1, (10, 8));
    let mut controller = AdvancedAi::new();
    controller.enable_battle_planner_2();
    let mut field = DangerField::new(&game, 0);
    let danger = field.rotation_danger(position, unit_id);
    assert!(danger > NO_DANGER, "unit must be under hostile fire");
    assert!(
        game.reachable(unit_id).is_empty(),
        "no escape tile in reach"
    );
    controller.rotate_wounded(&mut game, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    assert!(
        game.map.tiles[&position].pillaged,
        "trapped wounded unit should pillage the Farm to survive"
    );
    assert_eq!(game.units[&unit_id].hp, 90);
    assert!(controller.battle_planner_claims(unit_id));
    assert!(
        !controller.battle_planner_recovering.contains(&unit_id),
        "healed to 90 HP >= RETURN_HP so ready to fight next turn"
    );
}

#[cfg(any())]
fn safe_doomed_hold_pillages_enemy_improvement_before_fortifying() {
    let (mut game, unit_id, position) = recovery_pillage_board();
    game.units.get_mut(&unit_id).unwrap().hp = 100;
    game.map.tiles.get_mut(&position).unwrap().improvement = Some(crate::name!("mine"));
    let mut controller = AdvancedAi::new();
    controller.enable_battle_planner_2();
    let mut field = DangerField::new(&game, 0);
    assert!(field.rotation_danger(position, unit_id) <= NO_DANGER);
    controller.rotate_wounded(
        &mut game,
        0,
        &mut field,
        &BTreeSet::new(),
        &BTreeSet::from([unit_id]),
    );
    assert!(
        game.map.tiles[&position].pillaged,
        "safe doomed hold should pillage enemy improvement before fortifying"
    );
    assert!(controller.battle_planner_claims(unit_id));
}

fn archer_under_attack() -> (Game, AdvancedAi, u32, u32, Pos) {
    let mut g = Game::new_full(2, 36, 22, 377306, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.road = 0;
    }
    let city = (8, 8);
    g.found_city_for(0, city, None);
    g.found_city_for(1, (21, 8), None);
    g.current = 0;
    g.turn = 30;
    g.at_war.insert((0, 1));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let uid = g.spawn_test_unit("archer", 0, (9, 8));
    let enemy = g.spawn_test_unit("warrior", 1, (10, 8));
    g.units.get_mut(&uid).unwrap().hp = 35;
    let mut ai = AdvancedAi::new();
    ai.battle_planner_3 = true;
    ai.free_shot_is_taken = true;
    (g, ai, uid, enemy, city)
}

#[cfg(any())]
fn a_withdrawing_archer_fires_only_after_reaching_the_city() {
    let (mut g, mut ai, uid, enemy, city) = archer_under_attack();
    let mut field = DangerField::new(&g, 0);
    let (moved, fired) =
        ai.rotate_wounded(&mut g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    assert_eq!(moved, 1);
    assert_eq!(g.units[&uid].pos, city);
    assert!(fired);
    assert!(g.units[&enemy].hp < 100);
    assert!(ai.battle_planner_claims(uid));
    assert!(ai.battle_planner_recovering.contains(&uid));
}

#[cfg(any())]
fn a_resting_archer_keeps_its_heal_and_a_spent_one_does_not_fire() {
    let (mut g, mut ai, uid, enemy, city) = archer_under_attack();
    assert!(!ai.fire_after_rotation(&mut g, 0, uid, false));
    g.units.get_mut(&uid).unwrap().moves_left = 1.0;
    let mut field = DangerField::new(&g, 0);
    let (_, fired) = ai.rotate_wounded(&mut g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
    assert_eq!(g.units[&uid].pos, city);
    assert!(!fired);
    assert_eq!(g.units[&enemy].hp, 100);
}

#[cfg(any())]
fn a_withdrawal_respects_a_refused_shot_and_the_disabled_gene() {
    for blocked in [true, false] {
        let (mut g, mut ai, uid, enemy, city) = archer_under_attack();
        ai.free_shot_is_taken = blocked;
        if blocked {
            let target = g.units[&enemy].pos;
            std::sync::Arc::make_mut(&mut g.blocked_strikes).insert((uid, target));
        }
        let mut field = DangerField::new(&g, 0);
        let (moved, fired) =
            ai.rotate_wounded(&mut g, 0, &mut field, &BTreeSet::new(), &BTreeSet::new());
        assert_eq!(moved, 1);
        assert!(!fired);
        assert_eq!(g.units[&uid].pos, city);
        assert_eq!(g.units[&enemy].hp, 100);
    }
}

#[cfg(any())]
fn a_line_of_fire_breaks_an_exact_tie_in_retreats_only() {
    let (mut g, ai, old, enemy, _) = archer_under_attack();
    g.remove_unit(old);
    g.remove_unit(enemy);
    let uid = g.spawn_test_unit("archer", 0, (14, 8));
    let aim = (16, 8);
    g.spawn_test_unit("warrior", 1, aim);
    let retreat = (15, 7);
    let other = (14, 7);
    assert_eq!(
        g.unit_heal_rate_at(uid, retreat),
        g.unit_heal_rate_at(uid, other)
    );
    assert_eq!(g.wdist(retreat, aim), 2);
    assert_eq!(g.wdist(other, aim), 3);
    assert!(g.path_to(uid, retreat).is_some() && g.path_to(uid, other).is_some());
    std::sync::Arc::make_mut(&mut g.blocked_strikes).insert((uid, aim));
    let choices = [(-10, 1, other), (-10, 1, retreat)];
    assert!(ai.retreat_with_line_of_fire(&g, 0, uid, &choices).is_none());
    std::sync::Arc::make_mut(&mut g.blocked_strikes).clear();
    assert_eq!(
        ai.retreat_with_line_of_fire(&g, 0, uid, &choices),
        Some(retreat)
    );
    let unequal = [(-20, 1, other), (-10, 1, retreat)];
    assert!(ai.retreat_with_line_of_fire(&g, 0, uid, &unequal).is_none());
}
