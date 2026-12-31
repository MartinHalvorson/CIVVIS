use super::*;

fn power_game() -> (Game, u32) {
    power_game_beside(0)
}

fn power_game_beside(city_states: usize) -> (Game, u32) {
    let mut game = Game::new_full(1, 30, 20, 880_144, 120, city_states, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.found_city_for(0, game.units[&settler].pos, None);
    game.players[0].techs = game.rules.techs.keys().cloned().collect();
    let city = game.player_city_ids(0)[0];
    for position in game.cities[&city].owned_tiles.clone() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
    }
    (game, city)
}

fn install_power_plant(game: &mut Game, city: u32, plant: &str) {
    let position = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != game.cities[&city].pos)
        .unwrap();
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.district = Some(crate::name!("industrial_zone"));
    tile.pillaged = false;
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), position);
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(Name::new(plant));
}

#[test]
fn league_building_power_income_is_separate_from_base_yields() {
    use crate::setup::BaseRuleset;
    for base_ruleset in [
        BaseRuleset::Civ6,
        BaseRuleset::Bbg,
        BaseRuleset::CplPractice,
    ] {
        let g = Game::new_with(GameOptions {
            base_ruleset,
            barbarians: false,
            ..GameOptions::new(2, 30, 20, 880_144, 120, 0)
        });
        for (building, stock, league) in [
            ("research_lab", [0., 0., 5.], [0., 0., 3.]),
            ("stock_exchange", [0., 7., 0.], [0., 12., 0.]),
            ("food_market", [2., 0., 0.], [5., 0., 0.]),
            ("shopping_mall", [0., 2., 0.], [0., 10., 0.]),
        ] {
            let mut game = g.clone();
            game.players[0].civ = "Rome".into();
            let founder = game
                .player_unit_ids(0)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            let city = game.found_city_for(0, game.units[&founder].pos, None);
            let code = Name::new(building);
            let district = game.rules.buildings[code].district.unwrap();
            install_test_district(&mut game, city, district.as_str());
            game.cities.get_mut(&city).unwrap().buildings.push(code);
            let needed = game.city_power_demand(&game.cities[&city]);
            assert!(needed > 0.0);
            game.players[0].city_power.insert(city, needed - 1.0);
            let before = game.city_yields_before_palace(city, None);
            game.players[0].city_power.insert(city, needed);
            let powered = game.city_yields_before_palace(city, None);
            let difference = [
                powered.food - before.food,
                powered.gold - before.gold,
                powered.science - before.science,
            ];
            let expected = if base_ruleset.uses_bbg() {
                league
            } else {
                stock
            };
            assert_eq!(difference, expected, "{base_ruleset:?} {building}");
            game.players[0].city_power.insert(city, 0.0);
            assert_eq!(game.city_yields_before_palace(city, None), before);
        }
    }
}

#[test]
fn coal_is_burned_in_whole_units_and_powered_yields_stop_when_stock_runs_out() {
    let (mut game, city) = power_game();
    install_power_plant(&mut game, city, "coal_power_plant");
    install_test_district(&mut game, city, "campus");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    game.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 2.0);
    let starting_score = game.players[0].era_score;

    game.process_power(0);
    assert_eq!(game.city_power_demand(&game.cities[&city]), 3.0);
    // The city draws what it needs; the empire burns the whole unit.
    assert_eq!(game.city_power_supply(&game.cities[&city]), 3.0);
    assert!(game.city_is_powered(&game.cities[&city]));
    assert_eq!(game.strategic_stockpile(0, crate::name!("coal")), 1.0);
    assert_eq!(game.players[0].power_fuel_consumed["coal"], 1.0);
    assert_eq!(game.players[0].co2_emissions, 3_280.0);
    assert_eq!(game.players[0].era_score, starting_score + 3);
    let powered_science = game.city_yields(city).science;

    game.process_power(0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("coal")), 0.0);
    assert_eq!(game.players[0].co2_emissions, 6_560.0);
    game.process_power(0);
    assert_eq!(game.city_power_supply(&game.cities[&city]), 0.0);
    assert!(!game.city_is_powered(&game.cities[&city]));
    let unpowered_science = game.city_yields(city).science;
    let powered_bonus = 5.0 * game.amenity_yield_mult(&game.cities[&city]);
    assert!((powered_science - unpowered_science - powered_bonus).abs() < 1e-9);
}

