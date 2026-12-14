use super::*;

fn plain() -> Game {
    let mut game = Game::new_full(2, 24, 16, 91332, 250, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        tile.road = 0;
        tile.owner_city = None;
    }
    game
}

#[test]
fn flood_borders_share_only_the_access_of_a_known_city() {
    let mut game = plain();
    let home = game.found_city_for(0, (4, 7), None);
    let away = game.found_city_for(1, (16, 7), None);
    let start = (10, 7);
    let ring = game.nbrs(start);
    let uid = game.spawn_test_unit("warrior", 0, start);
    for (i, city) in [away, away, home, home, u32::MAX, u32::MAX]
        .into_iter()
        .enumerate()
    {
        game.map.tiles.get_mut(&ring[i]).unwrap().owner_city = Some(city);
    }
    // Authoritative local ownership wins on ring[2]. An unresolved ID
    // says nothing about whether the host closed the adjacent plot.
    game.closed_borders.extend([ring[2], ring[4]]);
    for open in [false, true, false] {
        game.players[1].borders_enforced = Some(!open);
        let _memo = game.query_memo();
        for through in [false, true] {
            let pass = game.neighbor_passer(uid, through);
            for i in [0, 1, 2, 3, 4, 5, 1, 5, 4, 0, 3, 2] {
                let tile = ring[i];
                let actual = pass(start, tile);
                assert_eq!(actual, [open, open, true, true, false, true][i]);
                assert_eq!(
                    actual,
                    game.entry_at_neighbor(uid, start, tile, through) != Entry::Blocked
                );
            }
        }
    }
}

#[test]
fn flood_patrols_expire_between_queries_and_apply_only_at_the_patrolled_tile() {
    let mut game = plain();
    let start = (10, 7);
    let ring = game.nbrs(start);
    let uid = game.spawn_test_unit("warrior", 0, start);
    let fighter = game.spawn_test_unit("fighter", 1, (15, 7));
    game.at_war.insert(pair(0, 1));
    for target in [None, Some(ring[3]), Some(ring[5]), None] {
        let unit = game.units.get_mut(&fighter).unwrap();
        unit.air_patrol = target.is_some();
        unit.air_patrol_pos = target;
        let _memo = game.query_memo();
        for through in [false, true] {
            let pass = game.neighbor_passer(uid, through);
            for &pos in ring.iter().chain(ring.iter().rev()) {
                assert_eq!(pass(start, pos), target != Some(pos));
            }
        }
    }
}

