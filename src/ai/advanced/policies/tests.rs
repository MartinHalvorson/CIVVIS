//! The final strategic deck can only upgrade a card that releases a wildcard.

use super::*;

fn monarchy(economic: &str, overflow: [&str; 2]) -> Game {
    let mut g = Game::new(2, 24, 16, 132_009, 200, 0);
    let unit = g
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| g.units[unit].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit }).unwrap();
    let cid = g.player_city_ids(0)[0];
    let city = g.cities.get_mut(&cid).unwrap();
    city.districts.insert(crate::name!("campus"), city.pos);
    g.players[0].government = Some("monarchy".into());
    g.players[0].policies = [
        "discipline",
        "limes",
        "merchant_confederation",
        economic,
        overflow[0],
        overflow[1],
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    assert_eq!(g.gov_slots(0).wildcard, 2);
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([crate::name!("gov_classical_republic")]));
    g
}

#[test]
fn republican_legacy_upgrades_either_half_without_spending_the_science_card() {
    for card in ["liberalism", "insulae"] {
        let mut g = monarchy(card, ["natural_philosophy", "urban_planning"]);
        let mut expected = g.players[0].policies.clone();
        expected.remove(&Name::new(card));
        expected.insert(crate::name!("gov_classical_republic"));
        AdvancedAi::targeting(VictoryTarget::Science).strategic_policies(
            &mut g,
            0,
            GrandStrategy::Science,
        );
        assert_eq!(g.players[0].policies, expected);
    }
}

#[test]
fn republican_legacy_cannot_fit_a_typed_economic_slot_or_take_an_unrelated_card() {
    for mut g in [
        monarchy("liberalism", ["strategos", "inspiration"]),
        monarchy("civil_prestige", ["natural_philosophy", "urban_planning"]),
    ] {
        let before = g.players[0].policies.clone();
        AdvancedAi::targeting(VictoryTarget::Science).strategic_policies(
            &mut g,
            0,
            GrandStrategy::Science,
        );
        assert_eq!(g.players[0].policies, before);
    }
}

#[test]
fn liberalism_cannot_push_out_an_earned_republican_legacy() {
    let mut g = monarchy("new_deal", ["civil_prestige", "gov_classical_republic"]);
    g.players[0]
        .civics
        .insert(crate::name!("the_enlightenment"));
    std::sync::Arc::make_mut(&mut g.host)
        .host_policy_choices
        .insert(0, BTreeSet::from([crate::name!("liberalism")]));
    assert!(g
        .available_policies(0)
        .contains(&crate::name!("liberalism")));
    let before = g.players[0].policies.clone();
    AdvancedAi::new().strategic_policies(&mut g, 0, GrandStrategy::Recovery);
    assert_eq!(g.players[0].policies, before);
}

#[test]
fn a_displaced_republican_legacy_can_still_upgrade_liberalism() {
    let legacy = crate::name!("gov_classical_republic");
    let market = crate::name!("market_economy");
    for offered in [true, false] {
        let mut g = monarchy("liberalism", ["civil_prestige", "gov_classical_republic"]);
        g.players[0].civics.insert(crate::name!("capitalism"));
        let mut menu = BTreeSet::from([market]);
        if offered {
            menu.insert(legacy);
        }
        std::sync::Arc::make_mut(&mut g.host)
            .host_policy_choices
            .insert(0, menu);
        assert!(!g.available_policies(0).contains(&legacy));

        // Recovery keeps Liberalism and Civil Prestige ahead of Market Economy.
        // The legacy must give way first. It can return in Liberalism's place
        // only when the host still offers it after that swap.
        let mut expected = g.players[0].policies.clone();
        expected.remove(&if offered {
            crate::name!("liberalism")
        } else {
            legacy
        });
        expected.insert(market);
        AdvancedAi::new().strategic_policies(&mut g, 0, GrandStrategy::Recovery);
        assert_eq!(g.players[0].policies, expected, "legacy offered: {offered}");
    }
}