#[test]
fn renewable_power_prevents_fuel_burn() {
    let (mut game, city) = power_game();
    install_power_plant(&mut game, city, "coal_power_plant");
    install_test_district(&mut game, city, "campus");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    let renewable_tiles: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| {
            *position != game.cities[&city].pos && game.map.tiles[position].district.is_none()
        })
        .take(2)
        .collect();
    assert_eq!(renewable_tiles.len(), 2);
    for position in renewable_tiles {
        game.map.tiles.get_mut(&position).unwrap().improvement = Some(crate::name!("solar_farm"));
    }
    game.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 1.0);

    game.process_power(0);
    assert_eq!(game.city_power_supply(&game.cities[&city]), 4.0);
    assert!(game.city_is_powered(&game.cities[&city]));
    assert_eq!(game.strategic_stockpile(0, crate::name!("coal")), 1.0);
    assert!(game.players[0].power_fuel_consumed.is_empty());
    assert_eq!(game.players[0].co2_emissions, 0.0);
}

#[test]
fn a_query_answers_every_shortage_as_if_it_were_asked_alone() {
    let (mut game, city) = power_game();
    install_power_plant(&mut game, city, "coal_power_plant");
    install_test_district(&mut game, city, "campus");
    let buildings = &mut game.cities.get_mut(&city).unwrap().buildings;
    buildings.push(crate::name!("oil_power_plant"));
    buildings.push(crate::name!("research_lab"));
    let bare: Vec<Pos> = (game.cities[&city].owned_tiles.iter().copied())
        .filter(|at| *at != game.cities[&city].pos && game.map.tiles[at].district.is_none())
        .collect();
    for (at, deposit) in bare.into_iter().zip(["iron", "coal"]) {
        let tile = game.map.tiles.get_mut(&at).unwrap();
        tile.resource = Some(Name::new(deposit));
        tile.improvement = Some(crate::name!("mine"));
    }
    game.board_written();

    let kinds = [
        "horses", "iron", "niter", "coal", "oil", "aluminum", "uranium",
    ]
    .map(Name::new);
    let shortages = |game: &Game| kinds.map(|kind| game.strategic_shortage(0, kind));
    let burnt = |game: &Game| kinds.map(|kind| game.plant_fuel_wanted(0, kind));
    let alone = (shortages(&game), burnt(&game));
    assert_eq!(alone.1, [0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0]);

    let _query = game.query_memo();
    assert_eq!((shortages(&game), burnt(&game)), alone);
    let incomes = game.memo.strategic_income.get(&0).unwrap();
    assert_eq!(incomes.len(), kinds.len());
    for (kind, income) in incomes {
        let asked = game.strategic_resource_rate(0, kind.as_str());
        assert_eq!(income, asked, "{kind}");
        let has_a_mine = ["iron", "coal"].contains(&kind.as_str());
        assert_eq!(income > 0.0, has_a_mine, "{kind}");
    }
}

#[test]
fn fuel_priority_is_efficiency_then_stockpile_then_technology() {
    let (mut game, target) = power_game();
    let target_pos = game.cities[&target].pos;
    let mut source_positions: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| {
            let distance = game.wdist(target_pos, *position);
            (3..=5).contains(&distance)
        })
        .collect();
    source_positions.sort();
    let oil_city = game.found_city_for(0, source_positions[0], Some("Oil Grid".to_string()));
    let coal_city = game.found_city_for(0, source_positions[1], Some("Coal Grid".to_string()));
    for city in game.player_city_ids(0) {
        for position in game.cities[&city].owned_tiles.clone() {
            let tile = game.map.tiles.get_mut(&position).unwrap();
            tile.resource = None;
            tile.improvement = None;
        }
    }
    install_power_plant(&mut game, target, "nuclear_power_plant");
    install_power_plant(&mut game, oil_city, "oil_power_plant");
    install_power_plant(&mut game, coal_city, "coal_power_plant");
    for district in ["campus", "commercial_hub", "theater_square", "aerodrome"] {
        install_test_district(&mut game, target, district);
    }
    game.cities.get_mut(&target).unwrap().buildings.extend([
        crate::name!("research_lab"),
        crate::name!("stock_exchange"),
        crate::name!("broadcast_center"),
        crate::name!("airport"),
    ]);
    assert_eq!(game.city_power_demand(&game.cities[&target]), 10.0);

    for (resource, amount) in [("uranium", 1.0), ("oil", 10.0), ("coal", 20.0)] {
        game.players[0]
            .strategic_resources
            .insert(Name::new(resource), amount);
    }
    game.process_power(0);
    assert_eq!(game.city_power_supply(&game.cities[&target]), 10.0);
    assert_eq!(game.players[0].power_fuel_consumed["uranium"], 1.0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 10.0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("coal")), 20.0);

    game.players[0]
        .strategic_resources
        .insert(crate::name!("uranium"), 0.0);
    game.process_power(0);
    assert_eq!(game.players[0].power_fuel_consumed["coal"], 3.0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 10.0);

    game.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 10.0);
    game.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 10.0);
    game.process_power(0);
    assert_eq!(game.players[0].power_fuel_consumed["oil"], 3.0);
    assert_eq!(game.strategic_stockpile(0, crate::name!("coal")), 10.0);
}

