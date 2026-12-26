use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;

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

/// A Settler with a site and a walk that ran this turn.
fn held() -> (Game, AdvancedAi, u32, Pos) {
    let (game, _, settler) = board();
    let mut ai = waiting(&game, settler, patience(&game));
    let site = site_of(&ai, &game, settler).unwrap();
    assert_ne!(game.units[&settler].pos, site);
    ai.settler_home_sites.insert(settler, site);
    let asked = HomeHold {
        asked_on: Some(game.turn),
        ..HomeHold::default()
    };
    ai.settler_home_holds.insert(settler, asked);
    (game, ai, settler, site)
}

#[test]
fn the_routine_is_kept_off_on_a_turn_the_walk_ran_and_only_with_the_gene() {
    let (game, mut ai, settler, site) = held();
    assert!(!ai.near_home_walk_keeps_the_settler(&game, settler), "off");
    ai.enable_near_home_walk_keeps_its_settler();
    assert!(ai.near_home_walk_keeps_the_settler(&game, settler));

    // Not on a turn the walk did not run, on its site, or with no site.
    let mut later = game.clone();
    later.turn += 1;
    assert!(!ai.near_home_walk_keeps_the_settler(&later, settler));
    let mut there = game.clone();
    there.relocate(settler, site);
    assert!(!ai.near_home_walk_keeps_the_settler(&there, settler));
    ai.settler_home_sites.remove(&settler);
    assert!(!ai.near_home_walk_keeps_the_settler(&game, settler));
}

#[test]
fn a_site_the_walk_makes_no_step_toward_is_set_aside_for_a_time() {
    let (game, mut ai, settler, site) = held();
    ai.enable_near_home_walk_keeps_its_settler();
    let due = patience(&game);
    let idle = |since: u32| HomeHold {
        idle_since: Some(since),
        ..HomeHold::default()
    };

    // One turn short of the count the site is kept.
    ai.settler_home_holds
        .insert(settler, idle(game.turn - due + 1));
    ai.close_to_home_hold_gives_up(&game, settler, due);
    assert_eq!(ai.settler_home_sites.get(&settler), Some(&site));
    assert_eq!(site_of(&ai, &game, settler), Some(site));

    ai.settler_home_holds.insert(settler, idle(game.turn - due));
    ai.settler_targets.insert(settler, site);
    ai.close_to_home_hold_gives_up(&game, settler, due);
    assert!(!ai.settler_home_sites.contains_key(&settler));
    assert!(!ai.settler_targets.contains_key(&settler));
    assert_ne!(site_of(&ai, &game, settler), Some(site));
    assert_eq!(ai.settler_home_holds[&settler].idle_since, None);

    // It is open again after the rest.
    let mut later = game.clone();
    later.turn += game.standard_duration(CLOSE_TO_HOME_IDLE_SITE_STANDARD_TURNS);
    ai.close_to_home_hold_gives_up(&later, settler, due);
    assert!(ai.settler_home_holds[&settler].set_aside.is_empty());
}

/// A turn the walk stepped on is not a turn without a step, however often
/// the Settler's turn is asked for after it.
#[test]
fn a_turn_with_a_step_does_not_count_as_idle() {
    let (mut game, mut ai, settler, _) = held();
    ai.note_close_to_home_step(&game, settler, true);
    ai.note_close_to_home_step(&game, settler, false);
    assert_eq!(ai.settler_home_holds[&settler].idle_since, None);
    game.turn += 1;
    ai.note_close_to_home_step(&game, settler, false);
    ai.note_close_to_home_step(&game, settler, false);
    assert_eq!(ai.settler_home_holds[&settler].idle_since, Some(game.turn));
    game.turn += 1;
    ai.note_close_to_home_step(&game, settler, false);
    assert_eq!(
        ai.settler_home_holds[&settler].idle_since,
        Some(game.turn - 1)
    );
    ai.note_close_to_home_step(&game, settler, true);
    assert_eq!(ai.settler_home_holds[&settler].idle_since, None);
}

#[test]
fn a_hold_follows_its_settler_to_a_new_number() {
    let (_, mut ai, settler, _) = held();
    let hold = ai.settler_home_holds[&settler].clone();
    ai.remap_unit_memory(&std::collections::BTreeMap::from([(settler, 9_001)]));
    assert_eq!(ai.settler_home_holds.get(&9_001), Some(&hold));
    assert_eq!(ai.settler_home_holds.len(), 1);
}

#[test]
fn the_keeps_its_settler_gene_is_opt_in() {
    opt_in_off_in_both_controllers("near-home-walk-keeps-its-settler", |ai| {
        ai.near_home_walk_keeps_its_settler
    });
}

/// The whole Settler turn. Our own Builders stand on every tile nearer to
/// the site, so the walk has no step and nothing threatens the Settler.
/// Without the gene the ordinary routine takes the turn and moves it; with
/// the gene it waits where it stands.
#[test]
fn a_walk_with_no_step_goes_to_the_routine_without_the_gene_and_waits_with_it() {
    for gene in [false, true] {
        let (mut game, _, settler) = board();
        let mut ai = waiting(&game, settler, patience(&game));
        if gene {
            ai.enable_near_home_walk_keeps_its_settler();
        }
        let site = site_of(&ai, &game, settler).unwrap();
        let start = game.units[&settler].pos;
        let left = game.wdist(start, site);
        assert!(left >= 2, "the site is {left} tiles off");
        for step in game.nbrs(start) {
            if game.wdist(step, site) < left {
                game.spawn_test_unit("builder", 0, step);
            }
        }
        ai.settler_home_sites.insert(settler, site);
        let mut probe = game.clone();
        let mut probe_ai = waiting(&game, settler, patience(&game));
        probe_ai.settler_home_sites.insert(settler, site);
        let walk = probe_ai.settler_founds_close_to_home_step(&mut probe, 0, settler);
        eprintln!(
            "DBG gene {gene} start {start:?} site {site:?} left {left} walk {walk:?} pos {:?} home {:?}",
            probe.units.get(&settler).map(|unit| unit.pos),
            probe_ai.settler_home_sites.get(&settler),
        );
        let acted = ai.advanced_settler_step(&mut game, 0, settler);
        eprintln!(
            "DBG after: acted {acted} pos {:?} moves {:?} home {:?} holds {:?} target {:?}",
            game.units.get(&settler).map(|unit| unit.pos),
            game.units.get(&settler).map(|unit| unit.moves_left),
            ai.settler_home_sites.get(&settler),
            ai.settler_home_holds.get(&settler),
            ai.settler_targets.get(&settler),
        );
        let stayed = game
            .units
            .get(&settler)
            .is_some_and(|unit| unit.pos == start);
        assert_eq!(stayed, gene, "gene {gene}: acted {acted}");
        assert_eq!(
            ai.settler_home_sites.get(&settler),
            Some(&site),
            "gene {gene}"
        );
        if gene {
            assert!(!acted);
            assert_eq!(ai.settler_home_holds[&settler].idle_since, Some(game.turn));
        }
    }
}
