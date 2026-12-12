use super::super::settler_walk_deadline::overdue::OVERDUE_SETTLER_RADIUS;
use super::*;

/// Open grassland, our capital at offset (5, 10), a rival's far east, and
/// one of our Settlers seven tiles out with a walk past the overdue clock.
/// Both live overdue genes are on.
fn overdue_walker(seed: u64) -> (Game, AdvancedAi, u32) {
    let mut game = Game::new(2, 34, 20, seed, 250, 0);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.improvement = None;
    }
    game.found_city_for(0, crate::hex::offset_to_axial(5, 10), None);
    game.found_city_for(1, crate::hex::offset_to_axial(31, 10), None);
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.current = 0;
    let start = crate::hex::offset_to_axial(12, 10);
    let settler = game.spawn_test_unit("settler", 0, start);
    let overdue = AdvancedAi::overdue_settler_turns(&game);
    game.turn = overdue + 5;
    let mut ai = AdvancedAi::new();
    ai.enable_overdue_settler_founds_what_it_reaches();
    ai.enable_overdue_clock_counts_the_held_turns();
    ai.settler_walk_clock
        .insert(settler, (1, game.turn, overdue));
    (game, ai, settler)
}

/// Set every tile within `radius` of the Settler aside for it, as the
/// host's refusals and the hold limit do.
fn dead_within(game: &Game, ai: &mut AdvancedAi, settler: u32, radius: i32) {
    let here = game.units[&settler].pos;
    let until = game.turn + 1_000;
    let dead = ai.settler_dead_sites.entry(settler).or_default();
    for pos in game.wdisk(here, radius) {
        dead.insert(pos, until);
    }
}

fn rested(game: &mut Game, settler: u32) {
    if let Some(unit) = game.units.get_mut(&settler) {
        unit.moves_left = 2.0;
        unit.acted = false;
    }
}

#[test]
fn with_nothing_in_four_tiles_the_gene_off_leaves_the_overdue_step_idle() {
    let (mut game, mut ai, settler) = overdue_walker(94_101);
    dead_within(&game, &mut ai, settler, OVERDUE_SETTLER_RADIUS);
    assert!(ai.overdue_settler_site(&game, 0, settler).is_none());
    rested(&mut game, settler);
    assert_eq!(
        ai.overdue_settler_step(&mut game, 0, settler),
        None,
        "off, the Settler goes back to the far search"
    );
    assert!(ai.overdue_settler_sites.is_empty());
    assert!(ai.overdue_wide_empty.is_empty(), "exact no-op off");
}

#[test]
fn the_gene_holds_a_legal_site_within_ten_and_walks_to_it() {
    let (mut game, mut ai, settler) = overdue_walker(94_102);
    dead_within(&game, &mut ai, settler, OVERDUE_SETTLER_RADIUS);
    ai.enable_overdue_settler_widens_its_reach();
    let start = game.units[&settler].pos;
    rested(&mut game, settler);
    assert_eq!(ai.overdue_settler_step(&mut game, 0, settler), Some(true));
    let (site, _) = ai.overdue_settler_sites[&settler];
    let reach = game.wdist(start, site);
    assert!(
        reach > OVERDUE_SETTLER_RADIUS && reach <= OVERDUE_SETTLER_WIDE_RADIUS,
        "the held site lies past four tiles and within ten ({reach})"
    );
    assert_eq!(ai.settler_targets.get(&settler), Some(&site));
    assert!(game.wdist(game.units[&settler].pos, site) < reach);
    // The next turn keeps the same site rather than picking again.
    game.turn += 1;
    rested(&mut game, settler);
    assert_eq!(ai.overdue_settler_step(&mut game, 0, settler), Some(true));
    assert_eq!(ai.overdue_settler_sites[&settler].0, site);
}

#[test]
fn the_wide_site_is_founded_on_arrival() {
    let (mut game, mut ai, settler) = overdue_walker(94_103);
    dead_within(&game, &mut ai, settler, OVERDUE_SETTLER_RADIUS);
    ai.enable_overdue_settler_widens_its_reach();
    let cities = game.player_city_ids(0).len();
    let mut site = None;
    for _ in 0..12 {
        rested(&mut game, settler);
        ai.overdue_settler_step(&mut game, 0, settler);
        if !game.units.contains_key(&settler) {
            break;
        }
        site = site.or(ai.overdue_settler_sites.get(&settler).map(|(pos, _)| *pos));
        game.turn += 1;
    }
    assert_eq!(game.player_city_ids(0).len(), cities + 1, "a city stands");
    let site = site.expect("a site was held");
    assert!(game.city_at(site).is_some(), "on the held site");
}

#[test]
fn a_site_within_four_tiles_is_still_preferred() {
    let (mut game, ai, settler) = overdue_walker(94_104);
    let mut on = ai.clone();
    on.enable_overdue_settler_widens_its_reach();
    let near = ai
        .overdue_settler_site(&game, 0, settler)
        .expect("open ground has a legal site within four tiles");
    let mut off = ai;
    let mut game_on = game.clone();
    rested(&mut game, settler);
    rested(&mut game_on, settler);
    assert_eq!(off.overdue_settler_step(&mut game, 0, settler), Some(true));
    assert_eq!(
        on.overdue_settler_step(&mut game_on, 0, settler),
        Some(true)
    );
    assert_eq!(
        off.overdue_settler_sites.get(&settler).map(|(pos, _)| *pos),
        Some(near.0)
    );
    assert_eq!(
        on.overdue_settler_sites.get(&settler).map(|(pos, _)| *pos),
        Some(near.0)
    );
    assert!(
        on.overdue_wide_empty.is_empty(),
        "the wide search was never asked"
    );
}

#[test]
fn an_empty_wide_search_waits_out_its_recheck_on_the_same_tile() {
    let (mut game, mut ai, settler) = overdue_walker(94_105);
    dead_within(&game, &mut ai, settler, OVERDUE_SETTLER_WIDE_RADIUS);
    ai.enable_overdue_settler_widens_its_reach();
    assert_eq!(ai.overdue_settler_wide_site(&game, 0, settler), None);
    let here = game.units[&settler].pos;
    assert_eq!(
        ai.overdue_wide_empty.get(&settler),
        Some(&(here, game.turn))
    );
    // Ground opens up six tiles out, but the same tile is not asked again
    // inside the recheck.
    let opened: Vec<Pos> = game
        .wdisk(here, OVERDUE_SETTLER_WIDE_RADIUS)
        .into_iter()
        .filter(|pos| game.wdist(here, *pos) == 6)
        .collect();
    for pos in &opened {
        ai.settler_dead_sites.get_mut(&settler).unwrap().remove(pos);
    }
    game.turn += OVERDUE_WIDE_RECHECK_TURNS - 1;
    assert_eq!(ai.overdue_settler_wide_site(&game, 0, settler), None);
    game.turn += 1;
    let (site, _) = ai
        .overdue_settler_wide_site(&game, 0, settler)
        .expect("asked again after the recheck");
    assert_eq!(game.wdist(here, site), 6);
    assert!(ai.overdue_wide_empty.is_empty());
}
