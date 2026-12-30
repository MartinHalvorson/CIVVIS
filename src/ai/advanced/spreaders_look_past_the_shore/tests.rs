use super::*;

/// How far the seat has seen around the start: open water in every direction.
const SEEN: i32 = 6;

/// LeapOfFaith's board in the middle of a crossing: it has seen water around
/// the start and nothing beyond it, holds a religion, and has met a rival none
/// of whose cities it knows. Returns the game, its Apostles and the start.
fn at_sea(apostles: usize, tech: bool) -> (Game, Vec<u32>, Pos) {
    let mut g = Game::new_full(2, 44, 26, 940_100, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.current = 0;
    g.turn = 82;
    g.edit_rules().enable_unknown_terrain();
    let start = crate::hex::offset_to_axial(22, 13);
    for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        let seen = g.wdist(pos, start) <= SEEN;
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.feature = None;
        tile.resource = None;
        tile.terrain = if seen {
            "ocean".into()
        } else {
            "unknown".into()
        };
    }
    g.grow_player_frontier(3);
    g.players[0].explored = g.wdisk(start, SEEN).into_iter().collect();
    g.players[0].religion = Some("Buddhism".into());
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    std::sync::Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(8);
    if tech {
        for tech in ["sailing", "shipbuilding", "cartography"] {
            g.players[0].techs.insert(Name::new(tech));
        }
    }
    let corps = g.wdisk(start, 1).into_iter().take(apostles);
    let corps = corps
        .collect::<Vec<_>>()
        .into_iter()
        .map(|pos| {
            let uid = g.spawn_test_unit("apostle", 0, pos);
            let unit = g.units.get_mut(&uid).unwrap();
            unit.religion = Some("Buddhism".into());
            unit.charges = 3;
            uid
        })
        .collect();
    (g, corps, start)
}

fn crusader() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_charts_the_rivals();
    ai
}

#[test]
fn an_apostle_at_sea_with_no_open_fog_makes_for_the_edge_of_the_water() {
    let (mut g, corps, start) = at_sea(1, true);
    let ai = crusader();
    let uid = corps[0];
    // What held the fleet: to a land unit, no unseen tile beyond water is open.
    let mut unseen = g.map.tiles.values().filter(|tile| g.rules.is_unknown(tile));
    assert!(unseen.all(|tile| !g.unit_can_traverse(uid, tile.pos)));

    let goal = ai
        .religion_seat_charting_goal(&g, 0, uid, "Buddhism", true)
        .expect("the edge of the known water");
    assert_eq!(g.wdist(start, goal), SEEN + 1);
    assert!(g.rules.is_unknown(&g.map.tiles[&goal]));
    assert_eq!(ai.charting_stop_range(&g, uid, goal), 1);

    let before = g.wdist(g.units[&uid].pos, goal);
    assert!(ai.religion_seat_spreader_charts(&mut g, 0, uid, "Buddhism", true));
    assert!(g.wdist(g.units[&uid].pos, goal) < before, "it sails there");
    // On the next step it holds its course.
    assert_eq!(
        ai.religion_seat_charting_goal(&g, 0, uid, "Buddhism", true),
        Some(goal)
    );
}

#[test]
fn the_corps_fans_out() {
    let (g, corps, _) = at_sea(3, true);
    let ai = crusader();
    let goals: Vec<Pos> = corps
        .iter()
        .map(|uid| {
            ai.religion_seat_charting_goal(&g, 0, *uid, "Buddhism", true)
                .expect("a goal for each")
        })
        .collect();
    for (index, goal) in goals.iter().enumerate() {
        for other in &goals[..index] {
            assert!(g.wdist(*goal, *other) >= FAN_OUT, "{goals:?}");
        }
    }
}

#[test]
fn before_it_can_embark_it_stays_ashore() {
    let (g, corps, _) = at_sea(1, false);
    let ai = crusader();
    assert_eq!(
        ai.religion_seat_charting_goal(&g, 0, corps[0], "Buddhism", true),
        None
    );
}

