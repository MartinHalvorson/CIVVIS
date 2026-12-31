use super::super::GrandStrategy;
use super::*;
use crate::game::Action;

fn open_land(g: &Game, pos: Pos) -> bool {
    g.city_at(pos).is_none()
        && g.unit_ids_at(pos).is_empty()
        && g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
}

fn threatened_city_with_a_settler() -> (Game, u32, u32, [u32; 2]) {
    let mut g = Game::new_full(2, 20, 14, 91_417, 60, 0, false);
    g.current = 0;
    let founder = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: founder }).unwrap();
    let id = g.player_city_ids(0)[0];
    let here = g.cities[&id].pos;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let first = g
        .nbrs(here)
        .into_iter()
        .find(|p| open_land(&g, *p))
        .unwrap();
    let second = g
        .nbrs(here)
        .into_iter()
        .find(|p| *p != first && open_land(&g, *p) && g.wdist(first, *p) == 1)
        .unwrap();
    let a = g.spawn_test_unit("swordsman", 1, first);
    let b = g.spawn_test_unit("warrior", 1, second);
    let s = g.spawn_test_unit("settler", 0, here);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.cities.get_mut(&id).unwrap().hp = 60;
    assert!(g.player_can_see(0, first) && g.player_can_see(0, second));
    (g, id, s, [a, b])
}

#[test]
fn live_settler_cannot_count_on_a_guard_with_less_than_one_hit_left() {
    let (mut g, city, settler, [enemy, other]) = threatened_city_with_a_settler();
    g.remove_unit(other);
    g.units.get_mut(&enemy).unwrap().kind = crate::name!("man_at_arms");
    let here = g.cities[&city].pos;
    let guard = g.spawn_test_unit("swordsman", 0, here);
    g.units.get_mut(&guard).unwrap().hp = 50;
    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();
    ai.settler_guard_holds = true;
    let can_guard =
        |ai: &mut AdvancedAi, game: &Game| ai.summon_guard_to(&mut game.clone(), 0, settler, here);
    assert!(can_guard(&mut ai, &g), "native ratio is exactly 1.5");
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    assert!(!can_guard(&mut ai, &g), "a bound guard must survive too");
    ai.disable_live_settler_capture_lessons();
    assert!(can_guard(&mut ai, &g));
    ai.enable_live_settler_capture_lessons();
    g.units.get_mut(&guard).unwrap().hp = 65;
    assert!(can_guard(&mut ai, &g), "wounded but expected to survive");
    g.units.get_mut(&guard).unwrap().hp = 50;
    g.units.get_mut(&enemy).unwrap().hp = 30;
    assert!(can_guard(&mut ai, &g), "price the attacker's wounds too");
}

#[test]
fn settler_escapes_falling_city_to_land_outside_capture_reach() {
    let (mut g, city, settler, _) = threatened_city_with_a_settler();
    let from = g.cities[&city].pos;
    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();
    let reach = ai.barbarian_reach(&g, 0, from, REACH_SCAN_RADIUS);
    assert_eq!(ai.civilian_flee_step(&mut g, 0, settler), Some(true));
    let to = g.units[&settler].pos;
    assert_ne!(to, from);
    assert!(!g.rules.is_water(&g.map.tiles[&to]) && !reach.covers(&g, to));
}

#[test]
fn settler_escapes_falling_city_only_with_a_plausible_capture_and_a_route() {
    let (g, city, settler, hostile) = threatened_city_with_a_settler();
    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();

    let mut intact = g.clone();
    intact.cities.get_mut(&city).unwrap().hp = 170;
    assert_eq!(ai.civilian_flee_step(&mut intact, 0, settler), None);

    let mut walled = g.clone();
    let w = walled.cities.get_mut(&city).unwrap();
    w.buildings.push(crate::name!("walls"));
    w.wall_hp = 25;
    assert_eq!(ai.civilian_flee_step(&mut walled, 0, settler), None);

    let mut shots_only = g.clone();
    for uid in hostile {
        shots_only.units.get_mut(&uid).unwrap().kind = crate::name!("archer");
    }
    assert_eq!(ai.civilian_flee_step(&mut shots_only, 0, settler), None);

    let mut stranded = g.clone();
    stranded.units.get_mut(&settler).unwrap().moves_left = 0.0;
    assert_eq!(ai.civilian_flee_step(&mut stranded, 0, settler), None);

    let mut disabled = g;
    ai.disable_live_settler_capture_lessons();
    assert_eq!(ai.civilian_flee_step(&mut disabled, 0, settler), None);
}