#[test]
fn flood_positions_use_the_observation_only_on_its_own_tile() {
    let mut game = plain();
    let ground = (8, 7);
    let coast = (9, 7);
    let bridge = (10, 7);
    for pos in [coast, bridge] {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    game.map.tiles.get_mut(&bridge).unwrap().wonder = Some(crate::name!("golden_gate_bridge"));
    for (kind, embarks) in [
        ("warrior", true),
        ("builder", true),
        ("giant_death_robot", false),
        ("galley", false),
        ("biplane", false),
    ] {
        let uid = game.spawn_test_unit(kind, 0, ground);
        for observation in [
            None,
            Some((ground, true)),
            Some((coast, false)),
            Some((bridge, true)),
        ] {
            game.units.get_mut(&uid).unwrap().host_embarked = observation;
            let unit = &game.units[&uid];
            let position = game.step_on_tile(unit);
            for pos in [ground, coast, bridge, coast, ground] {
                let tile = &game.map.tiles[&pos];
                let at = position(tile);
                let expected = observation
                    .filter(|&(p, _)| p == pos)
                    .map_or(embarks && pos == coast, |(_, flag)| flag);
                assert!(std::ptr::eq(at.tile, tile));
                assert_eq!(at.embarked, expected, "{kind} at {pos:?}");
                assert_eq!(game.unit_is_embarked_at(unit, pos), expected);
            }
        }
        game.remove_unit(uid);
    }
}

#[test]
fn borrowed_tiles_keep_directional_road_prices_and_the_river_penalty() {
    let mut game = plain();
    let (a, b) = ((8, 7), (9, 7));
    let uid = game.spawn_test_unit("warrior", 0, a);
    assert!(game.map.set_river_edge(a, b, true));
    for (from_road, to_road, outward, back) in [
        (0, 0, 3.0, 3.0),
        (0, 4, 3.0, 3.0),
        (1, 4, 0.5, 1.0),
        (3, 5, 0.25, 0.75),
    ] {
        game.map.tiles.get_mut(&a).unwrap().road = from_road;
        game.map.tiles.get_mut(&b).unwrap().road = to_road;
        let unit = &game.units[&uid];
        let position = game.step_on_tile(unit);
        let terms = game.step_terms(unit);
        let at = |pos| position(&game.map.tiles[&pos]);
        assert_eq!(game.price_step(unit, &terms, at(a), at(b)), outward);
        assert_eq!(game.price_step(unit, &terms, at(b), at(a)), back);
    }
}

#[test]
fn terrain_queries_keep_the_domain_gate_in_both_call_orders() {
    let mut game = plain();
    let coast = (9, 7);
    game.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    let ship = game.spawn_test_unit("galley", 0, coast);
    let land = game.spawn_test_unit("builder", 0, (10, 7));
    let air = game.spawn_test_unit("biplane", 0, (11, 7));
    for raw_first in [false, true] {
        let _memo = game.query_memo();
        for uid in [ship, land, air] {
            let raw = game.traversal_class_for(&game.units[&uid], uid == ship);
            if raw_first {
                assert_eq!(game.traversal_class(uid), raw);
            }
            let surface = (uid != air).then_some(raw);
            assert_eq!(game.unit_traversal(uid), surface);
            assert_eq!(game.traversal_class(uid), raw);
            let _inner = game.query_memo();
            for &pos in &[(10, 7), coast] {
                assert_eq!(
                    game.unit_can_traverse(uid, pos),
                    surface.is_some_and(|class| game.class_can_enter(class, pos))
                );
            }
        }
        assert_eq!(game.unit_traversal(u32::MAX), None);
        assert!(!game.unit_can_traverse(u32::MAX, coast));
    }
}

#[test]
fn terrain_queries_see_later_unlocks_host_restrictions_and_removal() {
    let mut game = plain();
    let builder = game.spawn_test_unit("builder", 0, (10, 7));
    let mountain = (11, 7);
    game.map.tiles.get_mut(&mountain).unwrap().terrain = crate::name!("mountain");
    {
        let _memo = game.query_memo();
        assert!(!game.unit_can_traverse(builder, mountain));
    }
    game.players[0]
        .civics
        .insert(crate::name!("professional_sports"));
    {
        let _memo = game.query_memo();
        assert!(game.unit_can_traverse(builder, mountain));
    }
    game.observed_builders_avoid_mountains = true;
    assert!(!game.unit_can_traverse(builder, mountain));
    game.remove_unit(builder);
    let _memo = game.query_memo();
    assert_eq!(game.unit_traversal(builder), None);
}

/// Price the same destinations in both directions within one flood. Each
/// entry must match a standalone read, including the unit's observed state.
fn check_allowances(game: &Game, uid: u32, positions: &[Pos]) {
    let _memo = game.query_memo();
    let unit = &game.units[&uid];
    let mut allowance = game.flood_allowance(uid);
    for &pos in positions.iter().chain(positions.iter().rev()) {
        let actual = allowance(game.step_position(unit, pos));
        assert_eq!(
            actual.to_bits(),
            game.unit_max_moves_at(uid, pos).to_bits(),
            "{} at {pos:?}",
            unit.kind,
        );
    }
}

#[test]
fn chariots_distinguish_clear_ground_rough_ground_and_embarkation() {
    let mut game = plain();
    let [flat, hill, wood, coast, bridge, observed] =
        [(5, 7), (6, 7), (7, 7), (8, 7), (9, 7), (10, 7)];
    game.map.tiles.get_mut(&hill).unwrap().hills = true;
    game.map.tiles.get_mut(&wood).unwrap().feature = Some(crate::name!("forest"));
    for pos in [coast, bridge] {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    game.map.tiles.get_mut(&bridge).unwrap().wonder = Some(crate::name!("golden_gate_bridge"));
    for kind in ["war_cart", "maryannu_chariot_archer"] {
        let uid = game.spawn_test_unit(kind, 0, observed);
        game.units.get_mut(&uid).unwrap().host_embarked = Some((observed, true));
        check_allowances(&game, uid, &[hill, flat, coast, wood, bridge, observed]);
        let at = |pos| game.unit_max_moves_at(uid, pos);
        assert!(at(flat) > at(hill));
        assert_eq!(at(hill), at(wood));
        assert_eq!(at(coast), at(observed));
        assert_eq!(at(bridge), at(flat));
        let unit = &game.units[&uid];
        assert!(game.step_position(unit, observed).embarked);
        assert!(!game.step_position(unit, bridge).embarked);
        game.remove_unit(uid);
    }
}

#[test]
fn emergency_allowance_applies_only_in_target_territory_and_expires() {
    let mut game = plain();
    let outside = (5, 7);
    let inside = (12, 7);
    let city = game.found_city_for(1, inside, None);
    let uid = game.spawn_test_unit("knight", 0, outside);
    game.active_emergencies.push(Emergency {
        id: 1,
        kind: "military".into(),
        target: 1,
        city,
        original_owner: 0,
        members: BTreeSet::from([0]),
        contributions: BTreeMap::new(),
        started: game.turn,
        ends: game.turn + 1,
    });
    check_allowances(&game, uid, &[outside, inside]);
    let ordinary = game.unit_max_moves_at(uid, outside);
    assert_eq!(game.unit_max_moves_at(uid, inside), ordinary + 1.0);
    game.turn += 1;
    check_allowances(&game, uid, &[inside, outside]);
    assert_eq!(game.unit_max_moves_at(uid, inside), ordinary);
}

#[test]
fn linked_caps_use_the_peers_own_embarkation_and_mobility() {
    let mut game = plain();
    let (start, next) = ((7, 7), (8, 7));
    for kind in ["knight", "keshig"] {
        let escort = game.spawn_test_unit(kind, 0, start);
        let builder = game.spawn_test_unit("builder", 0, start);
        game.units.get_mut(&escort).unwrap().linked_to = Some(builder);
        game.units.get_mut(&builder).unwrap().linked_to = Some(escort);
        game.units.get_mut(&builder).unwrap().host_embarked = Some((start, true));
        if kind == "keshig" {
            assert!(matches!(game.unit_moves_cap(builder), MovesCap::Peer(id) if id == escort));
            assert_eq!(
                game.unit_max_moves_at(builder, start),
                game.unit_base_max_moves(escort)
            );
        } else {
            assert!(matches!(game.unit_moves_cap(escort), MovesCap::Min(id) if id == builder));
            assert_eq!(
                game.unit_max_moves_at(escort, next),
                game.unit_base_max_moves_at(builder, next)
            );
        }
        check_allowances(&game, escort, &[start, next]);
        check_allowances(&game, builder, &[next, start]);
        game.remove_unit(escort);
        game.remove_unit(builder);
    }
}
