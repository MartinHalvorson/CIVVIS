use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use std::collections::BTreeSet;

/// Two majors at war with a capital each on flat, explored ground, and a
/// Settler of ours three tiles from home, away from the rival. Returns the
/// board, our capital and the Settler.
fn board() -> (Game, Pos, u32) {
    let mut game = Game::new_full(2, 30, 20, 8_133, 120, 0, false);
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

#[test]
fn the_gene_is_opt_in() {
    opt_in_off_in_both_controllers("settler-founds-close-to-home", |ai| {
        ai.settler_founds_close_to_home
    });
}

/// A pocket on the way to the site. From the Settler the route runs over
/// `first` and `blocked` to the site; a Builder of ours stands on `blocked`
/// and never leaves; every other tile beside `first` is a mountain. A route
/// ignores the units past its first step, so from the Settler's tile it runs
/// into the pocket, and from `first` it runs back out. Returns the tiles
/// `[start, first, blocked, site]`.
///
/// The three tiles are the first in board order that make the walk as merged
/// end its turn where it began.
fn pocket() -> (Game, AdvancedAi, u32, [Pos; 4]) {
    let (game, _, settler) = board();
    let ai = waiting(&game, settler, patience(&game));
    let start = game.units[&settler].pos;
    let visible = ai.battlefront_visibility(&game, 0);
    let mut lines = Vec::new();
    for first in game.nbrs(start) {
        for blocked in game.nbrs(first) {
            if game.wdist(start, blocked) == 2 {
                let sites = game.nbrs(blocked).into_iter();
                lines.extend(sites.map(|site| [start, first, blocked, site]));
            }
        }
    }
    let walled = |[start, first, blocked, site]: [Pos; 4]| {
        if game.wdist(start, site) != 3
            || !ai.close_to_home_site_stands(&game, 0, settler, site, &visible)
        {
            return None;
        }
        let mut game = game.clone();
        for wall in game.nbrs(first) {
            if wall != start && wall != blocked {
                game.map.tiles.get_mut(&wall).unwrap().terrain = crate::name!("mountain");
            }
        }
        game.spawn_test_unit("builder", 0, blocked);
        let mut ai = ai.clone();
        ai.settler_home_sites.insert(settler, site);
        let (mut tried, mut walker) = (game.clone(), ai.clone());
        let walked = walker.settler_founds_close_to_home_step(&mut tried, 0, settler);
        (walked == Some(true) && tried.units[&settler].pos == start).then_some((
            game,
            ai,
            settler,
            [start, first, blocked, site],
        ))
    };
    let found = lines.into_iter().find_map(walled);
    found.expect("a pocket the walk as merged paces in")
}

/// Seed 946000000, seat 5, turns 120 to 186: 411 steps between two tiles.
#[test]
fn the_walk_as_merged_paces_in_and_out_of_a_pocket() {
    let (mut game, mut ai, settler, [start, ..]) = pocket();
    for turn in 0..6 {
        let walked = ai.settler_founds_close_to_home_step(&mut game, 0, settler);
        assert_eq!(walked, Some(true), "turn {turn}");
        assert_eq!(game.units[&settler].pos, start, "turn {turn}");
        next_turn(&mut game, settler);
    }
}

#[test]
fn the_walk_learns_the_dead_end_and_goes_around_it() {
    let (mut game, mut ai, settler, [start, first, _, site]) = pocket();
    ai.enable_near_home_walk_gives_up_a_stalled_site();
    let walked = ai.settler_founds_close_to_home_step(&mut game, 0, settler);
    assert_eq!(walked, Some(true));
    assert_eq!(
        game.units[&settler].pos, start,
        "in, and out by the same step"
    );
    let walk = &ai.settler_home_walks[&settler];
    assert_eq!(walk.dead_ends, BTreeSet::from([first]));

    let mut stood = BTreeSet::from([start]);
    let founded = (1..=12).find(|turn| {
        next_turn(&mut game, settler);
        let walked = ai.settler_founds_close_to_home_step(&mut game, 0, settler);
        assert_eq!(walked, Some(true), "turn {turn}");
        let Some(unit) = game.units.get(&settler) else {
            return true;
        };
        assert_ne!(unit.pos, first, "turn {turn}");
        assert!(stood.insert(unit.pos), "turn {turn}: new ground every turn");
        false
    });
    assert!(founded.is_some(), "it goes around and founds");
    let city = game.city_at(site).expect("the city stands on its site");
    assert_eq!(game.cities[&city].owner, 0);
    assert!(ai.settler_home_walks[&settler].given_up.is_empty());
}

/// The same pocket with one other way to the site, held by a second Builder:
/// the walk learns the first dead end, goes around to the second way in, and
/// is turned back there.
#[test]
fn the_walk_sets_aside_a_site_every_way_to_is_held() {
    let (pocket, mut ai, settler, [start, first, blocked, site]) = pocket();
    ai.enable_near_home_walk_gives_up_a_stalled_site();
    let around = BTreeSet::from([first]);
    let two_ways = |other: Pos| {
        let mut game = pocket.clone();
        if other == blocked || !game.unit_ids_at(other).is_empty() {
            return None;
        }
        for wall in game.nbrs(site) {
            if wall != blocked && wall != other {
                game.map.tiles.get_mut(&wall).unwrap().terrain = crate::name!("mountain");
            }
        }
        game.spawn_test_unit("builder", 0, other);
        let way = game.route_step_avoiding_tiles(settler, site, &around);
        way.is_some().then_some(game)
    };
    let mut game = pocket
        .nbrs(site)
        .into_iter()
        .find_map(two_ways)
        .expect("a second way in");
    assert_eq!(game.units[&settler].pos, start);

    let due = patience(&game);
    let mut idle = 0;
    let set_aside = (0..40).find(|turn| {
        let walked = ai.settler_founds_close_to_home_step(&mut game, 0, settler);
        if ai.settler_home_walks[&settler].given_up.contains(&site) {
            return true;
        }
        assert_eq!(
            ai.settler_home_sites.get(&settler),
            Some(&site),
            "turn {turn}"
        );
        idle = if walked.is_none() { idle + 1 } else { 0 };
        next_turn(&mut game, settler);
        false
    });
    assert!(set_aside.is_some(), "it sets the site aside");
    assert_eq!(idle, due, "after {due} turns turned back");
    assert!(game.city_at(site).is_none());
    assert!(ai.settler_dead_sites[&settler].contains_key(&site));
    assert_ne!(ai.settler_targets.get(&settler), Some(&site));
    assert_ne!(ai.settler_home_sites.get(&settler), Some(&site));
    if game.units.contains_key(&settler) {
        assert_ne!(site_of(&ai, &game, settler), Some(site));
    }
}

/// Waiting is not pacing: no step back was open to it, so it keeps its site
/// for the day the raiders leave.
#[test]
fn a_settler_that_waits_for_raiders_keeps_its_site() {
    let (mut game, _, settler) = board();
    let mut ai = waiting(&game, settler, patience(&game));
    ai.enable_near_home_walk_gives_up_a_stalled_site();
    let site = site_of(&ai, &game, settler).unwrap();
    let start = game.units[&settler].pos;
    for step in game.nbrs(start) {
        if game.wdist(step, site) < game.wdist(start, site) {
            game.spawn_test_unit("warrior", 1, step);
        }
    }
    ai.settler_home_sites.insert(settler, site);
    for turn in 0..patience(&game) + 3 {
        let walked = ai.settler_founds_close_to_home_step(&mut game, 0, settler);
        assert_eq!(walked, None, "turn {turn}");
        assert_eq!(game.units[&settler].pos, start, "turn {turn}");
        assert_eq!(
            ai.settler_home_sites.get(&settler),
            Some(&site),
            "turn {turn}"
        );
        next_turn(&mut game, settler);
    }
    assert!(ai.settler_home_walks[&settler].given_up.is_empty());
}

/// Only the walk's own steps count: a Settler the routine took back walks
/// out the same way, turn after turn, and keeps its site.
#[test]
fn a_settler_brought_back_by_the_routine_walks_the_same_way_again() {
    let (mut game, _, settler) = board();
    let mut ai = waiting(&game, settler, patience(&game));
    ai.enable_near_home_walk_gives_up_a_stalled_site();
    let start = game.units[&settler].pos;
    let visible = ai.battlefront_visibility(&game, 0);
    let mut far = game.wring(start, 3).into_iter();
    let site = far
        .find(|site| ai.close_to_home_site_stands(&game, 0, settler, *site, &visible))
        .expect("a site more than a turn's walk away");
    ai.settler_home_sites.insert(settler, site);
    let mut first = None;
    for turn in 0..patience(&game) + 3 {
        let walked = ai.settler_founds_close_to_home_step(&mut game, 0, settler);
        assert_eq!(walked, Some(true), "turn {turn}");
        let stands = game.units[&settler].pos;
        assert_ne!(stands, start, "turn {turn}");
        assert_eq!(*first.get_or_insert(stands), stands, "turn {turn}");
        assert_eq!(
            ai.settler_home_sites.get(&settler),
            Some(&site),
            "turn {turn}"
        );
        game.relocate(settler, start);
        next_turn(&mut game, settler);
    }
    let walk = &ai.settler_home_walks[&settler];
    assert!(walk.dead_ends.is_empty() && walk.given_up.is_empty());
}

/// The whole Settler turn, the ordinary routine included.
#[test]
fn a_settler_in_a_pocket_founds_with_the_gene_and_not_without() {
    let (game, ai, settler, _) = pocket();
    let turns_to_found = |ai: &mut AdvancedAi, game: &mut Game| {
        (1..=40).find(|_| {
            ai.advanced_settler_step(game, 0, settler);
            next_turn(game, settler);
            !game.units.contains_key(&settler)
        })
    };
    let without = turns_to_found(&mut ai.clone(), &mut game.clone());
    assert_eq!(without, None, "as merged it paces for forty turns");
    let mut gives_up = ai.clone();
    gives_up.enable_near_home_walk_gives_up_a_stalled_site();
    let with = turns_to_found(&mut gives_up, &mut game.clone());
    assert!(with.is_some(), "it founds on another site");
}

#[test]
fn a_walk_follows_its_settler_to_a_new_number() {
    let (mut game, mut ai, settler, _) = pocket();
    ai.enable_near_home_walk_gives_up_a_stalled_site();
    ai.settler_founds_close_to_home_step(&mut game, 0, settler);
    let walk = ai.settler_home_walks[&settler].clone();
    ai.remap_unit_memory(&std::collections::BTreeMap::from([(settler, 9_001)]));
    assert_eq!(ai.settler_home_walks.get(&9_001), Some(&walk));
    assert_eq!(ai.settler_home_walks.len(), 1);
}

#[test]
fn the_stalled_site_gene_is_opt_in() {
    opt_in_off_in_both_controllers("near-home-walk-gives-up-a-stalled-site", |ai| {
        ai.near_home_walk_gives_up_a_stalled_site
    });
}