// In Series 5 Game 9 two Builders stayed with a Courser inside
// Popayán after both layers of defense were gone. The city fell and
// neither Builder appeared on the next board. Give this fixture an exit.
#[test]
fn live_builder_leaves_a_breached_city_with_a_guard_for_safe_ground() {
    let (mut g, city, settler, _) = threatened_city_with_a_settler();
    let from = g.cities[&city].pos;
    g.remove_unit(settler);
    let builder = g.spawn_test_unit("builder", 0, from);
    let guard = g.spawn_test_unit("courser", 0, from);
    // A live city with zero health stays on the mirror with one HP.
    g.cities.get_mut(&city).unwrap().hp = 1;

    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();
    ai.enable_builders_work_through_raiders();
    ai.enable_builders_dodge_the_war_reach();
    let reach = ai.barbarian_reach(&g, 0, from, REACH_SCAN_RADIUS);
    assert!(ai.advanced_builder_step(&mut g, 0, builder, GrandStrategy::Expansion));
    let to = g.units[&builder].pos;
    assert_ne!(to, from);
    assert!(!g.rules.is_water(&g.map.tiles[&to]) && !reach.covers(&g, to));
    assert_eq!(g.units[&guard].pos, from);
}

// Series 5 Game 1, turn 130. Despite its Crossbowman, Buda lost a
// Builder to a capture that turn. The walls were gone but the city
// still had 84 HP when the Builder could have left by road.
#[test]
fn a_builder_can_leave_before_the_city_reaches_zero_health() {
    let (mut g, city, settler, [taker, _]) = threatened_city_with_a_settler();
    let from = g.cities[&city].pos;
    g.remove_unit(settler);
    let builder = g.spawn_test_unit("builder", 0, from);
    let guard = g.spawn_test_unit("crossbowman", 0, from);
    g.units.get_mut(&taker).unwrap().kind = crate::name!("line_infantry");
    g.cities.get_mut(&city).unwrap().hp = 84;
    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();
    assert!(ai.advanced_builder_step(&mut g, 0, builder, GrandStrategy::Science));
    assert_ne!(g.units[&builder].pos, from);
    assert_eq!(g.units[&guard].pos, from);
}

#[test]
fn builder_needs_a_breach_a_visible_taker_and_a_safe_land_exit() {
    let (mut g, city, settler, [taker, gun]) = threatened_city_with_a_settler();
    let from = g.cities[&city].pos;
    g.remove_unit(settler);
    let builder = g.spawn_test_unit("builder", 0, from);
    g.units.get_mut(&gun).unwrap().kind = crate::name!("bombard");
    g.cities.get_mut(&city).unwrap().hp = 1;
    let mut ai = AdvancedAi::new();
    assert_eq!(ai.civilian_flee_step(&mut g, 0, builder), None);
    ai.enable_live_settler_capture_lessons();
    let stays = |mut board: Game| {
        assert!(!ai.civilian_escapes_falling_city(&mut board, 0, builder));
        assert_eq!(board.units[&builder].pos, from);
    };

    let mut strong = g.clone();
    strong.cities.get_mut(&city).unwrap().hp = CITY_MAX_HP / 2 + 1;
    stays(strong);

    let mut walls = g.clone();
    let c = walls.cities.get_mut(&city).unwrap();
    c.buildings.push(crate::name!("walls"));
    c.wall_hp = 1;
    stays(walls);

    let mut shots_only = g.clone();
    shots_only.remove_unit(taker);
    stays(shots_only);

    let mut stranded = g.clone();
    stranded.units.get_mut(&builder).unwrap().moves_left = 0.0;
    stays(stranded);

    // The same coastal crossing a Settler can use remains closed to a Builder.
    let (mut coast, settler, city, _, _) = besieged_coast();
    let pos = coast.units[&settler].pos;
    coast.remove_unit(settler);
    let builder = coast.spawn_test_unit("builder", 0, pos);
    let c = coast.cities.get_mut(&city).unwrap();
    c.wall_hp = 0;
    c.hp = 1;
    assert!(!ai.civilian_escapes_falling_city(&mut coast, 0, builder));
    assert_eq!(coast.units[&builder].pos, pos);
}

