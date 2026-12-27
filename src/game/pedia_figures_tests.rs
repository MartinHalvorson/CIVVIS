//! The figures on the Civilopedia's pages of city-states, beliefs, projects and
//! resources, held to the functions that pay them.

use super::*;

/// Every line of the page `key` under `label`.
fn lines(rules: &Rules, key: &str, label: &str) -> Vec<String> {
    let pages = crate::pedia::entries(rules);
    let page = pages.iter().find(|page| page.key == key);
    let page = page.unwrap_or_else(|| panic!("no page {key}"));
    let facts = page.facts.iter().filter(|(known, _)| known == label);
    facts.map(|(_, words)| words.clone()).collect()
}

/// The first number in `words`.
fn figure(words: &str) -> f64 {
    let digits = words.split(|c: char| !c.is_ascii_digit() && c != '.');
    let mut numbers = digits.filter_map(|word| word.parse().ok());
    numbers
        .next()
        .unwrap_or_else(|| panic!("no figure: {words}"))
}

fn game_with_city() -> (Game, u32) {
    let mut game = Game::new_full(1, 24, 16, 774_255, 120, 0, false);
    let units = game.player_unit_ids(0);
    let settler = units.iter().find(|unit| game.units[unit].kind == "settler");
    let place = game.units[settler.unwrap()].pos;
    game.found_city_for(0, place, None);
    let city = game.player_city_ids(0)[0];
    (game, city)
}

/// What `count` Envoys pay the city, of whichever yield the kind pays.
fn paid(game: &Game, city: u32, kind: &str, count: i64) -> f64 {
    let gain = game.envoy_type_yields_for_count(&game.cities[&city], kind, count);
    gain.production + gain.gold + gain.science + gain.culture + gain.faith
}

/// Each step on a city-state's page is what the engine pays the Capital, the
/// two diplomatic buildings, and every building the page names.
#[cfg(any())]
fn a_city_states_page_has_the_envoy_yields_of_the_engine() {
    let rules = Rules::shipped();
    for (seat, kind) in [
        ("Geneva", "scientific"),
        ("Kumasi", "cultural"),
        ("Jerusalem", "religious"),
        ("Kabul", "militaristic"),
        ("Hong Kong", "industrial"),
        ("Venice", "trade"),
    ] {
        let queued = match kind {
            "militaristic" => Item::Unit {
                unit: crate::name!("warrior"),
            },
            _ => Item::Building {
                building: crate::name!("monument"),
            },
        };
        let mut below = 0;
        for (count, label, hub) in [
            (1, "1 Envoy", None),
            (3, "3 Envoys", Some("consulate")),
            (6, "6 Envoys", Some("chancery")),
        ] {
            let said = lines(&rules, &format!("city_states/{seat}"), label).concat();
            let step = figure(&said);
            let (_, places) = said.split_once("from each ").unwrap();
            let places = places.split(", and in the city").next().unwrap();
            let mut named: Vec<String> = places
                .split(" or ")
                .map(|name| match name {
                    "Power Plant" => "coal_power_plant".to_string(),
                    "worship building, such as a Cathedral" => "cathedral".to_string(),
                    _ => name.to_lowercase().replace(' ', "_"),
                })
                .collect();
            named.extend(hub.map(str::to_string));
            for building in named {
                let (mut game, city) = game_with_city();
                game.cities.get_mut(&city).unwrap().queue = vec![queued.clone()];
                let bare = paid(&game, city, kind, count);
                assert_eq!(
                    bare,
                    figure(&lines(&rules, &format!("city_states/{seat}"), "1 Envoy").concat())
                );
                let district = game.rules.buildings[building.as_str()].district.unwrap();
                if district != "city_center" {
                    install_test_district(&mut game, city, district.as_str());
                }
                let place = game.cities.get_mut(&city).unwrap();
                place.buildings.push(Name::new(&building));
                assert_eq!(
                    paid(&game, city, kind, count) - bare,
                    step,
                    "{seat}: {building}"
                );
                assert_eq!(
                    paid(&game, city, kind, below),
                    if below == 0 { 0.0 } else { bare },
                    "{seat}: {building}"
                );
            }
            below = count;
        }
    }
}

#[cfg(any())]
fn prices_and_distances_on_the_pages_are_the_engines() {
    let rules = Rules::shipped();
    for id in rules.beliefs.pantheon.keys() {
        let cost = lines(&rules, &format!("beliefs/{id}"), "Cost").concat();
        assert_eq!(figure(&cost), PANTHEON_FAITH_STANDARD, "{id}");
    }
    let voyage = lines(&rules, "projects/exoplanet_expedition", "Effect");
    assert_eq!(figure(&voyage[1]), EXOPLANET_DESTINATION);
    let laser = lines(&rules, "projects/terrestrial_laser_station", "Effect");
    assert_eq!(figure(&laser[1]), power::TERRESTRIAL_LASER_POWER);
    let walls = lines(&rules, "projects/repair_outer_defenses", "Cost").concat();
    let a_point_mends = rules.parameters.combat_heal_city_outer_defenses;
    let mended = format!("every {a_point_mends} points");
    assert!(walls.contains(&mended), "{walls}");
}

