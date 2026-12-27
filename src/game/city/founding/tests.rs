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

/// A Settler may found on its own empire's land, four tiles out, and the new
/// city has the center and the ring of it. Of 430 logged ring tiles its owner's
/// other cities had without a district, 430 changed hands.
#[test]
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
    let mut opening = vec![site];
    opening.extend(g.nbrs(site));
    assert_eq!(g.cities[&city].owned_tiles, opening);
    assert_eq!(g.cities[&older].owned_tiles.len(), 7);
    assert_land_agrees(&g);

    g.expand_borders(city);
    assert_eq!(g.cities[&city].owned_tiles.len(), 8);
    assert_land_agrees(&g);
}

/// How many tiles of `city` lie one, two and three from its center.
fn rings(g: &Game, city: u32) -> [usize; 3] {
    let city = &g.cities[&city];
    let at = |n: i32| {
        let far = city.owned_tiles.iter().map(|pos| g.wdist(*pos, city.pos));
        far.filter(|far| *far == n).count()
    };
    [at(1), at(2), at(3)]
}

/// A district or a Wonder, begun or built, keeps its tile with the city it
/// belongs to, and so does everything a rival has. The new city takes as many
/// tiles beyond its ring as it goes without.
#[test]
fn a_new_city_makes_up_the_ring_tiles_it_cannot_have() {
    let mut g = board();
    let site = (16, 12);
    let older = g.place_city(0, (12, 12), None);
    let rival = g.place_city(1, (21, 12), None);
    let ring = g.nbrs(site);
    give(&mut g, older, &ring[..3]);
    give(&mut g, rival, &ring[3..4]);
    g.map.tiles.get_mut(&ring[0]).unwrap().district = Some(crate::name!("campus"));
    g.map.tiles.get_mut(&ring[1]).unwrap().wonder = Some(crate::name!("pyramids"));

    let city = g.place_city(0, site, None);
    assert_eq!(rings(&g, city), [3, 3, 0]);
    for (pos, holder) in [
        (ring[0], older),
        (ring[1], older),
        (ring[2], city),
        (ring[3], rival),
    ] {
        assert_eq!(g.map.tiles[&pos].owner_city, Some(holder), "{pos:?}");
    }
    assert_land_agrees(&g);
}

/// A city-state's number is one short of the ring, so it takes the whole ring
/// where it can and makes up nothing for the first tile it cannot have.
#[test]
fn a_city_state_makes_up_all_but_one() {
    let g = Game::new_full(1, 40, 24, 86_942, 200, 1, false);
    let state = g.players.iter().find(|p| p.is_city_state()).unwrap().id;
    let home = g.player_city_ids(state)[0];
    assert_eq!(g.cities[&home].owned_tiles.len(), 7);

    let mut g = board();
    g.players[1].is_minor = true;
    let site = (16, 12);
    let ring = g.nbrs(site);
    let older = g.place_city(0, (12, 12), None);
    let founded = |blocked: usize| {
        let mut g = g.clone();
        give(&mut g, older, &ring[..blocked]);
        let city = g.place_city(1, site, None);
        assert_land_agrees(&g);
        rings(&g, city)
    };
    assert_eq!(founded(0), [6, 0, 0]);
    assert_eq!(founded(1), [5, 0, 0]);
    assert_eq!(founded(2), [4, 1, 0]);
}

/// Hic Sunt Dracones: three Citizens on top of the first, on another continent
/// than the first city's.
#[test]
fn a_city_overseas_opens_with_four_citizens_under_hic_sunt_dracones() {
    let mut g = board();
    let overseas = (28, 12);
    g.map.tiles.get_mut(&overseas).unwrap().continent = Some(2);
    g.place_city(0, (12, 12), None);
    let founded = |g: &Game, pos: Pos| {
        let mut g = g.clone();
        let city = g.place_city(0, pos, None);
        g.cities[&city].pop
    };
    assert_eq!(founded(&g, overseas), 1);
    g.players[0].dedications = BTreeSet::from(["hic_sunt_dracones".to_string()]);
    g.players[0].age = "golden".to_string();
    assert_eq!(founded(&g, overseas), 4);
    assert_eq!(founded(&g, (20, 12)), 1);
}