#[test]
fn settler_escapes_falling_city_above_half_health_if_a_coastal_taker_can_finish_it() {
    let (mut g, city, settler, [ship, battery]) = threatened_city_with_a_settler();
    let from = g.cities[&city].pos;
    let coast = g.units[&ship].pos;
    g.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    g.units.get_mut(&ship).unwrap().kind = crate::name!("ironclad");
    g.units.get_mut(&battery).unwrap().kind = crate::name!("bombard");
    g.cities.get_mut(&city).unwrap().hp = 105;
    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();
    assert_eq!(ai.civilian_flee_step(&mut g, 0, settler), Some(true));
    assert_ne!(g.units[&settler].pos, from);
}

// Malinalco, turn 136. A siege gun and an adjacent taker could break
// through the remaining walls. The only crossing led to another city.
fn besieged_coast() -> (Game, u32, u32, u32, u32) {
    let mut g = Game::new_full(2, 20, 14, 91_417, 60, 0, false);
    g.current = 0;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = match tile.pos {
            (6..=8, 6) => crate::name!("coast"),
            (3..=5, 6) | (9, 6) => crate::name!("grassland"),
            _ => crate::name!("mountain"),
        };
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.cliff_edges = [false; 6];
        tile.river_edges = [false; 6];
    }
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    for pos in [(5, 6), (9, 6)] {
        let founder = g.spawn_test_unit("settler", 0, pos);
        g.apply(0, &Action::FoundCity { unit: founder }).unwrap();
    }
    let city = g.city_at((5, 6)).unwrap();
    let refuge = g.city_at((9, 6)).unwrap();
    let c = g.cities.get_mut(&city).unwrap();
    c.hp = 110;
    c.buildings.push(crate::name!("walls"));
    c.wall_hp = 25;
    for x in 6..=8 {
        g.map.tiles.get_mut(&(x, 6)).unwrap().owner_city = Some(if x <= 7 { city } else { refuge });
    }
    let settler = g.spawn_test_unit("settler", 0, (5, 6));
    g.spawn_test_unit("infantry", 1, (4, 6));
    let gun = g.spawn_test_unit("bombard", 1, (3, 6));
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    (g, settler, city, refuge, gun)
}

#[test]
fn trapped_settler_crosses_only_with_a_next_turn_landing() {
    let (mut g, settler, _, refuge, _) = besieged_coast();
    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();
    let to = g.cities[&refuge].pos;
    assert!(g.path_to(settler, to).is_none());
    assert_eq!(ai.civilian_flee_step(&mut g, 0, settler), Some(true));
    assert_eq!(g.units[&settler].pos, (7, 6));
    assert!(g.is_embarked(&g.units[&settler]));
    let allowance = g.unit_max_moves(settler);
    let u = g.units.get_mut(&settler).unwrap();
    u.moves_left = allowance;
    u.acted = false;
    u.moved = false;
    g.apply(0, &Action::MoveTo { unit: settler, to }).unwrap();
    assert_eq!(g.units[&settler].pos, to);
}

#[test]
fn trapped_settler_stays_when_walls_hold_or_the_crossing_is_unsafe() {
    let (g, settler, city, refuge, gun) = besieged_coast();
    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();
    let stays = |mut board: Game| {
        assert!(!ai.civilian_escapes_falling_city(&mut board, 0, settler));
        assert_eq!(board.units[&settler].pos, board.cities[&city].pos);
    };
    let mut intact = g.clone();
    intact.cities.get_mut(&city).unwrap().wall_hp = 95;
    stays(intact);
    let mut no_gun = g.clone();
    no_gun.remove_unit(gun);
    stays(no_gun);
    let mut unsafe_landing = g.clone();
    unsafe_landing.cities.get_mut(&refuge).unwrap().hp = 50;
    stays(unsafe_landing);
    let mut besieged_landing = g.clone();
    besieged_landing
        .map
        .tiles
        .get_mut(&(10, 6))
        .unwrap()
        .terrain = crate::name!("grassland");
    besieged_landing.spawn_test_unit("infantry", 1, (10, 6));
    stays(besieged_landing);
    let mut exposed = g.clone();
    for x in 6..=8 {
        exposed.map.tiles.get_mut(&(x, 6)).unwrap().owner_city = None;
    }
    stays(exposed);
    let mut blocked = g.clone();
    blocked.spawn_test_unit("settler", 0, g.cities[&refuge].pos);
    stays(blocked);
    let mut patrolled = g;
    patrolled.spawn_test_unit("galley", 1, (8, 6));
    stays(patrolled);
}

