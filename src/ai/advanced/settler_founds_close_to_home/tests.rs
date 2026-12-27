use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;

/// Two majors at war with a capital each on flat, explored ground, and a
/// Settler of ours three tiles from home, away from the rival. Returns the
/// board, our capital and the Settler.
fn board() -> (Game, Pos, u32) {
    let mut game = Game::new_full(2, 30, 20, 8_145, 120, 0, false);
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

#[test]
fn the_gene_is_opt_in() {
    opt_in_off_in_both_controllers("settler-founds-close-to-home", |ai| {
        ai.settler_founds_close_to_home
    });
}

/// The board's Settler with a guard bound to it on its tile, a site, and the
/// tile the walk steps to first.
fn guarded() -> (Game, AdvancedAi, u32, u32, Pos) {
    let (mut game, _, settler) = board();
    let mut ai = waiting(&game, settler, patience(&game));
    let site = site_of(&ai, &game, settler).unwrap();
    let start = game.units[&settler].pos;
    assert!(game.wdist(start, site) >= 1);
    let guard = game.spawn_test_unit("warrior", 0, start);
    ai.settler_guards.insert(settler, guard);
    ai.settler_home_sites.insert(settler, site);
    (game, ai, settler, guard, start)
}

#[test]
fn the_walk_as_merged_leaves_the_guard_behind() {
    let (mut game, mut ai, settler, guard, start) = guarded();
    assert_eq!(
        ai.settler_founds_close_to_home_step(&mut game, 0, settler),
        Some(true)
    );
    assert_eq!(game.units[&guard].pos, start);
    assert!(game
        .units
        .get(&settler)
        .is_none_or(|unit| unit.pos != start));
}

#[test]
fn the_guard_on_the_settlers_tile_steps_ahead_of_it() {
    let (mut game, mut ai, settler, guard, start) = guarded();
    ai.enable_near_home_walk_brings_its_guard();
    let site = ai.settler_home_sites[&settler];
    let visible = ai.battlefront_visibility(&game, 0);
    let first =
        AdvancedAi::close_to_home_next_tile(&game, 0, settler, site, &visible, |_| true).unwrap();
    assert!(ai.close_to_home_guard_steps_first(&mut game, 0, settler, (start, first)));
    assert_eq!(game.units[&guard].pos, first);
    assert_eq!(
        game.units[&settler].pos, start,
        "the Settler has not moved yet"
    );
}

#[test]
fn a_guarded_walk_ends_its_turn_with_the_guard() {
    let (mut game, mut ai, settler, guard, start) = guarded();
    ai.enable_near_home_walk_brings_its_guard();
    assert_eq!(
        ai.settler_founds_close_to_home_step(&mut game, 0, settler),
        Some(true)
    );
    assert_ne!(game.units[&guard].pos, start);
    // Founded where the guard stands, or still walking and on the guard's tile.
    let together = game
        .units
        .get(&settler)
        .is_none_or(|unit| unit.pos == game.units[&guard].pos);
    assert!(together);
}

#[test]
fn only_the_bound_guard_on_the_settlers_tile_is_moved() {
    // A soldier that is not this Settler's guard stays.
    let (mut game, mut ai, settler, guard, start) = guarded();
    ai.enable_near_home_walk_brings_its_guard();
    ai.settler_guards.remove(&settler);
    ai.settler_founds_close_to_home_step(&mut game, 0, settler);
    assert_eq!(game.units[&guard].pos, start);

    // A bound guard on another tile stays, and so does one out of movement.
    for spent in [false, true] {
        let (mut game, mut ai, settler, guard, start) = guarded();
        ai.enable_near_home_walk_brings_its_guard();
        let post = if spent {
            game.units.get_mut(&guard).unwrap().moves_left = 0.0;
            start
        } else {
            let away = tile_near(&game, start, 1, ai.settler_home_sites[&settler]);
            game.relocate(guard, away);
            away
        };
        assert_eq!(
            ai.settler_founds_close_to_home_step(&mut game, 0, settler),
            Some(true),
            "the walk is as it merged"
        );
        assert_eq!(game.units[&guard].pos, post);
    }
}

#[test]
fn the_brings_its_guard_gene_is_opt_in() {
    opt_in_off_in_both_controllers("near-home-walk-brings-its-guard", |ai| {
        ai.near_home_walk_brings_its_guard
    });
}

/// The out-of-reach board with a guard bound to the Settler on its tile.
fn raider_and_guard() -> (Game, AdvancedAi, u32, u32, Pos) {
    let (mut game, mut ai, settler, step) = raider_two_tiles_from_the_next_step();
    let start = game.units[&settler].pos;
    let guard = game.spawn_test_unit("warrior", 0, start);
    ai.settler_guards.insert(settler, guard);
    assert!(
        in_reach(&ai, &game, step),
        "the guard at home changes no reach"
    );
    (game, ai, settler, guard, step)
}

/// The out-of-reach rule alone tests the step before any guard has moved, so
/// a Settler with its guard on its tile still refuses the tile.
#[test]
fn out_of_reach_alone_refuses_a_step_its_guard_would_cover() {
    let (mut game, mut ai, settler, guard, step) = raider_and_guard();
    ai.enable_near_home_walk_keeps_out_of_reach();
    let start = game.units[&settler].pos;
    ai.settler_founds_close_to_home_step(&mut game, 0, settler);
    assert_eq!(game.units[&guard].pos, start, "nothing moves the guard");
    assert!(game.units.get(&settler).is_none_or(|unit| unit.pos != step));
}

/// With both rules the guard steps onto the tile first and the Settler
/// follows: it ends its turn inside the raider's reach and under its guard.
#[test]
fn the_two_walk_rules_together_take_the_step_under_the_guard() {
    let (mut game, mut ai, settler, guard, step) = raider_and_guard();
    ai.enable_near_home_walk_keeps_out_of_reach();
    ai.enable_near_home_walk_brings_its_guard();
    assert_eq!(
        ai.settler_founds_close_to_home_step(&mut game, 0, settler),
        Some(true)
    );
    assert_eq!(game.units[&guard].pos, step);
    assert_eq!(game.units[&settler].pos, step);
}

/// A guard too hurt to hold a tile opens none: the pair then walks as the
/// out-of-reach rule alone does.
#[test]
fn a_guard_too_hurt_to_hold_the_tile_opens_no_step() {
    let (mut game, mut ai, settler, guard, step) = raider_and_guard();
    ai.enable_near_home_walk_keeps_out_of_reach();
    ai.enable_near_home_walk_brings_its_guard();
    ai.settler_guard_holds = true;
    game.units.get_mut(&guard).unwrap().hp = STACKED_GUARD_MIN_HP - 1;
    ai.settler_founds_close_to_home_step(&mut game, 0, settler);
    assert_ne!(game.units[&guard].pos, step);
    assert!(game.units.get(&settler).is_none_or(|unit| unit.pos != step));
}
