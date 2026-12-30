use super::*;

fn fixture() -> (Game, AdvancedAi, StrategicPlan, Vec<u32>) {
    let mut g = Game::new_full(2, 24, 16, 366_400, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (4, 4), None);
    g.found_city_for(1, (18, 10), None);
    g.current = 0;
    g.turn = 125;
    g.players[0].techs.insert(crate::name!("machinery"));
    g.players[0].gold = 1000.0;
    g.players[0].gold_per_turn = 18.0;
    let units = [(4, 4), (4, 5)]
        .into_iter()
        .map(|pos| g.spawn_test_unit("archer", 0, pos))
        .collect();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(g.player_city_ids(1)[0]),
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Domination),
        plan,
        units,
    )
}

fn native_emergency_fixture() -> (Game, AdvancedAi, StrategicPlan, Vec<u32>, u32) {
    let (mut g, ai, mut plan, units) = fixture();
    let city = g.player_city_ids(0)[0];
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.at_war.insert((0, 1));
    let (position, turn) = (g.cities[&city].pos, g.turn);
    std::sync::Arc::make_mut(&mut g.host_observed).insert(position);
    std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
    let center = g.cities.get_mut(&city).unwrap();
    center.hp = 140;
    center.wall_hp = 0;
    center.last_attacked = turn;
    plan.strategy = GrandStrategy::Recovery;
    plan.threatened_city = Some(city);
    g.players[0].gold = 147.0;
    for &uid in &units {
        std::sync::Arc::make_mut(&mut g.host_unit_facts)
            .entry(uid)
            .or_default()
            .upgrade = Some(crate::game::HostUnitUpgrade {
            to: Some(crate::name!("crossbowman")),
            cost: Some(125.0),
            resources: Some(crate::game::HostUnitUpgradeResource {
                resource: None,
                cost: 0.0,
            }),
            blocked: None,
        });
    }
    (g, ai, plan, units, city)
}

#[test]
fn native_duel_spends_the_emergency_reserve_on_the_local_shooter() {
    let (mut g, mut ai, plan, units, city) = native_emergency_fixture();
    let mut second_frame_without_readback = g.clone();
    assert!(ai.fund_native_duel_emergency_ranged_upgrade(&mut g, 0, &plan));
    assert_eq!(g.units[&units[0]].kind, "crossbowman");
    assert_eq!(g.units[&units[1]].kind, "archer");
    assert_eq!(g.players[0].gold, 22.0);
    let again = &mut second_frame_without_readback;
    assert!(!ai.fund_native_duel_emergency_ranged_upgrade(again, 0, &plan));
    again.turn += 1;
    again.cities.get_mut(&city).unwrap().last_attacked = again.turn;
    assert!(ai.fund_native_duel_emergency_ranged_upgrade(again, 0, &plan));
}

#[test]
fn native_duel_emergency_requires_a_fresh_breach_and_a_payable_local_host_quote() {
    for case in [
        "missing wall readback",
        "standing walls",
        "old attack",
        "mild damage",
        "distant",
        "ran out of moves",
        "host refused",
        "unknown native material",
        "income deficit",
        "upkeep",
        "peace",
        "other setup",
    ] {
        let (mut g, mut ai, plan, units, city) = native_emergency_fixture();
        match case {
            "missing wall readback" => {
                std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).clear()
            }
            "standing walls" => g.cities.get_mut(&city).unwrap().wall_hp = 1,
            "old attack" => g.cities.get_mut(&city).unwrap().last_attacked -= 1,
            "mild damage" => g.cities.get_mut(&city).unwrap().hp += 1,
            "distant" => units
                .iter()
                .for_each(|uid| g.units.get_mut(uid).unwrap().pos = (9, 4)),
            "ran out of moves" => units
                .iter()
                .for_each(|uid| g.units.get_mut(uid).unwrap().moves_left = 0.0),
            "host refused" => std::sync::Arc::make_mut(&mut g.host_unit_facts)
                .values_mut()
                .for_each(|f| {
                    f.upgrade.as_mut().unwrap().blocked =
                        Some("Must be in friendly territory.".into());
                }),
            "unknown native material" => std::sync::Arc::make_mut(&mut g.host_unit_facts)
                .values_mut()
                .for_each(|f| {
                    f.upgrade.as_mut().unwrap().resources = None;
                }),
            "income deficit" => g.players[0].gold_per_turn = -1.0,
            "upkeep" => g.players[0].gold = 125.0,
            "peace" => g.at_war.clear(),
            "other setup" => {
                g.victory_conditions.science = true;
                ai.set_rival_rules_frozen();
            }
            _ => unreachable!(),
        }
        let gold = g.players[0].gold;
        assert!(
            !ai.fund_native_duel_emergency_ranged_upgrade(&mut g, 0, &plan),
            "{case}"
        );
        assert_eq!(g.players[0].gold, gold, "{case}");
        assert!(
            units.iter().all(|uid| g.units[uid].kind == "archer"),
            "{case}"
        );
    }

    // Live planning seats spend the emergency ranged upgrade on general speeds
    // and victory rules too.
    let (mut g, mut ai, plan, units, _) = native_emergency_fixture();
    g.game_speed = crate::setup::GameSpeed::Quick;
    g.victory_conditions = crate::game::VictoryConditions::default();
    assert!(ai.fund_native_duel_emergency_ranged_upgrade(&mut g, 0, &plan));
    assert_eq!(g.units[&units[0]].kind, "crossbowman");
}