/// The live game can hand a Settler to any hostile military owner, not only
/// the Barbarian seat. Keep the native/evaluator envelope frozen, but make
/// the host lessons model the same `resolve_entered_units` rule.
#[test]
fn live_capture_reach_includes_an_at_war_major_without_barbarians() {
    let mut game = Game::new_full(2, 20, 14, 91_401, 60, 0, false);
    game.current = 0;
    let founding_settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("player 0 has a starting Settler");
    game.apply(
        0,
        &Action::FoundCity {
            unit: founding_settler,
        },
    )
    .expect("the starting Settler founds the capital");
    let home = game
        .cities
        .values()
        .find(|city| city.owner == 0)
        .expect("player 0 has a capital")
        .pos;
    let start = game
        .nbrs(home)
        .into_iter()
        .find(|pos| open_land(&game, *pos))
        .expect("open land beside the capital");
    let hostile_pos = game
        .nbrs(start)
        .into_iter()
        .find(|pos| open_land(&game, *pos))
        .expect("open land beside the Settler");
    let settler = game.spawn_test_unit("settler", 0, start);
    let hostile = game.spawn_test_unit("warrior", 1, hostile_pos);
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));

    let native = AdvancedAi::new();
    assert!(
        !native
            .barbarian_reach(&game, 0, start, REACH_SCAN_RADIUS)
            .covers(&game, start),
        "native screens retain the barbarian-only envelope"
    );

    let mut live = AdvancedAi::new();
    live.enable_live_settler_capture_lessons();
    let reach = live.barbarian_reach(&game, 0, start, REACH_SCAN_RADIUS);
    assert!(
        reach.covers(&game, start),
        "the visible at-war major's Warrior can capture the Settler"
    );
    assert!(
        reach.raiders.iter().any(|raider| raider.pos == hostile_pos),
        "the major's unit is represented in the live reach"
    );

    game.at_war.clear();
    assert!(
        live.barbarian_reach(&game, 0, start, REACH_SCAN_RADIUS)
            .is_empty(),
        "a peaceful rival is not a capture threat"
    );
    let _ = settler;
    let _ = hostile;
}

/// A locally clear live board with one Builder inside a Warrior's full
/// movement envelope. The path's first hex is still covered, while the second
/// is safe; this catches a one-step order that strands the Builder in reach.
fn live_builder_escape_fixture() -> (Game, u32, Pos, Pos) {
    let mut game = Game::new_full(2, 20, 14, 91_402, 60, 0, false);
    game.current = 0;
    let founding_settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("player 0 has a starting Settler");
    game.apply(
        0,
        &Action::FoundCity {
            unit: founding_settler,
        },
    )
    .expect("the starting Settler founds the capital");
    let home = game.player_city_ids(0)[0];
    let home = game.cities[&home].pos;
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.players[1].is_barbarian = true;
    game.barb_pid = Some(1);
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));

    let (current, middle, refuge, raider_at) = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|current| open_land(&game, *current) && game.wdist(*current, home) >= 4)
        .find_map(|current| {
            game.nbrs(current)
                .into_iter()
                .filter(|raider| open_land(&game, *raider))
                .find_map(|raider| {
                    game.nbrs(current)
                        .into_iter()
                        .filter(|middle| {
                            open_land(&game, *middle) && game.wdist(*middle, raider) == 2
                        })
                        .find_map(|middle| {
                            game.nbrs(middle)
                                .into_iter()
                                .find(|refuge| {
                                    open_land(&game, *refuge)
                                        && game.wdist(*refuge, current) == 2
                                        && game.wdist(*refuge, raider) == 3
                                })
                                .map(|refuge| (current, middle, refuge, raider))
                        })
                })
        })
        .expect("a three-hex land line away from the capital");
    let builder = game.spawn_test_unit("builder", 0, current);
    let raider = game.spawn_test_unit("warrior", 1, raider_at);
    assert!(
        game.player_can_see(0, raider_at),
        "the Builder's own vision exposes the nearby Barbarian"
    );
    let reach = game.threat_reach(raider);
    assert!(reach.contains(&current) && reach.contains(&middle));
    assert!(
        !reach.contains(&refuge),
        "the second Builder step must be outside the Warrior's reach"
    );
    (game, builder, middle, refuge)
}

