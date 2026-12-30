use super::quests::CityStateQuest;
use super::*;

fn transfer_city_with_carried_aircraft(carrier_first: bool, conquest: bool) {
    let mut game = Game::new_full(2, 26, 16, 914_358_100, 300, 0, false);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let center = game
        .map
        .tiles
        .iter()
        .find(|(position, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.nbrs(**position).iter().any(|neighbor| {
                    game.map
                        .get(*neighbor)
                        .is_some_and(|tile| game.rules.is_water(tile))
                })
        })
        .map(|(position, _)| *position)
        .expect("fixture has a coastal city site");
    let city = game.found_city_for(0, center, None);
    // With its last city a player loses every unit it has.
    let elsewhere = game
        .map
        .tiles
        .iter()
        .find(|(position, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game.wdist(**position, center) >= 6
        })
        .map(|(position, _)| *position)
        .expect("fixture has a second city site");
    game.place_city(0, elsewhere, None);
    let (carrier, aircraft) = if carrier_first {
        let carrier = game.spawn_unit("aircraft_carrier", 0, center);
        let aircraft = game.spawn_unit("fighter", 0, center);
        (carrier, aircraft)
    } else {
        let aircraft = game.spawn_unit("fighter", 0, center);
        let carrier = game.spawn_unit("aircraft_carrier", 0, center);
        (carrier, aircraft)
    };
    let builder = game.spawn_unit("builder", 0, center);
    let settler = game.spawn_unit("settler", 0, center);
    let new_owner_unit = game.spawn_unit("warrior", 1, center);
    let evacuation_snapshot = game.units_at(center);
    assert_eq!(
        evacuation_snapshot.iter().position(|id| *id == carrier)
            < evacuation_snapshot.iter().position(|id| *id == aircraft),
        carrier_first
    );

    game.transfer_city(city, 1, conquest);

    assert_eq!(game.cities[&city].owner, 1);
    assert_eq!(game.cities[&city].captured_from, conquest.then_some(0));
    if !conquest {
        // Both sail out together, and the civilians stay their owner's.
        let outside = game.units[&carrier].pos;
        assert_eq!(game.wdist(outside, center), 1);
        assert_eq!(game.units[&aircraft].pos, outside);
        for unit in [builder, settler] {
            assert_eq!(
                (game.units[&unit].owner, game.units[&unit].pos),
                (0, center)
            );
        }
        assert_eq!(game.units[&new_owner_unit].pos, center);
        return;
    }
    assert!(!game.units.contains_key(&carrier));
    assert!(!game.units.contains_key(&aircraft));
    assert!(!game.unit_ids_at(center).contains(&carrier));
    assert!(!game.unit_ids_at(center).contains(&aircraft));
    assert_eq!(game.units[&builder].owner, 1);
    assert_eq!(game.units[&settler].owner, 1);
    assert_eq!(game.units[&new_owner_unit].owner, 1);
    assert_eq!(
        game.players[0].unit_lifetimes[&crate::name!("aircraft_carrier")].units,
        1,
        "the carrier is recorded exactly once"
    );
    assert_eq!(
        game.players[0].unit_lifetimes[&crate::name!("fighter")].units,
        1,
        "the aircraft is recorded exactly once, including recursive removal"
    );
    assert!(game
        .unit_ids_at(center)
        .iter()
        .all(|id| game.units.contains_key(id)));
}

#[test]
fn city_transfer_skips_aircraft_already_removed_with_their_carrier() {
    for conquest in [false, true] {
        transfer_city_with_carried_aircraft(true, conquest);
    }
}

#[test]
fn city_transfer_handles_aircraft_before_the_carrier_without_double_accounting() {
    for conquest in [false, true] {
        transfer_city_with_carried_aircraft(false, conquest);
    }
}

/// A coastal city of player 0's on bare land, and the water beside it. Player 1
/// is at war with player 0.
fn port() -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 26, 16, 914_358_101, 300, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let (center, sea) = ((12, 8), (13, 8));
    game.map.tiles.get_mut(&sea).unwrap().terrain = crate::name!("coast");
    game.place_city(0, (4, 8), None);
    game.place_city(1, (20, 8), None);
    let city = game.place_city(0, center, None);
    game.at_war.insert(pair(0, 1));
    (game, city, sea)
}

#[test]
fn a_levied_garrison_falls_with_its_city_or_fort() {
    for levied in [true, false] {
        let (mut game, _, _) = port();
        let minor = game.players.len();
        game.players.push(Player::new(minor, "Geneva", true));
        let city = game.place_city(minor, (12, 13), None);
        game.at_war.insert(pair(1, minor));
        let owner = if levied { 0 } else { minor };
        let garrison = game.spawn_unit("warrior", owner, (12, 13));
        game.units.get_mut(&garrison).unwrap().levied_from = levied.then_some(minor);

        let fort = (12, 11);
        game.map.tiles.get_mut(&fort).unwrap().owner_city = Some(city);
        game.cities.get_mut(&city).unwrap().owned_tiles.push(fort);
        let encampment = Item::District {
            district: crate::name!("encampment"),
            pos: fort,
        };
        assert!(game.complete_item(minor, city, &encampment));
        let at_the_fort = game.spawn_unit("archer", owner, fort);
        game.units.get_mut(&at_the_fort).unwrap().levied_from = levied.then_some(minor);
        let attacker = game.spawn_unit("warrior", 1, (12, 10));

        game.pillage_encampment(attacker, city, fort);
        assert!(!game.units.contains_key(&at_the_fort), "levied: {levied}");
        assert_eq!(game.units[&attacker].pos, fort);

        game.capture_city(city, 1);
        assert_eq!(game.cities[&city].owner, 1);
        assert!(!game.units.contains_key(&garrison), "levied: {levied}");
    }
}

