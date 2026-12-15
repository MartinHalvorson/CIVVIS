use super::super::*;

fn fixture_with_players(players: usize) -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new_full(players, 32, 24, 365_400, 300, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let mut home = Vec::new();
    for pos in [(4, 4), (10, 4), (4, 10), (10, 10)] {
        home.push(g.found_city_for(0, pos, None));
    }
    let invader = g.found_city_for(1, (22, 4), None);
    let ally = g.found_city_for(2, (22, 12), None);
    g.players[1].religion = Some("Buddhism".into());
    g.players[2].religion = Some("Orthodoxy".into());
    for (cid, faith) in home
        .iter()
        .copied()
        .map(|cid| {
            (
                cid,
                if cid == home[0] {
                    "Orthodoxy"
                } else {
                    "Buddhism"
                },
            )
        })
        .chain([(invader, "Buddhism"), (ally, "Orthodoxy")])
    {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.atheist_pressure = 0.0;
        city.pressure.clear();
        city.pressure.insert(faith.into(), 1000.0);
    }
    g.current = 0;
    g.turn = 98;
    g.players[0].faith = 300.0;
    g.players[0].gold_per_turn = 20.0;
    g.players[0].techs.insert(crate::name!("astrology"));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(invader),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, home[0])
}

fn held_counterfaith_source(district: &str) -> (Game, AdvancedAi, StrategicPlan, u32, u32, Item) {
    let (mut g, mut ai, plan, source) = fixture_with_players(4);
    let replacement = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != source)
        .unwrap();
    let city = g.cities.get_mut(&replacement).unwrap();
    city.pressure.clear();
    city.pressure.insert("Orthodoxy".into(), 1000.0);
    ai.enable_sanctuary_yields_a_held_queue();
    ai.disable_one_sanctuary();
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    crate::game::install_test_district(&mut g, source, "holy_site");
    g.cities
        .get_mut(&source)
        .unwrap()
        .buildings
        .push(crate::name!("shrine"));
    let held = g
        .district_sites(source, Name::new(district))
        .into_iter()
        .map(|pos| Item::District {
            district: Name::new(district),
            pos,
        })
        .find(|item| g.can_produce(0, source, item))
        .expect("the source has a legal second district");
    g.apply(
        0,
        &Action::Produce {
            city: source,
            item: held.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&source).unwrap().production = 12.0;
    assert!(ai.sanctuary_queue_held(&g, 0, source));
    assert_eq!(g.city_religion(&g.cities[&source]), Some("Orthodoxy"));
    assert!(ai.counterfaith_is_safe(&g, 0, "Orthodoxy"));
    assert_eq!(
        ai.adopted_faith_construction_threat(&g, 0).as_deref(),
        Some("Buddhism")
    );
    let quote = g
        .unit_purchase_cost(0, source, "missionary", "faith")
        .expect("the completed source can recruit despite its production queue");
    assert!(quote <= g.players[0].faith);
    let mut purchase = g.clone();
    purchase
        .apply(
            0,
            &Action::Buy {
                city: source,
                unit: crate::name!("missionary"),
                formation: 0,
                currency: "faith".into(),
            },
        )
        .expect("a religious purchase does not displace the held district");
    assert_eq!(purchase.cities[&source].queue.first(), Some(&held));
    eprintln!("held-source preconditions: {district}, source={source}, quote={quote}");
    (g, ai, plan, source, replacement, held)
}

#[cfg(any())]
fn held_campus_does_not_hide_a_completed_counterfaith_source() {
    let (mut g, ai, plan, source, replacement, held) = held_counterfaith_source("campus");
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
    ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
    assert_eq!(g.cities[&source].queue.first(), Some(&held));
    assert!(g.cities[&replacement].queue.is_empty());
}

#[cfg(any())]
fn held_industry_does_not_hide_a_completed_counterfaith_source() {
    let (mut g, ai, plan, source, replacement, held) = held_counterfaith_source("industrial_zone");
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
    ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
    assert_eq!(g.cities[&source].queue.first(), Some(&held));
    assert!(g.cities[&replacement].queue.is_empty());
}

