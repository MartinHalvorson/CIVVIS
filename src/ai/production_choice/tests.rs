use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn digger() -> Item {
    Item::Unit {
        unit: crate::name!("archaeologist"),
    }
}

fn museum_with_a_site() -> (BasicAi, Game, Vec<u32>, Pos) {
    let (mut g, cities) =
        crate::ai::industrial_zones::tests::producer_empire("CULTUREMUSEUMDIGGER", 475_201, 2);
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    crate::game::install_test_district(&mut g, cities[0], "theater_square");
    g.cities
        .get_mut(&cities[0])
        .unwrap()
        .buildings
        .push(crate::name!("archaeological_museum"));
    for tile in g.map.tiles.values_mut() {
        if matches!(
            tile.resource.as_deref(),
            Some("antiquity_site" | "shipwreck")
        ) {
            tile.resource = None;
        }
    }
    let site = g.cities[&cities[0]]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != g.cities[&cities[0]].pos && g.map.tiles[pos].district.is_none())
        .unwrap();
    let tile = g.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("plains");
    tile.feature = None;
    tile.resource = Some(crate::name!("antiquity_site"));
    tile.improvement = None;
    tile.district_foundation = None;
    tile.wonder = None;
    tile.flooded = false;
    tile.submerged = false;
    let mut ai = BasicAi::new();
    ai.digs_one_museum = true;
    ai.exclude_space_race = true;
    assert!(g.players[0].live_great_person_activation_needs.is_empty());
    assert!(g.can_produce(0, cities[0], &digger()));
    (ai, g, cities, site)
}

#[cfg(any())]
fn the_delegated_culture_picker_hires_a_digger_without_a_waiting_great_person() {
    let (ai, g, cities, _) = museum_with_a_site();
    let city = cities[0];
    assert_eq!(ai.culture_museum_digger(&g, 0, city), Some(digger()));
    assert_eq!(
        ai.pick_item(&g, 0, city, cities.len(), 100, 100, 100, 100, 100, 100, 100),
        Some(digger())
    );
    let mut off = ai;
    off.digs_one_museum = false;
    assert_eq!(off.culture_museum_digger(&g, 0, city), None);
    assert_ne!(
        off.pick_item(&g, 0, city, cities.len(), 100, 100, 100, 100, 100, 100, 100),
        Some(digger())
    );
}

#[cfg(any())]
fn culture_diggers_leave_wars_and_threatened_cities_to_defense() {
    let (mut ai, mut g, cities, _) = museum_with_a_site();
    let city = cities[0];
    ai.plan_threatened_city = Some(city);
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
    ai.plan_threatened_city = None;
    g.players[1].alive = true;
    g.at_war.insert((0, 1));
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
    g.at_war.clear();
    ai.minor = true;
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
}

#[cfg(any())]
fn one_active_or_queued_digger_prevents_parallel_training() {
    let (ai, mut g, cities, _) = museum_with_a_site();
    let city = cities[0];
    g.cities.get_mut(&cities[1]).unwrap().queue.push(digger());
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
    g.cities.get_mut(&cities[1]).unwrap().queue.clear();
    let unit = g.spawn_test_unit("archaeologist", 0, g.cities[&city].pos);
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
    g.remove_unit(unit);
    assert_eq!(ai.culture_museum_digger(&g, 0, city), Some(digger()));
}

#[cfg(any())]
fn the_digger_needs_an_owned_land_site_and_an_operational_empty_museum() {
    let (ai, mut g, cities, site) = museum_with_a_site();
    let city = cities[0];
    g.map.tiles.get_mut(&site).unwrap().owner_city = None;
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
    g.map.tiles.get_mut(&site).unwrap().owner_city = Some(city);
    g.cities
        .get_mut(&city)
        .unwrap()
        .pillaged_buildings
        .insert(crate::name!("archaeological_museum"));
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
    g.cities.get_mut(&city).unwrap().pillaged_buildings.clear();
    g.cities.get_mut(&city).unwrap().hp = 199;
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
    g.cities.get_mut(&city).unwrap().hp = 200;
    g.players[0]
        .counters
        .insert("great_work:artifact".into(), 3);
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
}