#[test]
fn the_empire_burns_each_fuel_once_rounded_up_to_whole_units() {
    // Two cities on one coal plant, each a fraction of a unit short: the
    // host burns the empire's draw rounded up, not each city's.
    let (mut game, plant_city) = power_game();
    install_power_plant(&mut game, plant_city, "coal_power_plant");
    let plant_pos = game.cities[&plant_city].pos;
    let second_pos = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|position| {
            let distance = game.wdist(plant_pos, *position);
            (4..=5).contains(&distance)
                && game.rules.is_passable(&game.map.tiles[position])
                && !game.rules.is_water(&game.map.tiles[position])
        })
        .min()
        .unwrap();
    let second = game.found_city_for(0, second_pos, Some("Second Grid".to_string()));
    // Five Power each: two units a city, three for the pair.
    for city in [plant_city, second] {
        install_test_district(&mut game, city, "campus");
        install_test_district(&mut game, city, "entertainment_complex");
        game.cities
            .get_mut(&city)
            .unwrap()
            .buildings
            .extend([crate::name!("research_lab"), crate::name!("stadium")]);
    }
    let demands: Vec<f64> = [plant_city, second]
        .iter()
        .map(|city| game.city_power_demand(&game.cities[city]))
        .collect();
    let per_city: f64 = demands.iter().map(|demand| (demand / 4.0).ceil()).sum();
    let pooled = (demands.iter().sum::<f64>() / 4.0).ceil();
    assert!(pooled < per_city, "{demands:?}");
    game.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 10.0);

    game.process_power(0);
    assert_eq!(game.players[0].power_fuel_consumed["coal"], pooled);
    assert_eq!(
        game.strategic_stockpile(0, crate::name!("coal")),
        10.0 - pooled
    );
    for (city, demand) in [plant_city, second].into_iter().zip(demands) {
        assert_eq!(game.city_power_supply(&game.cities[&city]), demand);
        assert!(game.city_is_powered(&game.cities[&city]));
    }
}

/// A second city of ours `steps` from the first, on open land.
fn second_city(game: &mut Game, first: u32, steps: std::ops::RangeInclusive<i32>) -> u32 {
    let from = game.cities[&first].pos;
    let at = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&at| {
            steps.contains(&game.wdist(from, at))
                && game.rules.is_passable(&game.map.tiles[&at])
                && !game.rules.is_water(&game.map.tiles[&at])
        })
        .min()
        .unwrap();
    game.found_city_for(0, at, Some("Second Grid".to_string()))
}

/// A Campus with a Research Lab: 3 Power.
fn lacks_three_power(game: &mut Game, city: u32) {
    install_test_district(game, city, "campus");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    assert_eq!(game.city_power_demand(&game.cities[&city]), 3.0);
}

#[test]
fn a_unit_of_fuel_is_shared_only_where_its_plant_reaches() {
    // Two cities, each with a coal plant of its own. Close by they round up
    // once, and out of each other's reach each rounds up alone.
    let burnt = |apart: bool| {
        let (mut game, first) = power_game();
        let steps = if apart { 12..=14 } else { 4..=5 };
        let second = second_city(&mut game, first, steps);
        for city in [first, second] {
            install_power_plant(&mut game, city, "coal_power_plant");
        }
        for city in [first, second] {
            lacks_three_power(&mut game, city);
            install_test_district(&mut game, city, "entertainment_complex");
            game.cities
                .get_mut(&city)
                .unwrap()
                .buildings
                .push(crate::name!("stadium"));
        }
        game.players[0]
            .strategic_resources
            .insert(crate::name!("coal"), 10.0);
        game.process_power(0);
        for city in [first, second] {
            assert!(game.city_is_powered(&game.cities[&city]));
        }
        let lacking: Vec<f64> = [first, second]
            .iter()
            .map(|city| game.city_power_demand(&game.cities[city]))
            .collect();
        (lacking, game.players[0].power_fuel_consumed["coal"])
    };
    let (together, apart) = (burnt(false), burnt(true));
    assert_eq!(together.0, apart.0);
    let one_grid = (together.0.iter().sum::<f64>() / 4.0).ceil();
    let two_grids: f64 = apart.0.iter().map(|power| (power / 4.0).ceil()).sum();
    assert!(one_grid < two_grids);
    assert_eq!((together.1, apart.1), (one_grid, two_grids));
}

