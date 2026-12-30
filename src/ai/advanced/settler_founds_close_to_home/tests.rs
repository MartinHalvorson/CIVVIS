use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;

/// Two majors at war with a capital each on flat, explored ground, and a
/// Settler of ours three tiles from home, away from the rival. Returns the
/// board, our capital and the Settler.
fn board() -> (Game, Pos, u32) {
    let mut game = Game::new_full(2, 30, 20, 8_151, 120, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let pos = game.units[&settler].pos;
        game.remove_unit(settler);
        game.found_city_for(pid, pos, None);
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for position in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        game.players[0].explored.insert(position);
    }
    game.barb_camps.clear();
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    game.current = 0;
    game.turn = 50;
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let rival = game.cities[&game.player_city_ids(1)[0]].pos;
    let start = game
        .wring(home, 3)
        .into_iter()
        .max_by_key(|pos| (game.wdist(*pos, rival), *pos))
        .unwrap();
    let settler = game.spawn_test_unit("settler", 0, start);
    (game, home, settler)
}

/// The gene on, and a Settler that set out `turns` ago.
fn waiting(game: &Game, settler: u32, turns: u32) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_settler_founds_close_to_home();
    let clock = (game.turn - turns, game.turn, turns);
    ai.settler_walk_clock.insert(settler, clock);
    ai
}

fn patience(game: &Game) -> u32 {
    game.standard_duration(CLOSE_TO_HOME_STANDARD_TURNS)
}

fn site_of(ai: &AdvancedAi, game: &Game, settler: u32) -> Option<Pos> {
    let visible = ai.battlefront_visibility(game, 0);
    ai.close_to_home_site(game, 0, settler, &visible)
        .map(|(site, _)| site)
}

fn next_turn(game: &mut Game, settler: u32) {
    game.turn += 1;
    if let Some(unit) = game.units.get_mut(&settler) {
        unit.moves_left = 2.0;
        unit.acted = false;
    }
}

/// An open tile `distance` from `from`, off our own ground, clear of `clear`.
fn tile_near(game: &Game, from: Pos, distance: i32, clear: Pos) -> Pos {
    game.wring(from, distance)
        .into_iter()
        .filter(|pos| {
            game.map
                .get(*pos)
                .is_some_and(|tile| tile.owner_city.is_none())
        })
        .filter(|pos| game.unit_ids_at(*pos).is_empty() && game.wdist(*pos, clear) > 1)
        .min()
        .unwrap()
}

#[test]
fn the_rule_waits_its_turns_and_only_with_the_gene() {
    let (game, _, settler) = board();
    let due = patience(&game);
    let mut off = AdvancedAi::new();
    off.settler_walk_clock
        .insert(settler, (game.turn - due, game.turn, due));
    let mut early = waiting(&game, settler, due - 1);
    let mut on = waiting(&game, settler, due);
    let step =
        |ai: &mut AdvancedAi| ai.settler_founds_close_to_home_step(&mut game.clone(), 0, settler);
    assert_eq!(step(&mut off), None, "off, the routine keeps the turn");
    assert_eq!(
        step(&mut early),
        None,
        "one turn early, the routine keeps it"
    );
    assert_eq!(step(&mut on), Some(true));
}

/// Game 9, seat 0, turns 52-80: a raider two or three tiles off sent the
/// Settler back every turn, with open sites beside it.
#[test]
fn a_waiting_settler_founds_near_home_with_a_raider_in_reach() {
    let (mut game, home, settler) = board();
    let mut ai = waiting(&game, settler, patience(&game));
    ai.enable_settler_shelters_from_the_war_3();
    let site = site_of(&ai, &game, settler).expect("open ground near home");
    let raider = tile_near(&game, game.units[&settler].pos, 2, site);
    game.spawn_test_unit("warrior", 1, raider);

    let mut careful = ai.clone();
    careful.disable_settler_founds_close_to_home();
    let turns_to_found = |ai: &mut AdvancedAi, game: &mut Game| {
        (1..=12).find(|_| {
            ai.advanced_settler_step(game, 0, settler);
            next_turn(game, settler);
            !game.units.contains_key(&settler)
        })
    };
    let without = turns_to_found(&mut careful, &mut game.clone());
    let with = turns_to_found(&mut ai, &mut game).expect("it founds");
    assert!(
        without.is_none_or(|turns| turns > with),
        "{with} against {without:?} turns"
    );
    let founded = game.city_at(site).expect("the city stands on its site");
    assert_eq!(game.cities[&founded].owner, 0);
    assert!(game.wdist(site, home) <= CLOSE_TO_HOME_RADIUS);
    assert!(ai.settler_home_sites.is_empty());
}

