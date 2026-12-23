use super::*;

/// A flat grass world, a Scout at `origin`, and player 0 having charted the
/// disk of `charted` rings around it and nothing else.
fn board(charted: i32) -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 91780, 250, 0, false);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    // A tile with seven whole rings round it: no test here meets the map's edge.
    let origin = *g
        .map
        .tiles
        .keys()
        .find(|p| g.wdisk(**p, 7).len() == 169)
        .unwrap();
    let scout = g.spawn_test_unit("scout", 0, origin);
    g.players[0].explored.clear();
    for pos in g.wdisk(origin, charted) {
        g.players[0].explored.insert(pos);
    }
    (g, scout, origin)
}

/// `board(3)` with the third ring turned to charted coast, all but three
/// tiles side by side: the only ground that leads out of the charted disk.
fn bay_board() -> (Game, u32, Pos, Vec<Pos>) {
    let (mut g, scout, origin) = board(3);
    let ring = g.wring(origin, 3);
    let first = ring[0];
    let mut gap: Vec<Pos> = ring
        .iter()
        .copied()
        .filter(|pos| g.wdist(first, *pos) <= 1)
        .collect();
    gap.sort();
    assert_eq!(gap.len(), 3, "a gap of three tiles side by side");
    for pos in ring {
        if !gap.contains(&pos) {
            g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
        }
    }
    (g, scout, origin, gap)
}

fn explorer(charted_fog_goal: bool) -> BasicAi {
    let mut ai = BasicAi::new();
    ai.explore_commit = true;
    ai.charted_fog_goal = charted_fog_goal;
    ai
}

#[test]
fn fog_across_charted_water_is_not_a_goal() {
    let (g, scout, origin, gap) = bay_board();
    let frontier = explorer(true)
        .charted_fog_frontier(&g, 0, scout)
        .expect("the gap leads to fog");
    // Every fog tile it holds lies beside the gap, four steps out: the
    // centre, two rings, the gap, the fog.
    for (pos, steps) in &frontier {
        assert!(!g.players[0].explored.contains(pos));
        assert!(gap.iter().any(|open| g.wdist(*open, *pos) == 1), "{pos:?}");
        assert_eq!(*steps, 4, "{pos:?}");
    }
    // Off, the sweep takes the fog that uncovers most, which is deep fog on
    // the far side of the charted water as often as not; on, it takes fog the
    // walk reaches.
    let off = explorer(false)
        .exploration_goal(&g, 0, scout, true)
        .expect("fog remains");
    assert!(!frontier.contains_key(&off), "off picked {off:?}");
    assert!(g.wdist(origin, off) > 4);
    let on = explorer(true)
        .exploration_goal(&g, 0, scout, true)
        .expect("fog remains");
    assert!(frontier.contains_key(&on), "on picked {on:?}");
}