#[test]
fn named_peacetime_offensive_upgrades_below_old_cash_floor() {
    let (mut g, ai, plan, units) = fixture();
    let price = g.unit_gold_upgrade_offer(0, units[0]).unwrap().1;
    g.players[0].gold = price + 31.0;
    let mut control = g.clone();
    BasicAi::modernize_army(&mut control, 0, 120.0, 0.0);
    assert_eq!(control.units[&units[0]].kind, "archer");
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(g.units[&units[0]].kind, "crossbowman");
    assert_eq!(g.units[&units[1]].kind, "archer");
    assert_eq!(g.players[0].gold, 31.0);
}

#[test]
fn deficit_and_spent_actions_keep_upgrade_money_in_reserve() {
    let (mut g, ai, plan, units) = fixture();
    let price = g.unit_gold_upgrade_offer(0, units[0]).unwrap().1;
    g.players[0].gold = price + 40.0;
    g.players[0].gold_per_turn = -11.0;
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert!(units.iter().all(|uid| g.units[uid].kind == "archer"));
    g.players[0].gold_per_turn = 0.0;
    for uid in &units {
        g.units.get_mut(uid).unwrap().acted = true;
    }
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(g.players[0].gold, price + 40.0);
}

#[test]
fn healthier_body_gets_the_limited_upgrade_budget() {
    let (mut g, ai, plan, units) = fixture();
    g.units.get_mut(&units[0]).unwrap().hp = 9;
    let price = g.unit_gold_upgrade_offer(0, units[1]).unwrap().1;
    g.players[0].gold = price + 31.0;
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(g.units[&units[0]].kind, "archer");
    assert_eq!(g.units[&units[1]].kind, "crossbowman");
}

#[test]
fn other_lanes_and_no_named_major_offensive_do_not_spend() {
    let (g, ai, plan, units) = fixture();
    let mut science = g.clone();
    AdvancedAi::targeting(VictoryTarget::Science).fund_domination_upgrades(&mut science, 0, &plan);
    assert_eq!(science.players[0].gold, g.players[0].gold);
    for target in [None, Some(1)] {
        let mut control = g.clone();
        let mut peaceful = plan.clone();
        peaceful.target_player = target;
        peaceful.strategy = GrandStrategy::Expansion;
        ai.fund_domination_upgrades(&mut control, 0, &peaceful);
        assert!(units.iter().all(|uid| control.units[uid].kind == "archer"));
    }
}

fn prepare_civics(g: &mut Game) {
    g.players[0].civics.extend(
        [
            "code_of_laws",
            "craftsmanship",
            "foreign_trade",
            "early_empire",
            "state_workforce",
            "political_philosophy",
            "military_tradition",
            "games_recreation",
            "defensive_tactics",
            "feudalism",
        ]
        .into_iter()
        .map(Name::new),
    );
    g.players[0].government = Some("monarchy".into());
    g.players[0].civic = None;
}