#[test]
fn six_player_wartime_limes_slots_for_active_walls_and_spares_solvency_cards() {
    let mut g = Game::new_full(6, 36, 24, 132_041, 250, 0, false);
    for pid in 0..6 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
        g.remove_unit(settler);
    }
    let cid = g.player_city_ids(0)[0];
    g.players[0].techs.insert(crate::name!("masonry"));
    g.players[0].civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("craftsmanship"),
        crate::name!("political_philosophy"),
        crate::name!("defensive_tactics"),
    ]);
    g.players[0].government = Some("oligarchy".into());
    g.players[0].policies = [
        "discipline",
        "conscription",
        "urban_planning",
        "charismatic_leader",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
        building: crate::name!("walls"),
    }];
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_walls_for_the_war_front();
    assert_eq!(ai.wartime_limes_window(&g, 0, true), Some(1));
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0].policies.contains(&crate::name!("limes")),
        "6P wartime wall build slots Limes: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("conscription")),
        "Limes must not displace Conscription"
    );
    assert!(
        !g.players[0].policies.contains(&crate::name!("discipline")),
        "Limes displaces routine military card Discipline"
    );

    // At peace without a threat, wartime Limes stands down.
    g.at_war.clear();
    assert_eq!(ai.wartime_limes_window(&g, 0, false), None);
}

#[test]
fn victor_prefers_besieged_frontier_city_over_safe_walled_rear_city() {
    let mut g = Game::new_full(2, 32, 20, 132_051, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let rear = g.found_city_for(0, crate::hex::offset_to_axial(5, 10), None);
    let frontier = g.found_city_for(0, crate::hex::offset_to_axial(18, 10), None);
    let _rival_cap = g.found_city_for(1, crate::hex::offset_to_axial(26, 10), None);
    g.cities.get_mut(&rear).unwrap().wall_hp = 200;
    g.cities.get_mut(&rear).unwrap().pop = 10;
    g.cities.get_mut(&frontier).unwrap().wall_hp = 0;
    g.cities.get_mut(&frontier).unwrap().pop = 4;
    g.turn = 80;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    // Two visible enemy melee units approaching the frontier city.
    let front_a = crate::hex::offset_to_axial(19, 10);
    let front_b = crate::hex::offset_to_axial(19, 11);
    g.spawn_test_unit("swordsman", 1, front_a);
    g.spawn_test_unit("swordsman", 1, front_b);
    assert!(g.player_can_see(0, front_a) && g.player_can_see(0, front_b));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        desired_cities: 4,
        target_player: Some(1),
        threatened_city: None,
        target_city: None,
        assessed_turn: 80,
    };

    let modern = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        modern.best_governor_city(&g, 0, "victor", &plan),
        Some(frontier),
        "Victor should deploy to the frontier city facing visible hostile major units"
    );

    // Legacy AI preserves its exact historical wall/pop scoring.
    let legacy = AdvancedAi::legacy();
    assert_eq!(
        legacy.best_governor_city(&g, 0, "victor", &plan),
        Some(rear),
        "AdvancedAi::legacy() must stay untouched"
    );
}

#[test]
fn victor_ignores_fogged_hostiles_and_prefers_recently_attacked_city() {
    let mut g = Game::new_full(2, 32, 20, 132_052, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let rear = g.found_city_for(0, crate::hex::offset_to_axial(5, 10), None);
    let frontier = g.found_city_for(0, crate::hex::offset_to_axial(18, 10), None);
    let _rival_cap = g.found_city_for(1, crate::hex::offset_to_axial(26, 10), None);
    g.cities.get_mut(&rear).unwrap().wall_hp = 200;
    g.cities.get_mut(&rear).unwrap().pop = 10;
    g.cities.get_mut(&frontier).unwrap().wall_hp = 0;
    g.cities.get_mut(&frontier).unwrap().pop = 4;
    g.turn = 80;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    // Place two hostile units 4 tiles away in fog (outside city's 2-tile sight).
    g.spawn_test_unit("swordsman", 1, crate::hex::offset_to_axial(22, 10));
    g.spawn_test_unit("swordsman", 1, crate::hex::offset_to_axial(22, 11));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        desired_cities: 4,
        target_player: Some(1),
        threatened_city: None,
        target_city: None,
        assessed_turn: 80,
    };

    let modern = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        modern.best_governor_city(&g, 0, "victor", &plan),
        Some(rear),
        "fogged hostiles must not leak into Victor city selection"
    );

    // Once the frontier city has actually been attacked recently, Victor targets it.
    g.cities.get_mut(&frontier).unwrap().last_attacked = 78;
    assert_eq!(
        modern.best_governor_city(&g, 0, "victor", &plan),
        Some(frontier),
        "recently attacked frontier city should outrank safe walled rear city"
    );
}

