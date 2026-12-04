use super::*;

/// A flat grass world with no units but player 0's: a city at `home`, a Scout
/// beside it, a Settler in it named for `site` five tiles east, and the four
/// rings round the city charted.
fn board() -> (Game, AdvancedAi, u32, Pos, Pos) {
    let mut g = Game::new_full(2, 28, 18, 717009, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.resource = None;
        tile.owner_city = None;
        tile.district = None;
        tile.river_edges = [false; 6];
    }
    g.current = 0;
    let home = crate::hex::offset_to_axial(15, 9);
    let site = crate::hex::offset_to_axial(20, 9);
    assert_eq!(g.wdist(home, site), 5);
    g.found_city_for(0, home, None);
    let scout = g.spawn_test_unit("scout", 0, g.nbrs(home)[0]);
    let settler = g.spawn_test_unit("settler", 0, home);
    g.players[0].explored = g.wdisk(home, 4).into_iter().collect();
    let mut ai = AdvancedAi::new();
    ai.settler_targets.insert(settler, site);
    (g, ai, scout, home, site)
}

#[test]
fn the_lead_scout_takes_the_fog_round_a_walking_settlers_site() {
    let (mut g, mut ai, scout, home, site) = board();
    ai.enable_settle_sooner();
    assert_eq!(ai.site_survey_sites(&g, 0).first(), Some(&site));
    let goal = ai
        .site_survey_goal(&g, 0, scout)
        .expect("fog round the site");
    assert!(!g.players[0].explored.contains(&goal));
    assert!(g.wdist(site, goal) <= SITE_SURVEY_RADIUS);
    // It borders ground the scout can walk: the fifth ring round the city.
    assert_eq!(g.wdist(home, goal), 5);
    // The goal in hand stands wherever the scout walks meanwhile.
    ai.base
        .explore_goal
        .borrow_mut()
        .insert(scout, (goal, g.turn));
    let elsewhere = *g
        .wring(home, 3)
        .iter()
        .max_by_key(|pos| (g.wdist(**pos, goal), **pos))
        .unwrap();
    g.units.get_mut(&scout).unwrap().pos = elsewhere;
    assert_eq!(ai.site_survey_goal(&g, 0, scout), Some(goal));
    // With the ground round the site charted the site is surveyed: whatever
    // is asked next lies round another site.
    let round_the_site = g.wdisk(site, SITE_SURVEY_RADIUS + 1);
    g.players[0].explored.extend(round_the_site);
    let next = ai.site_survey_goal(&g, 0, scout);
    assert!(next.is_none_or(|pos| g.wdist(site, pos) > SITE_SURVEY_RADIUS));
}

#[test]
fn the_survey_is_one_scouts_and_settle_sooners() {
    let (mut g, mut ai, scout, home, _site) = board();
    // Off, the scout keeps its lead or the ordinary sweep.
    assert_eq!(ai.site_survey_goal(&g, 0, scout), None);
    ai.enable_settle_sooner();
    assert!(ai.site_survey_goal(&g, 0, scout).is_some());
    // A second scout is not the lead.
    let second = g.spawn_test_unit("scout", 0, g.nbrs(home)[1]);
    assert!(ai.site_survey_goal(&g, 0, scout).is_some());
    assert_eq!(ai.site_survey_goal(&g, 0, second), None);
    // A board with no fog has nothing to survey.
    g.players[0].explored = g.map.tiles.keys().copied().collect();
    assert_eq!(ai.site_survey_goal(&g, 0, scout), None);
}

#[test]
fn a_seat_of_four_cities_plans_no_survey() {
    let (mut g, mut ai, _scout, home, site) = board();
    ai.enable_settle_sooner();
    // The walking Settler's site, and at most one planned behind it.
    let sites = ai.site_survey_sites(&g, 0);
    assert_eq!(sites.first(), Some(&site));
    assert!(sites.len() <= 2);
    // Without the Settler only a planned site is left, while the seat is small.
    ai.settler_targets.clear();
    assert!(ai.site_survey_sites(&g, 0).len() <= 1);
    for column in [3, 9, 24] {
        g.found_city_for(0, crate::hex::offset_to_axial(column, 3), None);
    }
    assert_eq!(g.player_city_ids(0).len(), SITE_SURVEY_CITY_LIMIT);
    assert!(ai.site_survey_sites(&g, 0).is_empty());
    let _ = home;
}

#[test]
fn the_scouts_step_walks_toward_the_site() {
    let (mut g, mut ai, scout, _home, _site) = board();
    ai.enable_settle_sooner();
    let goal = ai
        .site_survey_goal(&g, 0, scout)
        .expect("fog round the site");
    let before = g.units[&scout].pos;
    let moves = g.unit_max_moves(scout);
    let unit = g.units.get_mut(&scout).unwrap();
    unit.moves_left = moves;
    unit.moved = false;
    unit.acted = false;
    assert_eq!(ai.distance_scout_step(&mut g, 0, scout), Some(true));
    let after = g.units[&scout].pos;
    assert!(
        g.players[0].explored.contains(&goal) || g.wdist(after, goal) < g.wdist(before, goal),
        "the scout went from {before:?} to {after:?} for {goal:?}"
    );
}
