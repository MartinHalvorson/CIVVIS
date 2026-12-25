//! A building that goes up takes out of the queue the ones it rules out.
use super::*;

fn city_with(district: &str, buildings: &[&str]) -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 95_018, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    install_test_district(&mut game, city, district);
    let techs: Vec<Name> = game.rules.techs.keys().copied().collect();
    let civics: Vec<Name> = game.rules.civics.keys().copied().collect();
    game.players[0].techs.extend(techs);
    game.players[0].civics.extend(civics);
    game.players[0].gold = 100_000.0;
    for building in buildings {
        let city = game.cities.get_mut(&city).unwrap();
        city.buildings.push(Name::new(building));
    }
    (game, city)
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

#[cfg(any())]
fn a_bought_building_ends_work_on_the_one_it_rules_out() {
    for (district, standing, queued, bought) in [
        ("encampment", &[][..], "barracks", "stable"),
        ("encampment", &[], "stable", "barracks"),
        (
            "theater_square",
            &["amphitheater"],
            "archaeological_museum",
            "art_museum",
        ),
    ] {
        let (mut game, id) = city_with(district, standing);
        let city = game.cities.get_mut(&id).unwrap();
        city.queue = vec![building(queued), building("monument")];
        city.production = 40.0;
        city.production_progress
            .insert(Game::item_progress_key(&building("monument")), 7.0);
        game.do_buy_building(0, id, bought, "gold").unwrap();
        let city = &game.cities[&id];
        assert!(city.buildings.contains(&Name::new(bought)));
        assert_eq!(city.queue, [building("monument")], "{queued} is off");
        assert_eq!(city.production, 7.0, "the Monument keeps its own work");
    }
}

#[cfg(any())]
fn a_bought_building_leaves_other_work_alone() {
    let (mut game, id) = city_with("encampment", &["barracks"]);
    let city = game.cities.get_mut(&id).unwrap();
    city.queue = vec![building("monument"), building("granary")];
    city.production = 40.0;
    game.do_buy_building(0, id, "armory", "gold").unwrap();
    let city = &game.cities[&id];
    assert_eq!(city.queue, [building("monument"), building("granary")]);
    assert_eq!(city.production, 40.0);
}
