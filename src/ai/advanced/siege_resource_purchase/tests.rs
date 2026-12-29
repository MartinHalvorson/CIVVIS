use super::*;
use crate::ai::advanced::VictoryTarget;

fn fixture() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new_full(2, 40, 24, 370500, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let city = g.found_city_for(0, (10, 10), None);
    let target = g.found_city_for(1, (25, 10), None);
    g.current = 0;
    g.players[0].techs.extend([
        crate::name!("mining"),
        crate::name!("military_engineering"),
        crate::name!("metal_casting"),
    ]);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0].gold = 180.0;
    g.players[0].gold_per_turn = 10.0;
    g.map.tiles.get_mut(&(12, 10)).unwrap().resource = Some(crate::name!("niter"));
    g.spawn_test_unit("trebuchet", 0, (10, 11));
    let builder = g.spawn_test_unit("builder", 0, (11, 10));
    g.units.get_mut(&builder).unwrap().charges = 3;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target),
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: 1,
    };
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Domination),
        plan,
        city,
    )
}

#[cfg(any())]
fn buys_the_siege_supply_before_surplus_shopping() {
    let (mut g, ai, plan, city) = fixture();
    let cost = g.plot_purchase_cost(0, city, (12, 10)).unwrap();
    let before = g.players[0].gold;
    assert!(ai.advanced_gold_spending(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&(12, 10)].owner_city, Some(city));
    assert_eq!(g.players[0].gold, before - cost);
}

#[cfg(any())]
fn refuses_without_a_builder_researched_upgrade_or_safe_treasury() {
    for case in ["builder", "tech", "treasury", "home", "frozen"] {
        let (mut g, mut ai, mut plan, _) = fixture();
        match case {
            "builder" => {
                for u in g.units.values_mut().filter(|u| u.kind == "builder") {
                    u.charges = 0;
                }
            }
            "tech" => {
                g.players[0].techs.remove(&crate::name!("metal_casting"));
            }
            "treasury" => g.players[0].gold = 40.0,
            "home" => plan.threatened_city = Some(g.player_city_ids(0)[0]),
            "frozen" => {
                ai = AdvancedAi::targeting(VictoryTarget::Science);
                ai.rival_rules_frozen = true;
            }
            _ => unreachable!(),
        }
        assert!(!ai.siege_resource_purchase(&mut g, 0, &plan), "{case}");
        assert_eq!(g.map.tiles[&(12, 10)].owner_city, None);
    }
}

#[cfg(any())]
fn a_campaign_need_does_not_require_a_strategic_city_assignment() {
    let (mut g, ai, mut plan, city) = fixture();
    plan.target_city = None;
    assert!(ai.advanced_gold_spending(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&(12, 10)].owner_city, Some(city));
}

#[cfg(any())]
fn does_not_buy_a_second_deposit_when_an_owned_mine_needs_repair() {
    let (mut g, ai, plan, city) = fixture();
    let source = (9, 10);
    let tile = g.map.tiles.get_mut(&source).unwrap();
    tile.owner_city = Some(city);
    tile.resource = Some(crate::name!("niter"));
    tile.improvement = Some(crate::name!("mine"));
    tile.pillaged = true;
    assert!(!ai.siege_resource_purchase(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&(12, 10)].owner_city, None);
}

fn melee_fixture() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let (mut g, ai, mut plan, city) = fixture();
    let siege = g.units.values().find(|u| u.kind == "trebuchet").unwrap().id;
    g.remove_unit(siege);
    g.spawn_test_unit("warrior", 0, (10, 11));
    g.players[0]
        .techs
        .extend([crate::name!("bronze_working"), crate::name!("iron_working")]);
    let deposit = g.map.tiles.get_mut(&(12, 10)).unwrap();
    deposit.resource = Some(crate::name!("iron"));
    deposit.hills = true;
    plan.strategy = GrandStrategy::Expansion;
    plan.target_player = None;
    plan.target_city = None;
    (g, ai, plan, city)
}

#[cfg(any())]
fn domination_connects_existing_melee_upgrades_before_declaring_a_campaign() {
    let (mut g, ai, plan, city) = melee_fixture();
    let cost = g.plot_purchase_cost(0, city, (12, 10)).unwrap();
    let before = g.players[0].gold;
    assert!(ai.advanced_gold_spending(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&(12, 10)].owner_city, Some(city));
    assert_eq!(g.players[0].gold, before - cost);
}

