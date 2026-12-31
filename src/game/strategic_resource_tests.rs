use super::*;

fn strategic_game() -> Game {
    strategic_game_for(crate::setup::BaseRuleset::Civ6)
}

fn strategic_game_for(base_ruleset: crate::setup::BaseRuleset) -> Game {
    let mut game = Game::new_with(GameOptions {
        base_ruleset,
        barbarians: false,
        ..GameOptions::new(2, 24, 16, 912_447, 120, 0)
    });
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.players[pid].gold = 500.0;
        let techs = game.rules.techs.keys().cloned().collect();
        game.players[pid].techs = techs;
        for city in game.player_city_ids(pid) {
            for position in game.cities[&city].owned_tiles.clone() {
                let tile = game.map.tiles.get_mut(&position).unwrap();
                tile.resource = None;
                tile.improvement = None;
                tile.pillaged = false;
            }
        }
    }
    game.record_contact(0, 1);
    game
}

fn supply_rates(game: &Game) -> [f64; 7] {
    let resources = [
        "horses", "iron", "niter", "coal", "oil", "aluminum", "uranium",
    ];
    let scalar = resources.map(|res| game.strategic_resource_rate(0, res));
    let batch = game.modeled_strategic_resource_rates_batch(0, &resources.map(Name::new));
    for (idx, (name, value)) in batch.into_iter().enumerate() {
        assert_eq!(name.as_str(), resources[idx]);
        assert_eq!(value, scalar[idx], "{name}");
    }
    scalar
}

/// Horses, Iron, Niter, Coal, Oil, Aluminum and Uranium that the league gives every
/// player who can see them.
const EVERY_PLAYERS: [f64; 7] = [0., 0., 1., 1., 1., 1., 1.];

#[test]
fn the_league_gives_every_major_player_one_of_each_late_resource_it_can_see() {
    let mut game = strategic_game_for(crate::setup::BaseRuleset::Bbg);
    game.players[0].civ = "Rome".into();
    assert_eq!(supply_rates(&game), EVERY_PLAYERS);
    let coal = crate::name!("coal");
    game.players[0].strategic_resources.insert(coal, 0.);
    game.process_strategic_resources(0);
    assert_eq!(game.strategic_stockpile(0, coal), 1.);
    assert_eq!(game.strategic_income_of_its_own(0, "coal"), 0.);
    let mut unseen = game.clone();
    unseen.players[0].techs.clear();
    assert_eq!(supply_rates(&unseen), [0.; 7]);
    game.players[0].is_minor = true;
    assert_eq!(supply_rates(&game), [0.; 7], "a city-state");
}

#[test]
fn each_league_building_supplies_only_its_listed_resources() {
    use crate::setup::BaseRuleset;
    for base in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut game = strategic_game_for(base);
        game.players[0].civ = "Rome".into();
        let id = game.player_city_ids(0)[0];
        for name in ["encampment", "harbor", "aerodrome", "government_plaza"] {
            install_test_district(&mut game, id, name);
        }
        let given = if base.uses_bbg() {
            EVERY_PLAYERS
        } else {
            [0.; 7]
        };
        assert_eq!(supply_rates(&game), given);
        for (building, amounts) in [
            ("barracks", [0., 2., 0., 0., 0., 0., 0.]),
            ("basilikoi_paides", [0., 2., 0., 0., 0., 0., 0.]),
            ("stable", [2., 0., 0., 0., 0., 0., 0.]),
            ("ordu", [2., 0., 0., 0., 0., 0., 0.]),
            ("armory", [0., 0., 2., 0., 0., 0., 0.]),
            ("military_academy", [0., 0., 0., 0., 2., 0., 0.]),
            ("shipyard", [0., 0., 0., 1., 0., 0., 0.]),
            ("seaport", [0., 0., 0., 1., 1., 0., 0.]),
            ("hangar", [0., 0., 0., 0., 0., 1., 0.]),
            ("airport", [0., 0., 0., 0., 0., 1., 1.]),
            ("warlords_throne", [2.; 7]),
        ] {
            let mut g = game.clone();
            let name = Name::new(building);
            g.cities.get_mut(&id).unwrap().buildings.push(name);
            let amounts = if base.uses_bbg() { amounts } else { [0.; 7] };
            let expected: [f64; 7] = std::array::from_fn(|i| given[i] + amounts[i]);
            assert_eq!(supply_rates(&g), expected, "{base:?} {name}");
            g.cities
                .get_mut(&id)
                .unwrap()
                .pillaged_buildings
                .insert(name);
            assert_eq!(supply_rates(&g), given, "pillaged {name}");
        }
    }
}

#[test]
fn free_building_supplies_respect_visibility_and_reach_the_stockpile() {
    let mut game = strategic_game_for(crate::setup::BaseRuleset::CplPractice);
    game.players[0].civ = "Rome".into();
    let id = game.player_city_ids(0)[0];
    for district in ["aerodrome", "encampment", "government_plaza"] {
        install_test_district(&mut game, id, district);
    }
    game.cities.get_mut(&id).unwrap().buildings.extend([
        crate::name!("hangar"),
        crate::name!("airport"),
        crate::name!("barracks"),
        crate::name!("warlords_throne"),
    ]);
    let all = game.players[0].techs.clone();
    game.players[0].techs.clear();
    assert_eq!(supply_rates(&game), [0., 0., 0., 0., 0., 1., 0.]);
    game.players[0].techs.insert(crate::name!("bronze_working"));
    assert_eq!(supply_rates(&game), [0., 4., 0., 0., 0., 1., 0.]);
    game.players[0].techs = all;
    assert_eq!(supply_rates(&game), [2., 4., 3., 3., 3., 5., 4.]);
    let iron = crate::name!("iron");
    game.players[0].strategic_resources.insert(iron, 0.);
    game.process_strategic_resources(0);
    assert_eq!(game.strategic_stockpile(0, iron), 4.);
    assert_eq!(game.strategic_resource_rate(1, "iron"), 0.);
}