/// Rise and Fall's Governors have another tree. There Pingala's first titles only hurry
/// the buildings of a district, and either of them opens the way to Grants. No title of
/// that tree is one the lists do not know.
#[test]
fn a_governor_of_rise_and_fall_takes_the_titles_of_that_tree() {
    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: crate::setup::BaseRuleset::RiseAndFall,
        ..crate::game::GameOptions::new(2, 24, 16, 132_010, 200, 0)
    });
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    let rules = g.rules.clone();
    let ai = AdvancedAi::targeting(VictoryTarget::Religion);
    let mut order = |governor: &str, strategy: GrandStrategy| -> Vec<String> {
        let roster = &mut g.players[0].governor_roster;
        roster.clear();
        roster.insert(
            governor.into(),
            crate::game::GovernorState {
                city: None,
                assigned_turn: 0,
                disabled_until: 0,
                promotions: BTreeSet::new(),
            },
        );
        let mut taken: Vec<String> = Vec::new();
        while let Some(title) = ai.preferred_governor_promotion(&g, 0, strategy, governor) {
            let state = g.players[0].governor_roster.get_mut(governor).unwrap();
            assert!(state.promotions.insert(title.clone()), "{title} again");
            taken.push(title);
        }
        taken
    };
    let science = order("pingala", GrandStrategy::Science);
    assert_eq!(science[..3], ["researcher", "grants", "space_initiative"]);
    let culture = order("pingala", GrandStrategy::Culture);
    assert_eq!(culture[..2], ["connoisseur", "grants"]);
    for (governor, spec) in &rules.governors {
        for strategy in [GrandStrategy::Science, GrandStrategy::Culture] {
            let taken = order(governor, strategy);
            assert_eq!(taken.len(), spec.promotions.len(), "{governor}: {taken:?}");
        }
    }
}

#[test]
fn bbg_moksha_prioritizes_connoisseur_curator_and_third_anchor_timing() {
    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: crate::setup::BaseRuleset::Bbg,
        ..crate::game::GameOptions::new(2, 24, 16, 51_901, 200, 0)
    });
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let c1 = g.found_city_for(0, (5, 5), None);
    let c2 = g.found_city_for(0, (11, 5), None);
    let c3 = g.found_city_for(0, (17, 5), None);
    for cid in [c1, c2, c3] {
        g.cities.get_mut(&cid).unwrap().pop = 8;
    }
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    let mut order = |strategy: GrandStrategy| {
        g.players[0].governor_roster.clear();
        g.players[0].governor_roster.insert(
            "moksha".into(),
            crate::game::GovernorState {
                city: Some(c1),
                assigned_turn: 0,
                disabled_until: 0,
                promotions: BTreeSet::new(),
            },
        );
        g.players[0]
            .counters
            .insert("district_governor_titles".into(), 6);
        let mut taken = Vec::new();
        while let Some(title) = ai.preferred_governor_promotion(&g, 0, strategy, "moksha") {
            let state = g.players[0].governor_roster.get_mut("moksha").unwrap();
            assert!(state.promotions.insert(title.clone()));
            taken.push(title);
        }
        taken
    };

    let sci = order(GrandStrategy::Science);
    assert_eq!(sci[..2], ["connoisseur", "divine_architect"]);
    let exp = order(GrandStrategy::Expansion);
    assert_eq!(exp[..2], ["connoisseur", "divine_architect"]);
    let cul = order(GrandStrategy::Culture);
    assert_eq!(cul[..3], ["connoisseur", "divine_architect", "curator"]);
    let rel = order(GrandStrategy::Religion);
    assert_eq!(rel[..2], ["citadel_of_god", "patron_saint"]);

    // Under BBG, once the first 2 governors (Pingala + Magnus) each hold 2
    // promotions and Rocketry is unknown, the 7th title appoints Moksha as
    // the 3rd anchor instead of taking Pingala's 3rd promotion first.
    g.players[0].governor_roster.clear();
    g.players[0].governor_roster.insert(
        "pingala".into(),
        crate::game::GovernorState {
            city: Some(c1),
            assigned_turn: 10,
            disabled_until: 0,
            promotions: ["researcher".into(), "grants".into()].into_iter().collect(),
        },
    );
    g.players[0].governor_roster.insert(
        "magnus".into(),
        crate::game::GovernorState {
            city: Some(c2),
            assigned_turn: 25,
            disabled_until: 0,
            promotions: ["industrialist".into(), "provision".into()]
                .into_iter()
                .collect(),
        },
    );
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 7);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    ai.strategic_governors(&mut g, 0, &plan);
    assert!(
        g.players[0].governor_roster.contains_key("moksha"),
        "BBG Science appoints Moksha as 3rd anchor after Pingala + Magnus foundations"
    );
}