#[cfg(any())]
fn the_native_training_quote_and_remaining_game_bound_the_digger() {
    let (ai, mut g, cities, _) = museum_with_a_site();
    let city = cities[0];
    let quotes = Arc::make_mut(&mut g.host_buildable);
    quotes.entry(city).or_default().insert(
        "unit:archaeologist".into(),
        HostMenuEntry {
            cost: Some(200.0),
            turns: Some(4.0),
        },
    );
    assert_eq!(g.host_production_turns(city, &digger()), Some(4.0));
    assert_eq!(ai.culture_museum_digger(&g, 0, city), Some(digger()));
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&city)
        .unwrap()
        .get_mut("unit:archaeologist")
        .unwrap()
        .turns = Some(30.0);
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&city)
        .unwrap()
        .get_mut("unit:archaeologist")
        .unwrap()
        .turns = Some(4.0);
    g.max_turns = g.turn + 5;
    assert_eq!(ai.culture_museum_digger(&g, 0, city), None);
}

#[cfg(any())]
fn scythian_training_prices_a_native_pair_without_dropping_the_first_archer() {
    let (mut g, cities) =
        crate::ai::industrial_zones::tests::producer_empire("SCYTHIAPAIR", 475_201, 2);
    g.players[0].civ = "Scythia".into();
    g.players[0].techs.clear();
    for tech in ["archery", "horseback_riding"] {
        g.players[0].techs.insert(Name::new(tech));
    }
    g.players[0].gold_per_turn = 7.0;
    let (city, second) = (cities[0], cities[1]);
    for (unit, cost, turns) in [("archer", 30.0, 2.0), ("saka_horse_archer", 50.0, 3.0)] {
        Arc::make_mut(&mut g.host_buildable)
            .entry(city)
            .or_default()
            .insert(
                format!("unit:{unit}"),
                HostMenuEntry {
                    cost: Some(cost),
                    turns: Some(turns),
                },
            );
    }
    let ai = BasicAi::new();
    let archer = crate::name!("archer");
    let saka = crate::name!("saka_horse_archer");
    let preferred = |g: &Game| ai.scythian_training_alternative(g, 0, city, archer);
    assert_eq!(preferred(&g), None);

    let home = g.cities[&city].pos;
    let support = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| {
            g.wdist(home, *pos) == 4
                && g.rules.is_passable(&g.map.tiles[pos])
                && !g.rules.is_water(&g.map.tiles[pos])
        })
        .unwrap();
    g.spawn_test_unit("archer", 0, support);
    assert_eq!(
        preferred(&g),
        None,
        "a remote shooter does not cover open ground"
    );
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    let max_wall_hp = g.city_max_wall_hp(&g.cities[&city]);
    assert!(max_wall_hp > 0);
    g.cities.get_mut(&city).unwrap().wall_hp = max_wall_hp;
    assert_eq!(preferred(&g), Some(saka));
    assert_eq!(
        ai.pick_item(&g, 0, city, 2, 0, 2, 2, 1, 0, 2, 1),
        Some(Item::Unit { unit: saka }),
        "the actual production entry point uses the pair valuation"
    );
    g.cities.get_mut(&city).unwrap().wall_hp -= 1;
    assert_eq!(
        preferred(&g),
        None,
        "wait for the full-range defender under fire"
    );
    g.cities.get_mut(&city).unwrap().wall_hp = max_wall_hp;

    g.cities
        .get_mut(&second)
        .unwrap()
        .queue
        .push(Item::Unit { unit: saka });
    assert_eq!(preferred(&g), None);
    g.cities.get_mut(&second).unwrap().queue.clear();

    let set_turns = |g: &mut Game, turns| {
        Arc::make_mut(&mut g.host_buildable)
            .get_mut(&city)
            .unwrap()
            .get_mut("unit:saka_horse_archer")
            .unwrap()
            .turns = Some(turns);
    };
    set_turns(&mut g, 8.0);
    assert_eq!(preferred(&g), None);
    set_turns(&mut g, 3.0);
    g.players[0].gold_per_turn = 2.0;
    assert_eq!(preferred(&g), None);
}
