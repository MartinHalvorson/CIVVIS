use super::*;

/// A capital on grassland with one open coast tile and one Woods tile in its
/// first ring.
fn coastal_capital(civ: &str) -> (Game, u32, Pos, Pos) {
    let mut g = Game::new_full(1, 24, 16, 86_941, 100, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    let center = g.units[&settler].pos;
    let cid = g.found_city_for(0, center, None);
    g.remove_unit(settler);
    for pos in g.wdisk(center, 4) {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.owner_city = g.cities[&cid].owned_tiles.contains(&pos).then_some(cid);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    let ring = g.nbrs(center);
    let (coast, woods) = (ring[0], ring[3]);
    g.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    g.map.tiles.get_mut(&woods).unwrap().feature = Some(crate::name!("forest"));
    let player = &mut g.players[0];
    player.civ = civ.to_string();
    player.techs.extend([
        crate::name!("mining"),
        crate::name!("writing"),
        crate::name!("sailing"),
        crate::name!("celestial_navigation"),
    ]);
    (g, cid, coast, woods)
}

#[cfg(any())]
fn vietnam_places_a_harbor_on_the_open_coast_and_a_campus_only_in_the_woods() {
    let (campus, harbor) = (crate::name!("campus"), crate::name!("harbor"));
    let (mut g, cid, coast, woods) = coastal_capital("Vietnam");
    assert_eq!(g.district_sites(cid, harbor), vec![coast]);
    assert_eq!(g.district_sites(cid, campus), vec![woods]);
    // The production menu ranks sites on its own scan of the city.
    let offered = |g: &Game, wanted: Name| -> Vec<Pos> {
        g.producible_items(0, cid)
            .into_iter()
            .filter_map(|item| match item {
                Item::District { district, pos } if district == wanted => Some(pos),
                _ => None,
            })
            .collect()
    };
    assert_eq!(offered(&g, harbor), vec![coast]);
    assert_eq!(offered(&g, campus), vec![woods]);
    // A Settler prices the site through the placement rule alone.
    let center = g.cities[&cid].pos;
    assert!(g.plot_fits_placement(0, harbor, coast, center));
    assert!(!g.plot_fits_placement(0, campus, g.nbrs(center)[1], center));
    g.do_produce(
        0,
        cid,
        &Item::District {
            district: harbor,
            pos: coast,
        },
    )
    .unwrap();
}

#[cfg(any())]
fn another_civilization_still_places_a_campus_on_open_ground() {
    let (g, cid, coast, _) = coastal_capital("Rome");
    assert_eq!(g.district_sites(cid, crate::name!("harbor")), vec![coast]);
    assert!(g.district_sites(cid, crate::name!("campus")).len() > 1);
}