fn resource_tile(game: &Game, pid: usize) -> Pos {
    game.player_city_ids(pid)
        .into_iter()
        .flat_map(|city| game.cities[&city].owned_tiles.clone())
        .find(|position| game.city_at(*position).is_none())
        .unwrap()
}

fn set_resource_tile(
    game: &mut Game,
    position: Pos,
    resource: &str,
    improvement: &str,
    pillaged: bool,
) {
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.terrain = crate::name!("coast");
    tile.feature = None;
    tile.hills = false;
    tile.resource = Some(Name::new(resource));
    tile.improvement = Some(Name::new(improvement));
    tile.pillaged = pillaged;
}

#[test]
fn improved_sources_use_gathering_storm_rates_and_buildings_raise_capacity() {
    let mut game = strategic_game();
    let tile = resource_tile(&game, 0);
    for (resource, improvement, expected) in [
        ("horses", "pasture", 2.0),
        ("iron", "mine", 2.0),
        ("niter", "mine", 2.0),
        ("coal", "mine", 3.0),
        ("oil", "oil_well", 3.0),
        ("aluminum", "mine", 2.0),
        ("uranium", "mine", 3.0),
    ] {
        let owned = game.map.tiles.get_mut(&tile).unwrap();
        owned.resource = Some(Name::new(resource));
        owned.improvement = Some(Name::new(improvement));
        assert_eq!(game.strategic_resource_rate(0, resource), expected);
    }

    let owned = game.map.tiles.get_mut(&tile).unwrap();
    owned.resource = Some(crate::name!("iron"));
    owned.improvement = Some(crate::name!("mine"));
    game.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 49.0);
    game.process_strategic_resources(0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("iron")), 50.0);
    assert_eq!(game.strategic_stockpile_capacity(0), 50.0);

    let city = game.player_city_ids(0)[0];
    install_test_district(&mut game, city, "encampment");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("barracks"));
    assert_eq!(game.strategic_stockpile_capacity(0), 60.0);
    game.process_strategic_resources(0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("iron")), 52.0);

    game.players[0]
        .policies
        .insert(crate::name!("equestrian_orders"));
    assert_eq!(game.strategic_resource_rate(0, "iron"), 3.0);
}

#[test]
fn a_source_under_a_district_accumulates_from_placement_until_it_is_pillaged() {
    let mut game = strategic_game();
    let city = game.player_city_ids(0)[0];
    let site = install_test_district(&mut game, city, "holy_site");
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.resource = Some(crate::name!("niter"));
    tile.improvement = None;
    let both = |game: &Game| {
        let one = game.strategic_resource_rate(0, "niter");
        // Two resources, because one alone is not batched.
        let asked = [crate::name!("niter"), crate::name!("iron")];
        let batch = game.modeled_strategic_resource_rates_batch(0, &asked);
        assert_eq!(batch[0].1, one, "the two ways of asking agree");
        one
    };
    assert_eq!(both(&game), 2.0);
    game.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert_eq!(both(&game), 0.0);

    // Placed and not yet built.
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.pillaged = false;
    tile.district = None;
    assert_eq!(both(&game), 0.0, "bare ground is worked by nobody");
    game.map.tiles.get_mut(&site).unwrap().district_foundation =
        Some(crate::world::DistrictFoundation {
            district: crate::name!("holy_site"),
            cost: 54.0,
        });
    assert_eq!(both(&game), 2.0);
}

#[test]
fn hattusas_bonus_ends_with_any_improvement_on_the_resource_and_not_with_a_district() {
    let mut game = strategic_game();
    let city = game.player_city_ids(0)[0];
    let minor = game.players.len();
    game.players.push(Player::new(minor, "Hattusa", true));
    game.record_contact(0, minor);
    game.players[0].envoys = vec![(minor, 6)];
    assert!(game.grants_city_state_unique_bonus(0, "Hattusa"));
    let both = |game: &Game| {
        let one = game.strategic_resource_rate(0, "niter");
        let asked = [crate::name!("niter"), crate::name!("iron")];
        let batch = game.modeled_strategic_resource_rates_batch(0, &asked);
        assert_eq!(batch[0].1, one, "the two ways of asking agree");
        one
    };
    assert_eq!(both(&game), 2.0, "nothing of our own");

    let site = install_test_district(&mut game, city, "holy_site");
    game.map.tiles.get_mut(&site).unwrap().resource = Some(crate::name!("niter"));
    assert_eq!(
        both(&game),
        4.0,
        "the source under the district, and the bonus"
    );

    let field = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|&pos| pos != site && pos != game.cities[&city].pos)
        .unwrap();
    let tile = game.map.tiles.get_mut(&field).unwrap();
    tile.resource = Some(crate::name!("niter"));
    tile.improvement = Some(crate::name!("farm"));
    assert_eq!(
        both(&game),
        2.0,
        "a farm works no Niter, and ends the bonus"
    );
    let tile = game.map.tiles.get_mut(&field).unwrap();
    tile.improvement = Some(crate::name!("mine"));
    assert_eq!(both(&game), 4.0, "two sources");
    game.map.tiles.get_mut(&field).unwrap().pillaged = true;
    assert_eq!(both(&game), 4.0, "a pillaged mine leaves the bonus");
}