#[test]
fn existing_cohort_brings_military_training_then_mercenaries_forward() {
    let (mut g, ai, plan, _) = fixture();
    prepare_civics(&mut g);
    assert!(g
        .available_civics(0)
        .contains(&crate::name!("military_training")));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].civic.as_deref(), Some("military_training"));
    g.players[0]
        .civics
        .insert(crate::name!("military_training"));
    g.players[0].civic = None;
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].civic.as_deref(), Some("mercenaries"));
    g.players[0].civics.insert(crate::name!("mercenaries"));
    assert!(ai.domination_upgrade_civic_goal(&g, 0).is_none());
}

#[test]
fn discount_policy_displaces_ordinary_card_and_funds_actual_cohort() {
    let (mut g, ai, plan, units) = fixture();
    prepare_civics(&mut g);
    g.players[0].civics.extend(
        ["mercenaries", "military_training"]
            .into_iter()
            .map(Name::new),
    );
    g.players[0].policies = [
        "conscription",
        "retainers",
        "feudal_contract",
        "charismatic_leader",
        "urban_planning",
        "inspiration",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    let undiscounted = g.unit_gold_upgrade_offer(0, units[0]).unwrap().1;
    // Exactly enough for one discounted upgrade, but not a full-price one.
    g.players[0].gold = undiscounted / 2.0 + 31.0;
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("professional_army")));
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("conscription")));
    let discounted = g
        .unit_upgrade_price_in_formation(
            0,
            crate::name!("archer"),
            crate::name!("crossbowman"),
            g.units[&units[1]].formation,
        )
        .unwrap()
        .0;
    assert!(discounted < undiscounted);
    assert_eq!(g.units[&units[0]].kind, "crossbowman");
    assert_eq!(
        ai.domination_upgrade_policy(&g, 0),
        Some("professional_army")
    );
    g.players[0].gold = discounted + 31.0;
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(g.units[&units[1]].kind, "crossbowman");
    assert!(ai.domination_upgrade_policy(&g, 0).is_none());
}

