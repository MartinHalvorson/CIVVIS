//! Which religion a rule means by a player's, and what every Envoy that arrives
//! at a city-state brings: `docs/FIDELITY.md`, "Which religion is a player's" and
//! "Every Envoy takes the same way".

use super::city_state_unique_tests::{
    add_city_state, assert_close, convert_whole, game_with_capitals, make_suzerain, two_cities_near,
};
use super::outright_conversion::TWICE_OVER;
use super::*;

const OURS: &str = "Ours";
const THEIRS: &str = "Theirs";

/// Seat 0 with three cities, two of them of `faith`, and seat 1's Capital.
fn empire_of(faith: &str, seed: u64) -> (Game, Vec<u32>, u32) {
    let (mut game, cities) = game_with_capitals(2, seed);
    game.players[0].civ = "Greece".to_string();
    let home = game.cities[&cities[0]].pos;
    let mut mine = vec![cities[0]];
    mine.extend(two_cities_near(&mut game, 0, home));
    game.cities.get_mut(&cities[0]).unwrap().pressure.clear();
    for &city in &mine[1..] {
        convert_whole(&mut game, city, faith, 5);
    }
    assert_eq!(game.majority_religion_of(0), Some(faith));
    (game, mine, cities[1])
}

fn held(game: &Game, city: u32, religion: &str) -> f64 {
    let pressure = &game.cities[&city].pressure;
    pressure.get(religion).copied().unwrap_or(0.0)
}

#[cfg(any())]
fn a_religious_unit_has_the_citys_faith_then_yours_then_most_of_the_empires() {
    let (mut game, mine, _) = empire_of(THEIRS, 89_201);
    let faith_of = |game: &Game, kind: &str, city: u32| {
        let mut game = game.clone();
        let unit = game.spawn_unit(kind, 0, game.cities[&city].pos);
        game.units[&unit].religion.clone()
    };
    for kind in ["missionary", "warrior_monk"] {
        assert_eq!(faith_of(&game, kind, mine[0]).as_deref(), Some(THEIRS));
    }
    game.players[0].religion = Some(OURS.to_string());
    for kind in ["missionary", "warrior_monk"] {
        assert_eq!(faith_of(&game, kind, mine[0]).as_deref(), Some(OURS));
        assert_eq!(faith_of(&game, kind, mine[1]).as_deref(), Some(THEIRS));
    }
}

#[cfg(any())]
fn kotoku_in_stands_without_a_religion_and_brings_no_monks() {
    let (mut game, cities) = game_with_capitals(1, 89_202);
    let city = cities[0];
    let holy_site = install_test_district(&mut game, city, "holy_site");
    let home = game.cities.get_mut(&city).unwrap();
    home.buildings.push(crate::name!("shrine"));
    home.buildings.push(crate::name!("temple"));
    home.pressure.clear();
    game.players[0].civics.insert(crate::name!("divine_right"));
    let wonder = crate::name!("kotoku_in");
    let center = game.cities[&city].pos;
    let pos = game
        .nbrs(holy_site)
        .into_iter()
        .find(|pos| *pos != center && game.map.tiles[pos].owner_city == Some(city))
        .unwrap();
    let plot = game.map.tiles.get_mut(&pos).unwrap();
    plot.terrain = crate::name!("grassland");
    plot.hills = false;
    plot.feature = None;
    plot.resource = None;
    plot.improvement = None;
    assert!(game.clone().wonder_sites(city, "kotoku_in").contains(&pos));
    let monks = |game: &Game| {
        let mut game = game.clone();
        assert!(game.complete_item(0, city, &Item::Wonder { wonder, pos }));
        game.player_unit_ids(0)
            .into_iter()
            .filter(|unit| game.units[unit].kind == "warrior_monk")
            .count()
    };
    assert_eq!(monks(&game), 0);
    convert_whole(&mut game, city, THEIRS, 3);
    assert_eq!(monks(&game), 4);
}

#[cfg(any())]
fn a_city_that_falls_beside_a_conquistador_takes_the_captors_faith() {
    let (mut game, mine, target) = empire_of(OURS, 89_203);
    // The city that falls counts among the cities already.
    convert_whole(&mut game, mine[0], OURS, 3);
    // The faith of most of the empire, not the one it founded.
    game.players[0].religion = Some(THEIRS.to_string());
    convert_whole(&mut game, target, THEIRS, 4);
    let beside = game
        .nbrs(game.cities[&target].pos)
        .into_iter()
        .find(|&pos| {
            game.unit_ids_at(pos).is_empty() && !game.rules.is_water(&game.map.tiles[&pos])
        })
        .unwrap();
    let taken_with = |kind: &str| {
        let mut game = game.clone();
        game.spawn_unit(kind, 0, beside);
        game.at_war.insert(pair(0, 1));
        game.capture_city(target, 0);
        let faith = game
            .city_religion(&game.cities[&target])
            .map(str::to_string);
        (faith, held(&game, target, OURS))
    };
    assert_eq!(taken_with("musketman"), (Some(THEIRS.to_string()), 0.0));
    let (faith, pressure) = taken_with("conquistador");
    assert_eq!(faith.as_deref(), Some(OURS));
    assert!(pressure > held(&game, target, THEIRS));
}