#[test]
fn bbg_planning_slots_collectivization_for_domestic_routes_and_raj_for_cs_routes() {
    let mut options = crate::game::GameOptions::new(2, 24, 16, 132_081, 250, 1);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    let mut g = Game::new_with(options);
    let c1 = g.found_city_for(0, (5, 5), None);
    let c2 = g.found_city_for(0, (11, 5), None);
    let c3 = g.found_city_for(0, (17, 5), None);
    let cs_pid = g
        .players
        .iter()
        .find(|p| p.is_city_state())
        .map(|p| p.id)
        .expect("one city-state");
    let cs_city = g.player_city_ids(cs_pid)[0];

    g.turn = 110;
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 40.0;
    g.players[0].government = Some("democracy".into());
    g.players[0].civics.extend(
        [
            "ideology",
            "suffrage",
            "capitalism",
            "globalization",
            "colonialism",
            "professional_sports",
        ]
        .into_iter()
        .map(Name::new),
    );
    // Two domestic routes (Democracy is NOT Communism, valid under BBG 7.5.1)
    // and two City-State routes.
    g.routes.push(crate::game::TradeRoute {
        origin: c2,
        dest: c1,
        owner: 0,
        ends: 150,
    });
    g.routes.push(crate::game::TradeRoute {
        origin: c3,
        dest: c1,
        owner: 0,
        ends: 150,
    });
    g.routes.push(crate::game::TradeRoute {
        origin: c1,
        dest: cs_city,
        owner: 0,
        ends: 150,
    });
    g.routes.push(crate::game::TradeRoute {
        origin: c2,
        dest: cs_city,
        owner: 0,
        ends: 150,
    });
    // Democracy has 1 Military, 3 Economic, 2 Diplomatic, 2 Wildcard = 8 slots.
    g.players[0].policies = [
        "levee_en_masse",
        "five_year_plan",
        "rationalism",
        "ecommerce",
        "gunboat_diplomacy",
        "cryptography",
        "new_deal",
        "market_economy",
    ]
    .into_iter()
    .map(Name::new)
    .collect();

    // Even with two Theater Squares built, Science keeps its Economic slots
    // instead of pushing Sports Media into core_power.
    crate::game::install_test_district(&mut g, c1, "theater_square");
    crate::game::install_test_district(&mut g, c2, "theater_square");
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("collectivization")),
        "BBG Democracy Science seat with 2 domestic routes slots Collectivization: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0].policies.contains(&crate::name!("raj")),
        "BBG seat with 2 City-State routes slots Raj over diplomatic filler: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("five_year_plan"))
            && g.players[0].policies.contains(&crate::name!("rationalism")),
        "Core Science multipliers remain protected: {:?}",
        g.players[0].policies
    );
    assert!(
        !g.players[0]
            .policies
            .contains(&crate::name!("sports_media")),
        "Sports Media stays out of Science core_power even with 2 Theater Squares: {:?}",
        g.players[0].policies
    );
}