/// A plot can still name a city that is gone.
#[test]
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
#[test]
fn the_forecast_stands_the_city_that_is_founded() {
    let mut g = board();
    g.place_city(0, (12, 12), None);
    let mut forecast = g.clone();
    let expected = forecast.stand_city(0, (20, 12));
    let city = g.place_city(0, (20, 12), Some(String::new()));
    let saved = |g: &Game, city: u32| serde_json::to_value(&g.cities[&city]).unwrap();
    assert_eq!(saved(&forecast, expected), saved(&g, city));
}

/// What the estimate made without standing the city says, and what standing it gives.
fn assert_estimate_is_exact(g: &Game, site: Pos, case: &str) {
    let ctx = g.loyalty_empire_ctx(0);
    let planned = g.speculative_settlement_loyalty_per_turn(0, site, Some(&ctx));
    let mut founded = g.speculative_clone();
    let cid = founded.stand_city(0, site);
    let city = &founded.cities[&cid];
    let real = founded.settlement_loyalty_per_turn(city);
    assert_eq!(
        planned.to_bits(),
        real.to_bits(),
        "{case}: {planned} for {real}"
    );
    if let SpeculativeLoyaltyBounds::Range { base } =
        g.speculative_settlement_loyalty_bounds(0, site, &ctx)
    {
        let range = base - 10.0..=base + 6.0;
        assert!(range.contains(&real), "{case}: {real} outside {range:?}");
    }
}

/// A site is judged with the land its city would open with: what a sister city hands over,
/// and what it takes past the ring for the tiles it cannot have. The nightly self-checks
/// found estimates 3 Loyalty out for an improved luxury left two tiles from the site.
#[test]
fn a_site_is_judged_with_the_land_its_city_opens_with() {
    let site = (20, 12);
    let set = |g: &mut Game, pos: Pos, improvement: &str, resource: Option<&str>| {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.improvement = Some(Name::new(improvement));
        tile.resource = resource.map(Name::new);
    };

    let mut left = board();
    left.place_city(0, (12, 12), None);
    let rival = left.place_city(1, (28, 12), None);
    let ring = left.nbrs(site);
    give(&mut left, rival, &ring[..2]);
    assert_estimate_is_exact(&left, site, "two ring tiles are a rival's");
    for pos in left.wdisk(site, 2) {
        if left.wdist(pos, site) == 2 {
            set(&mut left, pos, "plantation", Some("cocoa"));
        }
    }
    assert_estimate_is_exact(&left, site, "a plantation stands past the ring");

    for improvement in ["golf_course", "open_air_museum", "mission"] {
        let mut shared = board();
        let sister = shared.place_city(0, (16, 12), None);
        let near = shared.nbrs(site);
        let theirs = near.into_iter().find(|&at| shared.wdist(at, (16, 12)) == 3);
        let theirs = theirs.unwrap();
        give(&mut shared, sister, &[theirs]);
        set(&mut shared, theirs, improvement, None);
        for pos in shared.wdisk(site, 1) {
            shared.map.tiles.get_mut(&pos).unwrap().continent = Some(2);
        }
        assert_estimate_is_exact(&shared, site, improvement);
    }
}

/// The same board where the two have met, so that each one's cities press on the other's.
fn neighbours() -> Game {
    let mut g = board();
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g
}

/// Later starts open a city with more Citizens. A rival's capital stands four tiles off, so
/// that each Citizen of the new city counts.
#[test]
fn a_site_is_judged_with_the_citizens_of_the_starting_era() {
    for era in 0..=8 {
        let mut g = neighbours();
        g.start_era = era;
        g.place_city(0, (12, 12), None);
        g.place_city(1, (24, 12), None);
        assert_estimate_is_exact(&g, (20, 12), &format!("era {era}"));
    }
}

#[test]
fn a_site_overseas_is_judged_with_the_citizens_of_hic_sunt_dracones() {
    let mut g = neighbours();
    g.place_city(0, (8, 12), None);
    let rival = g.place_city(1, (30, 12), None);
    g.cities.get_mut(&rival).unwrap().pop = 5;
    for pos in g.wdisk((24, 12), 3) {
        g.map.tiles.get_mut(&pos).unwrap().continent = Some(2);
    }
    g.players[0].age = "golden".to_string();
    g.players[0].dedications = BTreeSet::from(["hic_sunt_dracones".to_string()]);
    assert!(g.dedication_active(0, "hic_sunt_dracones"));
    assert_estimate_is_exact(&g, (24, 12), "four Citizens overseas");
}
