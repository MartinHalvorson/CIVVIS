//! What Hypatia, Newton, Einstein, Leonardo and Watt give every building of a
//! kind reaches the cities held when they are used and those founded later.
//! A city taken later never gets it, nor one lost and taken back, nor one founded
//! after the district they acted in was pillaged.
use super::*;

const NEWTON: &str = "great_person:university_science";
const WATT: &str = "great_person:factory_production";

/// Seat 0 with one city, seat 1 with three.
fn board() -> (Game, u32, [u32; 3]) {
    let mut game = Game::new_full(2, 40, 24, 95_018, 250, 0, false);
    let settler = |game: &Game, pid: usize| {
        let units = game.player_unit_ids(pid);
        let mut settlers = units.iter().filter(|id| game.units[id].kind == "settler");
        game.units[settlers.next().unwrap()].pos
    };
    let home = game.found_city_for(0, settler(&game, 0), None);
    let capital = game.found_city_for(1, settler(&game, 1), None);
    let [early, late] = [(); 2].map(|()| found(&mut game, 1));
    game.at_war.insert(pair(0, 1));
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    (game, home, [capital, early, late])
}

/// One more city for `pid`, on the first open land far enough from any other.
fn found(game: &mut Game, pid: usize) -> u32 {
    let at = *game
        .map
        .tiles
        .keys()
        .find(|at| {
            let tile = &game.map.tiles[*at];
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && tile.owner_city.is_none()
                && (game.cities.values()).all(|city| game.wdist(city.pos, **at) > 5)
        })
        .expect("open land");
    game.found_city_for(pid, at, None)
}

/// Stand up a working Campus and Industrial Zone in a loyal city, whatever the
/// capture left.
fn equip(game: &mut Game, city: u32) {
    for district in ["campus", "industrial_zone"] {
        if !game.cities[&city]
            .districts
            .contains_key(Name::new(district))
        {
            install_test_district(game, city, district);
        }
        let at = *(game.cities[&city].districts)
            .get(Name::new(district))
            .unwrap();
        game.map.tiles.get_mut(&at).unwrap().pillaged = false;
    }
    let city = game.cities.get_mut(&city).unwrap();
    city.pillaged_buildings.clear();
    city.loyalty = 100.0;
    for building in ["library", "university", "workshop", "factory"] {
        if !city.buildings.contains(&Name::new(building)) {
            city.buildings.push(Name::new(building));
        }
    }
}

/// What `counter` pays this city: Science and Production, before nothing else
/// changes.
fn paid(game: &Game, city: u32, counter: &str) -> f64 {
    let mut game = game.clone();
    equip(&mut game, city);
    let owner = game.cities[&city].owner;
    let with = game.city_yields(city);
    game.players[owner].counters.remove(counter);
    game.cities.get_mut(&city).unwrap().keepsakes.missed = Default::default();
    let without = game.city_yields(city);
    with.science - without.science + with.production - without.production
}

#[cfg(any())]
fn a_city_taken_after_somebody_was_used_never_gets_what_they_give() {
    for (person, counter) in [("isaac_newton", NEWTON), ("james_watt", WATT)] {
        let (mut game, home, [_, early, late]) = board();
        game.transfer_city(early, 0, true);
        let used = BTreeSet::from([person.to_string()]);
        game.set_used_great_people(0, &used);
        game.transfer_city(late, 0, true);
        let founded = found(&mut game, 0);
        for city in [home, early, founded] {
            let gets = paid(&game, city, counter);
            assert!(gets > 1.0, "{person} {city} {gets}");
        }
        assert_eq!(paid(&game, late, counter), 0.0, "{person}");

        // Lost and taken back, a city of ours is a city taken later.
        game.transfer_city(home, 1, true);
        assert_eq!(paid(&game, home, counter), 0.0, "seat 1 used nobody");
        game.transfer_city(home, 0, true);
        assert_eq!(paid(&game, home, counter), 0.0, "{person} taken back");

        // Somebody used after that reaches all of them.
        let before = game.cities[&late].keepsakes.missed;
        game.players[0].counters.insert(counter.to_string(), 5);
        assert!(paid(&game, late, counter) > 1.5, "{person} and another");
        assert_eq!(game.cities[&late].keepsakes.missed, before);
    }
}

#[cfg(any())]
fn a_city_given_back_comes_too_late_for_its_founders_people() {
    let (mut game, _, [_, early, late]) = board();
    game.transfer_city(early, 0, true);
    game.set_used_great_people(1, &BTreeSet::from(["isaac_newton".to_string()]));
    assert!(paid(&game, late, NEWTON) > 1.0);
    game.transfer_city(early, 1, false);
    assert_eq!(paid(&game, early, NEWTON), 0.0);
}

#[cfg(any())]
fn what_a_city_missed_survives_a_save() {
    let (mut game, _, [_, _, late]) = board();
    game.set_used_great_people(0, &BTreeSet::from(["hypatia".to_string()]));
    game.transfer_city(late, 0, true);
    let missed = game.cities[&late].keepsakes.missed;
    assert_eq!(missed.library_science, 1);
    let saved = crate::protocol::save_value(&game).unwrap();
    let back = crate::protocol::game_from_save(saved).unwrap();
    assert_eq!(back.cities[&late].keepsakes.missed, missed);
}

/// In the logged games 37 cities were founded after the Campus where Hypatia or Newton was
/// used had been pillaged. None ever had the Science the other later cities have.
#[cfg(any())]
fn a_pillaged_district_ends_the_gift_for_cities_founded_later() {
    for (person, counter, district) in [
        ("isaac_newton", NEWTON, "campus"),
        ("james_watt", WATT, "industrial_zone"),
    ] {
        let (mut game, home, _) = board();
        equip(&mut game, home);
        let kind = game.rules.great_people[person].kind.clone();
        let earlier: Vec<String> = (game.rules.great_people.iter())
            .filter(|(other, spec)| spec.kind == kind && other.as_str() != person)
            .map(|(other, _)| other.to_string())
            .collect();
        game.retired_great_people.extend(earlier);
        let cost = game.gp_cost(0, &kind);
        game.players[0].gpp.insert(kind, cost);
        super::tests::retire(&mut game, person);
        let at = *(game.cities[&home].districts)
            .get(Name::new(district))
            .unwrap();
        assert_eq!(game.players[0].lasting_gifts.len(), 1, "{person}");
        assert_eq!(game.players[0].lasting_gifts[0].at, at, "{person}");
        game.begin_turn(0);
        let before = found(&mut game, 0);

        game.map.tiles.get_mut(&at).unwrap().pillaged = true;
        game.begin_turn(0);
        let during = found(&mut game, 0);
        game.map.tiles.get_mut(&at).unwrap().pillaged = false;
        game.begin_turn(0);
        let after = found(&mut game, 0);

        for city in [home, before] {
            let gets = paid(&game, city, counter);
            assert!(gets > 1.0, "{person} {city} {gets}");
        }
        for city in [during, after] {
            assert_eq!(paid(&game, city, counter), 0.0, "{person}");
        }
    }
}