#[cfg(any())]
fn unfinished_unsafe_and_threatened_sources_still_allow_sanctuary() {
    for mode in ["unfinished", "unsafe", "threatened"] {
        let (mut g, ai, _, source, _, held) = held_counterfaith_source("campus");
        let mut threatened = None;
        match mode {
            "unfinished" => g
                .cities
                .get_mut(&source)
                .unwrap()
                .buildings
                .retain(|building| building != "shrine"),
            "unsafe" => {
                let city = g.cities.get_mut(&source).unwrap();
                city.pressure.clear();
                city.pressure.insert("Buddhism".into(), 1000.0);
            }
            _ => threatened = Some(source),
        }
        assert!(
            ai.adopted_faith_sanctuary_choice(&g, 0, threatened)
                .is_some(),
            "{mode} still needs an available source"
        );
        assert_eq!(g.cities[&source].queue.first(), Some(&held));
    }
}

#[cfg(any())]
fn unprotected_completed_source_keeps_the_existing_stop() {
    let (g, mut ai, _, source, _, held) = held_counterfaith_source("campus");
    ai.disable_sanctuary_yields_a_held_queue();
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
    assert_eq!(g.cities[&source].queue.first(), Some(&held));
}

#[cfg(any())]
fn founder_keeps_its_second_source_despite_a_held_first_source() {
    let (mut g, mut ai, _, source, replacement, held) = held_counterfaith_source("campus");
    g.players[0].religion = Some("Catholicism".into());
    for cid in [source, replacement] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Catholicism".into(), 1000.0);
    }
    ai.enable_founder_keeps_two_sources();
    assert_eq!(AdvancedAi::own_faith_sources(&g, 0), 1);
    assert!(ai.founder_wants_a_second_source(&g, 0));
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_some());
    assert_eq!(g.cities[&source].queue.first(), Some(&held));
}

#[cfg(any())]
fn waiting_unconverted_shrine_keeps_the_existing_source_stop() {
    let (mut g, mut ai, _, source, replacement, _) = held_counterfaith_source("campus");
    for cid in [source, replacement] {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.atheist_pressure = 1000.0;
    }
    g.cities.get_mut(&source).unwrap().queue.clear();
    g.cities.get_mut(&source).unwrap().production = 0.0;
    let converted = g.found_city_for(3, (22, 19), None);
    let city = g.cities.get_mut(&converted).unwrap();
    city.pop = 4;
    city.atheist_pressure = 0.0;
    city.pressure.clear();
    city.pressure.insert("Buddhism".into(), 1000.0);
    ai.enable_counterweight_from_the_first_convert();
    assert!(g.civ_follows_religion(3, "Buddhism"));
    assert!(ai.first_convert_sanctuary_fallback(&g, 0));
    assert_eq!(g.city_religion(&g.cities[&source]), None);
    assert!(!ai.sanctuary_queue_held(&g, 0, source));
    assert!(g.cities[&source]
        .buildings
        .contains(&crate::name!("shrine")));
    assert!(g.producible_items(0, replacement).iter().any(|item| {
        matches!(item, Item::District { district, .. } if district == "holy_site")
    }));
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
}

#[cfg(any())]
fn minority_counterfaith_in_first_city_is_not_the_invasion() {
    let (g, ai, _, _) = fixture();
    assert_eq!(
        ai.home_conversion_threat(&g, 0).as_deref(),
        Some("Buddhism")
    );
}

#[cfg(any())]
fn legal_holy_site_reservation_survives_production_review() {
    let (mut g, mut ai, plan, home) = fixture();
    ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
    let item = g.cities[&home]
        .queue
        .first()
        .cloned()
        .expect("defensive source reserved");
    assert!(matches!(item, Item::District { district, .. } if district == "holy_site"));
    ai.advanced_production(&mut g, 0, &plan, false);
    assert_eq!(g.cities[&home].queue.first(), Some(&item));
}

#[cfg(any())]
fn completed_holy_site_gets_shrine_then_existing_defense_buys_counterfaith() {
    let (mut g, mut ai, plan, home) = fixture();
    crate::game::install_test_district(&mut g, home, "holy_site");
    ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&home].queue.first(),
        Some(&Item::Building {
            building: crate::name!("shrine")
        })
    );
    g.cities.get_mut(&home).unwrap().queue.clear();
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .push(crate::name!("shrine"));
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
    ai.religious_defense(&mut g, 0, "Buddhism");
    assert!(g.units.values().any(|u| u.owner == 0
        && u.kind == "missionary"
        && u.religion.as_deref() == Some("Orthodoxy")));
}

