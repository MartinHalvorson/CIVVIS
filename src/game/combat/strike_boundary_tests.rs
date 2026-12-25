use super::*;

fn check(g: &Game, uid: u32, key: u64) {
    let (targets, reached) = g.attack_reach_from_flood(uid);
    let cached = g.cached_attack_reach_from_flood((g.turn, key), uid);
    assert_eq!(cached.shared_targets().as_ref(), targets);
    let footprint = cached.flood().iter().copied().collect::<BTreeSet<_>>();
    assert_eq!(footprint.len(), cached.flood().len());
    assert!(footprint.iter().all(|p| reached.contains(p)));
    // The cache watches the footprint and every neighbor of it.
    assert!(reached
        .iter()
        .all(|p| footprint.contains(p) || g.nbrs(*p).into_iter().any(|n| footprint.contains(&n))));
    if !footprint.is_empty() {
        let mut stands = Vec::new();
        g.approach_arrivals_on_a_fresh_turn(uid, &mut stands);
        assert!(stands.iter().all(|(p, _)| footprint.contains(p)));
    }

    let start = g.units[&uid].pos;
    let moves = g.unit_max_moves(uid);
    let exact = g.flow_past_unordered(uid, start, moves, true);
    let mut boundary = AttackFootprint::default();
    g.flow_past_into(uid, start, moves, true, &mut boundary);
    let active = |rows: Vec<(Pos, f64)>| {
        rows.into_iter()
            .filter(|(_, left)| *left > 0.0)
            .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(active(exact), active(boundary.0));
}

fn board() -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 32, 20, 73_625, 100, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.resource = None;
        tile.feature = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.road = 0;
    }
    let start = crate::hex::offset_to_axial(16, 10);
    let uid = g.spawn_test_unit("warrior", 0, start);
    (g, uid, start)
}

#[cfg(any())]
fn the_last_step_is_already_watched_from_the_adjacent_stand() {
    let (mut g, uid, start) = board();
    let blocked = (start.0 + 2, start.1);
    check(&g, uid, 1);
    let cached = g.cached_attack_reach_from_flood((g.turn, 1), uid);
    assert!(!cached.flood().contains(&blocked));
    assert!(cached.flood().contains(&(start.0 + 1, start.1)));
    assert!(g.attack_reach_from_flood(uid).1.contains(&blocked));
    assert!(cached.shared_targets().contains(&blocked));
    g.map.tiles.get_mut(&blocked).unwrap().terrain = crate::name!("mountain");
    check(&g, uid, 2);
    assert!(!g.attack_reach_from_flood(uid).1.contains(&blocked));
    assert!(!g
        .flow_past(uid, start, 2.0, true)
        .iter()
        .any(|(p, _)| *p == blocked));
}

#[cfg(any())]
fn a_stop_with_movement_to_spare_watches_the_unit_exerting_control() {
    let (mut g, uid, start) = board();
    let stop = (start.0 + 1, start.1);
    g.at_war.insert(pair(0, 1));
    g.spawn_test_unit("warrior", 1, (start.0 + 2, start.1));
    let mut boundary = AttackFootprint::default();
    g.flow_past_into(uid, start, 2.0, true, &mut boundary);
    assert!(boundary.0.contains(&(stop, 0.0)));
    let mut stands = Vec::new();
    g.approach_arrivals_on_a_fresh_turn(uid, &mut stands);
    assert!(stands.contains(&(stop, 1.0)));
    check(&g, uid, 5);
}

#[cfg(any())]
fn the_boundary_accepts_a_later_better_path_and_respects_control() {
    let (mut g, uid, start) = board();
    let hill = (start.0 + 1, start.1);
    let rail = (start.0, start.1 + 1);
    g.map.tiles.get_mut(&hill).unwrap().hills = true;
    g.map.tiles.get_mut(&hill).unwrap().road = 5;
    g.map.tiles.get_mut(&rail).unwrap().road = 5;
    assert_eq!(g.unit_step_cost(uid, start, hill), 2.0);
    let mut boundary = AttackFootprint::default();
    g.flow_past_into(uid, start, 2.0, true, &mut boundary);
    assert!(boundary.0.contains(&(hill, 0.75)));
    check(&g, uid, 2);
    g.at_war.insert(pair(0, 1));
    g.spawn_test_unit("warrior", 1, (start.0 + 2, start.1));
    check(&g, uid, 3);
    g.units.get_mut(&uid).unwrap().zoc_stopped = true;
    check(&g, uid, 4);
}

#[cfg(any())]
fn cached_attacks_match_the_full_flood_on_every_topology() {
    for topology in [
        MapTopology::Flat,
        MapTopology::Planet,
        MapTopology::Mobius,
        MapTopology::Tetrahedron,
    ] {
        for seed in [8181, 7328601, 7328602] {
            let mut options = GameOptions::new(2, 40, 26, seed, 100, 0);
            options.map_topology = topology;
            let mut game = Game::new_with(options);
            let start = game.units[&game.player_unit_ids(0)[0]].pos;
            for kind in ["warrior", "horseman", "archer", "catapult"] {
                let uid = game.spawn_test_unit(kind, 0, start);
                check(&game, uid, u64::from(uid));
                game.remove_unit(uid);
            }
        }
    }
}