/// Burn `coal` for the empire and read what each of `cities` was given.
fn given(game: &mut Game, coal: f64, cities: &[u32]) -> Vec<f64> {
    game.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), coal);
    game.process_power(0);
    cities
        .iter()
        .map(|city| game.city_power_supply(&game.cities[city]))
        .collect()
}

/// civvis-t12-20261222T121758Z turns 196 to 212 and 173 more turns short of
/// coal: a plant serves its own city, then the others in city order.
#[test]
fn a_short_plant_serves_its_own_city_and_then_in_city_order() {
    let (mut game, first) = power_game();
    let second = second_city(&mut game, first, 4..=5);
    install_power_plant(&mut game, second, "coal_power_plant");
    for city in [first, second] {
        lacks_three_power(&mut game, city);
    }
    // The second city has the plant. One Power of its unit is left over.
    assert_eq!(given(&mut game, 1.0, &[first, second]), [1.0, 3.0]);
    assert_eq!(given(&mut game, 2.0, &[first, second]), [3.0, 3.0]);
    // With a plant in each, the first city's burns first.
    install_power_plant(&mut game, first, "coal_power_plant");
    assert_eq!(given(&mut game, 1.0, &[first, second]), [3.0, 1.0]);
}

/// civvis-t12-20261222T123730Z-cont1 turns 191 to 201: 7 coal made 29 Power
/// while Magnus's city drew on the plants and 28 once it did not.
#[test]
fn magnus_adds_power_to_a_unit_burnt_for_his_own_city() {
    let (mut game, first) = power_game();
    let second = second_city(&mut game, first, 4..=5);
    install_power_plant(&mut game, first, "coal_power_plant");
    lacks_three_power(&mut game, second);
    install_test_district(&mut game, second, "commercial_hub");
    let buildings = &mut game.cities.get_mut(&second).unwrap().buildings;
    buildings.push(crate::name!("stock_exchange"));
    assert!(game.city_power_demand(&game.cities[&second]) > 5.0);
    let mut sits_in = |city: u32| {
        game.turn = 10;
        game.players[0].governor_roster.insert(
            "magnus".to_string(),
            GovernorState {
                city: Some(city),
                assigned_turn: 0,
                disabled_until: 0,
                promotions: ["industrialist".to_string()].into_iter().collect(),
            },
        );
        game.sync_governor_cities(0);
        given(&mut game, 1.0, &[second])
    };
    // Beside the plant he adds nothing to what another city draws.
    assert_eq!(sits_in(first), [4.0]);
    assert_eq!(sits_in(second), [5.0]);
}

/// civvis-t12-20261222T183345Z turn 159: Mexico City's suzerain powered
/// Vimayapura from plants 7 and 8 tiles off. civvis-t12-20261222T101856Z turn
/// 163: the plant Tesla retired at powered Mtskheta at 9.
#[test]
fn mexico_city_and_tesla_carry_a_plants_power_three_tiles_farther() {
    let (mut game, first) = power_game_beside(1);
    install_power_plant(&mut game, first, "coal_power_plant");
    let zone = game
        .city_district_family_position(&game.cities[&first], crate::name!("industrial_zone"))
        .unwrap();
    let at = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&at| {
            (7..=9).contains(&game.wdist(zone, at))
                && game.rules.is_passable(&game.map.tiles[&at])
                && !game.rules.is_water(&game.map.tiles[&at])
        })
        .min()
        .unwrap();
    let far = game.found_city_for(0, at, Some("Far Grid".to_string()));
    lacks_three_power(&mut game, far);
    assert_eq!(given(&mut game, 5.0, &[far]), [0.0]);
    assert_eq!(game.reachable_fuel_power(&game.cities[&far]), 0.0);

    let mut tesla = game.clone();
    tesla
        .cities
        .get_mut(&first)
        .unwrap()
        .keepsakes
        .industry_reach = 3;
    assert_eq!(given(&mut tesla, 5.0, &[far]), [3.0]);
    assert_eq!(tesla.players[0].power_fuel_consumed["coal"], 1.0);
    assert_eq!(tesla.reachable_fuel_power(&tesla.cities[&far]), 16.0);

    let minor = game
        .players
        .iter()
        .find(|player| player.is_city_state())
        .expect("a city-state")
        .id;
    game.players[minor].civ = "Mexico City".to_string();
    game.players[0].envoys.retain(|entry| entry.0 != minor);
    game.players[0].envoys.push((minor, 3));
    assert_eq!(game.suzerain_of(minor), Some(0));
    assert_eq!(given(&mut game, 5.0, &[far]), [3.0]);
}