#[test]
fn a_raider_beside_every_nearer_tile_leaves_the_turn_to_the_routine() {
    let (mut game, _, settler) = board();
    let mut ai = waiting(&game, settler, patience(&game));
    let site = site_of(&ai, &game, settler).unwrap();
    let start = game.units[&settler].pos;
    assert!(game.wdist(start, site) >= 1);
    for step in game.nbrs(start) {
        if game.wdist(step, site) < game.wdist(start, site) {
            game.spawn_test_unit("warrior", 1, step);
        }
    }
    ai.settler_home_sites.insert(settler, site);
    assert_eq!(
        ai.settler_founds_close_to_home_step(&mut game, 0, settler),
        None
    );
    assert_eq!(game.units[&settler].pos, start);
}

/// The rule reads what the seat can see, and no more.
#[test]
fn a_raider_beside_the_site_counts_only_in_sight() {
    let (mut game, home, settler) = board();
    let ai = waiting(&game, settler, patience(&game));
    // A Settler at home sees nothing of a site four tiles off.
    game.remove_unit(settler);
    let settler = game.spawn_test_unit("settler", 0, home);
    let site = site_of(&ai, &game, settler).unwrap();
    let raider = tile_near(&game, site, 1, home);
    game.spawn_test_unit("warrior", 1, raider);
    assert_eq!(site_of(&ai, &game, settler), Some(site), "out of sight");
    let scout = tile_near(&game, raider, 2, raider);
    game.spawn_test_unit("scout", 0, scout);
    assert_ne!(site_of(&ai, &game, settler), Some(site), "in sight");
}

/// The live board renumbers its units when it is rebuilt.
#[test]
fn a_held_site_follows_its_settler_to_a_new_number() {
    let (game, _, settler) = board();
    let mut ai = waiting(&game, settler, patience(&game));
    let site = site_of(&ai, &game, settler).unwrap();
    ai.settler_home_sites.insert(settler, site);
    ai.remap_unit_memory(&std::collections::BTreeMap::from([(settler, 9_001)]));
    assert_eq!(ai.settler_home_sites.get(&9_001), Some(&site));
    assert_eq!(ai.settler_home_sites.len(), 1);
}

/// Makes the rival seat the barbarians, as the boards of `civilian_safety`
/// do: the reach a simulated seat reads counts barbarian soldiers.
fn the_rival_seat_is_the_barbarians(game: &mut Game) {
    game.players[1].is_barbarian = true;
    game.barb_pid = Some(1);
    game.at_war.insert((1, 0));
}

fn in_reach(ai: &AdvancedAi, game: &Game, pos: Pos) -> bool {
    ai.barbarian_reach(game, 0, pos, REACH_SCAN_RADIUS)
        .covers(game, pos)
}

/// Stands a barbarian Warrior two tiles from `target` and two from `seen_from`
/// (a unit of ours sees two tiles), on the first such tile where `holds`. It
/// stands beside neither, and not beside `clear`.
fn raider_two_tiles_from(
    game: &mut Game,
    (target, seen_from, clear): (Pos, Pos, Pos),
    holds: impl Fn(&Game) -> bool,
) {
    let tiles: Vec<Pos> = game
        .wring(target, 2)
        .into_iter()
        .filter(|pos| game.wdist(*pos, seen_from) == 2 && game.wdist(*pos, clear) > 1)
        .filter(|pos| game.unit_ids_at(*pos).is_empty() && game.city_at(*pos).is_none())
        .collect();
    for tile in tiles {
        let raider = game.spawn_test_unit("warrior", 1, tile);
        if holds(game) {
            return;
        }
        game.remove_unit(raider);
    }
    panic!("no tile from which a seen raider reaches {target:?}");
}

/// A Settler with the movement for one step, the tile its walk takes next,
/// and a barbarian Warrior in sight two tiles from that tile: not beside it,
/// and able to walk onto it. Returns the board, the rule's agent, the Settler
/// and that tile.
fn raider_two_tiles_from_the_next_step() -> (Game, AdvancedAi, u32, Pos) {
    let (mut game, _, settler) = board();
    the_rival_seat_is_the_barbarians(&mut game);
    let mut ai = waiting(&game, settler, patience(&game));
    let site = site_of(&ai, &game, settler).expect("open ground near home");
    ai.settler_home_sites.insert(settler, site);
    let start = game.units[&settler].pos;
    assert!(game.wdist(start, site) >= 2, "a walk of two tiles or more");
    let step = game.route_step(settler, site, 0).expect("a first step");
    raider_two_tiles_from(&mut game, (step, start, site), |game| {
        in_reach(&ai, game, step) && game.route_step(settler, site, 0) == Some(step)
    });
    // The movement for that step and no more, whatever the ground charges.
    let cost = game.step_cost_for(settler, start, step);
    game.units.get_mut(&settler).unwrap().moves_left = cost;
    (game, ai, settler, step)
}