#[cfg(any())]
fn converted_or_threatened_supplier_is_not_reserved() {
    let (mut g, ai, _, home) = fixture();
    assert!(ai
        .adopted_faith_sanctuary_choice(&g, 0, Some(home))
        .is_none());
    let city = g.cities.get_mut(&home).unwrap();
    city.pressure.clear();
    city.pressure.insert("Buddhism".into(), 1000.0);
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
}

#[cfg(any())]
fn founder_other_lane_and_disabled_victory_stand_aside() {
    let (mut g, ai, _, _) = fixture();
    let science = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(science
        .adopted_faith_sanctuary_choice(&g, 0, None)
        .is_none());
    g.players[0].religion = Some("Our faith".into());
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
    g.players[0].religion = None;
    g.victory_conditions.religious = false;
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
}

#[cfg(any())]
fn counterfaith_cannot_finish_another_founders_victory() {
    let (mut g, ai, _, _) = fixture();
    for cid in g.player_city_ids(1) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Orthodoxy".into(), 1000.0);
    }
    assert!(!AdvancedAi::safe_adopted_counterfaith(&g, 0, "Orthodoxy"));
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
}

/// See `sanctuary_queue_held`: under the gene, walls at the head and a
/// district that already holds production keep their city.
#[cfg(any())]
fn a_held_queue_keeps_its_city_under_the_gene() {
    let walls = Item::Building {
        building: crate::name!("walls"),
    };
    let reserved = |held: Item, production: f64, gene: bool| {
        let (mut g, mut ai, plan, home) = fixture();
        if gene {
            ai.enable_sanctuary_yields_a_held_queue();
        }
        let city = g.cities.get_mut(&home).unwrap();
        city.queue = vec![held];
        city.production = production;
        ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
        g.cities[&home].queue.first().cloned()
    };
    let holy = |item: &Option<Item>| matches!(item, Some(Item::District { district, .. }) if district == "holy_site");
    assert!(
        holy(&reserved(walls.clone(), 0.0, false)),
        "off, the sanctuary takes the walls' queue"
    );
    assert_eq!(
        reserved(walls.clone(), 0.0, true),
        Some(walls),
        "the walls keep their queue"
    );
    let theater = Item::District {
        district: crate::name!("theater_square"),
        pos: (5, 5),
    };
    assert!(
        holy(&reserved(theater.clone(), 0.0, true)),
        "an unstarted district yields"
    );
    assert_eq!(
        reserved(theater.clone(), 12.0, true),
        Some(theater),
        "a started one holds"
    );
}

#[cfg(any())]
fn repeated_reservation_does_not_start_a_second_supplier() {
    let (mut g, ai, plan, home) = fixture();
    let other = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != home)
        .unwrap();
    let city = g.cities.get_mut(&other).unwrap();
    city.pressure.clear();
    city.pressure.insert("Orthodoxy".into(), 1000.0);
    ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
    ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
    assert_eq!(
        g.player_city_ids(0)
            .into_iter()
            .filter(|cid| g.cities[cid].queue.first().is_some_and(
                |item| matches!(item, Item::District { district, .. } if district == "holy_site")
            ))
            .count(),
        1
    );
}

#[cfg(any())]
fn one_sanctuary_does_not_chase_the_counterfaith_into_a_second_city() {
    for gene in [false, true] {
        let (mut g, mut ai, plan, home) = fixture();
        if gene {
            ai.enable_one_sanctuary();
        }
        ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
        assert!(g.cities[&home].queue.first().is_some_and(
            |item| matches!(item, Item::District { district, .. } if district == "holy_site")
        ));
        // The supplier converts to the threat; another city takes up the
        // counterfaith. Live King 20261004T094143Z: four cities by turn 98.
        let other = g
            .player_city_ids(0)
            .into_iter()
            .find(|cid| *cid != home)
            .unwrap();
        for (cid, faith) in [(home, "Buddhism"), (other, "Orthodoxy")] {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pressure.clear();
            city.pressure.insert(faith.into(), 1000.0);
        }
        let choice = ai.adopted_faith_sanctuary_choice(&g, 0, None);
        if gene {
            assert!(choice.is_none(), "{choice:?}");
        } else {
            assert!(matches!(
                choice,
                Some((cid, Item::District { district, .. })) if cid == other && district == "holy_site"
            ));
        }
    }
}