#[test]
fn live_builder_uses_the_full_turn_escape_before_work() {
    let (mut game, builder, middle, _refuge) = live_builder_escape_fixture();
    let start = game.units[&builder].pos;
    let mut live = AdvancedAi::new();
    live.enable_live_settler_capture_lessons();
    assert!(live.civilian_reach_safety_on());

    assert!(
        live.advanced_builder_step(&mut game, 0, builder, GrandStrategy::Expansion),
        "the live Builder spends its turn escaping rather than starting work"
    );
    let escaped = game.units[&builder].pos;
    assert_ne!(escaped, middle);
    assert_eq!(game.wdist(start, escaped), 2, "the full safe route is used");
    let reach = live.barbarian_reach(&game, 0, escaped, REACH_SCAN_RADIUS);
    assert!(
        !reach.covers(&game, escaped),
        "the Builder ends the turn outside the known capture envelope"
    );
}

#[test]
fn live_builder_does_not_borrow_a_military_stack_as_protection() {
    let (mut game, builder, _middle, _refuge) = live_builder_escape_fixture();
    let current = game.units[&builder].pos;
    game.spawn_test_unit("warrior", 0, current);
    let mut live = AdvancedAi::new();
    live.enable_live_settler_capture_lessons();
    let reach = live.barbarian_reach(&game, 0, current, REACH_SCAN_RADIUS);
    assert!(reach.covers(&game, current));
    assert!(
        !live.civilian_safe_at(&game, 0, builder, current, &reach),
        "the guard is free to move later this turn, so it cannot make a live Builder safe"
    );
}

#[test]
fn live_builder_refuses_a_job_step_a_barbarian_can_take() {
    let mut game = Game::new_full(2, 20, 14, 91_403, 60, 0, false);
    game.current = 0;
    let founding_settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("player 0 has a starting Settler");
    game.apply(
        0,
        &Action::FoundCity {
            unit: founding_settler,
        },
    )
    .expect("the starting Settler founds the capital");
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    game.players[1].is_barbarian = true;
    game.barb_pid = Some(1);
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    let target = game
        .nbrs(home)
        .into_iter()
        .find(|pos| open_land(&game, *pos))
        .expect("an open Builder job beside the capital");
    let raider_at = game
        .nbrs(target)
        .into_iter()
        .find(|pos| open_land(&game, *pos) && game.wdist(*pos, home) > 1)
        .expect("an open Barbarian tile beside the job but outside the city");
    let builder = game.spawn_test_unit("builder", 0, home);
    let raider = game.spawn_test_unit("warrior", 1, raider_at);
    assert!(game.player_can_see(0, raider_at));

    let mut live = AdvancedAi::new();
    live.enable_live_settler_capture_lessons();
    let reach = live.barbarian_reach(&game, 0, home, REACH_SCAN_RADIUS);
    assert!(reach.covers(&game, target));
    assert!(
        !live.builder_step_out_of_reach(&mut game, 0, builder, target),
        "the live Builder holds in the city rather than take an exposed job step"
    );
    assert_eq!(game.units[&builder].pos, home);

    game.current = 1;
    game.apply(
        1,
        &Action::Move {
            unit: raider,
            to: target,
        },
    )
    .expect("the Barbarian can occupy the job during its hostile phase");
    assert_eq!(
        game.units[&builder].owner, 0,
        "holding in the city preserves the Builder instead of donating it"
    );
}