#[test]
fn a_stockpile_below_its_cap_takes_a_whole_delivery_and_keeps_the_cap_of_it() {
    let mut game = strategic_game();
    game.game_speed = GameSpeed::Online;
    let tile = resource_tile(&game, 0);
    let iron = crate::name!("iron");
    let source = game.map.tiles.get_mut(&tile).unwrap();
    source.resource = Some(iron);
    source.improvement = Some(crate::name!("mine"));
    game.players[0].strategic_resources.insert(iron, 24.0);

    // Room for one is room for the whole of a delivery.
    let mut delivery = DealItems::default();
    delivery.resources.insert("iron".to_string(), 10);
    assert_eq!(game.strategic_stockpile_capacity(0), 25.0);
    assert!(game.strategic_receipts_fit(0, &delivery));
    assert_eq!(game.strategic_resource_rate(0, "iron"), 2.0);
    let mut delivered = game.clone();
    delivered.players[1].strategic_resources.insert(iron, 10.0);
    delivered.transfer_strategic_items(1, 0, &delivery);
    assert_eq!(delivered.strategic_stockpile(0, iron), 34.0, "for the turn");
    delivered.process_strategic_resources(0);
    assert_eq!(delivered.strategic_stockpile(0, iron), 25.0);
    game.process_strategic_resources(0);
    assert_eq!(game.strategic_stockpile(0, iron), 25.0);
    assert!(!game.strategic_receipts_fit(0, &delivery));

    let city = game.player_city_ids(0)[0];
    let district = install_test_district(&mut game, city, "encampment");
    for (building, expected) in [
        ("barracks", 30.0),
        ("armory", 35.0),
        ("military_academy", 40.0),
    ] {
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .push(Name::new(building));
        assert_eq!(game.strategic_stockpile_capacity(0), expected);
    }
    assert!(game.strategic_receipts_fit(0, &delivery));
    game.map.tiles.get_mut(&district).unwrap().pillaged = true;
    let fallen = ["barracks", "armory", "military_academy"].map(Name::new);
    game.pillage_buildings(city, fallen);
    assert_eq!(game.strategic_stockpile_capacity(0), 25.0);
    assert!(!game.strategic_receipts_fit(0, &delivery));
}

#[test]
fn england_works_two_more_iron_and_coal_from_each_source() {
    let mut game = strategic_game();
    let tile = resource_tile(&game, 0);
    game.players[0].civ = "England".to_string();
    for (resource, expected) in [("iron", 4.0), ("coal", 5.0), ("niter", 2.0)] {
        let owned = game.map.tiles.get_mut(&tile).unwrap();
        owned.resource = Some(Name::new(resource));
        owned.improvement = Some(crate::name!("mine"));
        assert_eq!(game.strategic_resource_rate(0, resource), expected);
        let asked = [Name::new(resource), crate::name!("horses")];
        let batch = game.modeled_strategic_resource_rates_batch(0, &asked);
        assert_eq!(batch[0].1, expected, "{resource} asked with another");
    }
}

#[test]
fn england_gets_storage_from_each_active_harbor_building() {
    let mut game = strategic_game();
    game.game_speed = GameSpeed::Online;
    game.players[0].civ = "England".to_string();
    game.players[1].civ = "Rome".to_string();
    for pid in 0..2 {
        let city = game.player_city_ids(pid)[0];
        let district = install_test_district(&mut game, city, "harbor");
        for (building, bonus) in [("lighthouse", 5.0), ("shipyard", 10.0), ("seaport", 15.0)] {
            game.cities
                .get_mut(&city)
                .unwrap()
                .buildings
                .push(Name::new(building));
            let expected = if pid == 0 { 25.0 + bonus } else { 25.0 };
            assert_eq!(game.strategic_stockpile_capacity(pid), expected);
        }
        if pid == 0 {
            game.cities
                .get_mut(&city)
                .unwrap()
                .pillaged_buildings
                .insert(crate::name!("shipyard"));
            assert_eq!(game.strategic_stockpile_capacity(pid), 35.0);
        }
        game.map.tiles.get_mut(&district).unwrap().pillaged = true;
        let fallen = ["lighthouse", "shipyard", "seaport"].map(Name::new);
        game.pillage_buildings(city, fallen);
        assert_eq!(game.strategic_stockpile_capacity(pid), 25.0);
    }
}

