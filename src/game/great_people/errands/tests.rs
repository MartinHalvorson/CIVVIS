//! People who wait for the place they act in, and what they do there.
use super::super::gifts::tests::{offer_in, retire};
use super::*;
use crate::game::great_commanders::field::tests::{commander, retire_wherever_they_can};

fn waiting(game: &Game, id: &str) -> bool {
    game.players[0]
        .counters
        .contains_key(&format!("{WAITING}{id}"))
}

/// The troops a new game starts with would stand in the way.
fn clear_units(game: &mut Game) {
    let units: Vec<u32> = game.units.values().map(|unit| unit.id).collect();
    for unit in units {
        game.remove_unit(unit);
    }
}

fn plain_land(game: &mut Game, at: Pos) {
    let tile = game.map.tiles.get_mut(&at).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.feature = None;
    tile.hills = false;
    tile.resource = None;
}

#[cfg(any())]
fn boudica_waits_for_barbarians_beside_the_army() {
    let game = Game::new_full(1, 24, 16, 95_018, 250, 0, true);
    let (mut game, city) = offer_in(game, "boudica", &[]);
    clear_units(&mut game);
    assert_eq!(game.great_person_blocker(0, "general"), None);
    retire(&mut game, "boudica");
    let boudica = commander(&game, "boudica").expect("she waits for them");
    assert!(game
        .current_great_person("general")
        .is_none_or(|(id, _)| id != "boudica"));

    let barbarian = game.barb_pid.unwrap();
    let home = game.cities[&city].pos;
    let camp = game.wring(home, 5)[0];
    for at in game.wdisk(camp, 2) {
        plain_land(&mut game, at);
    }
    let near: Vec<u32> = game.nbrs(camp)[..2]
        .iter()
        .map(|at| game.spawn_unit("warrior", barbarian, *at))
        .collect();
    let far = game.wring(camp, 2)[0];
    let far = game.spawn_unit("warrior", barbarian, far);
    game.players[0].explored.remove(&camp);
    for at in game.wdisk(camp, 2) {
        game.players[0].explored.remove(&at);
    }
    assert!(game.commander_places(0, boudica).is_empty(), "nobody knows");
    for at in game.wdisk(camp, 2) {
        game.players[0].explored.insert(at);
    }
    game.relocate(boudica, camp);
    assert!(game.can_retire_commander(0, boudica));
    game.do_retire_great_person(0, boudica).unwrap();
    assert!(commander(&game, "boudica").is_none());
    assert!(near.iter().all(|unit| game.units[unit].owner == 0));
    assert_eq!(game.units[&far].owner, barbarian);

    // She has retired: the next one stays a Barbarian.
    let later = game.spawn_unit("warrior", barbarian, game.nbrs(camp)[2]);
    game.process_great_people(0);
    assert_eq!(game.units[&later].owner, barbarian);
}

#[cfg(any())]
fn marina_raskova_waits_for_an_aerodrome() {
    let game = Game::new_full(1, 24, 16, 95_018, 250, 0, false);
    let (mut game, city) = offer_in(game, "marina_raskova", &[]);
    retire(&mut game, "marina_raskova");
    assert!(commander(&game, "marina_raskova").is_some());
    let aerodrome = install_test_district(&mut game, city, "aerodrome");
    let before = game.air_capacity_at(0, aerodrome);
    retire_wherever_they_can(&mut game, 0, "marina_raskova");
    assert!(commander(&game, "marina_raskova").is_none());
    assert_eq!(game.air_capacity_at(0, aerodrome), before + 1);
}

#[cfg(any())]
fn tupac_amaru_raises_the_open_districts_of_an_enemy_city() {
    let game = Game::new_full(2, 32, 20, 95_019, 250, 0, false);
    let (mut game, _) = offer_in(game, "tupac_amaru", &[]);
    let settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let theirs = game.found_city_for(1, game.units[&settler].pos, None);
    clear_units(&mut game);
    let sites: BTreeMap<&str, Pos> = ["campus", "theater_square", "commercial_hub", "encampment"]
        .into_iter()
        .map(|district| {
            let at = install_test_district(&mut game, theirs, district);
            plain_land(&mut game, at);
            (district, at)
        })
        .collect();
    let guard = game.spawn_unit("warrior", 1, sites["commercial_hub"]);
    retire(&mut game, "tupac_amaru");
    let ground = game.cities[&theirs]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| *at != game.cities[&theirs].pos && !sites.values().any(|site| site == at))
        .unwrap();
    plain_land(&mut game, ground);
    let tupac = commander(&game, "tupac_amaru").unwrap();
    game.relocate(tupac, ground);
    assert!(!game.can_retire_commander(0, tupac), "at peace");

    game.at_war.insert(pair(0, 1));
    game.do_retire_great_person(0, tupac).unwrap();
    let raised: BTreeSet<Pos> = game
        .units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "musketman")
        .map(|unit| unit.pos)
        .collect();
    assert_eq!(raised, [sites["campus"], sites["theater_square"]].into());
    assert_eq!(game.units[&guard].owner, 1);
}