/// The rule as it merged: a raider two tiles off the next tile does not
/// stop the step, and the Settler ends its turn where the raider can take it.
#[test]
fn the_walk_as_merged_ends_its_turn_in_a_raiders_reach() {
    let (mut game, mut ai, settler, step) = raider_two_tiles_from_the_next_step();
    assert_eq!(
        ai.settler_founds_close_to_home_step(&mut game, 0, settler),
        Some(true)
    );
    assert_eq!(game.units[&settler].pos, step);
    assert!(in_reach(&ai, &game, step));
}

#[test]
fn the_walk_keeps_out_of_a_raiders_reach() {
    let (mut game, mut ai, settler, step) = raider_two_tiles_from_the_next_step();
    ai.enable_near_home_walk_keeps_out_of_reach();
    let start = game.units[&settler].pos;
    let acted = ai.settler_founds_close_to_home_step(&mut game, 0, settler);
    // A Settler that is gone has founded its city.
    let end = game.units.get(&settler).map(|unit| unit.pos);
    assert_ne!(end, Some(step), "the tile the raider can take");
    assert!(
        end.is_none_or(|end| end == start || !in_reach(&ai, &game, end)),
        "it holds or sidesteps to open ground, and ended at {end:?}"
    );
    assert_eq!(
        acted.is_none(),
        end == Some(start),
        "a held turn is the routine's"
    );
}

/// A Settler that arrives with movement left founds before the raider moves.
#[test]
fn the_walk_still_founds_inside_a_raiders_reach() {
    let (mut game, home, first) = board();
    the_rival_seat_is_the_barbarians(&mut game);
    let site = site_of(&waiting(&game, first, patience(&game)), &game, first)
        .expect("open ground near home");
    game.remove_unit(first);
    let beside = tile_near(&game, site, 1, home);
    let settler = game.spawn_test_unit("settler", 0, beside);
    assert!(game.step_cost_for(settler, beside, site) <= 1.0);
    let mut ai = waiting(&game, settler, patience(&game));
    ai.enable_near_home_walk_keeps_out_of_reach();
    ai.settler_home_sites.insert(settler, site);
    raider_two_tiles_from(&mut game, (site, beside, beside), |game| {
        in_reach(&ai, game, site)
    });
    assert_eq!(
        ai.settler_founds_close_to_home_step(&mut game, 0, settler),
        Some(true)
    );
    let founded = game.city_at(site).expect("the city stands on its site");
    assert_eq!(game.cities[&founded].owner, 0);
}

#[test]
fn the_reach_gene_is_opt_in() {
    opt_in_off_in_both_controllers("near-home-walk-keeps-out-of-reach", |ai| {
        ai.near_home_walk_keeps_out_of_reach
    });
}

/// A new Settler waits three Online turns, and none under the gene, unless it
/// plays by the rules of a live board.
#[test]
fn a_new_settler_turns_home_at_once() {
    for (at_once, live, walks) in [
        (false, false, false),
        (true, false, true),
        (true, true, false),
    ] {
        let (mut game, _, settler) = board();
        let start = game.units[&settler].pos;
        let mut ai = waiting(&game, settler, 0);
        ai.keeps_its_assignment = live;
        if at_once {
            ai.enable_settler_turns_home_at_once();
        }
        let acted = ai.settler_founds_close_to_home_step(&mut game, 0, settler);
        assert_eq!(acted.is_some(), walks, "at once {at_once}, live {live}");
        let stays = game.units.get(&settler).map(|unit| unit.pos) == Some(start);
        assert_eq!(stays, !walks, "at once {at_once}, live {live}");
    }
}

#[test]
fn the_wait_gene_is_opt_in() {
    opt_in_off_in_both_controllers("settler-turns-home-at-once", |ai| {
        ai.settler_turns_home_at_once
    });
}

#[test]
fn the_gene_is_opt_in() {
    opt_in_off_in_both_controllers("settler-founds-close-to-home", |ai| {
        ai.settler_founds_close_to_home
    });
}