#[test]
fn bbg_tier_three_promotions_unlock_space_initiative_vi_and_water_works_early() {
    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: crate::setup::BaseRuleset::Bbg,
        ..crate::game::GameOptions::new(2, 24, 16, 51_902, 200, 0)
    });
    let cid = g.found_city_for(0, (5, 5), None);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    let mut sequence = |seat: &AdvancedAi, governor: &str| {
        g.players[0].governor_roster.clear();
        g.players[0].governor_roster.insert(
            governor.into(),
            crate::game::GovernorState {
                city: Some(cid),
                assigned_turn: 0,
                disabled_until: 0,
                promotions: BTreeSet::new(),
            },
        );
        g.players[0]
            .counters
            .insert("district_governor_titles".into(), 6);
        let mut taken = Vec::new();
        while let Some(title) =
            seat.preferred_governor_promotion(&g, 0, GrandStrategy::Science, governor)
        {
            let state = g.players[0].governor_roster.get_mut(governor).unwrap();
            assert!(state.promotions.insert(title.clone()));
            taken.push(title);
        }
        taken
    };

    assert_eq!(
        sequence(&ai, "pingala"),
        [
            "researcher",
            "grants",
            "campus_buildings",
            "space_initiative",
            "domestic_trade"
        ],
        "BBG Pingala unlocks Space Initiative before Domestic Trade"
    );
    assert_eq!(
        sequence(&ai, "magnus"),
        [
            "industrialist",
            "provision",
            "surplus_logistics",
            "vertical_integration",
            "black_marketeer"
        ],
        "BBG Magnus unlocks Vertical Integration before Black Marketeer"
    );
    assert_eq!(
        sequence(&ai, "liang"),
        [
            "agriculture",
            "zoning_commissioner",
            "water_works",
            "reinforced_materials",
            "parks_and_recreation"
        ],
        "BBG Liang unlocks Water Works in 3 promotions"
    );
    assert_eq!(
        sequence(&frozen, "pingala")[3],
        "domestic_trade",
        "frozen rival keeps historical BBG Pingala order"
    );
}