#[test]
fn native_quote_and_denial_are_authoritative() {
    let (mut g, ai, plan, units) = fixture();
    for (index, uid) in units.iter().enumerate() {
        std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(
            *uid,
            crate::game::HostUnitFacts {
                upgrade: Some(crate::game::HostUnitUpgrade {
                    to: Some(crate::name!("crossbowman")),
                    cost: Some(125.0),
                    blocked: (index == 0).then(|| "host refusal".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
    }
    g.players[0].gold = 156.0;
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(g.units[&units[0]].kind, "archer");
    assert_eq!(g.units[&units[1]].kind, "crossbowman");
    assert_eq!(g.players[0].gold, 31.0);
}

#[test]
fn native_material_bill_funds_an_affordable_assault_upgrade() {
    let (mut g, ai, plan, units) = fixture();
    g.players[0].techs.insert(crate::name!("iron_working"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 15.0);
    for uid in &units {
        g.units.get_mut(uid).unwrap().kind = crate::name!("warrior");
        std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(
            *uid,
            crate::game::HostUnitFacts {
                upgrade: Some(crate::game::HostUnitUpgrade {
                    to: Some(crate::name!("swordsman")),
                    cost: Some(25.0),
                    resources: Some(crate::game::HostUnitUpgradeResource {
                        resource: Some(crate::name!("iron")),
                        cost: 10.0,
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
    }
    assert_eq!(ai.domination_upgrade_need(&g, 0).len(), 2);
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(
        units
            .iter()
            .filter(|uid| g.units[uid].kind == "swordsman")
            .count(),
        1
    );
    assert_eq!(g.strategic_stockpile(0, crate::name!("iron")), 5.0);
}

#[test]
fn locked_successors_and_scouts_do_not_redirect_the_civic_path() {
    let (mut g, ai, _, units) = fixture();
    prepare_civics(&mut g);
    g.players[0].techs.clear();
    assert!(ai.domination_upgrade_civic_goal(&g, 0).is_none());
    for uid in units {
        g.remove_unit(uid);
    }
    g.players[0].techs.insert(crate::name!("machinery"));
    g.spawn_test_unit("scout", 0, (4, 4));
    g.spawn_test_unit("scout", 0, (4, 5));
    assert!(ai.domination_upgrade_civic_goal(&g, 0).is_none());
}

fn funding_fixture() -> (Game, AdvancedAi, StrategicPlan, Vec<u32>) {
    let (mut g, mut ai, plan, units) = fixture();
    prepare_civics(&mut g);
    g.players[0].civics.extend(
        ["mercenaries", "military_training"]
            .into_iter()
            .map(Name::new),
    );
    g.players[0].policies = [
        "professional_army",
        "feudal_contract",
        "veterancy",
        "colonization",
        "charismatic_leader",
        "inspiration",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    g.players[0].gold = 21.0;
    g.players[0].gold_per_turn = 5.0;
    ai.plan = Some(plan.clone());
    (g, ai, plan, units)
}

#[test]
fn funding_relief_slots_upkeep_savings_without_evicting_upgrade_discount() {
    for war in [false, true] {
        let (mut g, ai, _, _) = funding_fixture();
        if war {
            g.at_war.insert((0, 1));
        }
        let before = g.unit_gold_maintenance(0);
        ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);
        assert!(
            g.players[0]
                .policies
                .contains(&crate::name!("conscription")),
            "war={war}"
        );
        assert!(g.players[0]
            .policies
            .contains(&crate::name!("professional_army")));
        assert!(g.unit_gold_maintenance(0) < before);
    }
}

#[test]
fn funding_relief_does_not_take_slots_when_cash_or_income_covers_upgrades() {
    for income_only in [false, true] {
        let (mut g, ai, _, _) = funding_fixture();
        if income_only {
            g.players[0].gold_per_turn = 1000.0;
        } else {
            g.players[0].gold = 1000.0;
        }
        ai.strategic_policies(&mut g, 0, GrandStrategy::Conquest);
        assert!(!g.players[0]
            .policies
            .contains(&crate::name!("conscription")));
    }
}

#[test]
fn funding_relief_requires_a_major_offensive_and_an_upgrade_cohort() {
    for mode in ["peace", "science", "one_unit", "no_successor"] {
        let (mut g, mut ai, _, units) = funding_fixture();
        let strategy = match mode {
            "peace" => {
                ai.plan = None;
                GrandStrategy::Expansion
            }
            "science" => {
                ai = AdvancedAi::targeting(VictoryTarget::Science);
                GrandStrategy::Science
            }
            "one_unit" => {
                g.units.remove(&units[1]);
                GrandStrategy::Conquest
            }
            _ => {
                g.players[0].techs.remove(&crate::name!("machinery"));
                GrandStrategy::Conquest
            }
        };
        ai.strategic_policies(&mut g, 0, strategy);
        assert!(
            !g.players[0]
                .policies
                .contains(&crate::name!("conscription")),
            "{mode}"
        );
    }
}

/// `siege-train-upgrades-first`: with Gold for one upgrade, an Archer of
/// the land force bound for the campaign's objective gets it ahead of an
/// identical one outside it; off, the Archer spawned first wins the tie as
/// before. Both stand at home: the host upgrades only on friendly ground.
#[test]
fn the_train_bound_for_the_objective_gets_the_one_upgrade_under_the_gene() {
    for gene in [false, true] {
        let (mut g, mut ai, plan, units) = fixture();
        let front = g.spawn_test_unit("archer", 0, (5, 4));
        ai.force_groups.push(ForceGroup {
            id: front,
            domain: ForceDomain::Land,
            units: vec![front],
            anchor: (5, 4),
            objective: g.cities[&plan.target_city.unwrap()].pos,
            focus_target: None,
            posture: ForcePosture::Advance,
            readiness: 1.0,
            local_strength_ratio: 2.0,
        });
        if gene {
            ai.enable_siege_train_upgrades_first();
        }
        let price = g.unit_gold_upgrade_offer(0, front).unwrap().1;
        g.players[0].gold = price + 31.0;
        ai.fund_domination_upgrades(&mut g, 0, &plan);
        let upgraded = |uid: u32| g.units[&uid].kind == "crossbowman";
        assert_eq!(upgraded(front), gene, "gene {gene}: the train's Archer");
        assert_eq!(upgraded(units[0]), !gene, "gene {gene}: the other Archer");
    }
}

#[test]
fn large_no_barbarians_board_arms_siege_train_upgrades_first_with_parity() {
    let make_board = || {
        let mut g = Game::new_full(6, 74, 46, 84_501, 250, 0, false);
        assert!(g.barb_pid.is_none());
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
        }
        g.found_city_for(0, (6, 6), None);
        let enemy = g.found_city_for(1, (16, 6), None);
        g.current = 0;
        g.turn = 125;
        g.record_contact(0, 1);
        g.players[0].techs.insert(crate::name!("machinery"));
        g.players[0].gold = 1000.0;
        g.players[0].gold_per_turn = 30.0;
        let rear = g.spawn_test_unit("archer", 0, (6, 7));
        let front = g.spawn_test_unit("archer", 0, (7, 6));
        let plan = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: Some(enemy),
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.force_groups.push(ForceGroup {
            id: front,
            domain: ForceDomain::Land,
            units: vec![front],
            anchor: (7, 6),
            objective: g.cities[&enemy].pos,
            focus_target: None,
            posture: ForcePosture::Advance,
            readiness: 1.0,
            local_strength_ratio: 2.0,
        });
        let price = g.unit_gold_upgrade_offer(0, front).unwrap().1;
        g.players[0].gold = price + 31.0;
        (g, ai, plan, rear, front)
    };

    let (mut g, ai, plan, rear, front) = make_board();
    assert!(!ai.siege_train_upgrades_first);
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(
        g.units[&front].kind, "crossbowman",
        "train Archer upgrades first"
    );
    assert_eq!(g.units[&rear].kind, "archer", "rear Archer waits");

    let (mut g, mut frozen, plan, rear, front) = make_board();
    frozen.rival_rules_frozen = true;
    frozen.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(
        g.units[&rear].kind, "crossbowman",
        "frozen rival keeps spawn-order parity"
    );
    assert_eq!(g.units[&front].kind, "archer");

    let (mut g, ai, plan, rear, front) = make_board();
    g.barb_pid = Some(6);
    ai.fund_domination_upgrades(&mut g, 0, &plan);
    assert_eq!(
        g.units[&rear].kind, "crossbowman",
        "Barbarian-active board keeps opt-in parity"
    );
    assert_eq!(g.units[&front].kind, "archer");
}

#[test]
fn non_domination_slots_professional_army_only_in_military_slot_not_wildcard() {
    let (mut g, _, _, units) = fixture();
    prepare_civics(&mut g);
    g.players[0].civics.extend(
        ["mercenaries", "military_training"]
            .into_iter()
            .map(Name::new),
    );
    // Monarchy has 3 military, 1 economic, 1 diplomatic, 1 wildcard slot.
    // Fill all slots: routine feudal_contract in military can yield, while
    // conscription, retainers, and economic/wildcard multipliers stay intact.
    g.players[0].policies = [
        "conscription",
        "retainers",
        "feudal_contract",
        "natural_philosophy",
        "charismatic_leader",
        "urban_planning",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    let undiscounted = g.unit_gold_upgrade_offer(0, units[0]).unwrap().1;
    g.players[0].gold = undiscounted + 50.0;

    let sci = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        sci.all_lane_upgrade_policy(&g, 0),
        Some("professional_army")
    );
    assert_eq!(AdvancedAi::legacy().all_lane_upgrade_policy(&g, 0), None);

    sci.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("professional_army")));
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("conscription")));
    assert!(g.players[0].policies.contains(&crate::name!("retainers")));
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("natural_philosophy")));
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("urban_planning")));
}

#[test]
fn non_domination_pre_upgrade_seats_discount_card_on_open_deck() {
    let (mut g, _, _, units) = fixture();
    prepare_civics(&mut g);
    g.players[0].civics.extend(
        ["mercenaries", "military_training"]
            .into_iter()
            .map(Name::new),
    );
    g.players[0].policies = [
        "conscription",
        "retainers",
        "feudal_contract",
        "urban_planning",
        "charismatic_leader",
        "inspiration",
    ]
    .into_iter()
    .map(Name::new)
    .collect();
    let undiscounted = g.unit_gold_upgrade_offer(0, units[0]).unwrap().1;
    // Enough to upgrade both Archers at 50% off (plus floor), but only one at full price.
    g.players[0].gold = undiscounted + 40.0;
    let sci = AdvancedAi::targeting(VictoryTarget::Science);
    let taken = sci.modernize_army_preserving_air_wing(&mut g, 0, 30.0, 0.5);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("professional_army")));
    assert_eq!(
        taken, 2,
        "both Archers should upgrade at the 50% discounted Gold price"
    );
}

#[test]
fn force_modernization_recognizes_halved_resource_bill_on_culture_lane() {
    let (mut g, _, _, units) = fixture();
    prepare_civics(&mut g);
    g.players[0].civics.insert(crate::name!("urbanization"));
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    for uid in &units {
        g.units.get_mut(uid).unwrap().kind = crate::name!("swordsman");
    }
    let full_res = g
        .unit_upgrade_resource_price(0, units[0], crate::name!("man_at_arms"))
        .unwrap();
    let half_res = (full_res * 0.5).floor();
    // Hold only enough Iron for the Force Modernization discounted bill, not the full bill.
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), half_res);
    g.players[0].gold = 500.0;

    let cul = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(
        cul.all_lane_upgrade_policy(&g, 0),
        Some("force_modernization")
    );
}