fn coastal_ship_board(enemy_civ: &str, barbarian: bool, ship_kind: &str) -> (Game, Pos, Pos, Pos) {
    let mut g = Game::new_full(2, 20, 14, 91_429, 60, 0, true);
    g.current = 0;
    g.clear_mirror_cities();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    let shore: Pos = (6, 6);
    let water_near: Pos = (7, 6);
    let ship_pos: Pos = (8, 6);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = match tile.pos {
            p if p == water_near || p == ship_pos => crate::name!("coast"),
            _ => crate::name!("grassland"),
        };
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.cliff_edges = [false; 6];
        tile.river_edges = [false; 6];
    }
    let enemy_pid = if barbarian {
        g.barb_pid.expect("barbarian seat exists")
    } else {
        g.players[1].civ = enemy_civ.to_string();
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        1
    };
    g.spawn_test_unit("settler", 0, shore);
    // Naval raiders (Privateer) are stealthy at distance 2 and only revealed
    // from an adjacent tile under Civ VI rules, so place raiders on water_near
    // (distance 1 from shore) and verify exact unit visibility.
    let spawn_at = if ship_kind == "privateer" {
        water_near
    } else {
        ship_pos
    };
    let ship = g.spawn_test_unit(ship_kind, enemy_pid, spawn_at);
    assert!(g.player_can_see(0, spawn_at) && g.unit_visible_to(ship, 0));
    (g, shore, water_near, ship_pos)
}

#[test]
fn non_raiding_ships_cover_water_but_not_coastal_land() {
    for ship_kind in ["galley", "quadrireme"] {
        let (g, shore, water_near, ship_pos) = coastal_ship_board("Rome", true, ship_kind);
        let ai = AdvancedAi::new();
        let reach = ai.barbarian_reach(&g, 0, shore, REACH_SCAN_RADIUS);
        assert!(
            !reach.covers(&g, shore),
            "non-raiding {ship_kind} cannot capture a civilian on coastal land"
        );
        assert!(
            reach.covers(&g, water_near) && reach.covers(&g, ship_pos),
            "non-raiding {ship_kind} still covers adjacent water tiles for embarked civilians"
        );

        let legacy = AdvancedAi::legacy();
        let legacy_reach = legacy.barbarian_reach(&g, 0, shore, REACH_SCAN_RADIUS);
        assert!(
            legacy_reach.covers(&g, shore),
            "AdvancedAi::legacy() preserves its historical coastal coverage"
        );
    }
}

#[test]
fn naval_raiders_and_norway_naval_melee_cover_coastal_land() {
    let (g_raider, shore, water_near, _) = coastal_ship_board("Rome", true, "privateer");
    let ai = AdvancedAi::new();
    let raider_reach = ai.barbarian_reach(&g_raider, 0, shore, REACH_SCAN_RADIUS);
    assert!(
        raider_reach.covers(&g_raider, shore),
        "a naval raider can Coastal Raid an adjacent coastal land tile"
    );
    assert!(raider_reach.covers(&g_raider, water_near));

    let (g_norway, shore_n, _, _) = coastal_ship_board("Norway", false, "galley");
    let mut live = AdvancedAi::new();
    live.enable_live_settler_capture_lessons();
    let norway_reach = live.barbarian_reach(&g_norway, 0, shore_n, REACH_SCAN_RADIUS);
    assert!(
        norway_reach.covers(&g_norway, shore_n),
        "Norway's naval melee can Coastal Raid adjacent coastal land"
    );

    let (g_rome, shore_r, _, _) = coastal_ship_board("Rome", false, "galley");
    let rome_reach = live.barbarian_reach(&g_rome, 0, shore_r, REACH_SCAN_RADIUS);
    assert!(
        !rome_reach.covers(&g_rome, shore_r),
        "a non-Norway major's Galley cannot Coastal Raid coastal land"
    );
}