#[test]
fn large_no_barbarians_culture_defense_slots_spare_culture_cards_behind_science_core() {
    let make_board = |barb: bool| {
        let mut options = crate::game::GameOptions::new(6, 76, 48, 132_089, 250, 1);
        options.barbarians = barb;
        let mut g = Game::new_with(options);
        for other in 1..6 {
            g.record_contact(0, other);
        }
        let c1 = g.found_city_for(0, (10, 10), None);
        let c2 = g.found_city_for(0, (16, 10), None);
        for cid in [c1, c2] {
            crate::game::install_test_district(&mut g, cid, "campus");
            crate::game::install_test_district(&mut g, cid, "theater_square");
            let city = g.cities.get_mut(&cid).unwrap();
            city.pop = 15;
            city.buildings.push(crate::name!("university"));
            city.buildings.push(crate::name!("amphitheater"));
        }
        let cs_pid = g
            .players
            .iter()
            .find(|p| p.is_city_state())
            .map(|p| p.id)
            .expect("one city-state");
        g.record_contact(0, cs_pid);
        g.players[0].envoys.retain(|&(m, _)| m != cs_pid);
        g.players[0].envoys.push((cs_pid, 6));
        g.turn = 120;
        g.world_era = 5;
        g.players[0].gold = 500.0;
        g.players[0].gold_per_turn = 50.0;
        g.players[0].government = Some("democracy".into());
        g.players[0].civics.extend(
            [
                "ideology",
                "suffrage",
                "the_enlightenment",
                "opera_ballet",
                "social_media",
                "globalization",
                "professional_sports",
            ]
            .into_iter()
            .map(Name::new),
        );
        g.players[0].policies = [
            "levee_en_masse",
            "five_year_plan",
            "rationalism",
            "triangular_trade",
            "international_space_agency",
            "gunboat_diplomacy",
            "new_deal",
            "ecommerce",
        ]
        .into_iter()
        .map(Name::new)
        .collect();
        // Player 0 holds the Domestic Tourist bar (100) while rival 1 is at 60%.
        let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats);
        stats.entry(0).or_default().domestic_tourists = Some(100);
        stats.entry(1).or_default().foreign_tourists = Some(60);
        g.board_written();
        g
    };

    let mut g = make_board(false);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("collective_activism")),
        "spare Diplomatic filler should yield to Collective Activism under >=50% Culture urgency: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0].policies.contains(&crate::name!("grand_opera")),
        "spare Economic filler should yield to Grand Opera under >=50% Culture urgency: {:?}",
        g.players[0].policies
    );
    assert!(
        g.players[0]
            .policies
            .contains(&crate::name!("international_space_agency"))
            && g.players[0].policies.contains(&crate::name!("rationalism"))
            && g.players[0].policies.contains(&crate::name!("ecommerce"))
            && g.players[0].policies.contains(&crate::name!("new_deal")),
        "Science core and high-value Economic cards must stay protected: {:?}",
        g.players[0].policies
    );

    // High-value Diplomatic/Economic cards (`cryptography`, `ecommerce`,
    // `market_economy`, `new_deal`) must never be evicted for Culture defense.
    let mut protected = make_board(false);
    protected.players[0].policies = [
        "levee_en_masse",
        "five_year_plan",
        "rationalism",
        "ecommerce",
        "international_space_agency",
        "cryptography",
        "new_deal",
        "market_economy",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    ai.strategic_policies(&mut protected, 0, GrandStrategy::Science);
    assert!(
        protected.players[0].policies.contains(&crate::name!("cryptography"))
            && protected.players[0].policies.contains(&crate::name!("ecommerce"))
            && protected.players[0].policies.contains(&crate::name!("market_economy"))
            && protected.players[0].policies.contains(&crate::name!("new_deal")),
        "Culture defense must never evict Cryptography, Ecommerce, Market Economy, or New Deal: {:?}",
        protected.players[0].policies
    );

    // Parity: Barbarian-active boards and frozen rivals do not pull these cards
    // into a Science deck.
    let mut with_barbs = make_board(true);
    ai.strategic_policies(&mut with_barbs, 0, GrandStrategy::Science);
    assert!(
        !with_barbs.players[0]
            .policies
            .contains(&crate::name!("collective_activism")),
        "Barbarian-active board keeps stock Science deck: {:?}",
        with_barbs.players[0].policies
    );

    let mut g_frozen = make_board(false);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    frozen.strategic_policies(&mut g_frozen, 0, GrandStrategy::Science);
    assert!(
        !g_frozen.players[0]
            .policies
            .contains(&crate::name!("collective_activism")),
        "frozen rival keeps stock Science deck: {:?}",
        g_frozen.players[0].policies
    );

    // Renaissance BBG at 36% urgency with a single Theater Square slots
    // `aesthetics` into spare Economic filler while protecting core Science and
    // high-value Economic cards; stock GS, Barbarians, and frozen stay quiet.
    let make_bbg_renaissance = |bbg: bool, barb: bool| {
        let mut options = crate::game::GameOptions::new(6, 74, 46, 51_889, 250, 0);
        options.barbarians = barb;
        if bbg {
            options.base_ruleset = crate::setup::BaseRuleset::Bbg;
        }
        let mut g = Game::new_with(options);
        for other in 1..6 {
            g.record_contact(0, other);
        }
        g.world_era = 3;
        let c0 = g.found_city_for(0, (8, 8), None);
        crate::game::install_test_district(&mut g, c0, "theater_square");
        crate::game::install_test_district(&mut g, c0, "campus");
        let city = g.cities.get_mut(&c0).unwrap();
        city.pop = 15;
        city.buildings
            .extend([crate::name!("library"), crate::name!("university")]);
        g.players[0].government = Some("merchant_republic".into());
        g.players[0].civics.extend(
            [
                "exploration",
                "medieval_faires",
                "humanism",
                "the_enlightenment",
            ]
            .into_iter()
            .map(Name::new),
        );
        g.players[0].policies = [
            "professional_army",
            "natural_philosophy",
            "triangular_trade",
            "charismatic_leader",
            "rationalism",
            "medina_quarter",
        ]
        .into_iter()
        .map(Name::new)
        .collect();
        let stats = std::sync::Arc::make_mut(&mut g.observed_public_empire_stats);
        stats.entry(0).or_default().domestic_tourists = Some(100);
        stats.entry(1).or_default().foreign_tourists = Some(36);
        g.board_written();
        g
    };

    let mut bbg_ren = make_bbg_renaissance(true, false);
    ai.strategic_policies(&mut bbg_ren, 0, GrandStrategy::Science);
    assert!(
        bbg_ren.players[0].policies.contains(&crate::name!("aesthetics")),
        "BBG Renaissance bar holder at 36% with 1 Theater Square slots Aesthetics into spare filler: {:?}",
        bbg_ren.players[0].policies
    );
    assert!(
        bbg_ren.players[0]
            .policies
            .contains(&crate::name!("rationalism"))
            && bbg_ren.players[0]
                .policies
                .contains(&crate::name!("natural_philosophy")),
        "core Science multipliers stay protected in BBG Renaissance defense: {:?}",
        bbg_ren.players[0].policies
    );

    let mut stock_ren = make_bbg_renaissance(false, false);
    ai.strategic_policies(&mut stock_ren, 0, GrandStrategy::Science);
    assert!(
        !stock_ren.players[0]
            .policies
            .contains(&crate::name!("aesthetics")),
        "stock GS keeps >= 50% threshold in Renaissance: {:?}",
        stock_ren.players[0].policies
    );

    let mut barb_ren = make_bbg_renaissance(true, true);
    ai.strategic_policies(&mut barb_ren, 0, GrandStrategy::Science);
    assert!(
        !barb_ren.players[0]
            .policies
            .contains(&crate::name!("aesthetics")),
        "Barbarian-active BBG board keeps stock policy threshold: {:?}",
        barb_ren.players[0].policies
    );

    let mut frozen_ren = make_bbg_renaissance(true, false);
    frozen.strategic_policies(&mut frozen_ren, 0, GrandStrategy::Science);
    assert!(
        !frozen_ren.players[0]
            .policies
            .contains(&crate::name!("aesthetics")),
        "frozen rival keeps stock policy threshold: {:?}",
        frozen_ren.players[0].policies
    );
}

