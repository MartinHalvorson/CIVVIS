use super::*;

/// Enumerate every blow independently, including duplicate targets and stands
/// that have a blocked shot where a later stand can see. No tile indices.
fn ordered_targets(game: &Game, uid: u32) -> Vec<Pos> {
    let unit = &game.units[&uid];
    let spec = &game.rules.units[unit.kind];
    let moves = game.unit_max_moves(uid);
    let mut targets = BTreeSet::new();
    for (from, left) in game.flow_past(uid, unit.pos, moves, true) {
        if left <= 0.0 {
            continue;
        }
        if spec.has_ranged_attack()
            && !game.unit_is_embarked_at(unit, from)
            && (!spec.siege || from == unit.pos || game.siege_may_attack_after_moving(unit))
        {
            for to in game.wdisk(from, game.unit_attack_range(uid)) {
                if from != to && game.unit_has_line_of_sight_from(uid, from, to) {
                    targets.insert(to);
                }
            }
        }
        if spec.is_melee_capable() {
            for to in game.nbrs(from) {
                if game.unit_can_melee_target_domain(uid, to)
                    && game.unit_can_cross_cliff(uid, from, to)
                    && ((from == unit.pos && left >= moves)
                        || left >= game.unit_step_cost(uid, from, to))
                {
                    targets.insert(to);
                }
            }
        }
    }
    targets.into_iter().collect()
}

#[test]
fn attack_targets_follow_position_order_across_map_shapes() {
    for topology in [
        MapTopology::Flat,
        MapTopology::Planet,
        MapTopology::Mobius,
        MapTopology::Tetrahedron,
    ] {
        let mut options = GameOptions::new(2, 40, 26, 8181, 100, 0);
        options.map_topology = topology;
        let mut game = Game::new_with(options);
        let start = game.units[&game.player_unit_ids(0)[0]].pos;
        for kind in ["horseman", "archer", "catapult"] {
            let uid = game.spawn_test_unit(kind, 0, start);
            let expected = ordered_targets(&game, uid);
            assert!(!expected.is_empty(), "{topology:?} {kind}");
            assert_eq!(game.attack_reach(uid), expected, "{topology:?} {kind}");
            game.remove_unit(uid);
        }
    }
}

#[test]
fn sharing_the_viewpoint_matches_individual_lines_across_rings_and_overlaps() {
    for topology in [
        MapTopology::Flat,
        MapTopology::Planet,
        MapTopology::Mobius,
        MapTopology::Tetrahedron,
    ] {
        let mut options = GameOptions::new(2, 40, 26, 7470, 100, 0);
        options.map_topology = topology;
        let mut g = Game::new_with(options);
        let start = g.units[&g.player_unit_ids(0)[0]].pos;
        let uid = g.spawn_test_unit("archer", 0, start);
        for sentry in [false, true] {
            if sentry {
                g.units
                    .get_mut(&uid)
                    .unwrap()
                    .promotions
                    .insert(crate::name!("sentry"));
            }
            for range in 1..=4 {
                for host in [false, true] {
                    let mark = g.ranged_targets(&g.units[&uid], range, host);
                    for tile in g.map.tiles.values().step_by(61) {
                        let mut reached = TileBits::with_capacity(g.map.tiles.len());
                        let mut expected = BTreeSet::new();
                        for from in
                            std::iter::once(tile.pos).chain(g.nbrs(tile.pos).into_iter().take(2))
                        {
                            mark(from, &mut reached);
                            expected.extend(g.wdisk(from, range).into_iter().filter(|&to| {
                                from != to && (host || g.unit_has_line_of_sight_from(uid, from, to))
                            }));
                            assert!(
                                g.map.tiles.positions(&reached).eq(expected.iter().copied()),
                                "{topology:?} {from:?} range {range} sentry={sentry} host={host}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn unordered_attack_flood_matches_the_ordered_movement_contract() {
    let mut game = Game::new_full(2, 32, 22, 8_181, 300, 0, false);
    game.at_war.insert(pair(0, 1));
    let ours = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| {
            let spec = &game.rules.units[game.units[uid].kind];
            spec.class == "military" && (spec.is_melee_capable() || spec.has_ranged_attack())
        })
        .expect("a new major begins with a combat unit");
    let home = game.units[&ours].pos;
    let dry_empty = |game: &Game, pos: Pos| {
        game.map
            .get(pos)
            .is_some_and(|tile| !game.rules.is_water(tile))
            && game.unit_ids_at(pos).is_empty()
    };
    let enemy_pos = game
        .nbrs(home)
        .into_iter()
        .find(|pos| dry_empty(&game, *pos))
        .expect("the starting combat unit has an open adjacent land tile");
    let enemy = game.spawn_test_unit("warrior", 1, enemy_pos);
    let archer_pos = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| game.wdist(*pos, home) > 8 && dry_empty(&game, *pos))
        .min_by_key(|pos| (game.wdist(*pos, home), *pos))
        .expect("the fixture offers a distant open land tile");
    let archer = game.spawn_test_unit("archer", 0, archer_pos);

    for uid in [ours, enemy, archer] {
        let start = game.units[&uid].pos;
        let moves = game.unit_max_moves(uid);
        let expected: Vec<(Pos, f64)> = game
            .flow_past(uid, start, moves, true)
            .into_iter()
            .collect();
        let mut actual = game.flow_past_unordered(uid, start, moves, true);
        actual.sort_unstable_by_key(|(position, _)| *position);
        assert_eq!(
            actual, expected,
            "the streamed flood changed the movement kept by unit {uid}"
        );

        let (_, mut flood) = game.attack_reach_from_flood(uid);
        flood.sort_unstable();
        assert_eq!(
            flood,
            expected
                .into_iter()
                .map(|(position, _)| position)
                .collect::<Vec<_>>(),
            "attack reach no longer receives this unit's complete movement flood"
        );
    }
}
