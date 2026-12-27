//! What a disaster takes from the city whose land it strikes.
use super::*;

/// A city of player 0 with five citizens, on dry flat land.
fn city() -> (Game, u32) {
    let seed = crate::rng::fixture_seed("CITIZENLOSS", 4_247);
    let mut game = Game::new_full(2, 30, 18, seed, 500, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    for position in game.cities[&city].owned_tiles.clone() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    game.cities.get_mut(&city).unwrap().pop = 5;
    (game, city)
}

/// The city's land beside its center: ground a citizen works, and ground
/// nobody does.
fn fields(game: &Game, city: u32) -> (Vec<Pos>, Vec<Pos>) {
    let center = game.cities[&city].pos;
    game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != center)
        .partition(|position| game.citizen_at_work(*position).is_some())
}

const DEADLY: DisasterDamage = DisasterDamage {
    improvement_destroyed: 0.0,
    improvement_pillaged: 0.0,
    district_pillaged: 0.0,
    building_pillaged: 0.0,
    coastal_lowland_pillaged: 0.0,
    civilian_killed: 0.0,
    citizen_killed: 1.0,
    city_garrison: [1.0, 30.0, 50.0],
    city_walls: [1.0, 30.0, 50.0],
    land_units: [0.0; 3],
    naval_units: [0.0; 3],
};

#[cfg(any())]
fn a_struck_tile_costs_the_citizen_who_works_it() {
    let (mut game, city) = city();
    let (worked, idle) = fields(&game, city);
    assert_eq!(worked.len(), 5, "every citizen has ground to work");
    let mut rng = Rng::new(3);
    if let Some(idle) = idle.first() {
        game.strike_tile_by_rows(*idle, DEADLY, &mut rng);
        assert_eq!(game.cities[&city].pop, 5, "nobody worked that ground");
    }
    game.strike_tile_by_rows(worked[0], DEADLY, &mut rng);
    let held = &game.cities[&city];
    assert_eq!(held.pop, 4, "one tile, one citizen");
    assert_eq!(held.hp, 200, "the City Center was not struck");
    assert_eq!(game.chronicle.disasters.losses[&0].citizens, 1);
}

/// `CITY_GARRISON` and `CITY_WALLS`. Logged floods took 30 to 70 HP from the
/// City Centers they reached, and the two amounts differed.
#[cfg(any())]
fn a_struck_city_center_loses_a_citizen_health_and_walls() {
    let mut apart = false;
    for seed in 0..12 {
        let (mut game, city) = city();
        game.cities.get_mut(&city).unwrap().wall_hp = 100;
        let center = game.cities[&city].pos;
        game.strike_tile_by_rows(center, DEADLY, &mut Rng::new(seed));
        let held = &game.cities[&city];
        assert_eq!(held.pop, 4);
        assert!((150..=170).contains(&held.hp), "{} HP left", held.hp);
        assert!((50..=70).contains(&held.wall_hp), "{} walls", held.wall_hp);
        apart |= 200 - held.hp != 100 - held.wall_hp;
    }
    assert!(apart, "the garrison and the walls are rolled apart");

    let (mut game, city) = city();
    game.cities.get_mut(&city).unwrap().hp = 20;
    game.cities.get_mut(&city).unwrap().pop = 1;
    let center = game.cities[&city].pos;
    game.strike_tile_by_rows(center, DEADLY, &mut Rng::new(1));
    let held = &game.cities[&city];
    assert_eq!((held.hp, held.wall_hp, held.pop), (0, 0, 1));
}

/// `RANDOM_EVENT_FOREST_FIRE`, `POPULATION_LOSS` 101, turn 0 alone.
#[cfg(any())]
fn a_worked_forest_that_catches_costs_its_citizen_once() {
    let (mut game, city) = city();
    let field = fields(&game, city).0[0];
    game.map.tiles.get_mut(&field).unwrap().feature = Some(crate::name!("forest"));
    assert_eq!(game.citizen_at_work(field), Some(city));
    game.ignite(field, FireKind::Forest);
    assert_eq!(game.cities[&city].pop, 4);
    game.turn += 1;
    game.advance_fires();
    assert!(game.cities[&city].pop >= 3, "only the turn it catches");
    let burning = game
        .fires
        .iter()
        .filter(|fire| game.cities[&city].owned_tiles.contains(&fire.pos))
        .count();
    assert_eq!(burning, 1, "bare ground beside it does not catch");
    assert_eq!(game.cities[&city].pop, 4);
}

/// The rows the ruleset carries for a flood, mildest first.
#[cfg(any())]
fn a_moderate_flood_takes_nobody() {
    let (game, _) = city();
    let flood = &game.rules.disasters["river_flood"];
    assert_eq!(
        [1, 2, 3].map(|severity| flood.damage(severity).citizen_killed),
        [0.0, 0.15, 0.25]
    );
    assert_eq!(
        [1, 2, 3].map(|severity| flood.damage(severity).city_garrison),
        [[0.0; 3], [1.0, 30.0, 50.0], [1.0, 50.0, 70.0]]
    );
}