#[test]
fn a_unit_of_fuel_emits_twice_as_much_on_online_speed() {
    // The host's climate screen: 6.56 points a coal in a plant, and one Oil
    // unit 3.92 every other turn.
    let emitted = |speed: GameSpeed| {
        let (mut game, city) = power_game();
        game.game_speed = speed;
        install_power_plant(&mut game, city, "coal_power_plant");
        lacks_three_power(&mut game, city);
        game.players[0]
            .strategic_resources
            .insert(crate::name!("coal"), 1.0);
        game.process_power(0);
        let plant = game.players[0].co2_emissions;
        let (mut game, city) = power_game();
        game.game_speed = speed;
        game.players[0]
            .techs
            .remove(&Name::new("advanced_power_cells"));
        game.spawn_unit("infantry", 0, game.cities[&city].pos);
        for _ in 0..2 {
            game.players[0]
                .strategic_resources
                .insert(crate::name!("oil"), 1.0);
            game.process_strategic_resources(0);
        }
        (plant, game.players[0].co2_emissions)
    };
    assert_eq!(emitted(GameSpeed::Standard), (3_280.0, 1_960.0));
    assert_eq!(emitted(GameSpeed::Online), (6_560.0, 3_920.0));
}

#[test]
fn a_short_stockpile_powers_what_its_whole_units_cover() {
    // One unit of coal is four Power for the empire, however many cities
    // draw on it.
    let (mut game, city) = power_game();
    install_power_plant(&mut game, city, "coal_power_plant");
    for district in ["campus", "commercial_hub"] {
        install_test_district(&mut game, city, district);
    }
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("research_lab"), crate::name!("stock_exchange")]);
    let demand = game.city_power_demand(&game.cities[&city]);
    assert!(demand > 4.0, "{demand}");
    game.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 1.0);

    game.process_power(0);
    assert_eq!(game.city_power_supply(&game.cities[&city]), 4.0);
    assert!(!game.city_is_powered(&game.cities[&city]));
    assert_eq!(game.strategic_stockpile(0, crate::name!("coal")), 0.0);
    assert_eq!(game.players[0].power_fuel_consumed["coal"], 1.0);
}

#[test]
fn carbon_recapture_reduces_lifetime_emissions_below_zero_and_awards_favor() {
    let (mut game, city) = power_game();
    install_power_plant(&mut game, city, "coal_power_plant");
    game.players[0]
        .civics
        .insert(crate::name!("global_warming_mitigation"));
    game.players[0].co2_emissions = 20_000.0;
    game.players[0].diplomatic_favor = 7.0;
    let project = Item::Project {
        project: crate::name!("carbon_recapture"),
    };

    assert!(game.can_produce(0, city, &project));
    assert_eq!(game.item_cost(&project), 400.0);
    assert!(game.complete_item(0, city, &project));
    assert_eq!(game.players[0].co2_emissions, -30_000.0);
    assert_eq!(game.players[0].diplomatic_favor, 37.0);
    assert_eq!(game.players[0].counters["project:carbon_recapture"], 1);

    assert!(game.complete_item(0, city, &project));
    assert_eq!(game.players[0].co2_emissions, -80_000.0);
    assert_eq!(game.players[0].diplomatic_favor, 67.0);
    assert_eq!(game.players[0].counters["project:carbon_recapture"], 2);
}

