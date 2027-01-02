use super::*;

pub(super) fn plain() -> Game {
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
    game.map.tiles.get_mut(&b).unwrap().hills = true;
    let uid = game.spawn_test_unit("warrior", 0, a);
    assert!(game.map.set_river_edge(a, b, true));
    // Mixed road tiers pay the slower connected route (`min(origin.road, tile.road)`),
    // while unroaded steps keep directional destination terrain plus the river penalty.
    for (from_road, to_road, outward, back) in [
        (0, 0, 4.0, 3.0),
        (0, 4, 4.0, 3.0),
        // An Ancient road carries no bridge (`SupportsBridges` 0) and is none here.
        (1, 4, 4.0, 3.0),
        (3, 5, 0.75, 0.75),
    ] {
        game.map.tiles.get_mut(&a).unwrap().road = from_road;
        game.map.tiles.get_mut(&b).unwrap().road = to_road;
        let unit = &game.units[&uid];
        let position = game.step_on_tile(unit);
        let terms = game.step_terms(unit);
        let at = |pos| position(&game.map.tiles[&pos]);
        let price = |from, to| {
            game.step_from(game.movement_tables(), at(from))
                .price_to(&terms, at(to))
        };
        assert_eq!(price(a, b), outward);
        assert_eq!(price(b, a), back);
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
fn terrain_queries_see_later_unlocks_and_removal() {
    let mut game = plain();
    let builder = game.spawn_test_unit("builder", 0, (10, 7));
    let coast = (11, 7);
    game.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    {
        let _memo = game.query_memo();
        assert!(!game.unit_can_traverse(builder, coast));
    }
    game.players[0].techs.insert(crate::name!("sailing"));
    {
        let _memo = game.query_memo();
        assert!(game.unit_can_traverse(builder, coast));
    }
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
fn a_search_can_reuse_a_land_allowance_only_on_uniform_ground() {
    let mut game = plain();
    game.players[0].civ = "Rome".into();
    for (kind, uniform) in [("knight", true), ("war_cart", false), ("berserker", false)] {
        let uid = game.spawn_test_unit(kind, 0, (7, 7));
        let unit = &game.units[&uid];
        let moves = game.unit_max_moves(uid);
        assert_eq!(game.flood_allowance_and_reach(unit).1, uniform, "{kind}");
        assert_eq!(
            game.flood_ordinary_allowance_for(unit, moves, false),
            uniform.then_some(moves),
            "{kind}"
        );
        assert_eq!(game.flood_ordinary_allowance_for(unit, moves, true), None);
        game.remove_unit(uid);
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
        religion: None,
        turns_held: 0,
    });
    check_allowances(&game, uid, &[outside, inside]);
    let ordinary = game.unit_max_moves_at(uid, outside);
    assert!(!game.flood_allowance_and_reach(&game.units[&uid]).1);
    assert_eq!(
        game.flood_ordinary_allowance_for(&game.units[&uid], ordinary, false),
        None
    );
    assert_eq!(game.unit_max_moves_at(uid, inside), ordinary + 1.0);
    // `EmergencyBuffs` has no Movement row for a City-State Emergency.
    game.active_emergencies[0].kind = "city_state".into();
    check_allowances(&game, uid, &[outside, inside]);
    assert_eq!(game.unit_max_moves_at(uid, inside), ordinary);
    game.active_emergencies[0].kind = "military".into();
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

#[test]
fn the_host_prices_the_current_turn_but_each_destination_prices_the_whole_column() {
    let mut game = plain();
    let (shore, sea) = ((7, 7), (8, 7));
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    let [escort, settler, ram] =
        ["knight", "settler", "battering_ram"].map(|kind| game.spawn_test_unit(kind, 0, shore));
    game.units.get_mut(&settler).unwrap().bonus_moves = 2.0;
    game.bind_formation(&[escort, settler, ram]);
    assert!(matches!(game.unit_moves_cap(escort), MovesCap::Slowest));

    // The ram limits the column on land. At sea its extra movement cannot
    // make the escort any faster, even on a return visit within the search.
    game.units.get_mut(&ram).unwrap().bonus_moves = 1.0;
    game.units.get_mut(&escort).unwrap().host_embarked = Some((shore, false));
    std::sync::Arc::make_mut(&mut game.host_unit_facts).insert(
        escort,
        HostUnitFacts {
            max_moves: Some(7.0),
            ..Default::default()
        },
    );
    assert_eq!(game.unit_max_moves(escort), 7.0);
    assert_eq!(game.unit_max_moves_for(&game.units[&escort]), 7.0);
    assert_eq!(game.unit_max_moves_at(escort, shore), 3.0);
    assert_eq!(game.unit_max_moves_at(escort, sea), 2.0);
    check_allowances(&game, escort, &[shore, sea]);

    // The host reading was for the previous embarkation state.
    game.units.get_mut(&escort).unwrap().host_embarked = Some((sea, true));
    assert_eq!(game.unit_max_moves(escort), 3.0);
    assert_eq!(game.unit_max_moves_for(&game.units[&escort]), 3.0);
}