#[test]
fn alternate_water_resources_connect_and_repair_without_builder_charges() {
    let mut game = strategic_game();
    let position = resource_tile(&game, 0);
    let city = game.map.tiles[&position].owner_city.unwrap();

    set_resource_tile(&mut game, position, "oil", "offshore_oil_rig", false);
    assert!(game.rules.improvements["offshore_oil_rig"]
        .resources
        .contains(&crate::name!("oil")));
    assert_eq!(game.connected_resource_count(0, "oil"), 1);
    assert_eq!(game.connected_resources(0).of(crate::name!("oil")), 1);
    let on_routes = game.route_resources(&game.cities[&city], "strategic");
    assert_eq!(on_routes, 1.0);
    assert_eq!(game.strategic_resource_rate(0, "oil"), 3.0);

    game.map.tiles.get_mut(&position).unwrap().pillaged = true;
    assert_eq!(game.connected_resource_count(0, "oil"), 0);
    assert_eq!(game.connected_resources(0).of(crate::name!("oil")), 0);
    let on_routes = game.route_resources(&game.cities[&city], "strategic");
    assert_eq!(on_routes, 1.0, "pillaged or not");
    assert_eq!(game.strategic_resource_rate(0, "oil"), 0.0);

    let builder = game.spawn_test_unit("builder", 0, position);
    let charges = game.units[&builder].charges;
    game.apply(0, &Action::RepairImprovement { unit: builder })
        .unwrap();
    assert_eq!(game.units[&builder].charges, charges);
    assert_eq!(game.connected_resource_count(0, "oil"), 1);
    assert_eq!(game.connected_resources(0).of(crate::name!("oil")), 1);
    assert_eq!(game.strategic_resource_rate(0, "oil"), 3.0);

    set_resource_tile(&mut game, position, "amber", "fishing_boats", false);
    assert!(game.rules.improvements["fishing_boats"]
        .resources
        .contains(&crate::name!("amber")));
    assert_eq!(game.connected_resource_count(0, "amber"), 1);
    assert_eq!(game.connected_resources(0).of(crate::name!("amber")), 1);
    assert_eq!(game.empire_luxuries(0), 1);

    game.map.tiles.get_mut(&position).unwrap().pillaged = true;
    game.units.get_mut(&builder).unwrap().moves_left = 2.0;
    assert_eq!(game.connected_resource_count(0, "amber"), 0);
    assert_eq!(game.empire_luxuries(0), 0);
    game.apply(0, &Action::RepairImprovement { unit: builder })
        .unwrap();
    assert_eq!(game.units[&builder].charges, charges);
    assert_eq!(game.connected_resource_count(0, "amber"), 1);
    assert_eq!(game.connected_resources(0).of(crate::name!("amber")), 1);
    assert_eq!(game.empire_luxuries(0), 1);
}

#[test]
fn builder_repair_respects_coastal_flooding_without_blocking_submerged_coast() {
    let mut game = strategic_game();
    let position = resource_tile(&game, 0);
    let city = game.map.tiles[&position].owner_city.unwrap();
    let coast = game.nbrs(position)[0];
    game.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.terrain = crate::name!("plains");
    tile.coastal_lowland = 1;
    tile.hills = true;
    tile.feature = None;
    tile.flooded = true;
    tile.pillaged = true;
    tile.improvement = Some(crate::name!("mine"));
    tile.resource = Some(crate::name!("niter"));

    let builder = game.spawn_test_unit("builder", 0, position);
    let moves = game.units[&builder].moves_left;
    let charges = game.units[&builder].charges;
    let repair = Action::RepairImprovement { unit: builder };
    let offers_repair = |game: &Game| {
        game.legal_actions(0)
            .iter()
            .any(|action| matches!(action, Action::RepairImprovement { unit } if *unit == builder))
    };
    assert!(!offers_repair(&game));
    assert!(game.apply(0, &repair).is_err());
    assert!(game.map.tiles[&position].pillaged);
    assert_eq!(game.units[&builder].moves_left, moves);
    assert_eq!(game.units[&builder].charges, charges);

    // Flood Barriers clear both flooding and the old damage. A subsequent
    // ordinary pillage of that same improvement can be repaired as before.
    assert!(game.complete_item(
        0,
        city,
        &Item::Building {
            building: crate::name!("flood_barrier"),
        },
    ));
    let tile = game.map.tiles.get_mut(&position).unwrap();
    assert!(!tile.flooded);
    assert!(!tile.pillaged);
    tile.pillaged = true;
    assert!(offers_repair(&game));
    game.apply(0, &repair).unwrap();
    assert!(!game.map.tiles[&position].pillaged);
    assert_eq!(game.units[&builder].charges, charges);

    // Native Civ VI also permits repairing a Fishery built on new coast
    // after land submerges. Submerged alone must not veto the action.
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.terrain = crate::name!("coast");
    tile.hills = false;
    tile.coastal_lowland = 0;
    tile.submerged = true;
    tile.resource = None;
    tile.improvement = Some(crate::name!("fishery"));
    tile.pillaged = true;
    game.units.get_mut(&builder).unwrap().moves_left = moves;
    assert!(offers_repair(&game));
    game.apply(0, &repair).unwrap();
    assert!(!game.map.tiles[&position].pillaged);
    assert_eq!(game.units[&builder].charges, charges);
}