#[test]
fn unit_fuel_upkeep_emits_half_the_plant_rate_and_advanced_cells_halves_it() {
    let (mut game, city) = power_game();
    game.players[0]
        .techs
        .remove(&Name::new("advanced_power_cells"));
    game.spawn_unit("infantry", 0, game.cities[&city].pos);
    let total_after = |game: &mut Game, turns: u32| {
        for _ in 0..turns {
            game.players[0]
                .strategic_resources
                .insert(crate::name!("oil"), 1.0);
            game.process_strategic_resources(0);
            assert_eq!(game.strategic_stockpile(0, crate::name!("oil")), 0.0);
        }
        game.players[0].co2_emissions
    };

    // Two turns make a whole Oil, and nothing is counted for the half.
    assert_eq!(total_after(&mut game, 1), 0.0);
    assert_eq!(total_after(&mut game, 1), 1_960.0);

    game.players[0]
        .techs
        .insert(crate::name!("advanced_power_cells"));
    assert_eq!(total_after(&mut game, 3), 1_960.0);
    assert_eq!(total_after(&mut game, 1), 3_920.0);
}

#[test]
fn a_turns_pollution_above_the_average_reduces_favor_and_is_capped_at_twenty() {
    let (mut game, _) = power_game();
    for _ in 0..5 {
        let id = game.players.len();
        game.players
            .push(Player::new(id, &format!("Rival {id}"), false));
    }
    let rival = game.players.len() - 1;
    let penalty = |game: &mut Game, ours: f64, theirs: f64| {
        game.players[0].co2_this_turn = ours * Game::CO2_PER_POINT;
        game.players[rival].co2_this_turn = theirs * Game::CO2_PER_POINT;
        game.carbon_favor_penalty(0)
    };
    // Rows of six-player logs where nobody else emitted yet.
    for (ours, favor) in [
        (6.0, 1.0),
        (7.0, 2.0),
        (13.0, 3.0),
        (14.0, 4.0),
        (19.0, 5.0),
        (27.0, 7.0),
    ] {
        assert_eq!(penalty(&mut game, ours, 0.0), favor, "{ours} points");
    }
    assert_eq!(
        penalty(&mut game, 39.0, 6.0),
        10.0,
        "a rival's share counts"
    );
    assert_eq!(game.carbon_favor_penalty(rival), 0.0, "below the average");
    assert_eq!(penalty(&mut game, 200.0, 0.0), 20.0, "at most 20");

    // The lifetime total is not what is charged.
    game.players[0].co2_emissions = 900_000.0;
    assert_eq!(penalty(&mut game, 0.0, 0.0), 0.0);
    // A fallen civilization still divides, and no longer emits.
    game.players[rival].alive = false;
    assert_eq!(penalty(&mut game, 26.0, 60.0), 7.0);
}

#[test]
fn climate_phases_are_map_scaled_irreversible_and_save_stable() {
    let (mut game, _) = power_game();
    assert!(game
        .map
        .tiles
        .values()
        .any(|tile| (1..=3).contains(&tile.coastal_lowland)));
    assert!(game
        .map
        .tiles
        .values()
        .all(|tile| tile.coastal_lowland <= 3));

    game.players[0].co2_emissions = 750_000.0;
    assert_eq!(game.co2_per_climate_point(), 250_000.0);
    assert_eq!(game.climate_points(), 3);
    game.process_climate();
    assert_eq!(game.climate_phase, 1, "the sea rises once a turn");
    game.process_climate();
    assert_eq!(game.climate_phase, 2);
    game.process_climate();
    assert_eq!(game.climate_phase, 2);

    game.players[0].co2_emissions = -100_000.0;
    game.process_climate();
    assert_eq!(game.climate_phase, 2, "climate phases never reverse");

    let saved = serde_json::to_string(&game).unwrap();
    let restored: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.climate_phase, 2);
    assert_eq!(restored.climate_points(), 0);
    assert!(restored
        .map
        .tiles
        .values()
        .any(|tile| tile.coastal_lowland > 0 || tile.submerged));
}