#[cfg(any())]
fn religious_colonization_is_for_everybody_most_of_whose_cities_follow_it() {
    let (mut game, _, _) = empire_of(THEIRS, 89_204);
    game.players[1].religion = Some(THEIRS.to_string());
    let site = game
        .map
        .tiles
        .iter()
        .find(|(&pos, tile)| {
            tile.owner_city.is_none()
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, pos) >= 4)
        })
        .map(|(&pos, _)| pos)
        .unwrap();
    let founded = |game: &Game| {
        let mut game = game.clone();
        let city = game.found_city_for(0, site, None);
        let faith = game.city_religion(&game.cities[&city]).map(str::to_string);
        (faith, held(&game, city, THEIRS))
    };
    assert_eq!(founded(&game), (None, 0.0));
    game.players[1].religion_beliefs = vec!["religious_colonization".into()];
    let (faith, pressure) = founded(&game);
    assert_eq!(faith.as_deref(), Some(THEIRS));
    // Twice the 50 of its first Citizen, that Citizen's own share and 1.
    assert_close(pressure, f64::from(TWICE_OVER) * (50.0 + 50.0 + 1.0));
}

#[cfg(any())]
fn byzantium_spreads_the_faith_of_most_of_the_empire_until_it_founds_one() {
    let (mut game, _, target) = empire_of(THEIRS, 89_205);
    game.players[0].civ = "Byzantium".to_string();
    let center = game.cities[&target].pos;
    let beside = game.nbrs(center)[0];
    let victim = game.spawn_unit("warrior", 1, beside);
    let killed = |game: &Game| {
        let mut game = game.clone();
        let fallen = game.units[&victim].clone();
        let before = [held(&game, target, OURS), held(&game, target, THEIRS)];
        game.record_kill(0, None, &fallen);
        [
            held(&game, target, OURS) - before[0],
            held(&game, target, THEIRS) - before[1],
        ]
    };
    let [ours, theirs] = killed(&game);
    assert!(ours == 0.0 && theirs > 0.0);
    game.players[0].religion = Some(OURS.to_string());
    let [ours, theirs] = killed(&game);
    assert!(ours > 0.0 && theirs == 0.0);
}

/// A city-state with a city, met by both seats without the gift for being first.
fn met_city_state(seed: u64) -> (Game, usize, u32) {
    let (mut game, _) = game_with_capitals(2, seed);
    let minor = add_city_state(&mut game, "Geneva");
    let site = game
        .map
        .tiles
        .iter()
        .find(|(&pos, tile)| {
            game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && game
                    .cities
                    .values()
                    .all(|city| game.wdist(city.pos, pos) >= 4)
        })
        .map(|(&pos, _)| pos)
        .unwrap();
    let city = game.found_city_for(minor, site, None);
    for player in 0..2 {
        game.players[player].met.insert(minor);
        game.players[player].envoys.clear();
    }
    (game, minor, city)
}

#[cfg(any())]
fn the_diplomatic_league_doubles_the_first_envoy_whatever_brings_it() {
    let (mut game, minor, _) = met_city_state(89_206);
    game.players[0]
        .policies
        .insert(crate::name!("diplomatic_league"));
    // A quest's, or one sent by hand: the first counts for two, the next for one.
    game.envoy_arrives(0, minor);
    assert_eq!(game.raw_envoys_at(0, minor), 2);
    game.envoy_arrives(0, minor);
    assert_eq!(game.raw_envoys_at(0, minor), 3);

    // The one for meeting a city-state first.
    let (mut game, minor, _) = met_city_state(89_207);
    for player in 0..2 {
        game.players[player].met.remove(&minor);
    }
    game.players[1]
        .policies
        .insert(crate::name!("diplomatic_league"));
    game.record_contact(1, minor);
    assert_eq!(game.raw_envoys_at(1, minor), 2);
    game.record_contact(0, minor);
    assert_eq!(game.raw_envoys_at(0, minor), 0);
}

#[cfg(any())]
fn papal_primacy_presses_with_every_envoy_and_once_when_they_are_lost() {
    let (mut game, minor, city) = met_city_state(89_208);
    game.players[0].religion = Some(OURS.to_string());
    game.players[0].religion_beliefs = vec!["papal_primacy".into()];
    game.players[0]
        .policies
        .insert(crate::name!("diplomatic_league"));
    game.envoy_arrives(0, minor);
    assert_close(held(&game, city, OURS), 400.0);
    game.envoy_arrives(0, minor);
    assert_close(held(&game, city, OURS), 600.0);
    make_suzerain(&mut game, 0, minor);
    game.set_envoys(0, minor, 0);
    assert_close(held(&game, city, OURS), 800.0);
    game.set_envoys(0, minor, 0);
    assert_close(held(&game, city, OURS), 800.0);
    // Somebody without the belief puts nothing there.
    game.envoy_arrives(1, minor);
    assert_close(held(&game, city, OURS), 800.0);
}