#[cfg(any())]
fn melee_resource_access_still_requires_a_real_upgrade_and_connection() {
    for case in [
        "army", "tech", "builder", "income", "stock", "lane", "threat", "treasury",
    ] {
        let (mut g, mut ai, mut plan, _) = melee_fixture();
        match case {
            "army" => {
                let id = g.units.values().find(|u| u.kind == "warrior").unwrap().id;
                g.remove_unit(id);
            }
            "tech" => {
                g.players[0].techs.remove(&crate::name!("iron_working"));
            }
            "builder" => {
                for u in g.units.values_mut().filter(|u| u.kind == "builder") {
                    u.charges = 0;
                }
            }
            "income" => {
                let tile = g.map.tiles.get_mut(&(9, 10)).unwrap();
                tile.resource = Some(crate::name!("iron"));
                tile.improvement = Some(crate::name!("mine"));
            }
            "stock" => {
                g.players[0]
                    .strategic_resources
                    .insert(crate::name!("iron"), 20.0);
            }
            // Planning seats now unlock strategic plot buyouts across all lanes;
            // legacy/frozen seats keep the old Domination-only lane guard.
            "lane" => {
                ai = AdvancedAi::targeting(VictoryTarget::Science);
                ai.rival_rules_frozen = true;
            }
            "threat" => plan.threatened_city = Some(g.player_city_ids(0)[0]),
            "treasury" => g.players[0].gold = 40.0,
            _ => unreachable!(),
        }
        assert!(!ai.siege_resource_purchase(&mut g, 0, &plan), "{case}");
        assert_eq!(g.map.tiles[&(12, 10)].owner_city, None, "{case}");
    }
}

fn air_resource_fixture() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let (mut g, ai, plan, city) = fixture();
    let siege = g.units.values().find(|u| u.kind == "trebuchet").unwrap().id;
    g.remove_unit(siege);
    g.players[0].techs.extend(
        ["flight", "radio", "advanced_flight"]
            .into_iter()
            .map(Name::new),
    );
    g.map.tiles.get_mut(&(12, 10)).unwrap().resource = Some(crate::name!("aluminum"));
    crate::game::install_test_district(&mut g, city, "aerodrome");
    (g, ai, plan, city)
}

#[cfg(any())]
fn air_resource_purchase_connects_first_bomber_source_before_surplus_shopping() {
    let (mut g, ai, plan, city) = air_resource_fixture();
    let cost = g.plot_purchase_cost(0, city, (12, 10)).unwrap();
    let before = g.players[0].gold;
    assert!(ai.advanced_gold_spending(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&(12, 10)].owner_city, Some(city));
    assert_eq!(g.players[0].gold, before - cost);
}

#[cfg(any())]
fn air_resource_purchase_requires_a_researched_bomber_and_usable_field() {
    for case in ["tech", "field", "pillaged"] {
        let (mut g, ai, plan, city) = air_resource_fixture();
        match case {
            "tech" => {
                g.players[0].techs.remove(&crate::name!("advanced_flight"));
            }
            "field" => {
                g.cities.get_mut(&city).unwrap().districts.clear();
            }
            "pillaged" => {
                let pos = *g.cities[&city]
                    .districts
                    .get(crate::name!("aerodrome"))
                    .unwrap();
                g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
            }
            _ => unreachable!(),
        }
        assert!(!ai.siege_resource_purchase(&mut g, 0, &plan), "{case}");
        assert_eq!(g.map.tiles[&(12, 10)].owner_city, None);
    }
}

#[cfg(any())]
fn bomber_supply_is_connected_during_the_final_beeline() {
    for queued_field in [false, true] {
        let (mut g, mut ai, plan, city) = air_resource_fixture();
        g.found_city_for(0, (5, 10), None);
        g.players[0].techs.remove(&crate::name!("advanced_flight"));
        g.players[0].techs.insert(crate::name!("industrialization"));
        ai.enable_air_surge_2();
        if queued_field {
            let pos = g
                .cities
                .get_mut(&city)
                .unwrap()
                .districts
                .remove(crate::name!("aerodrome"))
                .unwrap()[0];
            g.cities.get_mut(&city).unwrap().queue = vec![crate::game::Item::District {
                district: crate::name!("aerodrome"),
                pos,
            }];
        }
        assert!(
            ai.siege_resource_purchase(&mut g, 0, &plan),
            "queued={queued_field}"
        );
        assert_eq!(g.map.tiles[&(12, 10)].owner_city, Some(city));
    }
}

#[cfg(any())]
fn bomber_supply_does_not_mistake_a_stockpile_for_sustainable_income() {
    for stock in [1.0, 10.0, 100.0] {
        let (mut g, ai, plan, city) = air_resource_fixture();
        g.players[0]
            .strategic_resources
            .insert(crate::name!("aluminum"), stock);
        assert!(
            ai.siege_resource_purchase(&mut g, 0, &plan),
            "stock={stock}"
        );
        assert_eq!(g.map.tiles[&(12, 10)].owner_city, Some(city));
    }
}