fn two_archers_with_a_stronger_neighbor() -> Game {
    let (mut g, _, _, _) = fixture();
    g.players[0].techs.clear();
    g.players[0].techs.extend(
        [
            "pottery",
            "animal_husbandry",
            "mining",
            "masonry",
            "archery",
            "writing",
            "bronze_working",
            "iron_working",
            "wheel",
            "engineering",
            "currency",
            "apprenticeship",
        ]
        .into_iter()
        .map(Name::new),
    );
    // Three normal Campus+Library cities avoid pop-30 amenity penalties while
    // producing Medieval-era science well inside the 20-turn Machinery window.
    g.found_city_for(0, (8, 4), None);
    g.found_city_for(0, (4, 8), None);
    for cid in g.player_city_ids(0) {
        let pos = g.cities[&cid].pos;
        let campus_pos = (pos.0 + 1, pos.1);
        g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 6;
        city.districts.insert(crate::name!("campus"), campus_pos);
        city.buildings.push(crate::name!("library"));
        city.buildings.push(crate::name!("university"));
    }
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.clear();
    // Give the rival stronger forces so it registers as an unfriendly threat.
    for dy in 0..4 {
        g.spawn_test_unit("knight", 1, (14, 4 + dy));
    }
    g
}

#[test]
fn two_archers_wait_until_machinery_itself_is_available() {
    let mut g = two_archers_with_a_stronger_neighbor();
    let ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    let goal = |g: &Game| ai.standing_archers_machinery_goal(g, 0);
    assert_eq!(goal(&g), Some("machinery"));
    for missing in [crate::name!("iron_working"), crate::name!("engineering")] {
        g.players[0].techs.remove(&missing);
        assert_eq!(goal(&g), None);
        g.players[0].techs.insert(missing);
    }
    // A negative host answer overrides even a complete local tree.
    let machinery = crate::name!("machinery");
    std::sync::Arc::make_mut(&mut g.host_research_eligibility)
        .entry(0)
        .or_default()
        .insert(machinery, false);
    assert_eq!(goal(&g), None);
    std::sync::Arc::make_mut(&mut g.host_research_eligibility)
        .get_mut(&0)
        .unwrap()
        .insert(machinery, true);
    assert_eq!(goal(&g), Some("machinery"));
}

