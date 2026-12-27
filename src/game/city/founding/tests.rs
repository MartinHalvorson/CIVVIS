use super::*;

/// Two civilizations on flat grassland, with no units and no cities.
fn board() -> Game {
    let mut g = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        tile.continent = Some(1);
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = "Rome".to_string();
    g.players[1].civ = "Greece".to_string();
    g
}

fn give(g: &mut Game, city: u32, land: &[Pos]) {
    for pos in land {
        g.map.tiles.get_mut(pos).unwrap().change_hands(Some(city));
        g.cities.get_mut(&city).unwrap().owned_tiles.push(*pos);
    }
}

/// Every plot a city lists names that city, and the other way round.
fn assert_land_agrees(g: &Game) {
    for city in g.cities.values() {
        let named = |pos: &&Pos| g.map.tiles[*pos].owner_city == Some(city.id);
        assert!(city.owned_tiles.iter().all(|pos| named(&pos)));
        let mut listed = city.owned_tiles.clone();
        listed.sort_unstable();
        listed.dedup();
        assert_eq!(listed.len(), city.owned_tiles.len(), "no plot twice");
        assert_eq!(listed.len(), g.map.tiles.keys().filter(named).count());
    }
}

/// A Settler may found on its own empire's land, four tiles out. The city
/// once stood there without a plot of its own, and its borders, which grow
/// from what it has, never moved.
#[cfg(any())]
fn a_city_founded_on_its_own_empires_land_has_its_center() {
    let mut g = board();
    let (old_site, site) = ((12, 12), (16, 12));
    let older = g.place_city(0, old_site, None);
    let ring = g.nbrs(site);
    let open = ring[5];
    let owned: Vec<Pos> = ring.into_iter().filter(|pos| *pos != open).collect();
    give(&mut g, older, &owned);
    give(&mut g, older, &[site]);

    let city = g.place_city(0, site, None);
    assert_eq!(g.map.tiles[&site].owner_city, Some(city));
    assert_eq!(g.cities[&city].owned_tiles, [site, open]);
    // The rest of its ring stays with the city that had it.
    assert!(!g.cities[&older].owned_tiles.contains(&site));
    assert_eq!(g.cities[&older].owned_tiles.len(), 7 + 5);
    assert_land_agrees(&g);

    g.expand_borders(city);
    assert_eq!(g.cities[&city].owned_tiles.len(), 3);
    assert_land_agrees(&g);
}

/// A plot can still name a city that is gone.
#[cfg(any())]
fn land_of_a_vanished_city_goes_to_the_new_one() {
    let mut g = board();
    let site = (12, 12);
    g.map
        .tiles
        .get_mut(&site)
        .unwrap()
        .change_hands(Some(9_999));
    let city = g.place_city(0, site, None);
    assert_eq!(g.cities[&city].owned_tiles.len(), 7);
    assert_land_agrees(&g);
}

/// The Loyalty forecast stands the city that founding one would give, but for
/// its name.
#[cfg(any())]
fn the_forecast_stands_the_city_that_is_founded() {
    let mut g = board();
    g.place_city(0, (12, 12), None);
    let mut forecast = g.clone();
    let expected = forecast.stand_city(0, (20, 12));
    let city = g.place_city(0, (20, 12), Some(String::new()));
    let saved = |g: &Game, city: u32| serde_json::to_value(&g.cities[&city]).unwrap();
    assert_eq!(saved(&forecast, expected), saved(&g, city));
}
