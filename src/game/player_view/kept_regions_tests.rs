//! A regional building changes what is kept of the cities it reaches, and of no other. What
//! still holds at the start of a turn is not worked out again.

use super::*;

/// Seat 1 has three cities on open grassland and seat 0 one, among so many city-states.
pub(super) fn three_cities(city_states: usize) -> (Game, [u32; 3]) {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        ..GameOptions::new(2, 40, 24, 86_941, 200, city_states)
    });
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.place_city(0, (8, 4), None);
    let cities = [(8, 12), (13, 12), (24, 12)].map(|at| g.place_city(1, at, None));
    g.record_contact(0, 1);
    (g, cities)
}

/// The first of seat 1's cities has a Factory and a Zoo. They reach the second and not the
/// third.
fn board() -> (Game, [u32; 3]) {
    let (mut g, cities) = three_cities(0);
    let works = cities[0];
    let plots = g.nbrs(g.cities[&works].pos);
    for ((district, building), &plot) in [
        ("industrial_zone", "factory"),
        ("entertainment_complex", "zoo"),
    ]
    .into_iter()
    .zip(plots.iter())
    {
        let district = Name::new(district);
        g.map.tiles.get_mut(&plot).unwrap().district = Some(district);
        let city = g.cities.get_mut(&works).unwrap();
        city.districts.insert(district, plot);
        city.buildings.push(Name::new(building));
    }
    (g, cities)
}

/// The stamp of what all of seat 1's cities share and that of each city, once what is kept
/// of them has been brought up to date and found to be what they make.
pub(super) fn stamps(g: &Game) -> (u64, Vec<u64>) {
    let memo = g.query_memo();
    let told = g.public_science_and_culture_cached(1, &LentRates::of(g));
    drop(memo);
    assert_eq!(told, g.public_science_and_culture(1));
    let mut clean = g.clone();
    clean.board_written();
    let rates = g.query_memo.public_city_rates.borrow();
    let kept = rates.entries[1].as_ref().unwrap();
    let cities = kept.per_city.iter().map(|&(cid, stamp, _, yields)| {
        assert_eq!(yields, clean.city_yields(cid), "city {cid}");
        stamp
    });
    (kept.stamps.shared_empire_stamp, cities.collect())
}

/// Whether `change` leaves the third city's stamp and the shared one alone, and changes
/// what the second city makes.
fn reaches_the_second_alone(g: &mut Game, cities: [u32; 3], change: impl Fn(&mut Game)) {
    let (shared, before) = stamps(g);
    let made = g.clone().city_yields(cities[1]);
    change(g);
    let (still_shared, after) = stamps(g);
    assert_ne!(g.clone().city_yields(cities[1]), made, "fixture");
    assert_eq!(shared, still_shared);
    assert_ne!(before[1], after[1]);
    assert_eq!(before[2], after[2]);
}

#[test]
fn power_for_a_factory_changes_only_the_cities_it_reaches() {
    let (mut g, cities) = board();
    assert!(!g.city_is_powered(&g.cities[&cities[0]]), "fixture");
    reaches_the_second_alone(&mut g, cities, |g| {
        g.players[1].city_power.insert(cities[0], 20.0);
    });
    assert!(g.city_is_powered(&g.cities[&cities[0]]));
}

#[test]
fn a_pillaged_regional_building_changes_only_the_cities_it_reaches() {
    for building in ["factory", "zoo"] {
        let (mut g, cities) = board();
        let pillage = |g: &mut Game| {
            let works = g.cities.get_mut(&cities[0]).unwrap();
            works.pillaged_buildings.insert(Name::new(building));
        };
        // As many citizens as make one Amenity less tell.
        let tells = |g: &Game, pop: i32| {
            let mut g = g.clone();
            g.cities.get_mut(&cities[1]).unwrap().pop = pop;
            let before = g.clone().city_yields(cities[1]);
            pillage(&mut g);
            g.clone().city_yields(cities[1]) != before
        };
        let pop = (1..20).find(|&pop| tells(&g, pop));
        g.cities.get_mut(&cities[1]).unwrap().pop = pop.expect("fixture: a city it helps");
        reaches_the_second_alone(&mut g, cities, pillage);
    }
}

/// The cities whose kept yields the start of seat 1's turn would take over.
fn taken_over(g: &Game) -> Vec<u32> {
    let _memo = g.query_memo();
    let kept = g.kept_yields_that_hold(1);
    let mut clean = g.clone();
    clean.board_written();
    for &(cid, yields) in &kept {
        assert_eq!(yields, clean.city_yields(cid), "city {cid}");
    }
    kept.into_iter().map(|(cid, _)| cid).collect()
}

#[test]
fn a_turn_starts_with_what_still_holds() {
    let (mut g, cities) = board();
    assert!(taken_over(&g).is_empty(), "nobody has asked yet");
    stamps(&g);
    assert_eq!(taken_over(&g), cities);
    g.players[1].city_power.insert(cities[0], 20.0);
    assert_eq!(taken_over(&g), [cities[2]]);

    // The turn is the one of a board that kept nothing, though the first city grows in it
    // and takes a plot, after which the third is asked for once more.
    let first = g.cities.get_mut(&cities[0]).unwrap();
    first.food = 1_000.0;
    first.border_culture = 1_000.0;
    let (pop, plots) = (first.pop, first.owned_tiles.len());
    assert_eq!(taken_over(&g), [cities[2]]);
    let mut clean = g.clone();
    clean.board_written();
    let cities_of = |g: &mut Game| {
        let paid = g.process_player_cities_for_turn(1, &cities);
        let cities = cities.map(|cid| {
            let city = &g.cities[&cid];
            (city.pop, city.food, city.production, city.border_culture)
        });
        (paid, cities)
    };
    assert_eq!(cities_of(&mut g), cities_of(&mut clean));
    let first = &g.cities[&cities[0]];
    assert!(
        first.pop > pop && first.owned_tiles.len() > plots,
        "fixture"
    );
}
