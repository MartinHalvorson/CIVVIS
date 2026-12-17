use super::*;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// Two Theater cities of seven citizens with empty queues at Online turn 100,
/// every unit removed, the technologies and civics of the claim's districts
/// and of the Holy Site known, an Amphitheater in the first city (which opens
/// `culture-faith-site-per-theater-3`'s Faith sources). Returns the board, a
/// plan that names no threat, and a city that can place a Campus and a Holy
/// Site.
fn open_city() -> (Game, StrategicPlan, u32) {
    let mut g = Game::new_full(
        1,
        64,
        40,
        crate::rng::fixture_seed("CULTURESLOTS", 1),
        250,
        0,
        false,
    );
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    while g.player_city_ids(0).len() < 2 {
        let pos = g
            .map
            .tiles
            .values()
            .filter(|tile| {
                g.rules.is_passable(tile)
                    && !g.rules.is_water(tile)
                    && tile.owner_city.is_none()
                    && tile.district.is_none()
                    && tile.wonder.is_none()
                    && g.cities
                        .values()
                        .all(|city| g.wdist(city.pos, tile.pos) >= 5)
            })
            .map(|tile| tile.pos)
            .min()
            .expect("room for the fixture cities");
        g.found_city_for(0, pos, None);
    }
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    g.game_speed = GameSpeed::Online;
    g.turn = 100;
    for tech in [
        "astrology",
        "writing",
        "currency",
        "celestial_navigation",
        "mining",
        "bronze_working",
        "pottery",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    for civic in ["drama_poetry", "mysticism"] {
        g.players[0].civics.insert(Name::new(civic));
    }
    let cities = g.player_city_ids(0);
    for &cid in &cities {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 7;
        city.queue.clear();
        crate::game::install_test_district(&mut g, cid, "theater_square");
        Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
            cid,
            Yields {
                production: 20.0,
                ..Default::default()
            },
        );
    }
    g.cities
        .get_mut(&cities[0])
        .unwrap()
        .buildings
        .push(crate::name!("amphitheater"));
    let budget = g.standard_duration(CULTURE_SLOT_MAX_STANDARD) as f64;
    let city = cities
        .iter()
        .copied()
        .find(|cid| {
            BasicAi::first_district_item_with_budget(&g, 0, *cid, "campus", budget).is_some()
                && BasicAi::first_district_item(&g, 0, *cid, "holy_site").is_some()
        })
        .expect("fixture: a city can place a Campus and a Holy Site");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, plan, city)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    if gene {}
    ai
}

fn head(game: &mut Game, cid: u32, item: Item) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.queue.clear();
    city.production = 0.0;
    city.queue.push(item);
}

fn building(name: &str) -> Item {
    Item::Building {
        building: Name::new(name),
    }
}

fn head_family(game: &Game, cid: u32) -> Option<String> {
    match game.cities[&cid].queue.first() {
        Some(Item::District { district, .. }) => {
            Some(game.district_family(*district).as_str().to_owned())
        }
        _ => None,
    }
}

/// A Neighborhood, a Spy or a plain building gives way when at most a quarter
/// paid and at least as dear as the district; a Theater Square building,
/// Walls and every other unit keep their queue.
#[test]
fn what_waits_for_the_district() {
    let (mut game, _, city) = open_city();
    let university = building("university");
    let granary = building("granary");
    let dear = game.item_cost_for_city(0, city, &university);
    let cheap = game.item_cost_for_city(0, city, &granary);
    assert!(
        cheap < dear,
        "fixture: a Granary costs less than a University"
    );
    let between = 0.5 * (cheap + dear);

    head(&mut game, city, university.clone());
    assert!(AdvancedAi::culture_slot_may_defer(
        &game,
        0,
        city,
        &university,
        between
    ));
    game.cities.get_mut(&city).unwrap().production = 0.5 * dear;
    assert!(
        !AdvancedAi::culture_slot_may_defer(&game, 0, city, &university, between),
        "a building half paid finishes"
    );
    head(&mut game, city, granary.clone());
    assert!(
        !AdvancedAi::culture_slot_may_defer(&game, 0, city, &granary, between),
        "a cheaper building keeps its queue"
    );

    let pos = game.cities[&city].pos;
    for (item, waits) in [
        (
            Item::District {
                district: crate::name!("neighborhood"),
                pos,
            },
            true,
        ),
        (
            Item::Unit {
                unit: crate::name!("spy"),
            },
            true,
        ),
        (
            Item::District {
                district: crate::name!("holy_site"),
                pos,
            },
            false,
        ),
        (building("amphitheater"), false),
        (building("art_museum"), false),
        (building("broadcast_center"), false),
        (building("walls"), false),
        (
            Item::Unit {
                unit: crate::name!("settler"),
            },
            false,
        ),
        (
            Item::Unit {
                unit: crate::name!("builder"),
            },
            false,
        ),
    ] {
        head(&mut game, city, item.clone());
        assert_eq!(
            AdvancedAi::culture_slot_may_defer(&game, 0, city, &item, 1.0),
            waits,
            "{item:?}"
        );
    }
}