#[test]
fn shared_resource_connection_contract_preserves_defaults_and_rejects_mismatches() {
    let mut game = strategic_game();
    let position = resource_tile(&game, 0);
    let city = game.map.tiles[&position].owner_city.unwrap();

    // Every explicit improvement-resource row and every stock default is
    // accepted by the same predicate the accounting endpoints now use.
    for (improvement, spec) in &game.rules.improvements {
        for resource in &spec.resources {
            assert!(
                game.improvement_connects_resource(*improvement, *resource),
                "{} must connect its listed {} resource",
                improvement,
                resource
            );
        }
    }
    for (resource, spec) in &game.rules.resources {
        if !spec.improvement.is_empty() {
            assert!(
                game.improvement_connects_resource(Name::new(&spec.improvement), *resource),
                "{} must retain its stock {} connection",
                resource,
                spec.improvement
            );
        }
    }
    assert!(game.improvement_connects_resource(crate::name!("industry"), crate::name!("amber")));
    assert!(game.improvement_connects_resource(crate::name!("corporation"), crate::name!("amber")));
    assert!(!game.improvement_connects_resource(crate::name!("farm"), crate::name!("amber")));

    set_resource_tile(&mut game, position, "amber", "mine", false);
    assert_eq!(game.connected_resource_count(0, "amber"), 1);
    assert_eq!(game.connected_resources(0).of(crate::name!("amber")), 1);
    set_resource_tile(&mut game, position, "amber", "farm", false);
    assert_eq!(game.connected_resource_count(0, "amber"), 0);
    assert_eq!(game.connected_resources(0).of(crate::name!("amber")), 0);

    // The Grand Bazaar counts a Luxury under an improvement of any sort, and
    // not a pillaged one.
    install_test_district(&mut game, city, "commercial_hub");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("market"), crate::name!("grand_bazaar")]);
    let amenities = |game: &Game| game.city_local_amenities_uncached(&game.cities[&city]);
    let counted = amenities(&game);
    set_resource_tile(&mut game, position, "amber", "fishing_boats", false);
    assert_eq!(amenities(&game), counted);
    game.map.tiles.get_mut(&position).unwrap().pillaged = true;
    assert_eq!(amenities(&game), counted - 1);
    let center = game.cities[&city].pos;
    let under_center = game.map.tiles[&center].resource;
    game.map.tiles.get_mut(&center).unwrap().resource = Some(crate::name!("silk"));
    assert_eq!(
        amenities(&game),
        counted - 1,
        "no improvement in the center"
    );
    game.map.tiles.get_mut(&center).unwrap().resource = under_center;

    // The same building's strategic accumulation recognizes the water
    // Oil source, rather than silently paying only land Oil Wells.
    set_resource_tile(&mut game, position, "oil", "offshore_oil_rig", false);
    assert_eq!(game.strategic_resource_rate(0, "oil"), 4.0);
    game.players[0]
        .policies
        .insert(crate::name!("resource_management"));
    assert_eq!(game.strategic_resource_rate(0, "oil"), 5.0);
    game.players[0].government = Some("corporate_libertarianism".to_string());
    assert_eq!(game.strategic_resource_rate(0, "oil"), 6.0);
}

/// `EXTRA_ACCUMULATION_FOR_STRATEGIC_DIVERSITY`. A logged Ottoman city with two
/// Pastures on Horses and two Mines on Niter brought 4 more of each a turn once
/// its Grand Bazaar stood.
#[test]
fn a_grand_bazaar_adds_the_kinds_its_city_has_improved_to_every_source() {
    let mut game = strategic_game();
    let city = game.player_city_ids(0)[0];
    install_test_district(&mut game, city, "commercial_hub");
    let land: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|at| *at != game.cities[&city].pos && game.map.tiles[at].district.is_none())
        .collect();
    for at in &land {
        let tile = game.map.tiles.get_mut(at).unwrap();
        (tile.resource, tile.improvement) = (None, None);
    }
    assert!(land.len() >= 4);
    let sources = [
        ("horses", "pasture"),
        ("horses", "pasture"),
        ("niter", "mine"),
        ("niter", "mine"),
    ];
    for (at, (resource, improvement)) in land.iter().zip(sources) {
        set_resource_tile(&mut game, *at, resource, improvement, false);
    }
    let rates = |game: &Game| ["horses", "niter"].map(|kind| game.strategic_resource_rate(0, kind));
    assert_eq!(rates(&game), [4.0, 4.0]);
    let buildings = &mut game.cities.get_mut(&city).unwrap().buildings;
    buildings.extend([crate::name!("market"), crate::name!("grand_bazaar")]);
    assert_eq!(rates(&game), [8.0, 8.0]);
    // Asked for together, they are the same.
    let kinds = [crate::name!("horses"), crate::name!("niter")];
    let batch = game.modeled_strategic_resource_rates_batch(0, &kinds);
    assert_eq!(batch, [(kinds[0], 8.0), (kinds[1], 8.0)]);
    // One kind alone, and only one source of it.
    for at in &land[1..4] {
        game.map.tiles.get_mut(at).unwrap().pillaged = true;
    }
    assert_eq!(rates(&game), [3.0, 0.0]);
}

#[test]
fn china_trains_both_the_crouching_tiger_and_the_crossbowman() {
    // UnitReplaces carries no row for UNIT_CHINESE_CROUCHING_TIGER, so it
    // is an ADDITIONAL unique rather than a replacement -- the same shape
    // as Sumeria's War Cart, Egypt's Maryannu and Scythia's Saka Horse
    // Archer, all of which CIVVIS already had right. The two units are a
    // real choice: the Tiger hits for 50 at range 1 and costs 140, the
    // Crossbowman for 40 at range 2 and costs 180.
    let mut game = strategic_game();
    game.players[0].civ = "China".to_string();
    // Both units go obsolete at Advanced Ballistics, and the helper grants
    // every technology, so research back down to just Machinery.
    game.players[0].techs.clear();
    game.players[0].techs.insert(crate::name!("machinery"));
    let city = game.player_city_ids(0)[0];
    let unit = |name: &str| Item::Unit {
        unit: Name::new(name),
    };
    assert!(game.can_produce(0, city, &unit("crouching_tiger")));
    assert!(
        game.can_produce(0, city, &unit("crossbowman")),
        "the Crouching Tiger does not take the Crossbowman away"
    );

    // A civilization that really does replace its base unit still cannot
    // train it, so the suppression rule itself is intact.
    game.players[0].civ = "Rome".to_string();
    game.players[0].techs.clear();
    game.players[0].techs.insert(crate::name!("iron_working"));
    game.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 40.0);
    assert!(game.can_produce(0, city, &unit("legion")));
    assert!(!game.can_produce(0, city, &unit("swordsman")));

    // The two ranged units differ where the shipped columns say they do.
    let tiger = &game.rules.units["crouching_tiger"];
    let crossbow = &game.rules.units["crossbowman"];
    assert_eq!(
        (tiger.ranged_strength, tiger.range, tiger.cost),
        (50.0, 1, 140.0)
    );
    assert_eq!(
        (crossbow.ranged_strength, crossbow.range, crossbow.cost),
        (40.0, 2, 180.0)
    );
}