#[test]
fn a_charted_island_keeps_the_old_candidates() {
    let (mut g, scout, origin, gap) = bay_board();
    for pos in gap {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    assert!(explorer(true).charted_fog_frontier(&g, 0, scout).is_none());
    let off = explorer(false).exploration_goal(&g, 0, scout, true);
    let on = explorer(true).exploration_goal(&g, 0, scout, true);
    assert!(off.is_some());
    assert_eq!(on, off);
    let _ = origin;
}

#[test]
fn retired_charted_fog_leaves_the_old_candidates() {
    let (g, scout, _origin, _gap) = bay_board();
    let frontier = explorer(true)
        .charted_fog_frontier(&g, 0, scout)
        .expect("the gap leads to fog");
    // The host would not walk the unit onto any fog beside the gap.
    let retire = |ai: BasicAi| {
        ai.explore_dead.borrow_mut().insert(
            scout,
            frontier.keys().map(|pos| (*pos, g.turn + 40)).collect(),
        );
        ai
    };
    let mut off = explorer(false);
    off.explore_dead_targets = true;
    let mut on = explorer(true);
    on.explore_dead_targets = true;
    let off = retire(off).exploration_goal(&g, 0, scout, true);
    let on = retire(on).exploration_goal(&g, 0, scout, true);
    assert!(off.is_some_and(|goal| !frontier.contains_key(&goal)));
    assert_eq!(on, off);
}

#[test]
fn a_walk_round_the_water_counts_as_progress() {
    let (mut g, scout, origin, gap) = bay_board();
    let ai = explorer(true);
    let frontier = ai.charted_fog_frontier(&g, 0, scout).unwrap();
    let goal = *frontier.keys().min().unwrap();
    let from_home = ai.charted_walk_measure(&g, 0, scout, goal).unwrap();
    assert_eq!(from_home, 4 - CHARTED_WALK_MEASURE_BASE);
    assert!(from_home < g.wdist(origin, goal));
    // A step toward the gap is a step along the walk, wherever the goal lies.
    let door = *gap.iter().find(|pos| g.wdist(**pos, goal) == 1).unwrap();
    let toward = g
        .wring(origin, 1)
        .into_iter()
        .min_by_key(|pos| (g.wdist(*pos, door), *pos))
        .unwrap();
    g.units.get_mut(&scout).unwrap().pos = toward;
    assert!(ai.charted_walk_measure(&g, 0, scout, goal).unwrap() < from_home);
    // A goal no charted walk reaches keeps the straight line, and so does
    // every goal with the flag off.
    assert_eq!(ai.charted_walk_measure(&g, 0, scout, origin), None);
    assert_eq!(
        explorer(false).charted_walk_measure(&g, 0, scout, goal),
        None
    );
}

#[test]
fn another_seats_city_closes_the_walk() {
    let (mut g, scout, _origin, gap) = bay_board();
    // One tile of land leads out, and a rival founds a city on it.
    for pos in [gap[0], gap[2]] {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    assert!(explorer(true)
        .charted_fog_frontier(&g, 0, scout)
        .is_some_and(|frontier| frontier.values().all(|steps| *steps == 4)));
    g.found_city_for(1, gap[1], None);
    assert!(explorer(true).charted_fog_frontier(&g, 0, scout).is_none());
}

#[test]
fn fog_the_walk_cannot_reach_is_no_lead() {
    let (mut g, scout, origin, gap) = bay_board();
    let ai = explorer(true);
    let frontier = ai.charted_fog_frontier(&g, 0, scout).unwrap();
    // Fog across the charted water: candidates a lead's caller would offer.
    let across: Vec<Pos> = g
        .wring(origin, 4)
        .into_iter()
        .filter(|pos| !frontier.contains_key(pos))
        .collect();
    assert!(!across.is_empty());
    assert_eq!(ai.charted_lead_goal(&g, 0, scout, &across), None);
    // One tile the walk reaches among them is the lead.
    let reached = *frontier.keys().min().unwrap();
    let mut mixed = across.clone();
    mixed.push(reached);
    assert_eq!(ai.charted_lead_goal(&g, 0, scout, &mixed), Some(reached));
    // A scout whose charted walk touches no fog keeps the nearest candidate.
    for pos in gap {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    assert!(ai.charted_fog_frontier(&g, 0, scout).is_none());
    let nearest = across
        .iter()
        .copied()
        .min_by_key(|pos| (g.wdist(origin, *pos), *pos));
    assert_eq!(ai.charted_lead_goal(&g, 0, scout, &across), nearest);
}

#[test]
fn the_rule_reads_land_units_on_land_with_the_flag_on() {
    let (mut g, scout, origin) = board(2);
    assert!(explorer(false).charted_fog_frontier(&g, 0, scout).is_none());
    let open = explorer(true)
        .charted_fog_frontier(&g, 0, scout)
        .expect("open ground all round");
    // The third ring, three steps out, and nothing deeper.
    assert_eq!(open.len(), g.wring(origin, 3).len());
    assert!(open.values().all(|steps| *steps == 3));
    // A ship is found its goal the old way.
    let water = g.wring(origin, 1)[0];
    g.map.tiles.get_mut(&water).unwrap().terrain = crate::name!("coast");
    let galley = g.spawn_test_unit("galley", 0, water);
    assert!(explorer(true).charted_fog_frontier(&g, 0, galley).is_none());
    // So is a land unit that stands on water.
    g.map.tiles.get_mut(&origin).unwrap().terrain = crate::name!("coast");
    assert!(explorer(true).charted_fog_frontier(&g, 0, scout).is_none());
}

#[test]
fn the_bonus_pays_the_walk_and_earns_the_distance_from_home() {
    let (g, _scout, origin) = board(2);
    let near = g.wring(origin, 3)[0];
    let far = g.wring(origin, 6)[0];
    let frontier: HashMap<Pos, i32> = [(near, 3), (far, 9)].into_iter().collect();
    assert_eq!(
        BasicAi::charted_fog_bonus(&g, Some(&frontier), Some(origin), near),
        3 * CHARTED_OUTWARD_WEIGHT - 3 * CHARTED_WALK_STEP_PRICE
    );
    assert_eq!(
        BasicAi::charted_fog_bonus(&g, Some(&frontier), Some(origin), far),
        6 * CHARTED_OUTWARD_WEIGHT - 9 * CHARTED_WALK_STEP_PRICE
    );
    // Before the first city only the walk is priced.
    assert_eq!(
        BasicAi::charted_fog_bonus(&g, Some(&frontier), None, far),
        -9 * CHARTED_WALK_STEP_PRICE
    );
    // A goal the frontier does not hold, or no frontier, earns nothing.
    assert_eq!(
        BasicAi::charted_fog_bonus(&g, Some(&frontier), Some(origin), origin),
        0
    );
    assert_eq!(BasicAi::charted_fog_bonus(&g, None, Some(origin), near), 0);
}

/// `bay_board` turned inside out: charted coast with a hull on it, the third
/// ring grass all but three tiles side by side, the only water that leads out.
fn lagoon_board(kind: &'static str) -> (Game, u32, Pos, Vec<Pos>) {
    let (mut g, scout, origin, gap) = bay_board();
    g.remove_unit(scout);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("coast");
    }
    for pos in g.wring(origin, 3) {
        if !gap.contains(&pos) {
            g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("grassland");
        }
    }
    let hull = g.spawn_test_unit(kind, 0, origin);
    (g, hull, origin, gap)
}

fn charting_hull(lane_charting_gap: bool) -> BasicAi {
    let mut ai = explorer(false);
    ai.lane_charting_gap = lane_charting_gap;
    ai
}

#[test]
fn a_charting_hull_aims_only_at_fog_its_charted_water_reaches() {
    let (g, galley, origin, gap) = lagoon_board("galley");
    // No lane charts the rivals: the ship is found its goal the old way.
    assert!(charting_hull(false)
        .charted_fog_frontier(&g, 0, galley)
        .is_none());
    let ai = charting_hull(true);
    let frontier = ai
        .charted_fog_frontier(&g, 0, galley)
        .expect("the gap leads to fog");
    assert!(frontier
        .iter()
        .all(|(pos, steps)| *steps == 4 && gap.iter().any(|open| g.wdist(*open, *pos) == 1)));
    let goal = ai.exploration_goal(&g, 0, galley, false).unwrap();
    assert!(frontier.contains_key(&goal), "{goal:?} from {origin:?}");
    assert!(ai.charted_walk_measure(&g, 0, galley, goal).is_some());
}

#[test]
fn a_charting_hull_with_no_way_out_keeps_the_old_candidates() {
    let (mut g, galley, _, gap) = lagoon_board("galley");
    for pos in gap {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("grassland");
    }
    let ai = charting_hull(true);
    assert!(ai.charted_fog_frontier(&g, 0, galley).is_none());
    assert_eq!(
        ai.exploration_goal(&g, 0, galley, false),
        charting_hull(false).exploration_goal(&g, 0, galley, false)
    );
}

/// A hull that can cross Ocean takes the long landfall search instead of the
/// ordinary sweep; the charted water bounds that one too.
#[test]
fn the_long_landfall_search_reads_the_charted_water_too() {
    let (mut g, caravel, origin, _) = lagoon_board("caravel");
    let port = g
        .wring(origin, 3)
        .into_iter()
        .find(|pos| !g.rules.is_water(&g.map.tiles[pos]))
        .unwrap();
    g.found_city_for(0, port, None);
    g.players[0].techs.insert(crate::name!("cartography"));
    let search = |lane: bool| {
        let mut ai = charting_hull(lane);
        ai.contact_fleet = true;
        ai.charts_rival_majorities = true;
        ai.island_exploration = true;
        ai
    };
    let ai = search(true);
    assert!(BasicAi::naval_recon_can_cross_ocean(&g, 0));
    let frontier = ai.charted_fog_frontier(&g, 0, caravel).unwrap();
    let goal = ai.exploration_goal(&g, 0, caravel, false).unwrap();
    assert!(frontier.contains_key(&goal), "{goal:?} is across the land");
    // Without a charting lane the search takes deeper or unreachable fog.
    let before = search(false)
        .exploration_goal(&g, 0, caravel, false)
        .unwrap();
    assert!(!frontier.contains_key(&before), "{before:?}");
}

#[test]
fn a_shut_border_is_not_water_to_chart() {
    let (mut g, galley, _, gap) = lagoon_board("galley");
    let ai = charting_hull(true);
    assert!(ai.charted_fog_frontier(&g, 0, galley).is_some());
    for pos in gap {
        g.closed_borders.insert(pos);
    }
    assert!(ai.charted_fog_frontier(&g, 0, galley).is_none());
}