#[test]
fn large_nobarb_bbg_science_keeps_magnus_second_and_finishes_moksha_connoisseur_at_one_promo() {
    let make_board = |barb: bool| {
        let mut options = crate::game::GameOptions::new(6, 74, 46, 51_991, 250, 0);
        options.base_ruleset = crate::setup::BaseRuleset::Bbg;
        options.barbarians = barb;
        let mut g = Game::new_with(options);
        for (i, pos) in [(8, 8), (16, 8), (24, 8)].into_iter().enumerate() {
            let cid = g.found_city_for(0, pos, None);
            g.cities.get_mut(&cid).unwrap().pop = 10 - i as i32;
        }
        // Grant 9 Governor Titles via civics (no direct counters writes):
        // Pingala (3), Magnus (3), Moksha + Connoisseur (2), plus 1 extra title.
        g.players[0].civics.extend(
            [
                "state_workforce",
                "early_empire",
                "defensive_tactics",
                "recorded_history",
                "guilds",
                "medieval_faires",
                "civil_engineering",
                "nationalism",
                "mass_media",
            ]
            .into_iter()
            .map(Name::new),
        );
        g.board_written();
        g
    };

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: 60,
    };
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    // On large No-Barbarians BBG boards, Magnus stays 2nd (appointed before
    // Moksha), Moksha enters 3rd, and Connoisseur alone completes Moksha's
    // foundation so title 9 returns to Pingala instead of taking a second
    // Moksha promotion.
    let mut g = make_board(false);
    assert_eq!(g.governor_titles_available(0), 9);
    ai.strategic_governors(&mut g, 0, &plan);
    assert!(
        g.players[0].governor_roster.contains_key("magnus"),
        "Magnus remains appointed ahead of Moksha"
    );
    assert_eq!(
        g.players[0]
            .governor_roster
            .get("moksha")
            .map(|state| state.promotions.len()),
        Some(1),
        "Moksha stops at 1 promotion (connoisseur) on large No-Barbarians BBG Science: {:?}",
        g.players[0]
            .governor_roster
            .get("moksha")
            .map(|state| &state.promotions)
    );
    assert!(
        g.players[0]
            .governor_roster
            .get("moksha")
            .is_some_and(|state| state.promotions.contains("connoisseur")),
        "Moksha takes connoisseur as its single foundation promotion"
    );
    assert!(
        g.players[0]
            .governor_roster
            .get("pingala")
            .is_some_and(|state| state.promotions.len() >= 3),
        "Title 9 returns to Pingala once Moksha has connoisseur: {:?}",
        g.players[0]
            .governor_roster
            .get("pingala")
            .map(|state| &state.promotions)
    );

    // Barbarian boards and frozen rivals still invest a 2nd foundation promo in Moksha.
    let mut barb_g = make_board(true);
    ai.strategic_governors(&mut barb_g, 0, &plan);
    assert_eq!(
        barb_g.players[0]
            .governor_roster
            .get("moksha")
            .map(|state| state.promotions.len()),
        Some(2),
        "Barbarian BBG board completes Moksha's full 2-promo foundation: {:?}",
        barb_g.players[0]
            .governor_roster
            .get("moksha")
            .map(|state| &state.promotions)
    );

    let mut frozen_g = make_board(false);
    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    frozen.strategic_governors(&mut frozen_g, 0, &plan);
    assert!(
        !frozen_g.players[0].governor_roster.contains_key("moksha"),
        "frozen rival keeps pre-planning Pingala tree completion before appointing Moksha"
    );
}