#[test]
fn unit_build_commits_material_once_even_when_production_is_paused() {
    let mut game = strategic_game();
    // Rome replaces Swordsmen with Legions; use a civilization without a
    // unique melee replacement so this scenario isolates resource payment.
    game.players[0].civ = "Egypt".to_string();
    game.players[0].techs.clear();
    game.players[0].techs.insert(crate::name!("iron_working"));
    let city = game.player_city_ids(0)[0];
    let swordsman = Item::Unit {
        unit: crate::name!("swordsman"),
    };
    game.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 19.0);
    assert!(!game.can_produce(0, city, &swordsman));

    game.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 20.0);
    game.do_produce(0, city, &swordsman).unwrap();
    assert_eq!(game.strategic_stockpile(0, crate::name!("iron")), 0.0);
    assert!(game.unit_resource_is_committed(city, &swordsman));

    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.do_produce(0, city, &builder).unwrap();
    assert!(game.can_produce(0, city, &swordsman));
    game.do_produce(0, city, &swordsman).unwrap();
    assert_eq!(game.strategic_stockpile(0, crate::name!("iron")), 0.0);
    assert!(game.complete_item(0, city, &swordsman));
    assert!(!game.unit_resource_is_committed(city, &swordsman));
    assert!(game
        .player_unit_ids(0)
        .into_iter()
        .any(|unit| game.units[&unit].kind == "swordsman"));
}

#[test]
fn scythian_training_grants_two_bodies_for_one_material_payment() {
    for (civilization, unit, expected_horses, expected_bodies) in [
        ("Scythia", crate::name!("horseman"), 0.0, 2),
        ("Scythia", crate::name!("saka_horse_archer"), 20.0, 2),
        ("Scythia", crate::name!("heavy_chariot"), 20.0, 1),
        ("Egypt", crate::name!("horseman"), 0.0, 1),
    ] {
        let mut game = strategic_game();
        game.players[0].civ = civilization.to_string();
        game.players[0].techs.clear();
        for tech in ["wheel", "horseback_riding"] {
            game.players[0].techs.insert(Name::new(tech));
        }
        let city = game.player_city_ids(0)[0];
        for pos in std::iter::once(game.cities[&city].pos).chain(game.nbrs(game.cities[&city].pos))
        {
            let tile = game.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
        }
        let item = Item::Unit { unit };
        game.players[0]
            .strategic_resources
            .insert(crate::name!("horses"), 20.0);
        game.do_produce(0, city, &item).unwrap();
        assert!(game.complete_item(0, city, &item));
        let bodies = game
            .units
            .values()
            .filter(|u| u.owner == 0 && u.kind == unit);
        assert_eq!(bodies.count(), expected_bodies, "{civilization} {unit}");
        assert_eq!(
            game.strategic_stockpile(0, crate::name!("horses")),
            expected_horses
        );
    }
}

#[test]
fn a_scythian_corps_comes_twice() {
    let mut game = strategic_game();
    game.players[0].civ = "Scythia".to_string();
    game.players[0]
        .techs
        .insert(crate::name!("horseback_riding"));
    let city = game.player_city_ids(0)[0];
    for pos in std::iter::once(game.cities[&city].pos).chain(game.nbrs(game.cities[&city].pos)) {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let corps = Item::Formation {
        unit: crate::name!("horseman"),
        formation: 1,
    };
    game.players[0]
        .strategic_resources
        .insert(crate::name!("horses"), 100.0);
    assert!(game.complete_item(0, city, &corps));
    let formations: Vec<_> = game
        .units
        .values()
        .filter(|unit| unit.owner == 0 && unit.kind == "horseman")
        .map(|unit| unit.formation)
        .collect();
    assert_eq!(formations, [1, 1]);
}

#[test]
fn scythian_training_copy_is_not_added_to_a_gold_purchase() {
    let mut game = strategic_game();
    game.players[0].civ = "Scythia".to_string();
    game.players[0].techs.clear();
    game.players[0]
        .techs
        .insert(crate::name!("horseback_riding"));
    let city = game.player_city_ids(0)[0];
    vacate_land_combat_purchase_slot(&mut game, 0, city);
    game.do_buy(0, city, "saka_horse_archer", "gold").unwrap();
    assert_eq!(
        game.units
            .values()
            .filter(|u| u.owner == 0 && u.kind == "saka_horse_archer")
            .count(),
        1
    );
}

#[test]
fn researching_the_retiring_technology_clears_the_order_and_refunds_material() {
    let mut game = strategic_game();
    game.players[0].civ = "Egypt".to_string();
    // ⚠ `apprenticeship` belongs on this list: it unlocks the Man-At-Arms, and a
    // unit leaves the menu as soon as its upgrade is available. Without removing
    // it the Swordsman is already retired and this test cannot reach the
    // MandatoryObsoleteTech it is actually about.
    for tech in ["gunpowder", "replaceable_parts", "apprenticeship"] {
        game.players[0].techs.remove(&Name::new(tech));
    }
    let city = game.player_city_ids(0)[0];
    let swordsman = Item::Unit {
        unit: crate::name!("swordsman"),
    };
    game.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 20.0);
    game.do_produce(0, city, &swordsman).unwrap();
    assert_eq!(game.strategic_stockpile(0, crate::name!("iron")), 0.0);
    game.cities.get_mut(&city).unwrap().production = 30.0;

    game.players[0]
        .techs
        .insert(crate::name!("replaceable_parts"));
    game.drop_obsolete_production(0);
    assert!(game.cities[&city].queue.is_empty());
    assert_eq!(game.cities[&city].production, 0.0);
    // Iron committed to an order the ruleset just cancelled comes back.
    assert_eq!(game.strategic_stockpile(0, crate::name!("iron")), 20.0);
}

