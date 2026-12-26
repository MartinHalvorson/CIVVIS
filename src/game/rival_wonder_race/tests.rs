use super::*;

const TEMPLE: &str = "mahabodhi_temple";

/// Three majors with a capital each; seat 0 is the measured seat, 1 and 2 are
/// rival chairs.
fn field() -> Game {
    let mut game = Game::new_full(3, 40, 30, 44_810_001, 250, 0, false);
    game.handicap_exempt.insert(0);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| game.units[uid].kind == "settler")
            .expect("fixture: a settler");
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .expect("fixture: a city");
    }
    game
}

fn preaches(game: &mut Game, pid: usize) {
    game.players[pid].religion = Some(format!("Faith of seat {pid}"));
}

#[test]
fn only_a_chair_with_its_own_religion_may_hold_the_mahabodhi() {
    let mut game = field();
    assert_eq!(game.rival_to_finish_wonder(TEMPLE), None, "nobody preaches");
    preaches(&mut game, 0);
    assert_eq!(
        game.rival_to_finish_wonder(TEMPLE),
        None,
        "the measured seat is no chair"
    );
    preaches(&mut game, 2);
    assert_eq!(game.rival_to_finish_wonder(TEMPLE), Some(2));
    preaches(&mut game, 1);
    assert_eq!(
        game.rival_to_finish_wonder(TEMPLE),
        Some(1),
        "the lowest seat"
    );
    let theology = game.rules.wonders[TEMPLE].civic.expect("it has a civic");
    game.players[2].civics.insert(theology);
    assert_eq!(
        game.rival_to_finish_wonder(TEMPLE),
        Some(2),
        "the one that has the civic comes first"
    );
    game.players[2].alive = false;
    assert_eq!(game.rival_to_finish_wonder(TEMPLE), Some(1));
    // A wonder that asks for no religion goes to a chair without one.
    game.players[1].religion = None;
    assert_eq!(game.rival_to_finish_wonder("pyramids"), Some(1));
}

#[test]
fn the_chair_holds_the_wonder_with_its_points() {
    let mut game = field();
    preaches(&mut game, 1);
    let points = game.players[1].dvp;
    let ours = game.players[0].dvp;
    let city = game
        .rival_finishes_wonder(1, TEMPLE)
        .expect("it has a city to stand it in");
    assert_eq!(game.cities[&city].owner, 1);
    assert!(game.wonder_built(TEMPLE));
    let name = crate::name!("mahabodhi_temple");
    let pos = game.cities[&city].wonders[&name];
    let tile = &game.map.tiles[&pos];
    assert_eq!(tile.wonder, Some(name));
    assert_eq!(tile.owner_city, Some(city), "on its own ground");
    assert_ne!(pos, game.cities[&city].pos, "not on the city itself");
    assert!(!game.rules.terrains[tile.terrain].water);
    assert_eq!(game.players[1].dvp, points + 2, "two Diplomatic points");
    assert_eq!(game.players[0].dvp, ours);
    // It stands once.
    assert_eq!(game.rival_finishes_wonder(1, TEMPLE), None);
    assert_eq!(game.rival_finishes_wonder(2, TEMPLE), None);
    assert_eq!(game.rival_to_finish_wonder(TEMPLE), None);
}

#[test]
fn our_city_gives_up_the_one_it_was_building() {
    let mut game = field();
    preaches(&mut game, 1);
    let ours = game.player_city_ids(0)[0];
    let pos = game.nbrs(game.cities[&ours].pos)[0];
    let wonder = Item::Wonder {
        wonder: crate::name!("mahabodhi_temple"),
        pos,
    };
    {
        let city = game.cities.get_mut(&ours).unwrap();
        city.queue.insert(0, wonder.clone());
        city.production = 120.0;
    }
    game.give_up_a_lost_wonder(ours);
    assert_eq!(
        game.cities[&ours].queue.first(),
        Some(&wonder),
        "still open"
    );
    game.rival_finishes_wonder(1, TEMPLE).expect("the chair's");
    game.give_up_a_lost_wonder(ours);
    assert_ne!(game.cities[&ours].queue.first(), Some(&wonder));
    let kept = game.cities[&ours].leftover_production;
    assert!(
        (kept - 60.0).abs() < 1e-9,
        "half the work is left over: {kept}"
    );
}

#[test]
fn a_chair_without_a_city_holds_nothing() {
    let mut game = field();
    preaches(&mut game, 1);
    for city in game.player_city_ids(1) {
        game.cities.get_mut(&city).unwrap().owner = 2;
    }
    assert_eq!(game.rival_to_finish_wonder(TEMPLE), None);
    assert_eq!(game.rival_finishes_wonder(1, TEMPLE), None);
    assert!(!game.wonder_built(TEMPLE));
}

#[test]
fn it_stands_on_ground_the_sea_will_not_take() {
    let mut game = field();
    preaches(&mut game, 1);
    let name = crate::name!("mahabodhi_temple");
    let (_, first, _) = game.rival_wonder_site(1, name).expect("a site");
    assert_eq!(game.map.tiles[&first].coastal_lowland, 0, "fixture: dry");
    // The sea will take that tile: the wonder goes to the next dry one.
    game.map.tiles.get_mut(&first).unwrap().coastal_lowland = 1;
    let (_, second, _) = game.rival_wonder_site(1, name).expect("another site");
    assert_ne!(second, first);
    assert_eq!(game.map.tiles[&second].coastal_lowland, 0);
    // No dry ground at all: it still stands, on the first.
    let city = game.player_city_ids(1)[0];
    for tile in game.map.tiles.values_mut() {
        if tile.owner_city == Some(city) {
            tile.coastal_lowland = 1;
        }
    }
    assert!(game.rival_wonder_site(1, name).is_some());
    assert!(game.rival_finishes_wonder(1, TEMPLE).is_some());
}