#[test]
fn with_the_ocean_open_it_leaves_the_last_fog_of_its_own_shore() {
    let (mut g, corps, start) = at_sea(1, true);
    let ai = crusader();
    let uid = corps[0];
    // A strip of known land at the rim, and so unseen ground that is open to it.
    let rim = |pos: &Pos| g.wdist(*pos, start) == SEEN && pos.1 > start.1 + 3;
    let land: Vec<Pos> = g.wdisk(start, SEEN).into_iter().filter(rim).collect();
    for pos in &land {
        g.map.tiles.get_mut(pos).unwrap().terrain = "plains".into();
    }
    g.grow_player_frontier(3);
    let ashore = AdvancedAi::missionary_expedition_goal(&g, 0, uid, &[]);
    let ashore = ashore.expect("unseen ground beyond the strip");
    ai.charting_goals.borrow_mut().insert(uid, ashore);
    let goal = ai
        .religion_seat_charting_goal(&g, 0, uid, "Buddhism", true)
        .expect("the edge of the known water");
    assert!(g.map.tiles[&goal].assumed_navigable, "{goal:?}");

    // A chair of the frozen field goes on as before.
    let mut frozen = crusader();
    frozen.set_rival_rules_frozen();
    frozen.charting_goals.borrow_mut().insert(uid, ashore);
    assert_eq!(
        frozen.religion_seat_charting_goal(&g, 0, uid, "Buddhism", true),
        Some(ashore)
    );
}

#[test]
fn half_of_the_searchers_stay_on_their_own_shore() {
    let (mut g, corps, start) = at_sea(3, true);
    let ai = crusader();
    let (uid, others) = (corps[0], &corps[1..]);
    for pos in g.wdisk(start, 1) {
        g.map.tiles.get_mut(&pos).unwrap().terrain = "plains".into();
    }
    let unseen = g.map.tiles.values().filter(|tile| tile.assumed_navigable);
    let unseen: Vec<Pos> = unseen.map(|tile| tile.pos).take(2).collect();
    let (sea, ashore) = (unseen[0], unseen[1]);
    let tile = g.map.tiles.get_mut(&ashore).unwrap();
    (tile.assumed_navigable, tile.assumed_traversable) = (false, true);
    let look = |first: Pos, second: Pos| {
        let mut goals = ai.charting_goals.borrow_mut();
        goals.insert(others[0], first);
        goals.insert(others[1], second);
        drop(goals);
        ai.looks_past_the_shore(&g, 0, uid)
    };
    assert!(look(ashore, ashore), "nobody looks there yet");
    assert!(look(sea, ashore), "half do");
    assert!(!look(sea, sea), "enough do");
    // The goal of a unit that is gone does not count.
    let gone = others[1];
    g.remove_unit(gone);
    ai.charting_goals.borrow_mut().insert(others[0], ashore);
    assert!(ai.looks_past_the_shore(&g, 0, uid));
    ai.charting_goals.borrow_mut().insert(others[0], sea);
    assert!(!ai.looks_past_the_shore(&g, 0, uid));
    // One already at sea goes on.
    let tile = g.units[&uid].pos;
    g.map.tiles.get_mut(&tile).unwrap().terrain = "ocean".into();
    assert!(g.is_embarked(&g.units[&uid]));
    assert!(ai.looks_past_the_shore(&g, 0, uid));
}

fn known_board() -> Game {
    let mut g = Game::new_full(1, 24, 16, 815_203, 180, 0, false);
    g.edit_rules().enable_unknown_terrain();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
    }
    g
}

#[test]
fn shore_counts_follow_reveals_and_writes_on_sibling_maps() {
    let pos = (8, 5);
    let mut dark = known_board();
    let mut seen = dark.clone();
    dark.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("unknown");
    seen.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    assert_eq!(dark.map.tiles.epoch(), seen.map.tiles.epoch());
    for (g, expected) in [(&dark, 1), (&seen, 0), (&dark, 1)] {
        assert_eq!(unseen_around(g, pos), expected);
        assert_eq!(unseen_around(g, pos), expected);
        assert_eq!(unseen_around(g, (13, 5)), expected);
        assert_eq!(unseen_around(g, (14, 5)), 0);
    }
    dark.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    assert_eq!(unseen_around(&dark, pos), 0);
}

#[test]
fn shore_counts_follow_the_seam_and_match_the_disk_at_both_poles() {
    use crate::world::Topology;
    let mut g = known_board();
    let at = crate::hex::offset_to_axial;
    let seam = at(0, 7);
    g.map.tiles.get_mut(&at(23, 7)).unwrap().terrain = crate::name!("unknown");
    g.map.topology = Topology::Cylinder;
    assert_eq!(unseen_around(&g, seam), 1);
    g.map.topology = Topology::Rectangle;
    assert_eq!(unseen_around(&g, seam), 0);

    for tile in g.map.tiles.values_mut().step_by(3) {
        tile.terrain = crate::name!("unknown");
    }
    for shape in [Topology::Rectangle, Topology::Cylinder] {
        g.map.topology = shape;
        for &pos in g.map.tiles.keys() {
            let expected = g
                .map
                .disk(pos, REVEAL_RADIUS)
                .into_iter()
                .filter(|p| g.rules.is_unknown(&g.map.tiles[p]))
                .count() as i32;
            assert_eq!(unseen_around(&g, pos), expected, "{shape:?} {pos:?}");
        }
    }
}