#[test]
fn a_full_stockpile_stays_full_while_its_income_covers_the_fuel() {
    let mut game = strategic_game();
    let city = game.player_city_ids(0)[0];
    let pos = game.cities[&city].pos;
    let tile = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|&tile| tile != pos && !game.rules.is_water(&game.map.tiles[&tile]))
        .unwrap();
    game.players[0].techs.insert(crate::name!("refining"));
    let owned = game.map.tiles.get_mut(&tile).unwrap();
    owned.resource = Some(crate::name!("oil"));
    owned.improvement = Some(crate::name!("oil_well"));
    assert_eq!(game.strategic_resource_rate(0, "oil"), 3.0);
    let oil = crate::name!("oil");
    for _ in 0..2 {
        game.spawn_unit("infantry", 0, pos);
    }

    // +3 a turn, 2 burnt: a stock at its cap of 50 is not cut before the fuel.
    game.players[0].strategic_resources.insert(oil, 50.0);
    game.process_strategic_resources(0);
    assert_eq!(game.strategic_stockpile(0, oil), 50.0);

    // Two more units burn more than comes in.
    for _ in 0..2 {
        game.spawn_unit("infantry", 0, pos);
    }
    game.process_strategic_resources(0);
    assert_eq!(game.strategic_stockpile(0, oil), 49.0);
}

#[test]
fn unpaid_fuel_takes_the_same_strength_from_every_unit_that_burns_it() {
    let mut game = strategic_game();
    let city = game.player_city_ids(0)[0];
    let pos = game.cities[&city].pos;
    let infantry: Vec<u32> = (0..3)
        .map(|_| game.spawn_unit("infantry", 0, pos))
        .collect();
    game.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 1.0);

    game.process_strategic_resources(0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 0.0);
    assert_eq!(
        game.players[0].strategic_resource_shortages[&Name::new("oil")],
        13,
        "two thirds of 20"
    );
    assert!(infantry
        .iter()
        .all(|unit| game.unit_unembarked_strength(&game.units[unit]) == 62.0));

    game.process_strategic_resources(0);
    assert_eq!(
        game.players[0].strategic_resource_shortages[&Name::new("oil")],
        20
    );
    assert!(infantry
        .iter()
        .all(|unit| game.unit_unembarked_strength(&game.units[unit]) == 55.0));
}

#[test]
fn strategic_trade_is_an_immediate_permanent_stockpile_transfer() {
    let mut game = strategic_game();
    for player in 0..game.players.len() {
        game.players[player].met.clear();
    }
    game.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 30.0);
    let mut oil = DealItems::default();
    oil.resources.insert("oil".to_string(), 10);
    let payment = DealItems {
        gold: 110.0,
        ..DealItems::default()
    };

    assert!(game.do_trade(0, 1, &oil, &payment).is_err());
    assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 30.0);
    assert_eq!(game.strategic_stockpile(1, crate::name!("oil")), 0.0);
    game.record_contact(0, 1);
    game.do_trade(0, 1, &oil, &payment).unwrap();
    assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 20.0);
    assert_eq!(game.strategic_stockpile(1, crate::name!("oil")), 10.0);
    assert!(game.active_trade_deals.is_empty());

    game.turn += STANDARD_DEAL_TURNS + 1;
    game.process_trade_deals();
    assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 20.0);
    assert_eq!(game.strategic_stockpile(1, crate::name!("oil")), 10.0);
}