/// A civilization at peace with the conqueror levied the garrison. It is not
/// killed, and the conqueror's soldier has the City Center to itself.
#[test]
fn a_garrison_levied_by_a_friend_of_the_conqueror_walks_out() {
    let (mut game, _, _) = port();
    game.at_war.clear();
    let minor = game.players.len();
    game.players.push(Player::new(minor, "Geneva", true));
    let center = (12, 13);
    let city = game.place_city(minor, center, None);
    game.at_war.insert(pair(1, minor));
    let garrison = game.spawn_unit("warrior", 0, center);
    game.units.get_mut(&garrison).unwrap().levied_from = Some(minor);

    // The one in the Encampment stays, and the attacker stays outside.
    let fort = (12, 11);
    game.map.tiles.get_mut(&fort).unwrap().owner_city = Some(city);
    game.cities.get_mut(&city).unwrap().owned_tiles.push(fort);
    let encampment = Item::District {
        district: crate::name!("encampment"),
        pos: fort,
    };
    assert!(game.complete_item(minor, city, &encampment));
    let at_the_fort = game.spawn_unit("archer", 0, fort);
    game.units.get_mut(&at_the_fort).unwrap().levied_from = Some(minor);
    let raider = game.spawn_unit("warrior", 1, (12, 10));
    game.pillage_encampment(raider, city, fort);
    assert_eq!(game.units_at(fort), vec![at_the_fort]);
    assert_eq!(game.units[&raider].pos, (12, 10));
    game.remove_unit(at_the_fort);

    let attacker = game.spawn_unit("warrior", 1, (12, 12));
    game.capture_city(city, 1);
    game.enter_tile(attacker, center);

    assert_eq!(game.units[&garrison].owner, 0);
    assert_eq!(game.wdist(game.units[&garrison].pos, center), 1);
    assert_eq!(game.units_at(center), vec![attacker]);
}

#[test]
fn a_ship_leaves_the_ruins_of_a_razed_port() {
    let (mut game, city, sea) = port();
    let center = game.cities[&city].pos;
    let ship = game.spawn_unit("galley", 1, center);
    let guard = game.spawn_unit("warrior", 1, center);
    game.current = 1;
    game.capture_city(city, 1);

    game.apply(1, &Action::RazeCity { city }).unwrap();

    assert_eq!(game.units[&ship].pos, sea);
    assert_eq!(game.units[&guard].pos, center);
}

/// A seat's view remembers a rival city with its centre alone in
/// `owned_tiles`, and the tiles it saw still name the city. Razed there, the
/// city left its ring naming a city the view no longer held, and a General's
/// errand that indexed the city by such a tile ended a batch of games
/// (#10700).
#[test]
fn a_razed_city_is_named_by_no_tile_however_short_its_own_list() {
    let (mut game, city, _) = port();
    let center = game.cities[&city].pos;
    let named = |game: &Game| {
        let tiles = game.map.tiles.values();
        tiles.filter(|tile| tile.owner_city == Some(city)).count()
    };
    assert!(named(&game) > 1, "the city owns its first ring");
    // As a view remembers it.
    game.cities.get_mut(&city).unwrap().owned_tiles = vec![center];
    game.spawn_unit("warrior", 1, center);
    game.current = 1;
    game.capture_city(city, 1);

    game.apply(1, &Action::RazeCity { city }).unwrap();

    assert!(!game.cities.contains_key(&city));
    assert_eq!(named(&game), 0);
}

/// A city with a Campus finishes a quest for one, and the Envoy that pays counts all
/// levies again. A soldier whose levy no longer stands leaves in the middle of its own
/// attack, which used to end the game with a panic if its city-state was gone.
#[test]
fn a_soldier_whose_levy_ends_as_it_takes_a_city_does_not_go_in() {
    for lender_lives in [false, true] {
        let (mut game, city, _) = port();
        let center = game.cities[&city].pos;
        let campus = Item::District {
            district: crate::name!("campus"),
            pos: (11, 8),
        };
        assert!(game.complete_item(0, city, &campus));

        let lender = game.players.len();
        game.players.push(Player::new(lender, "Geneva", true));
        let asker = lender + 1;
        game.players.push(Player::new(asker, "Kabul", true));
        game.place_city(lender, (17, 13), None);
        game.place_city(asker, (4, 13), None);
        game.record_contact(1, asker);
        let quest = CityStateQuest {
            kind: "zone_district_type".into(),
            target: "campus".into(),
            ..CityStateQuest::default()
        };
        game.players[1].quests.insert(asker, quest);

        // The levy was made, and nobody is Suzerain of the lender any more.
        let soldier = game.spawn_unit("warrior", 1, (12, 9));
        let until = game.turn + 30;
        let unit = game.units.get_mut(&soldier).unwrap();
        (unit.levied_from, unit.levied_until) = (Some(lender), until);
        unit.moves_left = 2.0;
        unit.attacks_left = 1;
        game.players[lender].levy_contract = Some((1, until));
        game.players[lender].alive = lender_lives;

        game.cities.get_mut(&city).unwrap().hp = 0;
        game.current = 1;
        let attack = Action::Attack {
            unit: soldier,
            target: center,
        };
        game.apply(1, &attack).unwrap();

        assert_eq!(game.cities[&city].owner, 1);
        assert!(game.raw_envoys_at(1, asker) > 0, "the quest is paid");
        assert!(game.units_at(center).is_empty());
        let serves = game.units.get(&soldier).map(|unit| unit.owner);
        assert_eq!(serves, lender_lives.then_some(lender));
    }
}