#[test]
fn three_archers_keep_apprenticeship_first_unless_machinery_is_ready() {
    let mut g = two_archers_with_a_stronger_neighbor();
    g.spawn_test_unit("archer", 0, (4, 6));
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    g.players[0].techs.remove(&crate::name!("apprenticeship"));
    assert_eq!(ai.standing_archers_machinery_goal(&g, 0), Some("machinery"));
    g.players[0].techs.remove(&crate::name!("iron_working"));
    assert_eq!(ai.standing_archers_machinery_goal(&g, 0), None);
    // Once the mine production is in, a multi-step upgrade is still valid.
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    assert_eq!(ai.standing_archers_machinery_goal(&g, 0), Some("machinery"));
}

#[test]
fn standing_archers_unlock_machinery_after_apprenticeship_when_threatened() {
    let mut g = two_archers_with_a_stronger_neighbor();
    g.spawn_test_unit("archer", 0, (4, 6));

    let sci = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        sci.standing_archers_machinery_goal(&g, 0),
        Some("machinery"),
        "Science seat with 3 Archers, Apprenticeship, and a stronger unfriendly rival should unlock Machinery"
    );
    assert_eq!(
        AdvancedAi::legacy().standing_archers_machinery_goal(&g, 0),
        None
    );

    // Declared friendship removes the threat so a peaceful victory beeline is untouched.
    g.players[0].friends_until.insert(1, g.turn + 20);
    assert_eq!(
        sci.standing_archers_machinery_goal(&g, 0),
        None,
        "peaceful seat whose neighbors are Friendly should not divert off its victory tech"
    );
}