/// A city-state's Mine on Coal brings it Coal from the turn its Suzerain can
/// see Coal, whatever it has learned itself. Nobody else's discovery counts.
#[test]
fn a_city_state_works_what_its_suzerain_has_discovered() {
    let mut game = Game::new_full(2, 40, 26, 84_061, 200, 1, false);
    let state = (game.players.iter())
        .find(|player| player.is_city_state() && !player.is_free_city)
        .map(|player| player.id)
        .unwrap();
    let city = match game.player_city_ids(state).first() {
        Some(city) => *city,
        None => {
            let settler = game.player_unit_ids(state)[0];
            game.found_city_for(state, game.units[&settler].pos, None);
            game.player_city_ids(state)[0]
        }
    };
    let coal = crate::name!("coal");
    let site = (game.cities[&city].owned_tiles.iter().copied())
        .find(|pos| *pos != game.cities[&city].pos)
        .unwrap();
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("plains");
    tile.hills = true;
    tile.feature = None;
    tile.resource = Some(coal);
    tile.improvement = Some(crate::name!("mine"));
    tile.pillaged = false;
    let rate = |game: &Game| game.strategic_resource_rate(state, "coal");
    let reveals = game.rules.resources[&coal].tech.unwrap();

    game.players[0].techs.insert(reveals);
    assert!(!game.resource_visible_to(state, coal));
    assert_eq!(rate(&game), 0.0, "no Suzerain");
    game.players[1].envoys.push((state, 3));
    assert_eq!(rate(&game), 0.0, "a Suzerain that has not found it");
    game.players[0].envoys.push((state, 4));
    assert!(game.resource_visible_to(state, coal));
    assert!(rate(&game) > 0.0);
    assert!(!game.resource_visible_to(1, coal), "a rival learns nothing");
}

/// The rate asked alone and asked with another kind, which is a batch.
fn rate_both_ways(game: &Game, resource: &str) -> f64 {
    let alone = game.strategic_resource_rate(0, resource);
    let asked = [Name::new(resource), crate::name!("horses")];
    let batch = game.modeled_strategic_resource_rates_batch(0, &asked);
    assert_eq!(batch[0].1, alone, "{resource} asked with another");
    alone
}

/// `a11900` in the installed library adds up all that one source brings and
/// doubles the sum for Canada's cold ground.
#[test]
fn a_cold_source_doubles_a_cards_unit_too() {
    let mut game = strategic_game();
    let at = resource_tile(&game, 0);
    set_resource_tile(&mut game, at, "iron", "mine", false);
    let card = crate::name!("equestrian_orders");
    game.players[0].policies.insert(card);
    for (civ, terrain, rate) in [
        ("Rome", "tundra", 3.0),
        ("Canada", "plains", 3.0),
        ("Canada", "tundra", 6.0),
        ("Canada", "snow", 6.0),
    ] {
        game.players[0].civ = civ.to_string();
        game.map.tiles.get_mut(&at).unwrap().terrain = Name::new(terrain);
        assert_eq!(rate_both_ways(&game, "iron"), rate, "{civ} on {terrain}");
    }
}

/// The same function counts a source under a district as it does an improved
/// one, for the source itself and for all that is paid by the source.
#[test]
fn a_source_under_a_district_brings_what_an_improved_one_does() {
    let mut game = strategic_game();
    let city = game.player_city_ids(0)[0];
    let site = install_test_district(&mut game, city, "holy_site");
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.resource = Some(crate::name!("iron"));
    tile.improvement = None;
    assert_eq!(rate_both_ways(&game, "iron"), 2.0);
    let card = crate::name!("equestrian_orders");
    game.players[0].policies.insert(card);
    assert_eq!(rate_both_ways(&game, "iron"), 3.0);
    game.players[0].government = Some("corporate_libertarianism".to_string());
    assert_eq!(rate_both_ways(&game, "iron"), 4.0);
}

#[test]
fn league_military_engineers_need_one_intact_barracks_or_stable_family() {
    use crate::setup::BaseRuleset;
    let unit = crate::name!("military_engineer");
    let item = Item::Unit { unit };
    for rules in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let mut base = Game::new_with(GameOptions {
            base_ruleset: rules,
            barbarians: false,
            ..GameOptions::new(2, 36, 24, 591106, 250, 0)
        });
        let capital = base
            .units
            .values()
            .find(|u| u.owner == 0 && u.kind == "settler")
            .unwrap()
            .pos;
        for id in base.units.keys().copied().collect::<Vec<_>>() {
            base.remove_unit(id);
        }
        let cid = base.found_city_for(0, capital, None);
        assert!(base.purchase_slot_open(&base.cities[&cid], unit));
        let league = rules.uses_bbg();
        base.players[0].gold = 3_000.0;
        base.players[0].techs.insert(crate::name!("engineering"));
        let offered = |g: &Game, expected| {
            assert_eq!(g.can_produce(0, cid, &item), expected);
            assert_eq!(g.can_train(0, cid)(unit), expected);
            assert_eq!(
                g.unit_purchase_cost(0, cid, "military_engineer", "gold")
                    .is_some(),
                expected,
                "{rules:?} {:?}",
                g.cities[&cid].buildings
            );
        };
        offered(&base, false);
        for building in ["barracks", "basilikoi_paides", "stable", "ordu", "armory"] {
            let mut g = base.clone();
            let here = Name::new(building);
            g.cities.get_mut(&cid).unwrap().buildings.push(here);
            let entitled = league == (building != "armory");
            offered(&g, league && entitled);
            g.players[0]
                .techs
                .insert(crate::name!("military_engineering"));
            offered(&g, entitled);
            if !entitled {
                continue;
            }
            g.clone()
                .do_buy(0, cid, "military_engineer", "gold")
                .unwrap();
            let city = g.cities.get_mut(&cid).unwrap();
            city.queue = vec![item.clone()];
            city.pillaged_buildings.insert(here);
            g.stop_work_on_pillaged_ground(cid);
            assert!(g.cities[&cid].queue.is_empty());
            offered(&g, false);
            g.cities.get_mut(&cid).unwrap().pillaged_buildings.clear();
            offered(&g, true);
        }
    }
}
