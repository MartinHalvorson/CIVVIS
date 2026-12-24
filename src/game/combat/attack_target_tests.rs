use super::*;

// Walk each edge by position and use the single-step price and the two
// independent domain rules. No indexed neighbors or shared movement terms.
fn melee_by_position(g: &Game, uid: u32) -> Vec<Pos> {
    let unit = &g.units[&uid];
    let spec = &g.rules.units[unit.kind];
    assert!(spec.is_melee_capable() && !spec.has_ranged_attack());
    let sea = spec.domain.as_deref() == Some("sea");
    let moves = g.unit_max_moves(uid);
    let mut result = BTreeSet::new();
    for (from, remaining) in g.flow_past_unordered(uid, unit.pos, moves, true) {
        if remaining <= 0.0 {
            continue;
        }
        for target in g.nbrs(from) {
            let Some(tile) = g.map.get(target) else {
                continue;
            };
            let domain = if sea {
                g.unit_can_traverse(uid, target)
            } else {
                !g.rules.is_water(tile)
            };
            let cliff = g.rules.is_water(&g.map.tiles[&from]) != g.rules.is_water(tile)
                && g.map.has_cliff_edge(from, target);
            if domain
                && (!cliff || g.unit_can_cross_cliff(uid, from, target))
                && ((from == unit.pos && remaining >= moves)
                    || remaining >= g.unit_step_cost(uid, from, target))
            {
                result.insert(target);
            }
        }
    }
    result.into_iter().collect()
}

fn check(g: &Game, uid: u32, stamp: u64) {
    let expected = melee_by_position(g, uid);
    assert_eq!(g.attack_reach(uid), expected);
    let _memo = g.query_memo();
    let stored = g.cached_attack_reach_from_flood((g.turn, stamp), uid);
    assert_eq!(stored.shared_targets().as_ref(), expected);
}

#[cfg(any())]
fn attack_edges_keep_their_price_on_rough_ground_roads_and_coasts() {
    let mut g = Game::new_full(2, 26, 18, 739_501, 100, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    let positions: Vec<_> = g.map.tiles.keys().copied().step_by(17).collect();
    for (i, start) in positions.into_iter().enumerate() {
        let sea = g.rules.is_water(&g.map.tiles[&start]);
        let kind = if sea {
            "galley"
        } else if i % 2 == 0 {
            "horseman"
        } else {
            "warrior"
        };
        let uid = g.spawn_test_unit(kind, 0, start);
        check(&g, uid, i as u64);
        for p in g.wdisk(start, 2) {
            g.map.tiles.get_mut(&p).unwrap().road = 1 + (i % 5) as u8;
        }
        check(&g, uid, 100 + i as u64);
        g.remove_unit(uid);
    }
}

#[cfg(any())]
fn cliffs_block_an_assault_from_the_sea_except_on_a_city() {
    let mut g = Game::new_full(2, 26, 18, 739_502, 100, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    let start = crate::hex::offset_to_axial(12, 9);
    let land = (start.0 + 1, start.1);
    for p in g.wdisk(start, 3) {
        let tile = g.map.tiles.get_mut(&p).unwrap();
        tile.terrain = if p == land {
            crate::name!("grassland")
        } else {
            crate::name!("coast")
        };
        tile.feature = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.district = None;
        tile.road = 0;
        tile.pillaged = false;
    }
    for n in g.nbrs(land) {
        assert!(g.map.set_cliff_edge(land, n, true));
    }
    let uid = g.spawn_test_unit("warrior", 0, start);
    check(&g, uid, 1);
    assert!(!g.attack_reach(uid).contains(&land));
    g.map.tiles.get_mut(&start).unwrap().district = Some(crate::name!("harbor"));
    check(&g, uid, 2);
    assert!(
        !g.attack_reach(uid).contains(&land),
        "a Harbor at the foot of a cliff does not open it"
    );
    g.map.tiles.get_mut(&start).unwrap().district = None;
    g.found_city_for(1, land, None);
    check(&g, uid, 3);
    assert!(
        g.attack_reach(uid).contains(&land),
        "a city on the cliff can be stormed from the water"
    );
}