#[cfg(any())]
fn adopted_missionaries_stop_when_their_counterfaith_becomes_the_threat() {
    let (mut g, ai, _, home) = fixture();
    let target = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != home)
        .unwrap();
    let unit = g.spawn_test_unit("missionary", 0, g.cities[&target].pos);
    g.units.get_mut(&unit).unwrap().religion = Some("Orthodoxy".into());
    assert!(ai.advanced_missionary_step(&mut g, 0, unit, false));
    assert_eq!(
        g.units[&unit].charges, 2,
        "safe adopted faith still defends"
    );

    // The same purchased unit remains alive while the other cities convert.
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert(
            if cid == target {
                "Buddhism"
            } else {
                "Orthodoxy"
            }
            .into(),
            1000.0,
        );
    }
    assert_eq!(ai.adopted_faith_threat(&g, 0).as_deref(), Some("Orthodoxy"));
    g.units.get_mut(&unit).unwrap().moves_left = 4.0;
    let before = g.cities[&target].pressure.clone();
    for offensive in [false, true] {
        assert!(!ai.advanced_missionary_step(&mut g, 0, unit, offensive));
        assert_eq!(g.units[&unit].charges, 2);
        assert_eq!(g.cities[&target].pressure, before);
    }

    // Re-evaluate the current board, rather than permanently disabling a unit.
    for cid in g.player_city_ids(0).into_iter().filter(|cid| *cid != home) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Buddhism".into(), 1000.0);
    }
    assert!(ai.advanced_missionary_step(&mut g, 0, unit, false));
    assert_eq!(g.units[&unit].charges, 1);
}

#[cfg(any())]
fn adopted_spread_cannot_help_a_faith_that_holds_every_other_major() {
    let (mut g, ai, _, home) = fixture();
    let target = g
        .player_city_ids(0)
        .into_iter()
        .find(|cid| *cid != home)
        .unwrap();
    for cid in g.player_city_ids(1) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.pressure.insert("Orthodoxy".into(), 1000.0);
    }
    let unit = g.spawn_test_unit("missionary", 0, g.cities[&target].pos);
    g.units.get_mut(&unit).unwrap().religion = Some("Orthodoxy".into());
    assert!(!ai.advanced_missionary_step(&mut g, 0, unit, false));
    assert_eq!(g.units[&unit].charges, 3);
}

#[cfg(any())]
fn adopted_spread_restraint_preserves_founder_other_lane_and_disabled_victory() {
    for mode in ["founder", "science", "disabled"] {
        let (mut g, mut ai, _, home) = fixture();
        let unit = g.spawn_test_unit("missionary", 0, g.cities[&home].pos);
        g.units.get_mut(&unit).unwrap().religion = Some("Buddhism".into());
        match mode {
            "founder" => {
                g.players[1].religion = None;
                g.players[0].religion = Some("Buddhism".into());
            }
            "science" => ai = AdvancedAi::targeting(VictoryTarget::Science),
            _ => g.victory_conditions.religious = false,
        }
        assert!(
            ai.advanced_missionary_step(&mut g, 0, unit, false),
            "{mode}"
        );
        assert_eq!(g.units[&unit].charges, 2, "{mode}");
    }
}

fn fixture() -> (Game, AdvancedAi, StrategicPlan, u32) {
    fixture_with_players(3)
}

fn early_warning_fixture() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let (mut g, ai, plan, supplier) = fixture_with_players(4);
    let home = g.player_city_ids(0);
    for cid in home.iter().skip(2) {
        let city = g.cities.get_mut(cid).unwrap();
        city.pressure.clear();
        city.atheist_pressure = 1000.0;
    }
    let converted = g.found_city_for(3, (20, 18), None);
    let city = g.cities.get_mut(&converted).unwrap();
    city.pop = 4;
    city.atheist_pressure = 0.0;
    city.pressure.clear();
    city.pressure.insert("Buddhism".into(), 1000.0);
    (g, ai, plan, supplier, converted)
}

#[cfg(any())]
fn global_conversion_lead_reserves_supplier_before_home_majority() {
    let (mut g, mut ai, plan, supplier, _) = early_warning_fixture();
    assert!(ai.adopted_faith_threat(&g, 0).is_none());
    assert_eq!(
        g.player_city_ids(0)
            .iter()
            .filter(|cid| g.city_religion(&g.cities[cid]) == Some("Buddhism"))
            .count(),
        1
    );
    ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
    let item = g.cities[&supplier]
        .queue
        .first()
        .cloned()
        .expect("start the defensive chain while the minority source survives");
    assert!(matches!(item, Item::District { district, .. } if district == "holy_site"));
    ai.advanced_production(&mut g, 0, &plan, false);
    assert_eq!(g.cities[&supplier].queue.first(), Some(&item));
    assert!(
        ai.adopted_faith_threat(&g, 0).is_none(),
        "construction warning does not lower the ordinary spread/purchase alarm"
    );
}