#[test]
fn lowland_bands_flood_then_submerge_while_barriers_restore_and_protect() {
    let (mut game, city) = power_game();
    for tile in game.map.tiles.values_mut() {
        tile.coastal_lowland = 0;
        tile.flooded = false;
        tile.submerged = false;
    }
    let positions: Vec<Pos> = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != game.cities[&city].pos)
        .take(3)
        .collect();
    assert_eq!(positions.len(), 3);
    for (index, position) in positions.iter().copied().enumerate() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.pillaged = false;
        tile.district = None;
        tile.wonder = None;
        tile.coastal_lowland = index as u8 + 1;
    }
    game.cities.get_mut(&city).unwrap().pop = 10;
    assert!(game
        .valid_improvements(0, positions[0])
        .contains(&crate::name!("farm")));
    assert!(game
        .district_sites(city, crate::name!("campus"))
        .contains(&positions[0]));
    game.map.tiles.get_mut(&positions[0]).unwrap().improvement = Some(crate::name!("farm"));

    game.apply_climate_phase(2);
    assert!(game.map.tiles[&positions[0]].flooded);
    assert!(game.map.tiles[&positions[0]].pillaged);
    assert!(game.valid_improvements(0, positions[0]).is_empty());
    assert!(!game
        .district_sites(city, crate::name!("campus"))
        .contains(&positions[0]));
    assert_eq!(
        game.player_tile_yields(0, positions[0], &game.map.tiles[&positions[0]]),
        Yields::default()
    );
    assert!(!game.map.tiles[&positions[1]].flooded);

    game.climate_phase = 2;
    game.players[0].techs.insert(crate::name!("computers"));
    let barrier = Item::Building {
        building: crate::name!("flood_barrier"),
    };
    // Three tiles at the third sea level.
    assert_eq!(game.item_cost_for_city(0, city, &barrier), 720.0);
    assert!(game.complete_item(0, city, &barrier));
    assert!(!game.map.tiles[&positions[0]].flooded);
    assert!(!game.map.tiles[&positions[0]].pillaged);
    game.map.tiles.get_mut(&positions[0]).unwrap().improvement = None;
    assert!(game
        .valid_improvements(0, positions[0])
        .contains(&crate::name!("farm")));

    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .retain(|building| building != "flood_barrier");
    game.apply_climate_phase(4);
    assert!(game.map.tiles[&positions[0]].submerged);
    assert_eq!(game.map.tiles[&positions[0]].terrain, "coast");
    assert!(game.map.tiles[&positions[0]].improvement.is_none());
    // The host still charges for the tile the sea has taken.
    assert_eq!(game.item_cost_for_city(0, city, &barrier), 720.0);

    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("flood_barrier"));
    game.apply_climate_phase(6);
    assert!(!game.map.tiles[&positions[1]].submerged);
}

#[test]
fn the_sea_leaves_a_city_center_alone() {
    let (mut game, city) = power_game();
    let center = game.cities[&city].pos;
    game.map.tiles.get_mut(&center).unwrap().coastal_lowland = 1;
    game.cities.get_mut(&city).unwrap().pop = 10;
    game.apply_climate_phase(2);
    game.apply_climate_phase(4);
    let tile = &game.map.tiles[&center];
    assert!(!tile.flooded && !tile.submerged && !tile.pillaged);
    assert_eq!(game.cities[&city].pop, 10);

    game.mirror_set_climate_phase(7);
    assert!(!game.map.tiles[&center].flooded);
}

#[test]
fn submergence_drops_active_or_banked_land_district_work() {
    for parked in [false, true] {
        let (mut game, city) = power_game();
        let center = game.cities[&city].pos;
        let at = game
            .nbrs(center)
            .into_iter()
            .find(|pos| game.cities[&city].owned_tiles.contains(pos))
            .expect("the capital owns a neighboring plot");
        let tile = game.map.tiles.get_mut(&at).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.coastal_lowland = 1;
        tile.flooded = false;
        tile.submerged = false;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = Some(city);
        let campus = Item::District {
            district: crate::name!("campus"),
            pos: at,
        };
        let granary = Item::Building {
            building: crate::name!("granary"),
        };
        let campus_key = Game::item_progress_key(&campus);
        let granary_key = Game::item_progress_key(&granary);
        game.apply(
            0,
            &Action::Produce {
                city,
                item: campus.clone(),
            },
        )
        .unwrap();
        game.cities.get_mut(&city).unwrap().production = 63.0;
        if parked {
            game.apply(
                0,
                &Action::Produce {
                    city,
                    item: granary.clone(),
                },
            )
            .unwrap();
            game.cities.get_mut(&city).unwrap().production = 12.0;
            assert_eq!(game.cities[&city].production_progress[&campus_key], 63.0);
        } else {
            let queue = game.cities.get_mut(&city).unwrap();
            queue.queue.push(granary.clone());
            queue.production_progress.insert(granary_key, 12.0);
        }
        game.apply_climate_phase(2);
        assert!(game.map.tiles[&at].flooded);
        assert!(game.map.tiles[&at].district_foundation.is_some());
        game.apply_climate_phase(4);
        assert!(game.map.tiles[&at].submerged);
        assert!(game.map.tiles[&at].district_foundation.is_none());
        assert!(!game.can_produce(0, city, &campus));
        assert_eq!(game.cities[&city].queue.as_slice(), &[granary]);
        assert_eq!(game.cities[&city].production, 12.0);
        assert!(!game.cities[&city]
            .production_progress
            .contains_key(&campus_key));
    }
}