fn walk_from_capital() -> (Game, u32, u32) {
    let mut game = Game::new_full(2, 30, 20, 8_151, 120, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.river_edges = [false; 6];
        tile.riverside = false;
    }
    game.current = 0;
    game.turn = 50;
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.found_city_for(0, (8, 8), None);
    game.found_city_for(1, (22, 8), None);
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    let start = (9, 8);
    let uid = game.spawn_test_unit("settler", 0, start);
    game.spawn_test_unit("scout", 0, (14, 7));
    let enemy = game.spawn_test_unit("warrior", 1, (14, 8));
    (game, uid, enemy)
}

fn hills_after_first_step(g: &mut Game) {
    for pos in g.nbrs((10, 8)) {
        if g.wdist((9, 8), pos) == 2 {
            g.map.tiles.get_mut(&pos).unwrap().hills = true;
        }
    }
}

#[test]
fn a_contested_home_walk_checks_shelter_before_spending_its_only_forward_step() {
    let (game, uid, enemy) = walk_from_capital();
    let start = game.units[&uid].pos;
    let held = (12, 8);
    for case in ["unobserved", "off", "safe", "two steps", "at war"] {
        let mut g = game.clone();
        if case != "unobserved" {
            g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
        }
        if case == "safe" {
            g.remove_unit(enemy);
        }
        if case != "two steps" {
            hills_after_first_step(&mut g);
        }
        let mut ai = waiting(&g, uid, patience(&g));
        if case != "off" {
            ai.enable_settler_shelters_from_the_war_3();
        }
        ai.settler_home_sites.insert(uid, held);
        ai.settler_targets.insert(uid, held);
        let action = ai.settler_founds_close_to_home_step(&mut g, 0, uid);
        assert_eq!(ai.settler_targets[&uid], held);
        if case == "at war" {
            assert_eq!(action, None);
            assert_eq!(g.units[&uid].pos, start);
            assert_eq!(
                ai.settler_shelters_from_the_war_step(&mut g, 0, uid),
                Some(true)
            );
            assert_eq!(g.units[&uid].pos, (8, 8));
            assert!(g.units[&uid].moves_left > 0.0);
            assert_eq!(ai.settler_founds_close_to_home_step(&mut g, 0, uid), None);
            assert_eq!(g.units[&uid].pos, (8, 8));
            next_turn(&mut g, uid);
            g.remove_unit(enemy);
            assert_eq!(
                ai.settler_founds_close_to_home_step(&mut g, 0, uid),
                Some(true)
            );
            assert_ne!(g.units[&uid].pos, (8, 8));
        } else {
            assert_eq!(action, Some(true), "{case}");
            assert!(g.wdist(g.units[&uid].pos, held) < g.wdist(start, held));
        }
    }
}

#[test]
fn a_peaceful_home_walk_keeps_its_progress_when_the_other_search_retired_the_site() {
    let (mut game, uid, enemy) = walk_from_capital();
    game.remove_unit(enemy);
    game.at_war.clear();
    let site = (12, 8);
    for case in [
        "peace",
        "unobserved",
        "war",
        "barbarians",
        "ordinary",
        "flat",
    ] {
        let mut g = game.clone();
        if case != "unobserved" {
            g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
        }
        if case == "war" {
            g.at_war.insert((0, 1));
        }
        if case == "barbarians" {
            the_rival_seat_is_the_barbarians(&mut g);
        }
        if case != "flat" {
            hills_after_first_step(&mut g);
        }
        let mut ai = waiting(&g, uid, patience(&g));
        ai.settler_home_sites.insert(uid, site);
        if case != "ordinary" {
            ai.retire_settler_site(&g, uid, site);
        }
        assert_eq!(
            ai.settler_founds_close_to_home_step(&mut g, 0, uid),
            Some(true),
            "{case}"
        );
        if case == "flat" {
            assert_eq!(g.units[&uid].pos, (11, 8));
            continue;
        }
        let start = (9, 8);
        assert_eq!(g.units[&uid].pos, (10, 8));
        assert!(g.can_move(uid, start));
        assert_eq!(
            ai.base.revisits_this_turn(g.turn, uid, start, false),
            case == "peace",
            "{case}"
        );
        if case == "peace" {
            assert!(!ai.base.path_move(&mut g, 0, uid, start));
            assert_eq!(g.units[&uid].pos, (10, 8));
            next_turn(&mut g, uid);
            assert!(!ai.base.revisits_this_turn(g.turn, uid, start, false));
            assert!(ai.advanced_settler_step(&mut g, 0, uid));
            assert_eq!(g.units[&uid].pos, (11, 8));
        }
    }
}