#[cfg(any())]
fn construction_warning_requires_a_foreign_conversion_and_home_arrival() {
    let (mut g, ai, _, _, converted) = early_warning_fixture();
    let city = g.cities.get_mut(&converted).unwrap();
    city.pressure.clear();
    city.atheist_pressure = 1000.0;
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
    let (mut g, ai, _, _, _) = early_warning_fixture();
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        if city.pressure.contains_key("Buddhism") {
            city.pressure.clear();
            city.atheist_pressure = 1000.0;
        }
    }
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
}

#[cfg(any())]
fn one_converted_foreign_civilization_below_half_is_not_a_construction_alarm() {
    let (mut g, ai, _, _, _) = early_warning_fixture();
    let founder_city = g.player_city_ids(1)[0];
    let city = g.cities.get_mut(&founder_city).unwrap();
    city.pressure.clear();
    city.atheist_pressure = 1000.0;
    assert!(g.civ_follows_religion(3, "Buddhism"));
    assert!(!g.civ_follows_religion(1, "Buddhism"));
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
}

fn founder_supplier_fixture() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let (mut g, ai, plan, home) = fixture();
    g.players[0].religion = Some("Our faith".into());
    let city = g.cities.get_mut(&home).unwrap();
    city.pressure.clear();
    city.pressure.insert("Our faith".into(), 1000.0);
    crate::game::install_test_district(&mut g, home, "holy_site");
    (g, ai, plan, home)
}

#[cfg(any())]
fn founder_supplier_keeps_shrine_through_review_and_recruits_own_defender() {
    let (mut g, mut ai, plan, home) = founder_supplier_fixture();
    let shrine = Item::Building {
        building: crate::name!("shrine"),
    };
    ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
    assert_eq!(g.cities[&home].queue.first(), Some(&shrine));
    ai.advanced_production(&mut g, 0, &plan, false);
    assert_eq!(g.cities[&home].queue.first(), Some(&shrine));
    let city = g.cities.get_mut(&home).unwrap();
    city.queue.clear();
    city.buildings.push(crate::name!("shrine"));
    g = g.speculative_clone();
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
    ai.religious_defense(&mut g, 0, "Buddhism");
    assert!(g.units.values().any(|u| u.owner == 0
        && u.kind == "missionary"
        && u.religion.as_deref() == Some("Our faith")));
}

#[cfg(any())]
fn founder_supplier_requires_live_pressure_and_a_surviving_own_majority() {
    let (mut g, ai, _, home) = founder_supplier_fixture();
    for cid in g.player_city_ids(0).into_iter().filter(|cid| *cid != home) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.atheist_pressure = 1000.0;
    }
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
    let (mut g, ai, _, home) = founder_supplier_fixture();
    let city = g.cities.get_mut(&home).unwrap();
    city.pressure.clear();
    city.pressure.insert("Orthodoxy".into(), 1000.0);
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
}

#[cfg(any())]
fn founder_supplier_preserves_lane_and_local_defense_guards() {
    let (mut g, ai, _, home) = founder_supplier_fixture();
    assert!(ai
        .adopted_faith_sanctuary_choice(&g, 0, Some(home))
        .is_none());
    assert!(AdvancedAi::targeting(VictoryTarget::Science)
        .adopted_faith_sanctuary_choice(&g, 0, None)
        .is_none());
    g.victory_conditions.religious = false;
    assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
}

#[cfg(any())]
fn defensive_infrastructure_precedes_faith_savings_but_purchase_waits() {
    for founder in [false, true] {
        for bank in [0.0, 25.0] {
            let (mut g, mut ai, plan, home) = if founder {
                founder_supplier_fixture()
            } else {
                fixture()
            };
            g.players[0].faith = bank;
            ai.reserve_adopted_faith_sanctuary(&mut g, 0, &plan);
            let item = g.cities[&home]
                .queue
                .first()
                .cloned()
                .expect("preserve a religious recruitment source before saving for its units");
            assert!(
                matches!(&item, Item::District { district, .. } if district == "holy_site")
                    || matches!(&item, Item::Building { building } if building == "shrine")
            );
            ai.advanced_production(&mut g, 0, &plan, false);
            assert_eq!(g.cities[&home].queue.first(), Some(&item));

            // Once infrastructure is ready, low faith still cannot buy a unit.
            if !founder {
                crate::game::install_test_district(&mut g, home, "holy_site");
            }
            let city = g.cities.get_mut(&home).unwrap();
            city.queue.clear();
            city.buildings.push(crate::name!("shrine"));
            g = g.speculative_clone();
            assert!(ai.adopted_faith_sanctuary_choice(&g, 0, None).is_none());
            ai.religious_defense(&mut g, 0, "Buddhism");
            assert!(!g
                .units
                .values()
                .any(|u| u.owner == 0 && u.kind == "missionary"));
            assert_eq!(g.players[0].faith, bank);
        }
    }
}

