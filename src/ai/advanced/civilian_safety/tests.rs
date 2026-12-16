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
    g.units.get_mut(&guard).unwrap().hp = 47;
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
    g.units.get_mut(&guard).unwrap().hp = 47;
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

    let mut native = AdvancedAi::new();
    native.enable_civilian_out_of_reach();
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

/// Live 173830Z (Deity Indonesia, t96): a Settler was taken one tile from
/// its own city, and the capture lessons read that standing city as its
/// founding, so the ground kept no scar; the next Settler walked to a site
/// three tiles from the spot and was taken at t102. Under
/// `capture-scar-reads-the-new-city` only a city new since the last resolve
/// is a founding: a Settler that vanishes beside a city that already stood
/// scars the ground, and one that founds still leaves no scar. Off, the
/// any-city rule answers as before.
#[test]
fn a_settler_taken_beside_a_standing_city_scars_the_ground_under_the_gene() {
    use crate::ai::Ai;

    let mut game = Game::new_full(2, 20, 14, 91_407, 60, 0, false);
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
    let beside = game
        .nbrs(home)
        .into_iter()
        .find(|pos| open_land(&game, *pos))
        .expect("open land beside the capital");

    let mut gene = AdvancedAi::new();
    gene.enable_live_bridge();
    assert!(
        gene.live_settler_capture_lessons,
        "the live bridge carries the lessons"
    );
    assert!(!gene.capture_scar_reads_the_new_city, "the gene ships off");
    let mut stock = gene.clone();
    gene.enable_capture_scar_reads_the_new_city();
    let journal = crate::reasoning::Journal::recording();
    gene.attach_journal(journal.handle());
    // A first resolve records the cities that stand before any loss.
    gene.resolve_vanished_settlers(&game, 0);
    stock.resolve_vanished_settlers(&game, 0);

    let taken = game.spawn_test_unit("settler", 0, beside);
    gene.settler_last_seen.insert(taken, beside);
    stock.settler_last_seen.insert(taken, beside);
    game.remove_unit(taken);
    gene.resolve_vanished_settlers(&game, 0);
    stock.resolve_vanished_settlers(&game, 0);
    assert!(
        gene.settler_capture_scars.contains_key(&beside),
        "taken beside a city that already stood: the ground is scarred"
    );
    let lines: Vec<String> = journal
        .since(0)
        .thoughts
        .iter()
        .map(|thought| format!("{} | {}", thought.headline, thought.detail))
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("vanished beside a standing city")),
        "and the journal says why; journal:\n{}",
        lines.join("\n")
    );
    assert!(
        stock.settler_capture_scars.is_empty(),
        "off, the standing city still reads as the founding"
    );

    // A Settler that founds a new city is spent, not taken, under the gene.
    // Clear the first scar so its three-tile disk cannot cover the new site.
    gene.settler_capture_scars.clear();
    let candidates: Vec<Pos> = game
        .wdisk(home, 6)
        .into_iter()
        .filter(|pos| game.wdist(*pos, home) >= 4 && open_land(&game, *pos))
        .collect();
    let site = candidates
        .into_iter()
        .find(|pos| {
            let probe = game.spawn_test_unit("settler", 0, *pos);
            let legal = game.can_found_city(probe);
            game.remove_unit(probe);
            legal
        })
        .expect("a legal site four to six tiles out");
    let founder = game.spawn_test_unit("settler", 0, site);
    gene.settler_last_seen.insert(founder, site);
    game.apply(0, &Action::FoundCity { unit: founder })
        .expect("the site is legal");
    gene.resolve_vanished_settlers(&game, 0);
    assert!(
        !gene.settler_capture_scars.contains_key(&site),
        "a founding leaves a city, not a scar"
    );
}
