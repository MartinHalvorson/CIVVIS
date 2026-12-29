use super::*;

fn project_game() -> (Game, u32, Vec<Pos>) {
    let mut game = Game::new_full(1, 24, 16, 774_255, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.found_city_for(0, game.units[&settler].pos, None);
    let city = game.player_city_ids(0)[0];
    let positions = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .filter(|position| *position != game.cities[&city].pos)
        .collect();
    (game, city, positions)
}

fn install_district(game: &mut Game, city: u32, position: Pos, district: &str) {
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.district = Some(Name::new(district));
    tile.pillaged = false;
    game.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(Name::new(district), position);
}

#[cfg(any())]
fn stock_district_projects_scale_cost_and_completion_points_with_tree_progress() {
    let mut game = Game::new_full(1, 24, 16, 774_251, 120, 0, false);
    let project = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    assert_eq!(game.item_cost_for(0, &project), 25.0);
    for technology in game.rules.techs.keys().take(5).cloned().collect::<Vec<_>>() {
        game.players[0].techs.insert(technology);
    }
    assert_eq!(game.game_progress_ratio(0), 0.06);
    assert_eq!(game.item_cost_for(0, &project), 46.0);

    game.players[0].techs = game.rules.techs.keys().cloned().collect();
    assert_eq!(game.item_cost_for(0, &project), 375.0);
    assert_eq!(
        game.item_cost_for(
            0,
            &Item::Project {
                project: crate::name!("launch_earth_satellite")
            }
        ),
        900.0,
        "fixed city projects must not inherit district-project scaling"
    );

    let (mut completion, city, positions) = project_game();
    install_district(&mut completion, city, positions[0], "campus");
    let before = completion.players[0]
        .gpp
        .get("scientist")
        .copied()
        .unwrap_or(0.0);
    assert!(completion.complete_item(0, city, &project));
    assert_eq!(completion.players[0].gpp["scientist"] - before, 10.0);
}

/// The game's menu has 114 for a district project at 58% of the leading tree on Online
/// speed, 12.5 times 9.12. At no step of the tree does a fraction of a percent go missing.
#[cfg(any())]
fn a_district_project_costs_the_whole_number_at_every_percent() {
    let mut game = Game::new_full(1, 24, 16, 774_252, 120, 0, false);
    let project = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    let technologies: Vec<_> = game.rules.techs.keys().cloned().collect();
    for (known, technology) in technologies.iter().enumerate() {
        let percent = 100 * known / technologies.len();
        assert_eq!(game.game_progress_percent(0), percent as f64);
        let cost = game.item_cost_for(0, &project);
        assert_eq!(cost, (25 * (100 + 14 * percent) / 100) as f64, "{percent}%");
        for (class, points) in game.project_completion_gpp_awards(0, "campus_research_grants") {
            assert_eq!(points, (10 * (100 + 7 * percent) / 100) as f64, "{class}");
        }
        game.players[0].techs.insert(*technology);
    }
}

/// A finished project pays one whole number: 16 of 17 logged awards under
/// Classical Republic, all 7 under the Patronage resolution and 15 of 18 in a
/// city with Pingala's Grants were the bare award.
#[cfg(any())]
fn nothing_raises_what_a_finished_district_project_pays() {
    let (mut game, city, positions) = project_game();
    install_district(&mut game, city, positions[0], "campus");
    game.players[0].government = Some("classical_republic".to_string());
    let expires = game.turn + 30;
    game.active_congress_effects
        .push(crate::game::CongressEffect {
            resolution: "patronage".to_string(),
            outcome: "A".to_string(),
            target: "scientist".to_string(),
            expires,
        });
    let paid = game.project_completion_gpp_awards(0, "campus_research_grants");
    assert_eq!(paid["scientist"], 10.0);
    let before = game.players[0].gpp.get("scientist").copied();
    assert!(game.complete_item(
        0,
        city,
        &Item::Project {
            project: crate::name!("campus_research_grants"),
        }
    ));
    let after = game.players[0].gpp["scientist"];
    assert_eq!(after - before.unwrap_or(0.0), 10.0);
}

/// `PROJECT_CARNIVAL` and `PROJECT_WATER_CARNIVAL`: Brazil's alone, worked in
/// either of its two districts, an Amenity while it runs and five classes'
/// points when it ends.
#[cfg(any())]
fn brazil_holds_a_carnival_in_its_own_entertainment_districts() {
    let carnival = Item::Project {
        project: crate::name!("carnival"),
    };
    for (civ, district, held) in [
        ("Brazil", "street_carnival", true),
        ("Brazil", "copacabana", true),
        ("Brazil", "campus", false),
        ("Rome", "entertainment_complex", false),
        ("Rome", "water_park", false),
    ] {
        let (mut game, city, positions) = project_game();
        game.players[0].civ = civ.to_string();
        install_district(&mut game, city, positions[0], district);
        assert_eq!(
            game.can_produce(0, city, &carnival),
            held,
            "{civ}, {district}"
        );
        if !held {
            continue;
        }
        let idle = game.city_local_amenities(&game.cities[&city]);
        game.cities.get_mut(&city).unwrap().queue = vec![carnival.clone()];
        let running = game.city_local_amenities(&game.cities[&city]);
        assert_eq!(running, idle + 1);
        game.players[0].gpp.clear();
        assert!(game.complete_item(0, city, &carnival));
        for kind in ["engineer", "merchant", "writer", "artist", "musician"] {
            assert_eq!(game.players[0].gpp[kind], 5.0, "{kind}");
        }
        assert_eq!(game.players[0].gpp.len(), 5);
    }
}

#[cfg(any())]
fn district_projects_convert_live_production_and_stop_when_the_district_is_pillaged() {
    let (mut game, city, positions) = project_game();
    install_district(&mut game, city, positions[0], "campus");
    let project = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    assert!(game.can_produce(0, city, &project));
    let base = game.city_yields(city);
    game.cities.get_mut(&city).unwrap().queue = vec![project.clone()];
    // The conversion is a city yield (the host lists "+N from Campus
    // Research Grants" in the city's own ledger), so `city_yields` carries
    // it while the project runs, and turn processing pays exactly that.
    let running = game.city_yields(city);
    assert!(
        (running.science - base.science - 38.0 / 256.0 * base.production).abs() < 1e-9,
        "15%, in whole 256ths, of the Production rate as Science: {} -> {}",
        base.science,
        running.science
    );
    let observed = game.process_city(0, city);
    assert!((observed.science - running.science).abs() < 1e-9);

    game.cities.get_mut(&city).unwrap().production = 0.0;
    game.map.tiles.get_mut(&positions[0]).unwrap().pillaged = true;
    assert!(!game.can_produce(0, city, &project));
    // The order goes, and the city keeps the turn for its next one.
    let stopped = game.process_city(0, city);
    assert!(game.cities[&city].queue.is_empty());
    assert!((game.cities[&city].production - stopped.production).abs() < 1e-9);
    assert_eq!(stopped.science, game.city_yields(city).science);
}

#[cfg(any())]
fn city_states_cannot_run_ordinary_district_projects() {
    let (mut game, city, positions) = project_game();
    install_district(&mut game, city, positions[0], "campus");
    install_district(&mut game, city, positions[1], "entertainment_complex");
    game.players[0].is_minor = true;
    let grants = Item::Project {
        project: crate::name!("campus_research_grants"),
    };
    let loyalty = Item::Project {
        project: crate::name!("bread_and_circuses"),
    };

    assert!(!game.can_produce(0, city, &grants));
    assert!(!game.can_produce(0, city, &loyalty));
    game.players[0].is_barbarian = true;
    assert!(!game.can_produce(0, city, &grants));
}

#[cfg(any())]
fn industrial_zone_logistics_supplies_full_power_without_burning_fuel() {
    let (mut game, city, positions) = project_game();
    install_district(&mut game, city, positions[0], "industrial_zone");
    install_district(&mut game, city, positions[1], "campus");
    game.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("factory"), crate::name!("research_lab")]);
    let unpowered_science = game.city_yields(city).science;
    game.cities.get_mut(&city).unwrap().queue = vec![Item::Project {
        project: crate::name!("industrial_zone_logistics"),
    }];
    let running_science = game.city_yields(city).science;
    game.process_power(0);
    let demand = game.city_power_demand(&game.cities[&city]);
    assert!(demand > 0.0);
    assert_eq!(game.city_power_supply(&game.cities[&city]), demand);
    assert!(game.city_is_powered(&game.cities[&city]));
    assert!(
        (running_science - unpowered_science - 5.0 * game.amenity_yield_mult(&game.cities[&city]))
            .abs()
            < 1e-9,
        "a running full-power project must power building yields before turn processing"
    );
    assert!(game.players[0].power_fuel_consumed.is_empty());

    game.map.tiles.get_mut(&positions[0]).unwrap().pillaged = true;
    game.process_power(0);
    assert!(!game.city_is_powered(&game.cities[&city]));
}