#[cfg(any())]
fn an_existing_mine_does_not_hide_a_growing_wings_supply_deficit() {
    let (mut g, ai, plan, city) = air_resource_fixture();
    let source = g.map.tiles.get_mut(&(9, 10)).unwrap();
    source.resource = Some(crate::name!("aluminum"));
    source.improvement = Some(crate::name!("mine"));
    assert_eq!(g.strategic_resource_rate(0, "aluminum"), 2.0);
    g.spawn_test_unit("bomber", 0, (10, 10));
    g.spawn_test_unit("bomber", 0, (10, 10));
    g.spawn_test_unit("bomber", 0, (10, 10));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 10.0);
    assert!(ai.siege_resource_purchase(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&(12, 10)].owner_city, Some(city));
}

#[cfg(any())]
fn bomber_supply_uses_pending_aircraft_and_other_aluminum_consumers() {
    for kind in ["bomber", "fighter", "helicopter"] {
        let (mut g, ai, plan, city) = air_resource_fixture();
        let source = g.map.tiles.get_mut(&(9, 10)).unwrap();
        source.resource = Some(crate::name!("aluminum"));
        source.improvement = Some(crate::name!("mine"));
        g.spawn_test_unit("bomber", 0, (10, 10));
        g.spawn_test_unit("bomber", 0, (10, 10));
        g.cities.get_mut(&city).unwrap().queue = vec![crate::game::Item::Unit {
            unit: Name::new(kind),
        }];
        assert!(ai.siege_resource_purchase(&mut g, 0, &plan), "{kind}");
    }
}

#[cfg(any())]
fn bomber_supply_preserves_reveal_commitment_and_existing_connection_guards() {
    for case in [
        "hidden",
        "no_air_plan",
        "no_field",
        "sufficient",
        "repair",
        "unmined",
    ] {
        let (mut g, mut ai, plan, city) = air_resource_fixture();
        g.found_city_for(0, (5, 10), None);
        g.players[0].techs.insert(crate::name!("industrialization"));
        ai.enable_air_surge_2();
        match case {
            "hidden" => {
                g.players[0].techs.remove(&crate::name!("radio"));
            }
            "no_air_plan" => {
                g.players[0].techs.remove(&crate::name!("advanced_flight"));
                ai.disable_air_surge_2();
            }
            "no_field" => {
                g.players[0].techs.remove(&crate::name!("advanced_flight"));
                g.cities.get_mut(&city).unwrap().districts.clear();
            }
            _ => {
                let source = g.map.tiles.get_mut(&(9, 10)).unwrap();
                source.resource = Some(crate::name!("aluminum"));
                source.improvement = (case != "unmined").then_some(crate::name!("mine"));
                source.pillaged = case == "repair";
            }
        }
        assert!(!ai.siege_resource_purchase(&mut g, 0, &plan), "{case}");
        assert_eq!(g.map.tiles[&(12, 10)].owner_city, None, "{case}");
    }
}

#[cfg(any())]
fn air_resource_purchase_keeps_builder_treasury_home_and_lane_guards() {
    for case in ["builder", "treasury", "home", "lane"] {
        let (mut g, mut ai, mut plan, city) = air_resource_fixture();
        match case {
            "builder" => {
                for u in g.units.values_mut() {
                    u.charges = 0;
                }
            }
            "treasury" => g.players[0].gold = 40.0,
            "home" => plan.threatened_city = Some(city),
            // Planning seats unlock strategic plot buyouts across all lanes;
            // frozen rival chairs keep the old Domination-only lane guard.
            _ => {
                ai = AdvancedAi::targeting(VictoryTarget::Science);
                ai.rival_rules_frozen = true;
            }
        }
        assert!(!ai.siege_resource_purchase(&mut g, 0, &plan), "{case}");
        assert_eq!(g.map.tiles[&(12, 10)].owner_city, None);
    }
}

#[cfg(any())]
fn researched_air_supply_survives_recovery_and_rival_victory_counter_plans() {
    for strategy in [GrandStrategy::Recovery, GrandStrategy::Diplomacy] {
        let (mut g, ai, mut plan, city) = air_resource_fixture();
        plan.strategy = strategy;
        assert!(ai.siege_resource_purchase(&mut g, 0, &plan));
        assert_eq!(g.map.tiles[&(12, 10)].owner_city, Some(city));
    }
}

#[cfg(any())]
fn air_exception_does_not_expand_ground_upgrade_purchase_phases() {
    for strategy in [GrandStrategy::Recovery, GrandStrategy::Diplomacy] {
        for melee in [false, true] {
            let (mut g, ai, mut plan, _) = if melee { melee_fixture() } else { fixture() };
            plan.strategy = strategy;
            assert!(!ai.siege_resource_purchase(&mut g, 0, &plan));
            assert_eq!(g.map.tiles[&(12, 10)].owner_city, None);
        }
    }
}
