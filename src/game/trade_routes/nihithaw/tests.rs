use super::*;

/// `civ`'s capital and second city twelve tiles apart on open grass, with no
/// unit of its own and no Pottery.
fn two_cities(civ: &str) -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
        g.players[pid].techs.remove(&crate::name!("pottery"));
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let home = g.place_city(0, (8, 12), None);
    let second = g.place_city(0, (20, 12), None);
    g.players[0].civ = civ.to_string();
    (g, home, second)
}

fn traders(g: &Game) -> Vec<u32> {
    g.player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.units[uid].kind == "trader")
        .collect()
}

/// The unowned tiles of the way between two cities.
fn open_land(g: &Game, from: u32, to: u32) -> Vec<Pos> {
    g.trade_route_way(0, g.cities[&from].pos, g.cities[&to].pos)
        .unwrap()
        .tiles
        .iter()
        .copied()
        .filter(|pos| g.map.tiles[pos].owner_city.is_none())
        .collect()
}

#[cfg(any())]
fn pottery_brings_the_cree_a_trader_and_a_route_once() {
    let (mut g, home, _) = two_cities("Cree");
    let before = g.trade_capacity(0);
    g.grant_free_technology(0, crate::name!("pottery"));
    assert_eq!(g.trade_capacity(0), before + 1);
    let granted = traders(&g);
    assert_eq!(granted.len(), 1);
    assert_eq!(g.units[&granted[0]].pos, g.cities[&home].pos);

    // Used up, it does not come again.
    g.remove_unit(granted[0]);
    g.grant_nihithaw_trader(0);
    assert!(traders(&g).is_empty());

    let (mut rome, _, _) = two_cities("Rome");
    let before = rome.trade_capacity(0);
    rome.grant_free_technology(0, crate::name!("pottery"));
    assert_eq!(rome.trade_capacity(0), before);
    assert!(traders(&rome).is_empty());
}

#[cfg(any())]
fn a_people_with_pottery_and_no_capital_gets_the_trader_when_it_settles() {
    let mut g = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    g.players[0].civ = "Cree".to_string();
    g.players[0].techs.insert(crate::name!("pottery"));
    g.grant_nihithaw_trader(0);
    assert!(traders(&g).is_empty());
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    g.do_found_city(0, settler).unwrap();
    assert_eq!(traders(&g).len(), 1);
}

#[cfg(any())]
fn a_live_board_is_left_to_the_host() {
    let (mut g, home, second) = two_cities("Cree");
    Arc::make_mut(&mut g.host_observed).insert((8, 12));
    g.grant_free_technology(0, crate::name!("pottery"));
    assert!(traders(&g).is_empty());
    let open = open_land(&g, home, second);
    g.claim_nihithaw_land(0, open[0]);
    assert_eq!(open_land(&g, home, second), open);
}

#[cfg(any())]
fn a_cree_route_claims_the_open_land_it_crosses_near_a_city() {
    for (civ, claims) in [("Cree", true), ("Rome", false)] {
        let (mut g, home, second) = two_cities(civ);
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        g.players[0].techs.insert(crate::name!("pottery"));
        let trader = g.spawn_unit("trader", 0, g.cities[&home].pos);
        let open = open_land(&g, home, second);
        let near = |g: &Game, pos: Pos, cid: u32| g.wdist(pos, g.cities[&cid].pos) <= 3;
        let (claimed, left): (Vec<Pos>, Vec<Pos>) = open
            .iter()
            .partition(|&&pos| near(&g, pos, home) || near(&g, pos, second));
        assert!(!claimed.is_empty() && !left.is_empty());
        for pos in [claimed[0], left[0]] {
            g.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("goody_hut"));
        }
        g.do_trade_route(0, trader, second).unwrap();
        g.current = 0;
        for pos in g.route_ways[0].tiles.clone() {
            // Not before the Trader comes there.
            assert!(!claimed.contains(&pos) || g.map.tiles[&pos].owner_city.is_none());
            g.traders_step(0);
            g.turn += 1;
        }
        for pos in claimed {
            let owner = if near(&g, pos, home) { home } else { second };
            assert_eq!(
                g.map.tiles[&pos].owner_city,
                claims.then_some(owner),
                "{civ} {pos:?}"
            );
            assert_eq!(g.cities[&owner].owned_tiles.contains(&pos), claims);
            let village = g.map.tiles[&pos].improvement.is_some();
            assert!(!(claims && village), "{civ} {pos:?} keeps its village");
        }
        assert!(g.map.tiles[&left[0]].improvement.is_some());
        for pos in left {
            assert_eq!(g.map.tiles[&pos].owner_city, None, "{civ} {pos:?}");
        }
    }
}
