//! Whom a disaster kills, whom it wounds and whom it passes over
//! (`Game::disaster_takes`), and what it takes from an Encampment.
use super::*;

const NOTHING: DisasterDamage = DisasterDamage {
    improvement_destroyed: 0.0,
    improvement_pillaged: 0.0,
    district_pillaged: 0.0,
    building_pillaged: 0.0,
    coastal_lowland_pillaged: 0.0,
    civilian_killed: 0.0,
    citizen_killed: 0.0,
    city_garrison: [0.0; 3],
    city_walls: [0.0; 3],
    land_units: [0.0; 3],
    naval_units: [0.0; 3],
};

/// Every row about units and defences that can fall, falls.
const EVERYTHING: DisasterDamage = DisasterDamage {
    civilian_killed: 1.0,
    city_garrison: [1.0, 30.0, 50.0],
    city_walls: [1.0, 30.0, 50.0],
    land_units: [1.0, 40.0, 60.0],
    naval_units: [1.0, 20.0, 30.0],
    ..NOTHING
};

/// A city of player 0 with an Encampment, and open ground that nobody holds.
fn coast_watch() -> (Game, u32, Pos, Pos) {
    let seed = crate::rng::fixture_seed("UNITHARM", 4_248);
    let mut game = Game::new_full(2, 30, 18, seed, 500, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .unwrap();
    let center = game.units[&settler].pos;
    let city = game.found_city_for(0, center, None);
    let camp = crate::game::install_test_district(&mut game, city, "encampment");
    let open = *game
        .map
        .tiles
        .iter()
        .find(|(pos, tile)| {
            !game.rules.is_water(tile)
                && tile.owner_city.is_none()
                && game.units_at(**pos).is_empty()
        })
        .unwrap()
        .0;
    (game, city, camp, open)
}

/// HP left to one unit of each kind after a strike on its tile, none if dead.
fn left(kinds: &[&'static str], strike: impl Fn(&mut Game, Pos)) -> Vec<(&'static str, i32)> {
    kinds
        .iter()
        .map(|&kind| {
            let (mut game, _, _, open) = coast_watch();
            let unit = game.spawn_unit(kind, 0, open);
            strike(&mut game, open);
            (kind, game.units.get(&unit).map_or(0, |unit| unit.hp))
        })
        .collect()
}

const RETREATING: [&str; 5] = [
    "great_general",
    "great_admiral",
    "archaeologist",
    "naturalist",
    "rock_band",
];
const CIVILIANS: [&str; 7] = [
    "settler",
    "builder",
    "trader",
    "missionary",
    "apostle",
    "inquisitor",
    "guru",
];
const WOUNDED: [&str; 5] = [
    "warrior",
    "battering_ram",
    "siege_tower",
    "medic",
    "military_engineer",
];

#[cfg(any())]
fn a_flood_kills_civilians_wounds_support_units_and_spares_those_that_retreat() {
    let flood = |game: &mut Game, pos: Pos| {
        game.strike_tile_by_rows(pos, EVERYTHING, &mut Rng::new(5));
    };
    assert!(left(&CIVILIANS, flood).iter().all(|&(_, hp)| hp == 0));
    assert!(left(&RETREATING, flood).iter().all(|&(_, hp)| hp == 100));
    for (kind, hp) in left(&WOUNDED, flood) {
        assert!((41..=60).contains(&hp), "{kind} {hp}");
    }
}

#[cfg(any())]
fn a_fire_goes_by_the_same_rule() {
    let fire = |game: &mut Game, pos: Pos| {
        game.map.tiles.get_mut(&pos).unwrap().feature = Some(crate::name!("forest"));
        game.ignite(pos, FireKind::Forest);
    };
    assert!(left(&CIVILIANS, fire).iter().all(|&(_, hp)| hp == 0));
    assert!(left(&RETREATING, fire).iter().all(|&(_, hp)| hp == 100));
    for (kind, hp) in left(&WOUNDED, fire) {
        assert!((0..=50).contains(&hp), "{kind} {hp}");
    }
}

#[cfg(any())]
fn the_top_of_a_range_never_comes_up() {
    let mut rng = Rng::new(9);
    let rolls: BTreeSet<i32> = (0..2_000)
        .map(|_| damage_roll(40.0, 60.0, &mut rng))
        .collect();
    assert_eq!(rolls, (40..60).collect());
    assert_eq!(damage_roll(20.0, 20.0, &mut rng), 20);
}

#[cfg(any())]
fn an_encampment_loses_garrison_and_walls_as_a_city_center_does() {
    let (mut game, city, camp, _) = coast_watch();
    let mut state = game.defending_district_state(city, camp).unwrap();
    (state.hp, state.wall_hp) = (100, 100);
    game.set_defending_district_state(city, state);
    let center = game.cities[&city].hp;

    game.strike_tile_by_rows(camp, EVERYTHING, &mut Rng::new(5));
    let state = game.defending_district_state(city, camp).unwrap();
    assert!((51..=70).contains(&state.hp), "{}", state.hp);
    assert!((51..=70).contains(&state.wall_hp), "{}", state.wall_hp);
    assert_eq!(
        game.cities[&city].hp, center,
        "the City Center is elsewhere"
    );

    game.strike_tile_by_rows(camp, EVERYTHING, &mut Rng::new(6));
    game.strike_tile_by_rows(camp, EVERYTHING, &mut Rng::new(7));
    game.strike_tile_by_rows(camp, EVERYTHING, &mut Rng::new(8));
    let state = game.defending_district_state(city, camp).unwrap();
    assert_eq!((state.hp, state.wall_hp), (0, 0));
}