/// A district project's page: its price and its points, first and last.
#[cfg(any())]
fn a_district_projects_page_has_its_price_and_its_points() {
    let (mut game, _) = game_with_city();
    let rules = Rules::shipped();
    let projects = rules.projects.iter();
    let paying: Vec<_> = projects
        .filter(|(_, spec)| !spec.completion_gpp.is_empty())
        .collect();
    assert_eq!(paying.len(), 8);
    for done in [false, true] {
        if done {
            game.players[0].techs = rules.techs.keys().copied().collect();
            game.players[0].civics = rules.civics.keys().copied().collect();
        }
        for (id, _) in &paying {
            let page = format!("projects/{id}");
            let cost = lines(&rules, &page, "Cost").concat();
            let effects = lines(&rules, &page, "Effect");
            let points = effects
                .iter()
                .find(|line| line.contains(" points when "))
                .unwrap();
            let read = |words: &str| {
                let (first, last) = words.split_once(", rising to ").unwrap();
                figure(if done { last } else { first })
            };
            let project = Item::Project { project: **id };
            assert_eq!(game.item_cost_for(0, &project), read(&cost), "{id}");
            for award in game.project_completion_gpp_awards(0, id.as_str()).values() {
                assert_eq!(*award, read(points), "{id}");
            }
        }
    }
}

/// A strategic resource's page has what one improved source adds each turn.
#[cfg(any())]
fn a_strategic_resources_page_has_its_income() {
    let rules = Rules::shipped();
    let resources = rules.resources.iter();
    let strategic: Vec<_> = resources
        .filter(|(_, spec)| spec.class == "strategic")
        .collect();
    assert_eq!(strategic.len(), 7);
    for (id, spec) in strategic {
        let (mut game, city) = game_with_city();
        let center = game.cities[&city].pos;
        for place in game.cities[&city].owned_tiles.clone() {
            game.map.tiles.get_mut(&place).unwrap().resource = None;
        }
        game.players[0].techs = rules.techs.keys().copied().collect();
        assert_eq!(game.strategic_resource_rate(0, id.as_str()), 0.0, "{id}");
        let owned = game.cities[&city].owned_tiles.clone();
        let place = *owned.iter().find(|place| **place != center).unwrap();
        let tile = game.map.tiles.get_mut(&place).unwrap();
        tile.resource = Some(*id);
        tile.improvement = Some(Name::new(&spec.improvement));
        let said = lines(&rules, &format!("resources/{id}"), "Effect").concat();
        assert_eq!(
            game.strategic_resource_rate(0, id.as_str()),
            figure(&said),
            "{id}"
        );
    }
}

/// "To districts beside it" on the page of every terrain and feature is what
/// two such tiles earn the district between them.
#[cfg(any())]
fn a_tiles_page_has_what_it_earns_the_districts_beside_it() {
    let rules = Rules::shipped();
    let (mut game, city) = game_with_city();
    game.players[0].techs = rules.techs.keys().copied().collect();
    let center = game.cities[&city].pos;
    // Bare land all round, well away from the city.
    let places = game.map.tiles.keys().copied();
    let site = places
        .filter(|place| {
            game.wdist(*place, center) > 5 && game.map.neighbors(*place).into_iter().count() == 6
        })
        .min()
        .unwrap();
    let ring: Vec<Pos> = game.map.neighbors(site).into_iter().collect();
    for place in ring.iter().chain([&site]) {
        let tile = game.map.tiles.get_mut(place).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    let mut checked = 0;
    let grounds = rules.terrains.keys().map(|id| ("terrains", *id));
    let covers = rules.features.keys().map(|id| ("features", *id));
    for (category, id) in grounds.chain(covers) {
        let page = format!("{category}/{id}");
        if id == "impact_zone" {
            continue;
        }
        let said = lines(&rules, &page, "To districts beside it").concat();
        let mut with = game.clone();
        for place in &ring[..2] {
            let tile = with.map.tiles.get_mut(place).unwrap();
            match category {
                "terrains" => tile.terrain = id,
                _ => tile.feature = Some(id),
            }
        }
        for district in [
            "campus",
            "holy_site",
            "commercial_hub",
            "theater_square",
            "harbor",
        ] {
            let paid = with
                .district_adjacency(Name::new(district), site, None)
                .total()
                - game
                    .district_adjacency(Name::new(district), site, None)
                    .total();
            let name = crate::pedia::title(district);
            let line = said.split("; ").find(|line| line.starts_with(&name));
            let two = line.map_or(0.0, |line| {
                let each = if line.ends_with("for every 2") {
                    1.0
                } else {
                    2.0
                };
                figure(line) * each
            });
            assert_eq!(paid, two, "{page} beside a {district}: {said}");
            checked += usize::from(line.is_some());
        }
    }
    assert!(checked > 40, "{checked}");
}
