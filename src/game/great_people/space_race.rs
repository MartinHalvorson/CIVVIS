//! Space Race production earned by retiring Great People.
use super::*;

fn offer(id: &str) -> (Game, u32) {
    let mut game = Game::new_full(1, 24, 16, 95_018, 250, 0, false);
    game.game_speed = GameSpeed::Online;
    game.players[0].civ = "Rome".into();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    let kind = game.rules.great_people[id].kind.clone();
    while let Some((current, _)) = game.current_great_person(&kind) {
        if current == id {
            break;
        }
        let earlier = current.to_owned();
        game.retired_great_people.insert(earlier);
    }
    assert_eq!(game.current_great_person(&kind).unwrap().0, id);
    let cost = game.gp_cost(0, &kind);
    game.players[0].gpp.insert(kind, cost);
    (game, city)
}

fn multiplier(game: &Game, city: u32, project: &str) -> f64 {
    game.item_prod_mult(
        0,
        city,
        Some(&Item::Project {
            project: Name::new(project),
        }),
    )
}

fn check_rate(before: &Game, after: &Game, city: u32, gain: f64) {
    for project in [
        "launch_earth_satellite",
        "launch_moon_landing",
        "launch_mars_colony",
        "exoplanet_expedition",
        "lagrange_laser_station",
        "terrestrial_laser_station",
    ] {
        let diff = multiplier(after, city, project) - multiplier(before, city, project);
        assert!((diff - gain).abs() < 1e-9, "{project} changed by {diff}");
    }
    for project in ["train_astronauts", "campus_research_grants"] {
        assert_eq!(
            multiplier(before, city, project),
            multiplier(after, city, project)
        );
    }
}

#[cfg(any())]
fn kwolek_and_von_braun_need_a_spaceport_but_no_running_project() {
    for (id, kind) in [
        ("stephanie_kwolek", "scientist"),
        ("wernher_von_braun", "engineer"),
    ] {
        let (mut game, city) = offer(id);
        let points = game.players[0].gpp[kind];
        game.players[0].gold = 5000.0;
        assert!(!game.can_activate_current_great_person(0, kind));
        assert!(game.claim_great_person(0, kind, None).is_err());
        assert_eq!(game.players[0].gpp[kind], points);
        assert_eq!(game.current_great_person(kind).unwrap().0, id);
        let port = install_test_district(&mut game, city, "spaceport");
        game.map.tiles.get_mut(&port).unwrap().pillaged = true;
        assert!(!game.can_activate_current_great_person(0, kind));
        game.map.tiles.get_mut(&port).unwrap().pillaged = false;
        assert!(game.can_activate_current_great_person(0, kind));
        assert!(game.cities[&city].queue.is_empty());
        let original = game.clone();
        game.claim_great_person(0, kind, None).unwrap();
        check_rate(&original, &game, city, 1.0);
        assert!(game.retired_great_people.contains(id));
        assert_eq!(game.players[0].gpp[kind], 0.0);
        let saved = serde_json::to_vec(&game).unwrap();
        let loaded: Game = serde_json::from_slice(&saved).unwrap();
        check_rate(&original, &loaded, city, 1.0);
    }
}

#[cfg(any())]
fn goddard_earns_rocketry_once_and_production_for_each_charge() {
    let (mut game, city) = offer("robert_goddard");
    assert!(!game.can_activate_current_great_person(0, "engineer"));
    install_test_district(&mut game, city, "industrial_zone");
    let mut once = game.clone();
    once.claim_great_person(0, "engineer", None).unwrap();
    assert!(once.players[0]
        .boosted_techs
        .contains(&crate::name!("rocketry")));
    assert_eq!(
        once.players[0].research_progress,
        game.players[0].research_progress
    );
    check_rate(&game, &once, city, 0.20);

    let center = game.cities[&city].pos;
    game.cities
        .get_mut(&city)
        .unwrap()
        .wonders
        .insert(crate::name!("mausoleum_at_halicarnassus"), center);
    game.players[0].research = Some("rocketry".into());
    game.players[0].research_progress = 7.0;
    let expected = 7.0 + game.node_boost_credit(0, crate::name!("rocketry"), true);
    let prior = game.clone();
    game.claim_great_person(0, "engineer", None).unwrap();
    check_rate(&prior, &game, city, 0.40);
    assert_eq!(game.players[0].research_progress, expected);
    let mut known = prior.clone();
    known.players[0].research = None;
    known.players[0].techs.insert(crate::name!("rocketry"));
    known.claim_great_person(0, "engineer", None).unwrap();
    assert!(!known.players[0]
        .boosted_techs
        .contains(&crate::name!("rocketry")));
    check_rate(&prior, &known, city, 0.40);
}

#[cfg(any())]
fn native_recruitment_leaves_space_production_to_the_host() {
    let (mut game, city) = offer("wernher_von_braun");
    game.players[0].live_great_person_offers = Some(["engineer".to_owned()].into_iter().collect());
    game.players[0]
        .live_great_person_offer_individuals
        .insert("engineer".into(), "wernher_von_braun".into());
    let prior = game.clone();
    game.claim_great_person(0, "engineer", None).unwrap();
    check_rate(&prior, &game, city, 0.0);
    assert!(game.players[0].great_people.is_empty());
}