#[cfg(any())]
fn bread_and_circuses_projects_pressure_from_either_entertainment_district() {
    let mut game = Game::new_full(2, 24, 16, 774_259, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let source = game.found_city_for(0, game.units[&settler].pos, None);
    let source_pos = game.cities[&source].pos;
    let target_pos = game
        .wdisk(source_pos, 6)
        .into_iter()
        .filter(|position| game.wdist(source_pos, *position) >= 3)
        .find(|position| game.city_at(*position).is_none())
        .unwrap();
    let target = game.found_city_for(1, target_pos, Some("Pressure Target".to_string()));
    // Only a civilization that has met a city's owner presses on it.
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let district = game.cities[&source]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != source_pos)
        .unwrap();
    install_district(&mut game, source, district, "water_park");
    game.cities.get_mut(&source).unwrap().pop = 10;
    game.cities.get_mut(&target).unwrap().pop = 5;
    game.cities.get_mut(&target).unwrap().loyalty = 50.0;
    let project = Item::Project {
        project: crate::name!("bread_and_circuses"),
    };
    assert!(game.can_produce(0, source, &project));

    let mut baseline = game.clone();
    game.cities.get_mut(&source).unwrap().queue = vec![project.clone()];
    // `Projects_XP1.IdentityPerCitizenChange` is 1.0 in both the
    // `PROJECT_BREAD_AND_CIRCUSES` and the Water Park row. The "+0.5" of its
    // Civilopedia text is not what the game adds.
    assert_eq!(
        game.city_active_project_effect(&game.cities[&source], "citizen_loyalty_pressure"),
        1.0
    );
    baseline.process_loyalty(1);
    game.process_loyalty(1);
    assert!(
        game.cities[&target].loyalty < baseline.cities[&target].loyalty,
        "the active project must exert stronger offensive citizen pressure"
    );

    game.cities.get_mut(&source).unwrap().loyalty = 70.0;
    assert!(game.complete_item(0, source, &project));
    assert_eq!(game.cities[&source].loyalty, 90.0);
    game.map.tiles.get_mut(&district).unwrap().pillaged = true;
    assert!(!game.can_produce(0, source, &project));
    assert_eq!(
        game.city_active_project_effect(&game.cities[&source], "citizen_loyalty_pressure"),
        0.0
    );
}