/// Self-play seed 21: the sea took the Forbidden City at turn 282, and Greece
/// went on with eight cards in seven places.
#[test]
fn a_card_goes_with_the_wonder_the_sea_takes() {
    let (mut game, city) = power_game();
    for tile in game.map.tiles.values_mut() {
        tile.coastal_lowland = 0;
        tile.submerged = false;
    }
    let center = game.cities[&city].pos;
    let shore = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| *at != center && game.map.tiles[at].district.is_none())
        .unwrap();
    let wonder = crate::name!("forbidden_city");
    let tile = game.map.tiles.get_mut(&shore).unwrap();
    tile.coastal_lowland = 1;
    tile.wonder = Some(wonder);
    let built = game.cities.get_mut(&city).unwrap();
    built.wonders.insert(wonder, shore);
    game.players[0].government = Some("monarchy".to_string());
    let mut deck = NameSet::new();
    for card in game.rules.policies.keys() {
        deck.insert(*card);
        if !game.policies_fit(0, &deck) {
            deck.remove(card);
        }
    }
    let held = deck.len();
    game.players[0].policies = deck;

    game.apply_climate_phase(4);
    assert!(game.map.tiles[&shore].submerged);
    assert!(!game.cities[&city].wonders.contains_key(&wonder));
    assert_eq!(game.players[0].policies.len(), held - 1);
    assert!(game.policies_fit(0, &game.players[0].policies));
}

#[test]
fn only_a_major_civilization_needs_power() {
    let (mut game, city) = power_game();
    install_power_plant(&mut game, city, "coal_power_plant");
    install_test_district(&mut game, city, "campus");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    let coal = crate::name!("coal");
    game.players[0].strategic_resources.insert(coal, 5.0);
    game.process_power(0);
    assert_eq!(game.city_power_demand(&game.cities[&city]), 3.0);
    assert_eq!(game.strategic_stockpile(0, coal), 4.0);

    // The same city as a city-state's: no demand, no coal, and lit.
    game.players[0].is_minor = true;
    game.players[0].strategic_resources.insert(coal, 5.0);
    game.process_power(0);
    assert_eq!(game.city_power_demand(&game.cities[&city]), 0.0);
    assert_eq!(game.strategic_stockpile(0, coal), 5.0);
    assert!(game.city_is_powered(&game.cities[&city]));
}

/// Buildings that need Power count only while they and their district stand.
/// The others never count, and each laser station a city built adds its own.
#[test]
fn a_citys_demand_counts_what_stands_and_its_own_laser_stations() {
    let (mut game, city) = power_game();
    install_test_district(&mut game, city, "campus");
    let lab = crate::name!("research_lab");
    let broadcast = crate::name!("broadcast_center");
    let edit =
        |game: &mut Game, with: &dyn Fn(&mut City)| with(game.cities.get_mut(&city).unwrap());
    edit(&mut game, &|city| {
        for name in ["monument", "library", "university"] {
            city.buildings.push(Name::new(name));
        }
        city.buildings.push(lab);
        // No Theater Square stands for this one.
        city.buildings.push(broadcast);
    });
    let demand = |game: &Game| game.city_power_demand(&game.cities[&city]);
    let needs = game.rules.buildings[&lab].power;
    assert!(needs > 0.0 && game.rules.buildings[&broadcast].power > 0.0);
    assert_eq!(demand(&game), needs);

    edit(&mut game, &|city| {
        city.pillaged_buildings.insert(lab);
    });
    assert_eq!(demand(&game).to_bits(), 0.0_f64.to_bits());

    let counters = &mut game.players[0].counters;
    counters.insert("project:terrestrial_laser_station".to_string(), 2);
    counters.insert(terrestrial_laser_key(city), 2);
    assert_eq!(demand(&game), 2.0 * TERRESTRIAL_LASER_POWER);
    let read_back: Counters =
        serde_json::from_str(&serde_json::to_string(&game.players[0].counters).unwrap()).unwrap();
    game.players[0].counters = read_back;
    assert_eq!(demand(&game), 2.0 * TERRESTRIAL_LASER_POWER);
}