/// A seat plans on its own view, and the view keeps a city it remembers with
/// its center alone. Razing the city there clears that tile and leaves the
/// city's name on the others. A General standing on one of them asked for the
/// city by that name and the game stopped: game 134 of the Science-shape
/// batch from seed 945000000, on turn 150.
#[cfg(any())]
fn tupac_amaru_has_no_errand_on_a_tile_naming_a_city_the_board_no_longer_holds() {
    let game = Game::new_full(2, 32, 20, 95_019, 250, 0, false);
    let (mut game, _) = offer_in(game, "tupac_amaru", &[]);
    let settler = game
        .player_unit_ids(1)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let theirs = game.found_city_for(1, game.units[&settler].pos, None);
    clear_units(&mut game);
    let campus = install_test_district(&mut game, theirs, "campus");
    plain_land(&mut game, campus);
    retire(&mut game, "tupac_amaru");
    let center = game.cities[&theirs].pos;
    let ground = game.cities[&theirs]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| *at != center && *at != campus)
        .unwrap();
    plain_land(&mut game, ground);
    let tupac = commander(&game, "tupac_amaru").unwrap();
    game.relocate(tupac, ground);
    game.at_war.insert(pair(0, 1));
    assert!(game.can_retire_commander(0, tupac));
    assert!(game.commander_places(0, tupac).contains(&ground));

    // What `do_raze_city` leaves of a city whose copy lists its center alone.
    game.map.tiles.get_mut(&center).unwrap().change_hands(None);
    game.city_by_pos.remove(&game.map.tiles, center);
    game.cities.remove(&theirs);
    assert_eq!(game.map.get(ground).unwrap().owner_city, Some(theirs));

    assert!(!game.can_retire_commander(0, tupac));
    assert!(!game.commander_places(0, tupac).contains(&ground));
    assert!(game.do_retire_great_person(0, tupac).is_err());
    assert!(
        commander(&game, "tupac_amaru").is_some(),
        "he keeps his charge"
    );
}

/// A game with two city-states seat 0 has met.
fn among_city_states(id: &str) -> (Game, Vec<usize>) {
    let game = Game::new_full(2, 32, 20, 95_020, 250, 2, false);
    let (mut game, _) = offer_in(game, id, &[]);
    let minors: Vec<usize> = game
        .players
        .iter()
        .filter(|player| player.is_city_state())
        .map(|player| player.id)
        .collect();
    for &minor in &minors {
        if game.player_city_ids(minor).is_empty() {
            let settler = game
                .player_unit_ids(minor)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            let at = game.units[&settler].pos;
            game.found_city_for(minor, at, None);
        }
        let at = game.cities[&game.player_city_ids(minor)[0]].pos;
        game.players[0].explored.insert(at);
        game.record_contact(0, minor);
        // Without the Envoy the first to meet a city-state gets.
        game.players[0].envoys.clear();
    }
    assert_eq!(minors.len(), 2);
    (game, minors)
}

#[cfg(any())]
fn matthew_perry_takes_the_city_state_a_rival_holds() {
    let (mut game, minors) = among_city_states("matthew_perry");
    game.players[1].envoys.push((minors[1], 6));
    game.players[0].envoys.push((minors[1], 2));
    assert_eq!(game.suzerain_of(minors[1]), Some(1));
    retire(&mut game, "matthew_perry");
    assert!(commander(&game, "matthew_perry").is_none());
    assert_eq!(game.suzerain_of(minors[1]), Some(0));
    assert_eq!(game.envoys_at(0, minors[1]), 7);
    assert_eq!(game.envoys_at(1, minors[1]), 0);
    assert_eq!(game.envoys_at(0, minors[0]), 0);

    // Nobody anywhere: three Envoys make a Suzerain.
    let (mut game, minors) = among_city_states("matthew_perry");
    retire(&mut game, "matthew_perry");
    assert_eq!(game.envoys_at(0, minors[0]), 3);
    assert_eq!(game.suzerain_of(minors[0]), Some(0));
}

/// `GREATPERSON_CITY_STATE_TRADE_FAITH`, on every route to a city-state.
#[cfg(any())]
fn ibn_fadlans_owner_earns_faith_on_routes_to_city_states() {
    let (mut game, minors) = among_city_states("ibn_fadlan");
    let home = game.player_city_ids(0)[0];
    install_test_district(&mut game, home, "commercial_hub");
    let abroad = game.player_city_ids(minors[0])[0];
    let rivals = {
        let settler = (game.player_unit_ids(1).into_iter())
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(1, game.units[&settler].pos, None)
    };
    let faith = |game: &Game, dest: u32| {
        let route = TradeRoute {
            origin: home,
            dest,
            owner: 0,
            ends: game.turn + 30,
        };
        game.whole_route_yields(&route).faith
    };
    let before = [abroad, rivals].map(|to| faith(&game, to));
    retire(&mut game, "ibn_fadlan");
    let after = [abroad, rivals].map(|to| faith(&game, to));
    assert_eq!(after, [before[0] + 2.0, before[1]]);
}

#[cfg(any())]
fn stamford_raffles_waits_for_a_city_state_and_brings_it_home() {
    let (mut game, minors) = among_city_states("stamford_raffles");
    retire(&mut game, "stamford_raffles");
    assert!(waiting(&game, "stamford_raffles"));
    let city = game.player_city_ids(minors[0])[0];
    game.players[0].envoys.push((minors[0], 3));
    game.process_great_people(0);
    assert!(!waiting(&game, "stamford_raffles"));
    assert_eq!(game.cities[&city].owner, 0);
    assert_eq!(game.cities[&city].loyalty, 100.0);
    assert_eq!(game.cities[&city].keepsakes.loyalty, 10);
    assert_eq!(game.cities[&city].captured_from, None);
    assert!(!game.players[minors[0]].alive, "it was its only city");
    assert!(game.players[minors[1]].alive);
}