/// Live King 20261001T022028Z: Catholicism held every other major and took
/// two of thirteen cities before the half-converted alarm fired at turn 138;
/// the Religious victory came at 147. With the faith at its match point, the
/// first convert is the alarm for an air-surge-2 Domination seat.
#[cfg(any())]
fn a_faith_at_match_point_is_the_threat_from_its_first_convert() {
    let (mut g, mut ai, _, _) = fixture_with_players(3);
    // Orthodoxy's founder is the only other major; one of our four cities
    // follows it.
    for cid in g.player_city_ids(0).into_iter().skip(1) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.clear();
        city.atheist_pressure = 1000.0;
    }
    g.players[1].alive = false;
    assert_eq!(
        g.player_city_ids(0)
            .iter()
            .filter(|cid| g.city_religion(&g.cities[cid]) == Some("Orthodoxy"))
            .count(),
        1
    );
    assert!(
        ai.adopted_faith_threat(&g, 0).is_none(),
        "the half rule alone waits"
    );
    ai.enable_air_surge_2();
    // With only the founder left beside us, its faith holds every other
    // major by definition; add a third major that follows it instead.
    g.players[1].alive = true;
    let invader = g.player_city_ids(1)[0];
    let city = g.cities.get_mut(&invader).unwrap();
    city.pressure.clear();
    city.pressure.insert("Orthodoxy".into(), 1000.0);
    assert!(g.civ_follows_religion(1, "Orthodoxy"));
    assert_eq!(ai.adopted_faith_threat(&g, 0).as_deref(), Some("Orthodoxy"));
}

/// `counterfaith-leaves-two-holdouts`: with three living majors the shipped
/// test calls a living founder's faith safe while one other major holds out;
/// under the gene that last holdout is not enough.
#[cfg(any())]
fn a_living_founders_faith_needs_two_holdouts_under_the_gene() {
    let (g, mut ai, _, _) = fixture_with_players(3);
    assert!(AdvancedAi::safe_adopted_counterfaith(&g, 0, "Orthodoxy"));
    assert!(ai.counterfaith_is_safe(&g, 0, "Orthodoxy"));
    ai.enable_counterfaith_leaves_two_holdouts();
    assert!(!ai.counterfaith_is_safe(&g, 0, "Orthodoxy"));
}

/// A fourth major outside the faith is the second holdout: still safe.
#[cfg(any())]
fn a_second_holdout_keeps_the_counterfaith_safe() {
    let (mut g, mut ai, _, _) = fixture_with_players(4);
    let fourth = g.found_city_for(3, (20, 18), None);
    let city = g.cities.get_mut(&fourth).unwrap();
    city.pop = 4;
    city.atheist_pressure = 0.0;
    city.pressure.clear();
    city.pressure.insert("Buddhism".into(), 1000.0);
    ai.enable_counterfaith_leaves_two_holdouts();
    assert!(ai.counterfaith_is_safe(&g, 0, "Orthodoxy"));
    // Converting that fourth major to the faith leaves one holdout again.
    let city = g.cities.get_mut(&fourth).unwrap();
    city.pressure.clear();
    city.pressure.insert("Orthodoxy".into(), 1000.0);
    assert!(!ai.counterfaith_is_safe(&g, 0, "Orthodoxy"));
}

/// A faith whose founder is gone can never win: always a safe counterweight.
#[cfg(any())]
fn a_faith_without_a_living_founder_is_always_safe() {
    let (mut g, mut ai, _, _) = fixture_with_players(3);
    ai.enable_counterfaith_leaves_two_holdouts();
    assert!(ai.counterfaith_is_safe(&g, 0, "Sikhism"));
    g.players[2].alive = false;
    assert!(ai.counterfaith_is_safe(&g, 0, "Orthodoxy"));
}
