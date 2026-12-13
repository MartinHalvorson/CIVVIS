//! The set of all hidden goals is an independent oracle for the first move.

use super::*;

fn compare(g: &Game, uid: u32, dry: bool) -> Option<Pos> {
    let goals: crate::fast_map::FastSet<_> = {
        let _memo = g.query_memo();
        g.map
            .tiles
            .iter()
            .filter(|(p, tile)| {
                !g.players[0].explored.contains(p)
                    && g.unit_can_traverse(uid, **p)
                    && (!dry || !g.rules.is_water(tile))
            })
            .map(|(p, _)| *p)
            .collect()
    };
    let expected = g.route_step_to_any(uid, &goals);
    let actual = g.route_step_to_hidden(uid, 0, dry);
    assert_eq!(
        actual,
        expected,
        "unit {uid}, dry {dry}, {} goals",
        goals.len()
    );
    actual
}

fn plain() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 14_233, 80, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.clear_mirror_cities();
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.cliff_edges = [false; 6];
    }
    let uid = g.spawn_test_unit("warrior", 0, (7, 6));
    (g, uid)
}

fn hide(g: &mut Game, hidden: &[Pos]) {
    g.players[0].explored = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|p| !hidden.contains(p))
        .collect();
}

#[test]
fn tied_goals_obey_the_current_first_edge_and_access_rules() {
    let (mut g, uid) = plain();
    let goals = [(4, 6), (10, 6)];
    hide(&mut g, &goals);
    assert_eq!(compare(&g, uid, false), Some((8, 6)));
    let blocker = g.spawn_test_unit("warrior", 0, (8, 6));
    hide(&mut g, &goals);
    assert_eq!(compare(&g, uid, false), Some((6, 6)));
    g.remove_unit(blocker);
    g.found_city_for(1, (8, 6), None);
    hide(&mut g, &[(8, 6), (4, 6)]);
    assert_eq!(compare(&g, uid, true), Some((6, 6)));
    g.units.get_mut(&uid).unwrap().zoc_stopped = true;
    assert_eq!(compare(&g, uid, true), None);
}

#[test]
fn a_reverse_field_can_return_through_the_origin_but_a_single_goal_cannot() {
    let (mut g, uid) = plain();
    for t in g.map.tiles.values_mut() {
        if t.pos.1 != 6 || !(6..=11).contains(&t.pos.0) {
            t.terrain = crate::name!("mountain");
        }
    }
    g.spawn_test_unit("warrior", 0, (8, 6));
    hide(&mut g, &[(10, 6), (11, 6)]);
    assert_eq!(compare(&g, uid, false), Some((6, 6)));
    hide(&mut g, &[(10, 6)]);
    assert_eq!(compare(&g, uid, false), None);
    // The second recovery plot is on a mountain. Counting it before
    // filtering terrain still selects the multi-goal route.
    let plots: crate::fast_map::FastSet<_> = [(10, 6), (10, 5)].into_iter().collect();
    assert_eq!(g.route_step_to_any(uid, &plots), Some((6, 6)));
    assert_eq!(
        g.route_step_to_plots(uid, |tile, _| plots.contains(&tile.pos)),
        Some((6, 6))
    );
    hide(&mut g, &[]);
    assert_eq!(compare(&g, uid, false), None);
    hide(&mut g, &[(7, 6), (10, 6)]);
    assert_eq!(compare(&g, uid, false), None);
}

#[test]
fn fog_changes_terrain_and_seams_keep_the_exact_first_move() {
    for shape in [
        MapTopology::Flat,
        MapTopology::Mobius,
        MapTopology::Planet,
        MapTopology::Tetrahedron,
    ] {
        let mut options = GameOptions::new(2, 40, 26, 8181, 100, 0);
        options.map_topology = shape;
        let mut g = Game::new_with(options);
        let land = g.units[&g.player_unit_ids(0)[0]].pos;
        let water = g
            .map
            .tiles
            .values()
            .find(|t| t.terrain == "coast")
            .unwrap()
            .pos;
        let plots = g.map.tiles.keys().copied().collect::<Vec<_>>();
        for (kind, start) in [
            ("scout", land),
            ("galley", water),
            ("warrior", water),
            ("fighter", land),
        ] {
            let uid = g.spawn_test_unit(kind, 0, start);
            for stride in [1, 2, 13, 71, 257, 10_000] {
                let hidden = plots
                    .iter()
                    .copied()
                    .filter(|&p| p != start)
                    .step_by(stride)
                    .collect::<Vec<_>>();
                hide(&mut g, &hidden);
                compare(&g, uid, false);
                compare(&g, uid, true);
                // Recovery goals can include plots outside the traversal
                // class. They still count toward the singleton rule.
                let goals: crate::fast_map::FastSet<_> = hidden.iter().copied().collect();
                assert_eq!(
                    g.route_step_to_plots(uid, |tile, _| goals.contains(&tile.pos)),
                    g.route_step_to_any(uid, &goals),
                    "{kind} stride {stride}, {} plots",
                    goals.len()
                );
            }
            g.remove_unit(uid);
        }
    }
}