/// `Projects_XP2.ReligiousPressureModifier` 100 for
/// `PROJECT_ENHANCE_DISTRICT_HOLY_SITE`: the city's own pressure on others is
/// doubled while the project runs. It adds to a Governor's percentage and
/// multiplies a belief's.
#[cfg(any())]
fn holy_site_prayers_double_the_pressure_their_city_exerts() {
    let mut game = Game::new_full(2, 24, 16, 774_259, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let source = game.found_city_for(0, game.units[&settler].pos, None);
    let source_pos = game.cities[&source].pos;
    let target_pos = game
        .wdisk(source_pos, 6)
        .into_iter()
        .filter(|position| game.wdist(source_pos, *position) >= 3)
        .find(|position| game.city_at(*position).is_none())
        .unwrap();
    let target = game.found_city_for(1, target_pos, Some("Pressure Target".to_string()));
    let site = game.cities[&source]
        .owned_tiles
        .iter()
        .copied()
        .find(|position| *position != source_pos)
        .unwrap();
    install_district(&mut game, source, site, "holy_site");
    let faith = "Test Faith".to_string();
    game.players[0].religion = Some(faith.clone());
    game.cities
        .get_mut(&source)
        .unwrap()
        .pressure
        .insert(faith.clone(), 1_000.0);
    assert_eq!(
        game.city_religion(&game.cities[&source]),
        Some("Test Faith")
    );
    let gained = |game: &Game| {
        let mut game = game.clone();
        let before = game.cities[&target].pressure.get(&faith).copied();
        game.process_pressure(0);
        game.cities[&target].pressure[&faith] - before.unwrap_or(0.0)
    };
    let prayers = Item::Project {
        project: crate::name!("holy_site_prayers"),
    };
    let grants = Item::Project {
        project: crate::name!("bread_and_circuses"),
    };
    let idle = gained(&game);
    assert!(idle > 0.0);
    game.cities.get_mut(&source).unwrap().queue = vec![grants];
    assert_eq!(gained(&game), idle);
    game.cities.get_mut(&source).unwrap().queue = vec![prayers.clone()];
    assert_eq!(gained(&game), idle * 2.0);
    // A pillaged Holy Site stops the project, and is no Holy Site either.
    let mut pillaged = game.clone();
    pillaged.map.tiles.get_mut(&site).unwrap().pillaged = true;
    assert_eq!(gained(&pillaged), idle / 2.0);

    // Moksha's 100 and the project's 100 make 3, not 4.
    game.turn = 50;
    game.players[0].governor_roster.insert(
        "moksha".into(),
        GovernorState {
            city: Some(source),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    game.sync_governor_cities(0);
    assert_eq!(gained(&game), idle * 3.0);
    game.cities.get_mut(&source).unwrap().queue.clear();
    assert_eq!(gained(&game), idle * 2.0);
}

/// A city that may build every project with a `Project_ResourceCosts` row.
fn armed_game() -> (Game, u32) {
    let (mut game, city, positions) = project_game();
    install_district(&mut game, city, positions[0], "industrial_zone");
    install_district(&mut game, city, positions[1], "spaceport");
    let player = &mut game.players[0];
    player.techs = game.rules.techs.keys().copied().collect();
    player.civics = game.rules.civics.keys().copied().collect();
    for done in ["manhattan_project", "operation_ivy", "exoplanet_expedition"] {
        player.science_projects.insert(done.to_string());
    }
    (game, city)
}

fn stock(game: &mut Game, resource: Name, held: f64) {
    game.players[0].strategic_resources.insert(resource, held);
    // A fixture's own write: an applied action clears this memo itself.
    game.query_memo.producible.borrow_mut().clear();
}

/// `Project_ResourceCosts.StartProductionCost`: Orbital Laser 30 Aluminum,
/// Nuclear Device 10 Uranium, Thermonuclear Device 20 Uranium. Starting the
/// project takes it, once, at the game's speed.
#[cfg(any())]
fn projects_take_their_strategic_resource_when_they_start() {
    for (speed, project, resource, cost) in [
        (
            GameSpeed::Standard,
            "lagrange_laser_station",
            "aluminum",
            30.0,
        ),
        (GameSpeed::Standard, "build_nuclear_device", "uranium", 10.0),
        (
            GameSpeed::Standard,
            "build_thermonuclear_device",
            "uranium",
            20.0,
        ),
        (
            GameSpeed::Online,
            "lagrange_laser_station",
            "aluminum",
            15.0,
        ),
        (GameSpeed::Online, "build_nuclear_device", "uranium", 5.0),
        (
            GameSpeed::Online,
            "build_thermonuclear_device",
            "uranium",
            10.0,
        ),
    ] {
        let (mut game, city) = armed_game();
        game.game_speed = speed;
        let resource = Name::new(resource);
        let item = Item::Project {
            project: Name::new(project),
        };
        let listed = |game: &Game| {
            let listed = game.producible_items(0, city).contains(&item);
            assert_eq!(listed, game.can_produce(0, city, &item), "{project}");
            listed
        };
        assert!(!listed(&game), "{project} with an empty stockpile");
        stock(&mut game, resource, cost - 1.0);
        assert!(!listed(&game), "{project} one short");
        assert!(game
            .apply(
                0,
                &Action::Produce {
                    city,
                    item: item.clone()
                }
            )
            .is_err());
        stock(&mut game, resource, cost);
        assert!(listed(&game), "{project} at its price");

        let produce = |game: &mut Game, item: &Item| {
            game.apply(
                0,
                &Action::Produce {
                    city,
                    item: item.clone(),
                },
            )
            .unwrap();
        };
        produce(&mut game, &item);
        assert_eq!(game.strategic_stockpile(0, resource), 0.0);
        // Set aside and taken up again, it is not charged twice.
        let other = Item::Project {
            project: crate::name!("terrestrial_laser_station"),
        };
        produce(&mut game, &other);
        assert_eq!(game.strategic_stockpile(0, resource), 0.0);
        assert!(listed(&game), "{project} is paid for");
        produce(&mut game, &item);
        assert_eq!(game.strategic_stockpile(0, resource), 0.0);
        // The next one of a repeatable project pays its own price.
        assert!(game.complete_item(0, city, &item));
        game.cities.get_mut(&city).unwrap().queue.clear();
        stock(&mut game, resource, 0.0);
        assert!(!listed(&game), "a second {project} is not paid for");
    }
}

/// The menu a city keeps between asks answers for the stockpile too.
#[cfg(any())]
fn a_kept_menu_sees_the_stockpile_reach_a_projects_price() {
    let (mut game, city) = armed_game();
    let aluminum = crate::name!("aluminum");
    let laser = Item::Project {
        project: crate::name!("lagrange_laser_station"),
    };
    for (held, offered) in [(29.0, false), (30.0, true), (31.0, true), (12.0, false)] {
        stock(&mut game, aluminum, held);
        for _ in 0..2 {
            assert_eq!(
                game.producible_items(0, city).contains(&laser),
                offered,
                "{held} Aluminum"
            );
        }
    }
}
