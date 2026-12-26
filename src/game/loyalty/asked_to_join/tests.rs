use super::*;

const HERS: Pos = (4, 8);
const ASKING: Pos = (8, 8);
const RIVAL: Pos = (12, 8);

/// Player 0's great city, a Free City of player 1's four tiles off, and one of
/// player 1's own as far on the other side.
fn world() -> (Game, u32, usize) {
    let mut game = Game::new_full(2, 26, 16, 914_358_102, 300, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let great = game.place_city(0, HERS, None);
    game.cities.get_mut(&great).unwrap().pop = 20;
    game.place_city(1, RIVAL, None);
    let city = game.place_city(1, ASKING, None);
    game.revolt_to_free_cities(city, 0);
    let free = game.cities[&city].owner;
    (game, city, free)
}

/// The Free City's own turn, with its Loyalty all but gone.
fn give_way(game: &mut Game, city: u32, free: usize) {
    game.cities.get_mut(&city).unwrap().loyalty = 0.5;
    game.process_loyalty(free);
}

fn moments(game: &Game, pid: usize) -> i64 {
    game.players[pid]
        .counters
        .iter()
        .filter(|(key, _)| key.contains("DISLOYAL_FREE_CITY"))
        .map(|(_, count)| *count)
        .sum()
}

#[cfg(any())]
fn a_city_that_joins_asks_and_the_rest_of_the_turn_goes_on() {
    let (mut game, city, free) = world();
    give_way(&mut game, city, free);
    assert_eq!(game.cities[&city].owner, 0);
    assert_eq!(game.cities[&city].loyalty, 100.0);
    let legal = game.legal_actions(0);
    for answer in [Action::KeepCity { city }, Action::RefuseCity { city }] {
        assert!(legal.contains(&answer), "{answer:?}");
    }
    assert!(legal.contains(&Action::EndTurn));

    let score = game.players[0].era_score;
    game.apply(0, &Action::KeepCity { city }).unwrap();
    assert_eq!(game.cities[&city].owner, 0);
    assert_eq!(game.players[0].era_score, score + 2);
    assert!(game.asking_city_actions(0).is_empty());
    assert!(game.apply(0, &Action::RefuseCity { city }).is_err());
}

#[cfg(any())]
fn a_turn_that_ends_without_an_answer_keeps_the_city() {
    let (mut game, city, free) = world();
    give_way(&mut game, city, free);
    let score = game.players[0].era_score;
    assert_eq!(moments(&game, 0), 0);
    game.apply(0, &Action::EndTurn).unwrap();
    assert_eq!(game.cities[&city].owner, 0);
    assert!(!game.cities[&city].asks_to_join);
    assert_eq!(game.players[0].era_score, score + 2);
}

#[cfg(any())]
fn a_refused_city_stays_free_and_never_asks_again() {
    let (mut game, city, free) = world();
    give_way(&mut game, city, free);
    let score = game.players[0].era_score;
    game.apply(0, &Action::RefuseCity { city }).unwrap();
    assert_eq!(game.cities[&city].owner, free);
    assert_eq!(game.cities[&city].loyalty, 100.0);
    assert_eq!(game.players[0].era_score, score, "nobody joined");

    // The great city next door does not press on it any more; the rival does.
    let pressures = game.citizen_pressures(free, ASKING, Some(city)).2;
    assert!(!pressures.contains_key(&0));
    assert!(pressures.contains_key(&1));
    let saved = serde_json::to_string(&game).unwrap();
    let mut again: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(again.cities[&city].refused_by, BTreeSet::from([0]));

    // It can still be won over by somebody else, and remembers who refused it.
    let rival = again.city_at(RIVAL).unwrap();
    again.cities.get_mut(&rival).unwrap().pop = 20;
    give_way(&mut again, city, free);
    assert_eq!(again.cities[&city].owner, 1);
    assert!(again.cities[&city].refused_by.contains(&0));

    // Taken in war it is theirs like any other.
    again.capture_city(city, 0);
    assert!(again.cities[&city].refused_by.is_empty());
}

/// 36 of the 70 cities that joined our seat in the logs had their Walls, three of
/// them with a Castle and a Star Fort. Without Steel every damaged one was whole:
/// 18 as they rebelled and 11 as they joined.
#[cfg(any())]
fn a_city_keeps_its_walls_districts_and_improvements_when_it_rebels_and_joins() {
    let (mut game, city, _) = world();
    let mut land = game.cities[&city].owned_tiles.clone();
    land.retain(|pos| *pos != ASKING);
    let (campus, sphinx, plaza) = (land[0], land[1], land[2]);
    let hers = game.cities.get_mut(&city).unwrap();
    hers.owner = 1;
    hers.buildings = ["monument", "walls", "medieval_walls", "library"]
        .map(Name::new)
        .to_vec();
    hers.wall_hp = 150;
    hers.districts.insert(crate::name!("campus"), campus);
    hers.districts
        .insert(crate::name!("government_plaza"), plaza);
    for (pos, district) in [(campus, "campus"), (plaza, "government_plaza")] {
        game.map.tiles.get_mut(&pos).unwrap().district = Some(Name::new(district));
    }
    game.map.tiles.get_mut(&sphinx).unwrap().improvement = Some(crate::name!("sphinx"));
    assert!(!game.players[0].techs.contains(&crate::name!("writing")));

    game.revolt_to_free_cities(city, 0);
    let free = game.cities[&city].owner;
    give_way(&mut game, city, free);

    let joined = &game.cities[&city];
    assert_eq!(joined.owner, 0);
    for building in ["monument", "walls", "medieval_walls", "library"] {
        assert!(
            joined.buildings.contains(&Name::new(building)),
            "{building}"
        );
    }
    assert!(joined.pillaged_buildings.is_empty());
    assert_eq!(joined.wall_hp, 200, "as new");
    assert!(joined.districts.contains_key(crate::name!("campus")));
    assert!(!joined
        .districts
        .contains_key(crate::name!("government_plaza")));
    assert_eq!(game.map.tiles[&plaza].district, None);
    assert_eq!(
        game.map.tiles[&sphinx].improvement,
        Some(crate::name!("sphinx"))
    );
}

#[cfg(any())]
fn an_owner_with_steel_takes_the_old_damage_over_with_the_city() {
    let (mut game, city, free) = world();
    let theirs = game.cities.get_mut(&city).unwrap();
    theirs.buildings = vec![crate::name!("walls")];
    theirs.wall_hp = 60;
    game.players[0].techs.insert(crate::name!("steel"));
    give_way(&mut game, city, free);
    assert_eq!(game.city_max_wall_hp(&game.cities[&city]), 400);
    assert_eq!(game.cities[&city].wall_hp, 360);
    // And whoever has it from them.
    game.revolt_to_free_cities(city, 0);
    assert_eq!(game.cities[&city].wall_hp, 360);
}
