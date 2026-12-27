//! What rises in a Free City, against the installed library and 167 logged games in which
//! units of the Free Cities were seen.

use super::*;

const CENTER: Pos = (12, 8);

/// Bare land with a city of player 0's at [`CENTER`] and one of player 1's far off. The
/// owner knows Gunpowder and Castles, and has neither niter nor horses.
fn world() -> (Game, u32) {
    let mut game = Game::new_full(2, 26, 16, 914_358_101, 300, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    game.place_city(0, (4, 8), None);
    game.place_city(1, (20, 8), None);
    let city = game.place_city(0, CENTER, None);
    for tech in [
        "archery",
        "castles",
        "gunpowder",
        "horseback_riding",
        "machinery",
        "masonry",
    ] {
        game.players[0].techs.insert(Name::new(tech));
    }
    (game, city)
}

/// The kinds of the Free Cities' units, in order.
fn army(game: &Game, free: usize) -> Vec<&'static str> {
    let mut kinds: Vec<&str> = (game.units.values())
        .filter(|unit| unit.owner == free)
        .map(|unit| unit.kind.as_str())
        .collect();
    kinds.sort_unstable();
    kinds
}

fn turns(game: &mut Game, free: usize, count: u32) {
    for _ in 0..count {
        game.rebels_rise(free);
    }
}

#[cfg(any())]
fn two_melee_units_rise_beside_a_city_that_breaks_away() {
    let (mut game, city) = world();
    game.revolt_to_free_cities(city, FREE_CITY_DEFENDERS);
    let free = game.cities[&city].owner;
    assert_eq!(army(&game, free), ["musketman"; 2]);
    for unit in game.units.values().filter(|unit| unit.owner == free) {
        assert_eq!(game.wdist(CENTER, unit.pos), 1);
    }
    assert!(game.players[free].techs.is_empty(), "nothing is inherited");
}

#[cfg(any())]
fn one_more_rises_every_fifth_turn_up_to_six() {
    let (mut game, city) = world();
    game.revolt_to_free_cities(city, FREE_CITY_DEFENDERS);
    let free = game.cities[&city].owner;
    turns(&mut game, free, 4);
    assert_eq!(army(&game, free).len(), 2);
    turns(&mut game, free, 1);
    assert_eq!(army(&game, free).len(), 3);
    turns(&mut game, free, 15);
    let six = army(&game, free);
    assert_eq!(six.len(), 6);
    for kind in &six {
        assert!(["crossbowman", "horseman", "musketman"].contains(kind));
    }
    turns(&mut game, free, 20);
    assert_eq!(army(&game, free), six);
    // The clock ran on, so a fallen one is replaced at once.
    let fallen = *game.cities[&city]
        .rebels
        .as_ref()
        .unwrap()
        .units
        .first()
        .unwrap();
    game.remove_unit(fallen);
    turns(&mut game, free, 1);
    assert_eq!(army(&game, free).len(), 6);
}

#[cfg(any())]
fn a_ruin_calls_for_a_builder_when_no_enemy_is_near() {
    let (mut game, city) = world();
    let farm = game.map.tiles.get_mut(&(14, 8)).unwrap();
    farm.improvement = Some(crate::name!("farm"));
    farm.pillaged = true;
    game.revolt_to_free_cities(city, 0);
    let free = game.cities[&city].owner;
    let mut watched = game.clone();
    turns(&mut game, free, 5);
    assert_eq!(army(&game, free), ["builder"]);
    turns(&mut game, free, 5);
    assert_eq!(army(&game, free).len(), 2, "one Builder is enough");
    assert_ne!(army(&game, free), ["builder"; 2]);

    watched.spawn_unit("warrior", 1, (17, 8));
    turns(&mut watched, free, 5);
    assert_ne!(army(&watched, free), ["builder"]);
}

#[cfg(any())]
fn they_are_gone_when_the_city_joins_somebody() {
    let (mut game, city) = world();
    game.revolt_to_free_cities(city, FREE_CITY_DEFENDERS);
    let free = game.cities[&city].owner;
    turns(&mut game, free, 5);
    let trained = game.spawn_unit("slinger", free, (12, 12));
    let mut conquered = game.clone();
    game.transfer_city(city, 1, false);
    conquered.capture_city(city, 1);
    for mut game in [game, conquered] {
        assert_eq!(army(&game, free), ["slinger"]);
        assert_eq!(game.cities[&city].rebels, None);
        assert!(game.players[free].alive, "what it trained itself stays");
        game.remove_unit(trained);
        game.on_unit_lost(free);
        assert!(!game.players[free].alive);
    }
}

#[cfg(any())]
fn an_idle_free_city_repairs_and_then_builds_the_walls_its_owner_knew() {
    let (mut game, city) = world();
    let campus = crate::game::install_test_district(&mut game, city, "campus");
    game.map.tiles.get_mut(&campus).unwrap().pillaged = true;
    game.revolt_to_free_cities(city, 0);
    let free = game.cities[&city].owner;
    let building = |name: &str| Item::Building {
        building: Name::new(name),
    };

    game.rebels_rise(free);
    assert!(game.cities[&city].queue.is_empty(), "no Writing yet");
    game.players[free].techs.insert(Name::new("writing"));
    game.rebels_rise(free);
    let queue = &game.cities[&city].queue;
    assert!(matches!(queue[..], [Item::Repair { pos, .. }] if pos == campus));

    // The Free Cities must learn Masonry themselves.
    game.map.tiles.get_mut(&campus).unwrap().pillaged = false;
    game.cities.get_mut(&city).unwrap().queue.clear();
    game.rebels_rise(free);
    assert!(game.cities[&city].queue.is_empty());
    for tech in ["masonry", "castles", "siege_tactics"] {
        game.players[free].techs.insert(Name::new(tech));
    }
    for wall in ["walls", "medieval_walls"] {
        game.rebels_rise(free);
        assert_eq!(game.cities[&city].queue, [building(wall)]);
        let work = game.cities.get_mut(&city).unwrap().queue.remove(0);
        assert!(game.complete_item(free, city, &work));
    }
    // Its owner had not learned Siege Tactics.
    game.rebels_rise(free);
    assert!(game.cities[&city].queue.is_empty());
}

#[cfg(any())]
fn a_city_taken_from_the_free_cities_is_not_occupied() {
    let (mut game, city) = world();
    let mut stormed = game.clone();
    game.revolt_to_free_cities(city, 0);
    game.capture_city(city, 1);
    stormed.at_war.insert(pair(0, 1));
    stormed.capture_city(city, 1);
    // What a garrison brings: martial law, in a city taken from a civilization.
    let garrison = |game: &mut Game| {
        game.do_keep_city(1, city).unwrap();
        let before = game.city_loyalty_per_turn(&game.cities[&city]);
        game.spawn_unit("warrior", 1, CENTER);
        game.city_loyalty_per_turn(&game.cities[&city]) - before
    };
    assert_eq!(garrison(&mut game), 0.0);
    assert_eq!(garrison(&mut stormed), 8.0);
}