/// `gene_screen --auto-arms-off`: which auto-armed rules a seat leaves off
/// follows from its key and the rule's file, and the share is what was asked.
#[test]
fn a_seat_can_leave_auto_armed_rules_off() {
    let mut g = Game::new_full(6, 74, 46, 5_600_000, 250, 0, false);
    g.barb_pid = None;
    let mut ai = AdvancedAi::new();
    ai.retarget(crate::ai::VictoryTarget::Science);
    assert!(ai.large_no_barbarians_planning_game(&g));
    ai.set_auto_arms_off(7, 1000);
    assert!(
        !ai.large_no_barbarians_planning_game(&g),
        "every rule is off"
    );
    let mut off = 0;
    for key in 0..2000 {
        ai.set_auto_arms_off(key, 250);
        let named = ai.auto_arm_is_off("src/ai/advanced/spaceports.rs");
        assert_eq!(
            named,
            ai.auto_arm_is_off("/runner/src/ai/advanced/spaceports.rs")
        );
        off += u32::from(named);
    }
    assert!((420..580).contains(&off), "{off} of 2000 at one in four");
}

/// A globe answers a raider's reach from distances. That has to be the very
/// tiles its disks list, for a raider in sight, one last seen a turn ago and
/// a ship last seen a turn ago, around corners of five neighbours too.
#[test]
fn a_globe_measures_the_tiles_its_disks_list() {
    let mut board = Game::new_full(2, 20, 14, 91_611, 40, 0, false);
    for id in board.units.keys().copied().collect::<Vec<_>>() {
        board.remove_unit(id);
    }
    board.map = crate::world::WorldMap::globe(7);
    board.turn = 20;
    board.at_war.insert((0, 1));
    board.at_war.insert((1, 0));
    let live = || {
        let mut ai = AdvancedAi::new();
        ai.enable_live_settler_capture_lessons();
        ai
    };
    let moves = |g: &Game, kind: &str| g.rules.units[kind].moves.ceil() as i32;
    let centres: Vec<Pos> = board.map.tiles.keys().copied().step_by(37).collect();
    let mut beyond_the_walk = 0;
    for at in centres {
        let mut g = board.clone();
        let beside = g.nbrs(at).into_iter().next().unwrap();
        for (index, tile) in g.map.tiles.values_mut().enumerate() {
            tile.feature = None;
            tile.hills = index % 4 == 0;
            tile.terrain = match index % 5 {
                2 if tile.pos != at && tile.pos != beside => crate::name!("coast"),
                3 if tile.pos != at && tile.pos != beside => crate::name!("mountain"),
                _ => crate::name!("plains"),
            };
        }
        let water = |g: &Game, pos: Pos| g.rules.is_water(g.map.get(pos).unwrap());

        let mut seen = g.clone();
        seen.spawn_test_unit("scout", 0, beside);
        let raider = seen.spawn_test_unit("horseman", 1, at);
        assert!(seen.player_can_see(0, at));
        let walk = seen.threat_reach(raider);
        let floor = seen.wdisk(at, moves(&seen, "horseman"));
        let reach = live().barbarian_reach(&seen, 0, beside, REACH_SCAN_RADIUS);
        assert_eq!(reach.raiders.len(), 1);
        for pos in seen.map.tiles.keys().copied().collect::<Vec<_>>() {
            let on_the_floor = floor.contains(&pos) && !water(&seen, pos);
            assert_eq!(
                reach.raiders[0].reaches(&seen, pos),
                walk.contains(&pos) || on_the_floor,
                "{at:?} in sight, {pos:?}"
            );
            beyond_the_walk += usize::from(on_the_floor && !walk.contains(&pos) && pos != at);
        }

        for (kind, sea) in [("horseman", false), ("galley", true)] {
            let mut remembering = live();
            remembering.hostile_last_seen.insert(
                999_999,
                super::super::RememberedHostile {
                    pos: at,
                    when: g.turn - 1,
                    owner: 1,
                    kind: kind.into(),
                },
            );
            let disk = g.wdisk(at, moves(&g, kind) + 1);
            let reach = remembering.barbarian_reach(&g, 0, beside, REACH_SCAN_RADIUS);
            assert_eq!(reach.raiders.len(), 1);
            for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
                assert_eq!(
                    reach.raiders[0].reaches(&g, pos),
                    disk.contains(&pos) && water(&g, pos) == sea,
                    "{at:?} {kind} remembered, {pos:?}"
                );
            }
        }
    }
    assert!(beyond_the_walk > 0, "the floor adds tiles to the walk");
}