#[test]
fn standing_archers_machinery_preempts_long_air_surge_chain_and_keeps_frozen_parity() {
    // Reproduces live Series 3 Game 4 p3 SiegeTheDay (t137): Domination seat
    // with Industrial/Modern techs (Steam Power, Flight, Engineering), no Iron
    // Working or Machinery, standing Archers, city strike 25, and a stronger
    // unfriendly neighbor while air-surge-2 chases Advanced Flight via Radio.
    let (mut g, _, plan, _) = fixture();
    g.players[0].techs.extend(
        [
            "pottery",
            "animal_husbandry",
            "mining",
            "sailing",
            "astrology",
            "irrigation",
            "masonry",
            "archery",
            "writing",
            "bronze_working",
            "wheel",
            "engineering",
            "currency",
            "horseback_riding",
            "mathematics",
            "construction",
            "shipbuilding",
            "apprenticeship",
            "buttress",
            "military_tactics",
            "education",
            "cartography",
            "stirrups",
            "banking",
            "mass_production",
            "square_rigging",
            "astronomy",
            "industrialization",
            "scientific_theory",
            "steam_power",
            "flight",
        ]
        .into_iter()
        .map(Name::new),
    );
    g.players[0].techs.remove(&crate::name!("iron_working"));
    g.players[0].techs.remove(&crate::name!("machinery"));
    g.players[0].research = None;
    g.found_city_for(0, (8, 4), None);
    g.found_city_for(0, (4, 8), None);
    for cid in g.player_city_ids(0) {
        let pos = g.cities[&cid].pos;
        let campus_pos = (pos.0 + 1, pos.1);
        g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 8;
        city.districts.insert(crate::name!("campus"), campus_pos);
        city.buildings.push(crate::name!("library"));
        city.buildings.push(crate::name!("university"));
    }
    let cap = g.player_city_ids(0)[0];
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cap,
        crate::rules::Yields {
            science: 60.0,
            ..Default::default()
        },
    );
    // fixture() already spawned 2 Archers at (4, 4) and (4, 5); add 2 more.
    for dy in 6..8 {
        g.spawn_test_unit("archer", 0, (4, dy));
    }
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.clear();
    for dy in 0..6 {
        g.spawn_test_unit("knight", 1, (14, 4 + dy));
    }
    g.board_written();

    let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
    dom.enable_air_surge_2();
    assert_eq!(
        dom.air_surge_research_goal(&g, 0),
        Some("advanced_flight"),
        "fixture: air-surge-2 is actively chasing Advanced Flight"
    );
    assert_eq!(
        dom.standing_archers_machinery_goal(&g, 0),
        Some("machinery"),
        "fixture: standing Archers qualify for Machinery"
    );

    let mut live_g = g.clone();
    dom.advanced_research(&mut live_g, 0, &plan);
    assert_eq!(
        live_g.players[0].research.as_deref(),
        Some("iron_working"),
        "quick Iron Working -> Machinery detour should win ahead of multi-tech Advanced Flight"
    );

    let mut frozen = dom;
    frozen.set_rival_rules_frozen();
    frozen.advanced_research(&mut g, 0, &plan);
    assert_ne!(
        g.players[0].research.as_deref(),
        Some("iron_working"),
        "frozen rival chair preserves pre-fix behavior"
    );
}
