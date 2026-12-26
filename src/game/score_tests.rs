//! Gathering Storm score formula, per the Civilopedia Score/Time rules:
//! 3/civic, 5/city, 2/district that takes a population slot (4 unique),
//! 1/building with wonders among them, 1/Citizen,
//! 5/Great Person, 10 founding a religion + 2 per foreign follower city,
//! 2/technology, 15/wonder, plus Era Score.
use super::{Action, Game};

fn one_city_game() -> (Game, u32) {
    let mut game = Game::new_full(2, 30, 18, 909, 200, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    let city = game.player_city_ids(0)[0];
    (game, city)
}

#[cfg(any())]
fn score_uses_the_gathering_storm_category_values() {
    let (mut game, city) = one_city_game();
    game.players[0].techs.clear();
    game.players[0].civics.clear();
    game.players[0].great_people.clear();
    game.players[0].religion = None;
    game.players[0].era_score = 0;
    let c = game.cities.get_mut(&city).unwrap();
    c.pop = 4;
    c.buildings = vec![crate::name!("palace"), crate::name!("monument")];
    c.districts.clear();
    c.wonders.clear();
    // 5 city + 4 Citizens + 2 buildings = 11
    let base = game.score(0);
    assert_eq!(base, 11);

    game.players[0].techs.insert(crate::name!("mining"));
    assert_eq!(game.score(0) - base, 2, "2 points per technology");
    game.players[0].civics.insert(crate::name!("code_of_laws"));
    assert_eq!(game.score(0) - base, 5, "3 points per civic");
    game.players[0].great_people.push("hypatia".to_string());
    assert_eq!(game.score(0) - base, 10, "5 points per Great Person");
    game.players[0].era_score = 7;
    assert_eq!(game.score(0) - base, 17, "Era Score adds its points");
}

#[cfg(any())]
fn a_wonder_scores_fifteen_and_counts_as_a_building_too() {
    let (mut game, city) = one_city_game();
    let before = game.score(0);
    let pos = game.cities[&city].pos;
    let city = game.cities.get_mut(&city).unwrap();
    city.wonders.insert(crate::name!("pyramids"), pos);
    assert_eq!(game.score(0) - before, 16);
}

#[cfg(any())]
fn a_district_scores_by_the_population_slot_it_takes() {
    let (mut game, city) = one_city_game();
    game.cities.get_mut(&city).unwrap().districts.clear();
    let before = game.score(0);
    let pos = game.cities[&city].pos;
    for (district, points) in [
        ("campus", 2),
        ("aerodrome", 2),
        ("government_plaza", 2),
        ("aqueduct", 0),
        ("dam", 0),
        ("canal", 0),
        ("spaceport", 0),
        ("neighborhood", 0),
        // Unique ones: 2 more where the district they replace takes a slot.
        ("royal_navy_dockyard", 4),
        ("street_carnival", 4),
        ("thanh", 2),
        ("bath", 0),
    ] {
        let mut game = game.clone();
        let city = game.cities.get_mut(&city).unwrap();
        city.districts.insert(crate::name::Name::new(district), pos);
        assert_eq!(game.score(0) - before, points, "{district}");
    }
}

#[cfg(any())]
fn religion_scores_the_founding_bonus_and_foreign_followers() {
    let (mut game, _city) = one_city_game();
    let before = game.score(0);
    game.players[0].religion = Some("Home Faith".to_string());
    game.players[0].religion_beliefs = vec!["feed_the_world".into(), "tithe".into()];
    assert_eq!(game.score(0) - before, 10, "5 for each of two beliefs");

    let rival = game.player_city_ids(1)[0];
    game.cities
        .get_mut(&rival)
        .unwrap()
        .pressure
        .insert("Home Faith".to_string(), 500.0);
    assert_eq!(
        game.score(0) - before,
        12,
        "2 points per foreign city following our religion"
    );
}

/// Units score nothing in Civ 6 — the previous formula gave 1 point each,
/// which paid an AI for hoarding obsolete units at the turn limit.
#[cfg(any())]
fn units_do_not_score() {
    let (mut game, city) = one_city_game();
    let before = game.score(0);
    let pos = game.cities[&city].pos;
    for _ in 0..5 {
        game.spawn_test_unit("warrior", 0, pos);
    }
    assert_eq!(game.score(0), before);
}
