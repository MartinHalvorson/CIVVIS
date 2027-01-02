use super::*;
use crate::game::{Action, DealItems};
use std::sync::Arc;

fn board() -> Game {
    let mut g = Game::new_full(3, 30, 20, 79_217, 250, 0, false);
    for pid in 0..3 {
        g.current = pid;
        let unit = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(pid, &Action::FoundCity { unit }).unwrap();
        g.players[pid].gold = 1_000.0;
        g.players[pid].gold_per_turn = 10.0;
        g.players[pid].civics.insert(crate::name!("early_empire"));
    }
    g.current = 0;
    g.turn = 60;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    for (pid, domestic, foreign) in [(0, 100, 0), (1, 60, 55), (2, 80, 0)] {
        let stats = Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(pid)
            .or_default();
        stats.domestic_tourists = Some(domestic);
        stats.foreign_tourists = Some(foreign);
    }
    g
}

#[test]
fn a_funded_culture_tour_opens_before_a_later_government() {
    let mut g = board();
    let withheld = [
        "cold_war",
        "class_struggle",
        "suffrage",
        "totalitarianism",
        "corporate_libertarianism",
        "digital_democracy",
        "synthetic_technocracy",
    ];
    g.players[0].civics = g
        .rules
        .civics
        .keys()
        .copied()
        .filter(|civic| !withheld.contains(&civic.as_str()))
        .collect();
    g.turn = 162;
    g.players[0].government = Some("monarchy".into());
    // Past halfway, the ladder still offers a late government only while
    // another living major has more policy slots than us.
    g.players[1].government = Some("democracy".into());
    g.players[0].civic = None;
    let host = g.player_city_ids(1)[0];
    let stage = crate::game::install_test_district(&mut g, host, "theater_square");
    g.players[0].explored.insert(stage);
    let first_band = g.game_speed.scale(g.rules.units["rock_band"].cost * 2.0);
    g.players[0].faith = first_band;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_government_ladder_2();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: g.turn,
    };
    assert!(ai
        .government_ladder_goal(&g, 0, plan.strategy)
        .is_some_and(|goal| goal != "cold_war"));
    let choice = |mut board: Game, plan: &StrategicPlan| {
        ai.advanced_research(&mut board, 0, plan);
        board.players[0].civic.clone()
    };
    assert_eq!(choice(g.clone(), &plan).as_deref(), Some("cold_war"));

    let mut broke = g.clone();
    broke.players[0].faith = first_band - 1.0;
    assert_ne!(choice(broke, &plan).as_deref(), Some("cold_war"));

    let mut no_known_venue = g.clone();
    no_known_venue.players[0].explored.remove(&stage);
    assert_ne!(choice(no_known_venue, &plan).as_deref(), Some("cold_war"));

    let mut threatened = plan.clone();
    threatened.threatened_city = g.player_city_ids(0).first().copied();
    assert_ne!(choice(g.clone(), &threatened).as_deref(), Some("cold_war"));

    let mut recovery = plan.clone();
    recovery.strategy = GrandStrategy::Recovery;
    recovery.target_player = Some(2);
    let mut city_state_war = g.clone();
    city_state_war.players[2].is_minor = true;
    city_state_war.at_war.insert((0, 2));
    assert_eq!(
        choice(city_state_war.clone(), &recovery).as_deref(),
        Some("cold_war"),
        "a city-state war without a home threat does not block a funded tour"
    );
    recovery.threatened_city = threatened.threatened_city;
    assert_ne!(
        choice(city_state_war.clone(), &recovery).as_deref(),
        Some("cold_war")
    );
    recovery.threatened_city = None;
    city_state_war.at_war.insert((0, 1));
    assert_ne!(
        choice(city_state_war, &recovery).as_deref(),
        Some("cold_war"),
        "a concurrent major war does not qualify for the city-state exception"
    );

    g.players[0].civics.remove(&crate::name!("ideology"));
    assert_eq!(
        ai.funded_cold_war_goal(&g, 0, &plan, &g.available_civics(0)),
        None,
        "does not seize the civic slot for an unfinished prerequisite chain"
    );
}

#[test]
fn cold_war_window_keeps_the_opening_and_resumes_the_culture_chain() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!ai.culture_cold_war_window);
    ai.enable_culture_cold_war_window();
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("humanism"));
    g.players[0].civics.insert(crate::name!("humanism"));
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("conservation"));
    g.players[0].civics.insert(crate::name!("conservation"));
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("cold_war"));
    ai.disable_culture_cold_war_window();
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("professional_sports"));
    ai.enable_culture_cold_war_window();
    g.victory_conditions.culture = false;
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("professional_sports"));
    g.victory_conditions.culture = true;
    g.players[0].civics.insert(crate::name!("cold_war"));
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("cultural_heritage"));
    g.players[0]
        .civics
        .insert(crate::name!("cultural_heritage"));
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("environmentalism"));
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_culture_cold_war_window();
    g.players[0]
        .civics
        .remove(&crate::name!("cultural_heritage"));
    assert_eq!(
        legacy.culture_civic_goal(&g, 0),
        Some("professional_sports")
    );
}

#[test]
fn cold_war_window_changes_the_legal_civic_order_only_for_culture() {
    let mut g = board();
    let withheld = [
        "cold_war",
        "professional_sports",
        "cultural_heritage",
        "space_race",
        "environmentalism",
        "social_media",
    ];
    g.players[0].civics = g
        .rules
        .civics
        .keys()
        .copied()
        .filter(|c| !withheld.contains(&c.as_str()))
        .collect();
    g.players[0].civic = None;
    assert!(g.available_civics(0).contains(&crate::name!("cold_war")));
    assert!(g
        .available_civics(0)
        .contains(&crate::name!("professional_sports")));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    for target in [VictoryTarget::Culture, VictoryTarget::Science] {
        let mut control = g.clone();
        let mut treatment = g.clone();
        let mut ai = AdvancedAi::targeting(target);
        ai.advanced_research(&mut control, 0, &plan);
        ai.enable_culture_cold_war_window();
        ai.advanced_research(&mut treatment, 0, &plan);
        if target == VictoryTarget::Culture {
            assert_eq!(
                control.players[0].civic.as_deref(),
                Some("professional_sports")
            );
            assert_eq!(treatment.players[0].civic.as_deref(), Some("cold_war"));
        } else {
            assert_eq!(control.players[0].civic, treatment.players[0].civic);
        }
    }
}

#[test]
fn defense_uses_the_global_bar_and_only_known_living_opponents() {
    let mut g = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(ai.culture_trade_threats(&g, 0), BTreeSet::from([1]));
    assert_eq!(ai.culture_defense_urgency(&g, 0), 0.55);
    // Raising a third party's domestic count makes 55 visitors harmless;
    // neither our small count nor a rival's score may trigger an alarm.
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&2)
        .unwrap()
        .domestic_tourists = Some(300);
    assert!(ai.culture_trade_threats(&g, 0).is_empty());
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(180);
    assert_eq!(ai.culture_trade_threats(&g, 0), BTreeSet::from([1]));
    assert_eq!(
        ai.culture_defense_urgency(&g, 0),
        0.0,
        "our culture cannot reach that bar"
    );
    g.players[0].met.remove(&1);
    assert!(ai.culture_trade_threats(&g, 0).is_empty());
    g.record_contact(0, 1);
    g.players[1].alive = false;
    assert!(ai.culture_trade_threats(&g, 0).is_empty());
}

#[test]
fn disabled_culture_and_frozen_controller_do_not_raise_new_defenses() {
    let mut g = board();
    assert!(AdvancedAi::legacy().culture_trade_threats(&g, 0).is_empty());
    g.victory_conditions.culture = false;
    let ai = AdvancedAi::new();
    assert!(ai.culture_trade_threats(&g, 0).is_empty());
    assert_eq!(ai.culture_defense_urgency(&g, 0), 0.0);
    assert_eq!(
        ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture),
        0.0
    );
}

#[test]
fn defensive_trade_refuses_tourism_sales_but_keeps_income_and_purchases() {
    let threats = BTreeSet::from([1]);
    let mut deal = QuickDeal {
        partner: 1,
        category: "diplomatic".into(),
        item: "open_borders".into(),
        direction: "sell".into(),
        offer: DealItems::default(),
        request: DealItems::default(),
        my_value: 100.0,
        partner_value: 100.0,
    };
    assert!(!AdvancedAi::culture_deal_safe(&deal, &threats));
    deal.direction = "buy".into();
    assert!(AdvancedAi::culture_deal_safe(&deal, &threats));
    deal.direction = "sell".into();
    deal.item = "silk".into();
    deal.category = "luxury".into();
    assert!(AdvancedAi::culture_deal_safe(&deal, &threats));
    deal.category = "great_work".into();
    assert!(!AdvancedAi::culture_deal_safe(&deal, &threats));
    deal.partner = 2;
    assert!(
        !AdvancedAi::culture_deal_safe(&deal, &threats),
        "do not sell away defensive culture to a different buyer"
    );
}

#[test]
fn strategic_trade_does_not_grant_passage_to_the_culture_threat() {
    let mut g = board();
    // We already bought their passage; the dangerous quote sells OURS.
    g.players[1].open_borders_until.insert(0, 100);
    g.players[2].alive = false;
    let mut baseline = g.clone();
    AdvancedAi::legacy().strategic_bilateral_trade(&mut baseline, 0, None, GrandStrategy::Science);
    assert!(
        baseline.has_open_borders(1, 0),
        "fixture offers a profitable passage sale"
    );
    AdvancedAi::targeting(VictoryTarget::Science).strategic_bilateral_trade(
        &mut g,
        0,
        None,
        GrandStrategy::Science,
    );
    assert!(!g.has_open_borders(1, 0));
}

#[test]
fn tourism_routes_only_reward_new_major_markets_and_favor_the_largest_bar() {
    let mut g = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 100.0);
    let first = ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture);
    let second = ai.culture_route_bonus(&g, 0, 2, GrandStrategy::Culture);
    assert!(second > first && first > 0.0);
    assert_eq!(
        ai.culture_route_bonus(&g, 0, 0, GrandStrategy::Culture),
        0.0
    );
    assert_eq!(
        ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Science),
        0.0
    );
    g.routes.push(crate::game::TradeRoute {
        origin: g.player_city_ids(0)[0],
        dest: g.player_city_ids(1)[0],
        owner: 0,
        ends: g.turn + 10,
    });
    assert_eq!(
        ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture),
        0.0
    );
    g.routes[0].ends = g.turn;
    assert_eq!(
        ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture),
        first
    );
    g.players[1].is_minor = true;
    assert_eq!(
        ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture),
        0.0
    );
    g.players[1].is_minor = false;
    g.players[0].team = Some(7);
    g.players[1].team = Some(7);
    assert_eq!(
        ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture),
        0.0
    );
}

#[test]
fn culture_chain_stays_valuable_during_expansion_but_must_finish_in_time() {
    let mut g = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let amph = Item::Building {
        building: crate::name!("amphitheater"),
    };
    assert!(ai.culture_race_production_bonus(&g, 0, &amph, GrandStrategy::Expansion, 5.0) > 500.0);
    assert_eq!(
        ai.culture_race_production_bonus(
            &g,
            0,
            &Item::Unit {
                unit: crate::name!("warrior")
            },
            GrandStrategy::Culture,
            5.0
        ),
        0.0
    );
    // Extending the verification cap must not extend the development clock.
    g.max_turns = 650;
    g.turn = g.game_speed.turn_limit() - 2;
    assert_eq!(
        ai.culture_race_production_bonus(&g, 0, &amph, GrandStrategy::Culture, 5.0),
        0.0
    );
}

#[test]
fn explicit_culture_target_keeps_theater_buildings_through_recovery() {
    let mut g = board();
    for pid in 1..3 {
        Arc::make_mut(&mut g.observed_public_empire_stats)
            .get_mut(&pid)
            .unwrap()
            .foreign_tourists = Some(0);
    }
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let amphitheater = Item::Building {
        building: crate::name!("amphitheater"),
    };
    let culture_lane =
        ai.culture_race_production_bonus(&g, 0, &amphitheater, GrandStrategy::Culture, 5.0);
    let recovery_lane =
        ai.culture_race_production_bonus(&g, 0, &amphitheater, GrandStrategy::Recovery, 5.0);
    let science_lane = AdvancedAi::targeting(VictoryTarget::Science).culture_race_production_bonus(
        &g,
        0,
        &amphitheater,
        GrandStrategy::Recovery,
        5.0,
    );
    assert_eq!(
        recovery_lane - culture_lane,
        CULTURE_TARGETED_THEATER_POSTURE_BONUS,
        "Recovery keeps the explicit Culture building lane at its full posture premium"
    );
    assert_eq!(science_lane, 0.0);
}

#[test]
fn science_defense_lifts_the_culture_building_veto_without_switching_victory() {
    let mut g = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let cid = g.player_city_ids(0)[0];
    let pos = g.cities[&cid].pos;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), pos);
    let item = Item::Building {
        building: crate::name!("amphitheater"),
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    let defended = ai.production_value(&g, 0, cid, &item, &plan, &ai.counts(&g, 0));
    assert!(
        defended > 0.0,
        "defense must reach the production scorer: {defended}"
    );
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(0);
    let peaceful = ai.production_value(&g, 0, cid, &item, &plan, &ai.counts(&g, 0));
    assert_eq!(peaceful, -10_000.0);
    assert_eq!(ai.active_victory_target(&g), Some(VictoryTarget::Science));
}

#[test]
fn culture_defense_policies_replace_occupied_slots_and_release_after_threat() {
    let mut g = board();
    g.players[0].government = Some("classical_republic".to_string());
    g.players[0].civics.extend([
        crate::name!("political_philosophy"),
        crate::name!("foreign_trade"),
        crate::name!("code_of_laws"),
        crate::name!("state_workforce"),
        crate::name!("mysticism"),
        crate::name!("globalization"),
        crate::name!("space_race"),
        crate::name!("exodus_imperative"),
    ]);
    g.players[1].civics.insert(crate::name!("cold_war"));
    g.players[0].policies.extend([
        crate::name!("caravansaries"),
        crate::name!("urban_planning"),
        crate::name!("international_space_agency"),
        crate::name!("revelation"),
    ]);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("music_censorship")));
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("future_counter_culture")));
    assert!(!g.players[0]
        .policies
        .contains(&crate::name!("international_space_agency")));
    assert_eq!(g.policy_effect(0, "block_foreign_rock_bands"), 1.0);
    assert_eq!(g.policy_effect(0, "incoming_tourism_pct"), -20.0);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(0);
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(g.players[0]
        .policies
        .contains(&crate::name!("international_space_agency")));
    assert!(!g.players[0]
        .policies
        .contains(&crate::name!("music_censorship")));
}

#[test]
fn culture_production_recovers_the_treasury_before_adding_upkeep() {
    let mut g = board();
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -12.0;
    g.players[0].techs.insert(crate::name!("pottery"));
    let cid = g.player_city_ids(0)[0];
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.disable_war_economy();
    let recovery = ai
        .base
        .economic_recovery_item(&g, 0, cid, ai.counts(&g, 0).traders)
        .or_else(|| ai.base.upkeep_free_recovery_item(&g, 0, cid))
        .unwrap();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    ai.advanced_production(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&recovery));
}

#[test]
fn censorship_amenity_cost_ends_even_without_a_replacement_card() {
    let mut g = board();
    g.players[0].government = Some("classical_republic".to_string());
    g.players[0]
        .policies
        .insert(crate::name!("music_censorship"));
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(0);
    // An exhausted/host-blocked menu cannot supply a replacement. The
    // condition ending must itself remove the downside, not await a swap.
    Arc::make_mut(&mut Arc::make_mut(&mut g.host).blocked_policies)
        .extend(g.rules.policies.keys().copied());
    AdvancedAi::targeting(VictoryTarget::Culture).strategic_policies(
        &mut g,
        0,
        GrandStrategy::Culture,
    );
    assert!(!g.players[0]
        .policies
        .contains(&crate::name!("music_censorship")));
}

#[test]
fn an_assigned_culture_racer_keeps_conservation_while_behind_on_visitors() {
    let mut g = board();
    g.turn = 150;
    let withheld = ["conservation", "capitalism"];
    g.players[0].civics = g
        .rules
        .civics
        .keys()
        .copied()
        .filter(|civic| !withheld.contains(&civic.as_str()))
        .collect();
    g.players[0].civic = None;
    assert!(g
        .available_civics(0)
        .contains(&crate::name!("conservation")));
    assert!(g.victory_races(1, 0).culture > g.victory_races(0, 0).culture);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_lane_release_when_hopeless();
    ai.lane_lost = ai.assigned_lane_is_lost(&g, 0);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].civic.as_deref(), Some("conservation"));
    assert!(
        !ai.lane_lost,
        "low accumulated tourism is not a verdict on an assigned Culture finish"
    );
}

#[test]
fn a_ready_culture_museum_unlocks_archaeology_before_another_government() {
    let mut g = board();
    let withheld = [
        "civil_engineering",
        "natural_history",
        "class_struggle",
        "suffrage",
        "totalitarianism",
        "corporate_libertarianism",
        "digital_democracy",
        "synthetic_technocracy",
    ];
    g.players[0].civics = g
        .rules
        .civics
        .keys()
        .copied()
        .filter(|civic| !withheld.contains(&civic.as_str()))
        .collect();
    g.players[0].government = Some("monarchy".to_string());
    g.players[0].civic = None;
    let cid = g.player_city_ids(0)[0];
    crate::game::install_test_district(&mut g, cid, "theater_square");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("archaeological_museum"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_government_ladder_2();
    let mut plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    let mut ready = g.clone();
    ai.advanced_research(&mut ready, 0, &plan);
    assert_eq!(ready.players[0].civic.as_deref(), Some("natural_history"));
    ready.players[0]
        .civics
        .insert(crate::name!("natural_history"));
    ready.players[0].civic = None;
    ai.advanced_research(&mut ready, 0, &plan);
    assert_eq!(ready.players[0].civic.as_deref(), Some("civil_engineering"));
    plan.strategy = GrandStrategy::Recovery;
    let mut recovery = g.clone();
    ai.advanced_research(&mut recovery, 0, &plan);
    assert_eq!(
        recovery.players[0].civic.as_deref(),
        Some("civil_engineering")
    );
    plan.strategy = GrandStrategy::Culture;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .retain(|building| building != "archaeological_museum");
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].civic.as_deref(), Some("civil_engineering"));
}

fn heritage_ready_board(kind: &str, count: usize) -> Game {
    let mut g = board();
    let withheld = [
        "cultural_heritage",
        "corporate_libertarianism",
        "digital_democracy",
        "synthetic_technocracy",
    ];
    g.players[0].civics = g
        .rules
        .civics
        .keys()
        .copied()
        .filter(|civic| !withheld.contains(&civic.as_str()))
        .collect();
    g.players[0].government = Some("democracy".into());
    g.players[0].civic = None;
    let city = g.player_city_ids(0)[0];
    crate::game::install_test_district(&mut g, city, "theater_square");
    g.cities.get_mut(&city).unwrap().buildings.extend([
        crate::name!("amphitheater"),
        Name::new(if kind == "artifact" {
            "archaeological_museum"
        } else {
            "art_museum"
        }),
    ]);
    for _ in 0..count {
        g.grant_great_work(0, kind, 4, "Heritage fixture");
    }
    g
}

#[test]
fn heritage_priority_requires_usable_works_and_existing_policy_capacity() {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_cold_war_window();
    for (kind, count) in [
        ("art", 0),
        ("art", 2),
        ("writing", 3),
        ("music", 3),
        ("relic", 3),
    ] {
        let g = heritage_ready_board(kind, count);
        assert_eq!(
            ai.culture_heritage_unlock_goal(&g, 0),
            None,
            "{kind}/{count}"
        );
    }
    let ready = heritage_ready_board("art", 3);
    assert_eq!(
        ai.culture_heritage_unlock_goal(&ready, 0),
        Some("cultural_heritage")
    );
    let mut unhoused = ready.clone();
    let city = unhoused.player_city_ids(0)[0];
    unhoused.cities.get_mut(&city).unwrap().buildings.clear();
    assert_eq!(ai.culture_heritage_unlock_goal(&unhoused, 0), None);
    let mut early = ready.clone();
    early.players[0].government = Some("monarchy".into());
    assert_eq!(
        ai.culture_heritage_unlock_goal(&early, 0),
        Some("cultural_heritage"),
        "active controller opens Heritage Tourism at 6-slot tier-2 governments"
    );
    let mut tier1 = ready.clone();
    tier1.players[0].government = Some("classical_republic".into());
    assert_eq!(
        ai.culture_heritage_unlock_goal(&tier1, 0),
        None,
        "4-slot tier-1 governments stay below the policy capacity floor"
    );
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_culture_cold_war_window();
    assert_eq!(
        legacy.culture_heritage_unlock_goal(&early, 0),
        None,
        "legacy keeps the 8-slot floor"
    );
    let mut no_band_unlock = ready.clone();
    no_band_unlock.players[0]
        .civics
        .remove(&crate::name!("cold_war"));
    assert_eq!(ai.culture_heritage_unlock_goal(&no_band_unlock, 0), None);
    let mut disabled = ready.clone();
    disabled.victory_conditions.culture = false;
    assert_eq!(ai.culture_heritage_unlock_goal(&disabled, 0), None);
    ai.lane_lost = true;
    assert_eq!(ai.culture_heritage_unlock_goal(&ready, 0), None);
    ai.lane_lost = false;
    ai.disable_culture_cold_war_window();
    assert_eq!(ai.culture_heritage_unlock_goal(&ready, 0), None);
}

#[test]
fn visible_rival_band_earns_censorship_without_private_civic_names() {
    let mut world = board();
    world.players[0].government = Some("classical_republic".into());
    world.players[0].civics.extend([
        crate::name!("political_philosophy"),
        crate::name!("code_of_laws"),
        crate::name!("space_race"),
    ]);
    world.players[0]
        .policies
        .insert(crate::name!("charismatic_leader"));
    world.players[1].civics.insert(crate::name!("cold_war"));
    Arc::make_mut(&mut world.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(75);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let home = world.cities[&world.player_city_ids(0)[0]].pos;
    let sight = world.player_visibility(0);
    let far = *world
        .map
        .tiles
        .keys()
        .find(|&p| !sight.contains(p))
        .expect("fixture needs an unseen plot");
    let band = world.spawn_unit("rock_band", 1, far);
    let fog = world.player_decision_view(0);
    assert!(!fog.players[1].civics.contains(&crate::name!("cold_war")));
    assert!(!fog.units.contains_key(&band));
    assert_eq!(
        ai.culture_defense_cards(&fog, 0),
        vec!["future_counter_culture"]
    );
    assert!(!AdvancedAi::culture_visible_band_threat(
        &world,
        0,
        &BTreeSet::from([1])
    ));

    world.remove_unit(band);
    let band = world.spawn_unit("rock_band", 1, home);
    let mut visible = world.player_decision_view(0);
    assert!(visible.units.contains_key(&band));
    assert!(!visible.players[1]
        .civics
        .contains(&crate::name!("cold_war")));
    assert_eq!(
        ai.culture_defense_cards(&visible, 0),
        vec!["future_counter_culture", "music_censorship"]
    );
    ai.strategic_policies(&mut visible, 0, GrandStrategy::Science);
    assert!(visible.has_policy(0, "music_censorship"));

    // Keep the passive-tourism response but release the costly concert card
    // when the same rival falls below the visible-band threshold.
    Arc::make_mut(&mut visible.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(55);
    ai.strategic_policies(&mut visible, 0, GrandStrategy::Science);
    assert!(!visible.has_policy(0, "music_censorship"));
    assert_eq!(
        ai.culture_defense_cards(&visible, 0),
        vec!["future_counter_culture"]
    );
}

#[test]
fn a_rapid_rise_against_our_domestic_tourists_can_outpace_the_clock() {
    // Series 5 Game 1. Greece went from 64/155 to 148/229 while
    // World Rankings still gave no ETA. Three turns later it read 3.
    // Build the seat view first. Its native public readings arrive from
    // World Rankings, including the negative estimate a simulation omits.
    let mut g = board().player_decision_view(0);
    g.world_era = 5;
    g.players[0].government = Some("democracy".into());
    g.players[0].civics.insert(crate::name!("space_race"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.denial_nearest_finish = true;
    ai.culture_reads_the_engine_clock = true;
    let start = g.turn;
    let span = g
        .standard_duration(super::super::denial_nearest_finish::CULTURE_CURVE_MIN_SPAN)
        .max(2);
    let report = |world: &mut Game, home, visitors, goal, turns| {
        let stats = Arc::make_mut(&mut world.observed_public_empire_stats);
        stats.get_mut(&0).unwrap().domestic_tourists = Some(home);
        let other = stats.get_mut(&1).unwrap();
        other.foreign_tourists = Some(visitors);
        other.culture_tourists_required = Some(goal);
        other.culture_turns_to_victory = Some(turns);
    };
    report(&mut g, 154, 64, 155, -1.0);
    ai.record_culture_curves(&g, 0);
    let blocks =
        |ai: &AdvancedAi, g: &Game| ai.culture_defense_cards(g, 0).contains(&"music_censorship");
    g.turn = start + span;
    report(&mut g, 228, 148, 229, -1.0);
    let mut fresh = ai.clone();
    fresh.culture_curves.clear();
    fresh.record_culture_curves(&g, 0);
    assert!(!blocks(&fresh, &g));
    ai.record_culture_curves(&g, 0);
    assert_eq!(ai.rival_culture_pressures(&g)[&1], 50);
    assert!(blocks(&ai, &g));
    assert_eq!(ai.engine_culture_clock(&g, 1), Some(None));

    // An early ban must not knock a large city out of its happiness band.
    let mut capital = g.clone();
    let city = capital.player_city_ids(0)[0];
    capital.cities.get_mut(&city).unwrap().pop = 10;
    let base = capital.city_amenity_surplus(&capital.cities[&city]);
    for (surplus, safe) in [(5, false), (6, true), (3, false), (4, true)] {
        Arc::make_mut(&mut capital.observed_city_amenity_adjustments).insert(city, surplus - base);
        assert_eq!(blocks(&ai, &capital), safe, "surplus {surplus}");
    }
    capital.players[0]
        .policies
        .insert(crate::name!("music_censorship"));
    let with_ban = capital.city_amenity_surplus(&capital.cities[&city]);
    *Arc::make_mut(&mut capital.observed_city_amenity_adjustments)
        .get_mut(&city)
        .unwrap() += 4 - with_ban;
    assert!(!blocks(&ai, &capital)); // Removing the card restores the higher band at +5.

    // Before a real clock starts, keep the yields of our existing envoys.
    let mut allies = g.clone();
    allies.players[2].is_minor = true;
    allies.players[0].policies.extend([
        crate::name!("collective_activism"),
        crate::name!("international_space_agency"),
    ]);
    assert_eq!(
        ai.culture_defense_cards(&allies, 0),
        ["future_counter_culture", "music_censorship"]
    );
    allies.players[0].envoys.push((2, 6));
    assert_eq!(allies.suzerain_of(2), Some(0));
    // Two diplomatic slots are already earning yields. Do not ask
    // for a third until the government has room to carry all three.
    assert_eq!(allies.gov_slots(0).diplomatic, 2);
    assert!(!blocks(&ai, &allies));
    allies.players[0].government = Some("digital_democracy".into());
    assert_eq!(allies.gov_slots(0).diplomatic, 3);
    assert_eq!(
        ai.culture_defense_cards(&allies, 0),
        [
            "future_counter_culture",
            "collective_activism",
            "international_space_agency",
            "music_censorship",
        ]
    );
    // A government change can temporarily have one of these cards out
    // of the plan even when it was in the player's previous deck.
    allies.players[0]
        .policies
        .remove(&crate::name!("international_space_agency"));
    allies.players[0]
        .civics
        .insert(crate::name!("globalization"));
    assert!(allies.policy_available(0, crate::name!("international_space_agency")));
    assert!(!blocks(&ai, &allies));
    report(&mut allies, 228, 148, 229, 3.0);
    let mut urgent = ai.clone();
    urgent.record_culture_curves(&allies, 0);
    assert_eq!(
        urgent.culture_defense_cards(&allies, 0),
        ["future_counter_culture", "music_censorship"]
    );

    for (home, visitors, target, eta) in [
        (115, 148, 229, -1.0), // Another player sets the target.
        (223, 134, 224, -1.0), // Just below 60 percent.
        (228, 148, 229, 54.0), // A real, distant estimate.
        (279, 175, 280, -1.0), // The numerical gap got wider.
        (120, 82, 121, -1.0),  // The target fell.
    ] {
        report(&mut g, home, visitors, target, eta);
        ai.record_culture_curves(&g, 0);
        assert!(!blocks(&ai, &g), "{home} {visitors}/{target} {eta}");
    }
}

#[test]
fn atomic_censorship_slots_proactively_without_private_rival_civics() {
    let mut world = board();
    world.world_era = 6;
    world.players[0].civics.insert(crate::name!("space_race"));
    Arc::make_mut(&mut world.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(70);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let fog = world.player_decision_view(0);
    assert!(!fog.players[1].civics.contains(&crate::name!("cold_war")));
    assert_eq!(
        ai.culture_defense_cards(&fog, 0),
        vec!["future_counter_culture", "music_censorship"]
    );

    // At 55% pressure while holding International Space Agency, wait until 60%
    // rather than sacrificing the Suzerain Science multiplier prematurely.
    Arc::make_mut(&mut world.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(55);
    world.players[0]
        .policies
        .insert(crate::name!("international_space_agency"));
    let fog_isa = world.player_decision_view(0);
    assert_eq!(
        ai.culture_defense_cards(&fog_isa, 0),
        vec!["future_counter_culture"]
    );

    // Without International Space Agency and with healthy Amenities, 55% slots
    // proactively in the Atomic era; legacy() stays completely unchanged.
    world.players[0]
        .policies
        .remove(&crate::name!("international_space_agency"));
    let fog_no_isa = world.player_decision_view(0);
    assert_eq!(
        ai.culture_defense_cards(&fog_no_isa, 0),
        vec!["future_counter_culture", "music_censorship"]
    );
    // In Modern era (`world_era == 5`, typical BBG t125-t155 Culture race) once
    // `space_race` is researched, >= 60% threat slots Music Censorship proactively.
    world.world_era = 5;
    Arc::make_mut(&mut world.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(65);
    let fog_modern = world.player_decision_view(0);
    assert_eq!(
        ai.culture_defense_cards(&fog_modern, 0),
        vec!["future_counter_culture", "music_censorship"]
    );
    assert!(AdvancedAi::legacy()
        .culture_defense_cards(&fog_no_isa, 0)
        .is_empty());
}

/// Rome's public view before the turn 82 Economic Alliance in Series 5
/// Game 15. The game first showed a finish estimate on turn 101.
fn rome_and_sweden() -> (Game, AdvancedAi) {
    let mut options = crate::game::GameOptions::new(6, 76, 48, 44_998, 250, 0);
    options.barbarians = false;
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    let mut g = Game::new_with(options);
    g.turn = 82;
    g.world_era = 3;
    for other in 1..6 {
        g.record_contact(0, other);
    }
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    stats.entry(0).or_default().domestic_tourists = Some(46);
    let leader = stats.entry(1).or_default();
    leader.domestic_tourists = Some(49);
    leader.foreign_tourists = Some(0);
    leader.culture_tourists_required = Some(47);
    leader.culture_turns_to_victory = Some(-1.0);
    Arc::make_mut(&mut g.observed_tourism_per_turn)
        .extend([10., 106., 46., 20., 0., 0.].into_iter().enumerate());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.culture_reads_the_engine_clock = true;
    (g, ai)
}

#[test]
fn the_tourism_lead_precedes_the_first_visitor_and_the_first_forecast() {
    let (mut g, ai) = rome_and_sweden();
    assert!(ai.culture_leader_bars_pact(&g, 0, 1));
    assert!(ai.is_culture_open_borders_threat(&g, 0, 1));
    assert!(ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Science) < 0.0);
    assert_eq!(ai.culture_leader_race(&g, 0, 1), None);
    assert_eq!(ai.rival_culture_pressures(&g)[&1], 0);
    assert_eq!(ai.culture_defense_urgency(&g, 0), 0.0);
    assert!(ai.culture_trade_threats(&g, 0).is_empty());
    assert!(ai.culture_defense_cards(&g, 0).is_empty());
    let theater = Item::District {
        district: crate::name!("theater_square"),
        pos: (3, 3),
    };
    let bonus =
        |g: &Game| ai.culture_race_production_bonus(g, 0, &theater, GrandStrategy::Science, 3.0);
    assert!(bonus(&g) > 0.0);
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    assert_eq!(
        ai.culture_race_production_bonus(&g, 0, &monument, GrandStrategy::Science, 1.0),
        0.0
    );
    assert_eq!(
        ai.culture_race_production_bonus(&g, 0, &theater, GrandStrategy::Science, 100.0),
        0.0
    );
    // Another player now sets the target. Keep the route penalty, but
    // leave the queues alone until the ordinary defense would start.
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    stats.get_mut(&0).unwrap().domestic_tourists = Some(45);
    stats.entry(2).or_default().domestic_tourists = Some(46);
    assert_eq!(bonus(&g), 0.0);
    assert!(ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Science) < 0.0);
}

/// Sweden is refused an alliance and open borders, which would bring it
/// tourists, and may still be a friend, which only keeps its army at home.
#[test]
fn a_tourism_leader_may_be_a_friend_but_not_an_ally() {
    let (g, _) = rome_and_sweden();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.culture_reads_the_engine_clock = true;
    assert!(ai.culture_leader_bars_pact(&g, 0, 1));
    assert!(!ai.culture_leader_bars_friendship(&g, 0, 1));
    // The war on a leader, once it is fought, is not ended by a friendship.
    ai.culture_leader_war = Some(1);
    assert!(ai.culture_leader_bars_friendship(&g, 0, 1));
    assert!(!ai.culture_leader_bars_friendship(&g, 0, 2));
    ai.culture_leader_war = None;

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    let offer = |friendship, open_borders, alliance: Option<&str>| crate::game::DiplomaticDeal {
        id: 1,
        from: 1,
        to: 0,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders,
        friendship,
        peace: false,
        alliance: alliance.map(str::to_string),
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: g.turn + 5,
    };
    let value = |deal| ai.incoming_deal_value(&g, 0, &deal, &plan);
    assert!(value(offer(true, false, None)) > 0.0);
    assert!(value(offer(true, true, None)) <= -1_000.0);
    let economic = Some("economic");
    assert!(value(offer(true, false, economic)) <= -1_000.0);

    // A table of five keeps the whole bar.
    let mut small = g;
    small.players[5].is_minor = true;
    assert_eq!(
        ai.culture_leader_bars_friendship(&small, 0, 1),
        ai.culture_leader_bars_pact(&small, 0, 1)
    );
}

#[test]
fn early_bbg_warning_requires_public_evidence_of_both_leads() {
    let (g, ai) = rome_and_sweden();
    let quiet = |ai: &AdvancedAi, g: &Game| {
        assert!(!ai.culture_leader_bars_pact(g, 0, 1));
        assert!(!ai.early_theater_defense(g, 0));
        assert_eq!(ai.culture_route_bonus(g, 0, 1, GrandStrategy::Science), 0.0);
    };
    let mut off = ai.clone();
    off.culture_reads_the_engine_clock = false;
    quiet(&off, &g);
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    quiet(&frozen, &g);
    for change in [
        |g: &mut Game| g.base_ruleset = crate::setup::BaseRuleset::Civ6,
        |g: &mut Game| g.world_era = 2,
        |g: &mut Game| g.victory_conditions.culture = false,
        |g: &mut Game| g.barb_pid = Some(5),
        |g: &mut Game| g.players[1].alive = false,
        |g: &mut Game| {
            g.players[0].met.remove(&1);
        },
        |g: &mut Game| {
            g.players[0].met.remove(&5);
        },
        |g: &mut Game| {
            Arc::make_mut(&mut g.observed_tourism_per_turn).remove(&2);
        },
        |g: &mut Game| {
            Arc::make_mut(&mut g.observed_tourism_per_turn).insert(1, 99.);
        },
        |g: &mut Game| {
            Arc::make_mut(&mut g.observed_tourism_per_turn).insert(2, 54.);
        },
        |g: &mut Game| {
            Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 54.);
        },
        |g: &mut Game| {
            Arc::make_mut(&mut g.observed_public_empire_stats)
                .get_mut(&1)
                .unwrap()
                .domestic_tourists = Some(46)
        },
        |g: &mut Game| {
            Arc::make_mut(&mut g.observed_public_empire_stats)
                .get_mut(&1)
                .unwrap()
                .culture_tourists_required = None
        },
    ] {
        let mut changed = g.clone();
        change(&mut changed);
        quiet(&ai, &changed);
    }
}

/// Canada sent a Trader to Egypt on turn 88 of Deity 030424Z. Egypt had
/// 6 of 49 visitors, 160 domestic tourists and 268 Tourism. The route was
/// still active at Egypt's Culture victory on turn 111.
fn canada_and_egypt() -> (Game, AdvancedAi) {
    let mut g = board();
    g.world_era = 3;
    g.turn = 88;
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    stats.get_mut(&0).unwrap().domestic_tourists = Some(7);
    stats.get_mut(&2).unwrap().domestic_tourists = Some(48);
    let egypt = stats.get_mut(&1).unwrap();
    egypt.foreign_tourists = Some(6);
    egypt.domestic_tourists = Some(160);
    egypt.culture_tourists_required = Some(49);
    egypt.culture_turns_to_victory = Some(-1.0);
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(1, 268.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.culture_reads_the_engine_clock = true;
    (g, ai)
}

#[test]
fn a_trader_can_avoid_a_runaway_before_the_engine_has_a_finish_date() {
    let (mut g, ai) = canada_and_egypt();
    let origin = g.player_city_ids(0)[0];
    let egypt = g.player_city_ids(1)[0];
    let alternative = g.player_city_ids(2)[0];
    let menu = Arc::make_mut(&mut g.observed_route_options);
    for (dest, gold) in [(egypt, 12.0), (alternative, 10.0)] {
        menu.insert(
            (origin, dest),
            crate::rules::Yields {
                gold,
                production: 1.0,
                ..Default::default()
            },
        );
    }
    let choose = |ai: &AdvancedAi, g: &Game| {
        ai.best_trade_route_destination(g, 0, origin, GrandStrategy::Diplomacy)
            .unwrap()
            .1
    };
    let mut off = ai.clone();
    off.culture_reads_the_engine_clock = false;
    assert_eq!(choose(&off, &g), egypt);
    assert_eq!(choose(&ai, &g), alternative);
    assert_eq!(ai.culture_open_borders_threats(&g, 0), BTreeSet::from([1]));
    assert!(ai.is_culture_open_borders_threat(&g, 0, 1));
    assert!(!off.is_culture_open_borders_threat(&g, 0, 1));
    assert!(ai.culture_leader_bars_pact(&g, 0, 1));
    assert!(!off.culture_leader_bars_pact(&g, 0, 1));
    // Other responses still read the ordinary pressure.
    assert_eq!(ai.rival_culture_pressures(&g)[&1], 12);
    assert!(ai.culture_trade_threats(&g, 0).is_empty());
    assert_eq!(ai.culture_defense_urgency(&g, 0), 0.0);
    assert!(ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture) > 0.0);
    Arc::make_mut(&mut g.observed_route_options).remove(&(origin, alternative));
    assert_eq!(choose(&ai, &g), egypt, "the only route remains usable");
}

#[test]
fn detouring_around_egypt_keeps_the_treasury_solvent() {
    let (mut g, ai) = canada_and_egypt();
    g.players[0].gold = 0.0;
    g.players[0].gold_per_turn = -9.3;
    let origin = g.player_city_ids(0)[0];
    let egypt = g.player_city_ids(1)[0];
    let cardiff = g.player_city_ids(2)[0];
    g.players[2].is_minor = true;
    let home = g.found_city_for(0, (14, 10), None);
    let menu = Arc::make_mut(&mut g.observed_route_options);
    for (dest, gold, production) in [(egypt, 12.0, 1.0), (cardiff, 13.0, 0.0), (home, 0.0, 8.0)] {
        menu.insert(
            (origin, dest),
            crate::rules::Yields {
                gold,
                production,
                ..Default::default()
            },
        );
    }
    let detour = |g: &Game| {
        ai.solvent_route_past_culture_leader(g, 0, origin, GrandStrategy::Expansion)
            .map(|(_, city)| city)
    };
    assert_eq!(detour(&g), Some(cardiff));
    let refused = (g.cities[&origin].pos, g.cities[&cardiff].pos);
    Arc::make_mut(&mut g.blocked_trade_routes).insert(refused);
    assert_eq!(detour(&g), Some(egypt));
    g.players[0].gold = 10.0;
    assert_eq!(detour(&g), None);
    g.players[0].gold = 0.0;
    Arc::make_mut(&mut g.observed_route_options).remove(&(origin, egypt));
    assert_eq!(detour(&g), None);
}

#[test]
fn early_tourism_defense_requires_an_observed_lead_and_a_real_opponent() {
    let (g, ai) = canada_and_egypt();
    let guarded = |ai: &AdvancedAi, g: &Game| {
        let route = ai.culture_route_bonus(g, 0, 1, GrandStrategy::Science) < 0.0;
        assert_eq!(route, ai.is_culture_open_borders_threat(g, 0, 1));
        assert_eq!(route, ai.culture_open_borders_threats(g, 0).contains(&1));
        route
    };
    assert!(guarded(&ai, &g));
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(!guarded(&frozen, &g));
    assert!(!guarded(&AdvancedAi::legacy(), &g));
    let changes: [fn(&mut Game); 7] = [
        |g| g.world_era = 2,
        |g| g.victory_conditions.culture = false,
        |g| g.players[1].alive = false,
        |g| g.players[1].is_minor = true,
        |g| {
            g.players[0].met.remove(&1);
        },
        |g| {
            g.players[0].team = Some(1);
            g.players[1].team = Some(1);
        },
        |g| {
            Arc::make_mut(&mut g.observed_tourism_per_turn).remove(&1);
        },
    ];
    for change in changes {
        let mut quiet = g.clone();
        change(&mut quiet);
        assert!(!guarded(&ai, &quiet));
    }
    for (foreign, domestic, required, eta) in [
        (5, 160, Some(49), Some(-1.0)),
        (6, 95, Some(49), Some(-1.0)),
        (6, 160, Some(80), Some(-1.0)),
        (6, 160, Some(16), Some(-1.0)),
        (6, 160, None, Some(-1.0)),
        (6, 160, Some(49), None),
    ] {
        let mut quiet = g.clone();
        let rival = Arc::make_mut(&mut quiet.observed_public_empire_stats)
            .get_mut(&1)
            .unwrap();
        rival.foreign_tourists = Some(foreign);
        rival.domestic_tourists = Some(domestic);
        rival.culture_tourists_required = required;
        rival.culture_turns_to_victory = eta;
        assert!(!guarded(&ai, &quiet));
    }
}

#[test]
fn culture_open_borders_hygiene_follows_industrial_thresholds() {
    let mut g = board();
    g.world_era = 4;
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(38);
    let sci = AdvancedAi::targeting(VictoryTarget::Science);
    let cult = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(sci.culture_open_borders_threats(&g, 0), BTreeSet::from([1]));
    assert!(sci.culture_trade_threats(&g, 0).is_empty());
    assert!(AdvancedAi::legacy()
        .culture_open_borders_threats(&g, 0)
        .is_empty());

    // Before Industrial era (world_era < 4), early low-denominator ratios do
    // not block Open Borders.
    g.world_era = 3;
    assert!(sci.culture_open_borders_threats(&g, 0).is_empty());
    g.world_era = 4;

    // Below CULTURE_THREAT_MIN_TOURISTS (25), small early ratios do not block.
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(20);
    assert!(sci.culture_open_borders_threats(&g, 0).is_empty());
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(38);

    // At >= 35% pressure in Industrial+, incoming Open Borders is refused on
    // non-Culture seats while Culture seats and legacy() stay open.
    let deal = crate::game::DiplomaticDeal {
        id: 1,
        from: 1,
        to: 0,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: true,
        friendship: false,
        peace: false,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: g.turn + 5,
    };
    let sci_plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    let cult_plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        ..sci_plan.clone()
    };
    assert!(sci.incoming_deal_value(&g, 0, &deal, &sci_plan) <= -1_000.0);
    assert!(cult.incoming_deal_value(&g, 0, &deal, &cult_plan) > 0.0);
    assert!(AdvancedAi::legacy().incoming_deal_value(&g, 0, &deal, &sci_plan) > 0.0);

    // At >= 50% pressure in Industrial+, international trade routes away from
    // a Research Alliance are penalized on non-Culture seats while Culture
    // seats and legacy() stay open.
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(55);
    assert!(sci.culture_route_bonus(&g, 0, 1, GrandStrategy::Science) < -50.0);
    assert!(cult.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture) >= 0.0);
    assert_eq!(
        AdvancedAi::legacy().culture_route_bonus(&g, 0, 1, GrandStrategy::Science),
        0.0
    );
}

#[test]
fn post_cold_war_culture_civics_prioritize_heritage_and_environmentalism() {
    let mut g = board();
    g.players[0].civics.insert(crate::name!("humanism"));
    g.players[0].civics.insert(crate::name!("conservation"));
    g.players[0].civics.insert(crate::name!("cold_war"));
    g.players[0].government = Some("democracy".into());

    let mut cult = AdvancedAi::targeting(VictoryTarget::Culture);
    cult.enable_culture_cold_war_window();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };

    // Active controller routes Cultural Heritage -> Environmentalism ahead of
    // Professional Sports and tier-4 government filler.
    assert_eq!(cult.culture_civic_goal(&g, 0), Some("cultural_heritage"));
    assert_eq!(
        cult.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        Some("cultural_heritage")
    );
    g.players[0]
        .civics
        .insert(crate::name!("cultural_heritage"));
    assert_eq!(cult.culture_civic_goal(&g, 0), Some("environmentalism"));
    assert_eq!(
        cult.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        Some("environmentalism")
    );
    g.players[0].civics.insert(crate::name!("environmentalism"));
    assert_eq!(
        cult.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        None
    );

    // Heritage Tourism goal opens at 6-slot tier-2 governments on active AI,
    // while legacy() preserves the historical order and 8-slot floor.
    g.players[0]
        .civics
        .remove(&crate::name!("cultural_heritage"));
    g.players[0].government = Some("monarchy".into());
    let mut legacy = AdvancedAi::legacy();
    legacy.enable_culture_cold_war_window();
    assert_eq!(
        legacy.culture_civic_goal(&g, 0),
        Some("professional_sports")
    );
    assert_eq!(
        legacy.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        None
    );
}

#[test]
fn bbg_culture_hygiene_blocks_open_borders_and_pacts_from_renaissance() {
    let mut g = board();
    g.base_ruleset = crate::setup::BaseRuleset::Bbg;
    g.world_era = 3;
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(22);

    let sci = AdvancedAi::targeting(VictoryTarget::Science);
    let cult = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(sci.culture_open_borders_threats(&g, 0), BTreeSet::from([1]));
    assert!(sci.culture_leader_bars_pact(&g, 0, 1));

    // Under BBG, even a Culture seat refuses Open Borders to a Culture threat
    // that already leads it in foreign tourists.
    let deal = crate::game::DiplomaticDeal {
        id: 2,
        from: 1,
        to: 0,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: true,
        friendship: false,
        peace: false,
        alliance: None,
        joint_war_target: None,
        promise: None,
        demand: false,
        trade: None,
        expires: g.turn + 5,
    };
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    assert!(cult.incoming_deal_value(&g, 0, &deal, &plan) <= -1_000.0);
}

#[test]
fn bbg_culture_recovery_keeps_environmentalism_and_space_race_ahead_of_tier4() {
    let mut options = crate::game::GameOptions::new(2, 24, 16, 44_991, 250, 0);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    options.barbarians = false;
    let mut g = Game::new_with(options);
    g.players[0].government = Some("democracy".to_string());
    g.players[0].civics.insert(crate::name!("conservation"));
    g.players[0]
        .civics
        .insert(crate::name!("cultural_heritage"));
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_cold_war_window();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };

    assert_eq!(
        ai.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        Some("environmentalism"),
        "BBG Culture seat in unthreatened Recovery prioritizes Environmentalism before Tier-4 filler"
    );
    g.players[0].civics.insert(crate::name!("environmentalism"));
    assert_eq!(
        ai.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        Some("space_race"),
        "BBG Culture seat then prioritizes Space Race (Rock Bands) before Tier-4 filler"
    );

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        None,
        "frozen rival preserves legacy Recovery veto"
    );
}

#[test]
fn planning_culture_sweeps_open_borders_through_player_view_and_boosts_uncovered_routes() {
    let mut g = Game::new_full(4, 30, 16, 79_204, 200, 0, false);
    for rival in 1..4 {
        g.record_contact(0, rival);
        g.players[rival].gold = 500.0;
        // Player view hides rival civics while keeping public borders_enforced.
        g.players[rival]
            .civics
            .remove(&crate::name!("early_empire"));
        g.players[rival].borders_enforced = Some(true);
    }
    g.players[0].gold = 500.0;
    g.players[0].civics.insert(crate::name!("early_empire"));
    g.turn = 12; // trade_turn for seat 0 (12 % 6 == 0)
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 60.0);

    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!ai.culture_keeps_every_border_open);
    ai.strategic_bilateral_trade(&mut g, 0, None, GrandStrategy::Culture);
    for rival in 1..4 {
        assert!(
            g.has_open_borders(0, rival),
            "planning Culture seat should sweep Open Borders from rival {rival} even with hidden civics"
        );
        assert!(
            !g.players[rival]
                .civics
                .contains(&crate::name!("early_empire")),
            "temporary Early Empire reveal must be restored after trade"
        );
    }

    // Trade route bonus for uncovered rivals clears routine domestic routes.
    let planning_bonus = ai.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture);
    let legacy = AdvancedAi::legacy();
    let legacy_bonus = legacy.culture_route_bonus(&g, 0, 1, GrandStrategy::Culture);
    assert!(
        planning_bonus > legacy_bonus + 50.0,
        "planning Culture route bonus ({planning_bonus}) should decisively outbid legacy ({legacy_bonus})"
    );
}

#[test]
fn bbg_culture_routes_neighborhood_capitalism_social_media_and_admits_steel_early() {
    let mut options = crate::game::GameOptions::new(2, 24, 16, 44_992, 250, 0);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    options.barbarians = false;
    let mut g = Game::new_with(options);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    g.apply(0, &crate::game::Action::FoundCity { unit: settler })
        .unwrap();
    let cid = g.player_city_ids(0)[0];
    let nbr = g.nbrs(g.cities[&cid].pos)[0];
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("neighborhood"), nbr);
    g.players[0].government = Some("democracy".to_string());
    g.players[0].civics.insert(crate::name!("humanism"));
    g.players[0].civics.insert(crate::name!("conservation"));
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.skip_opening_book();
    ai.enable_culture_cold_war_window();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    // 1. BBG Culture seat with a standing Neighborhood prioritizes Capitalism
    //    (+10 Tourism Shopping Mall) right after Conservation, while frozen skips it.
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("capitalism"));
    assert_eq!(frozen.culture_civic_goal(&g, 0), Some("cultural_heritage"));

    // 2. Post-Space-Race BBG Culture prioritizes Social Media (+50% route Tourism)
    //    ahead of Tier-4 filler.
    g.players[0]
        .civics
        .insert(crate::name!("cultural_heritage"));
    g.players[0].civics.insert(crate::name!("environmentalism"));
    g.players[0].civics.insert(crate::name!("space_race"));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    assert_eq!(
        ai.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        Some("social_media")
    );
    assert_eq!(
        frozen.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        None
    );

    // 3. Before turn 125 specialization, a Renaissance (era 3) Culture seat still
    //    admits Flight steps past a Medieval tech backlog instead of stalling.
    g.turn = 80;
    g.world_era = 3;
    g.players[0].techs.extend(
        g.rules
            .techs
            .iter()
            .filter(|(_, spec)| spec.era < 3)
            .map(|(tech, _)| *tech),
    );
    g.players[0].techs.extend(
        g.rules.tech_ancestors["flight"]
            .iter()
            .map(|t| crate::name::Name::new(t)),
    );
    g.players[0].techs.insert(crate::name!("printing"));
    g.players[0]
        .techs
        .remove(&crate::name!("celestial_navigation"));
    g.players[0].research = None;
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(
        g.players[0].research.as_deref(),
        Some("flight"),
        "Renaissance Culture seat should admit Flight ahead of Medieval backfill"
    );
}

#[test]
fn large_no_barbarians_culture_defense_wakes_early_in_stock_and_bbg_with_parity() {
    let make_board = |bbg: bool, barb: bool, era: usize, domestic: usize, foreign: usize| {
        let mut options = crate::game::GameOptions::new(6, 76, 48, 44_998, 250, 0);
        options.barbarians = barb;
        if bbg {
            options.base_ruleset = crate::setup::BaseRuleset::Bbg;
        }
        let mut g = Game::new_with(options);
        for other in 1..6 {
            g.record_contact(0, other);
        }
        g.world_era = era;
        let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
        stats.entry(0).or_default().domestic_tourists = Some(domestic);
        stats.entry(2).or_default().domestic_tourists = Some(100);
        stats.entry(1).or_default().foreign_tourists = Some(foreign);
        g
    };

    let sci = AdvancedAi::targeting(VictoryTarget::Science);
    let mut frozen = sci.clone();
    frozen.set_rival_rules_frozen();

    // 1. Renaissance low-pressure (28%) stays quiet in both BBG and stock so
    //    Science/adaptive empires do not false-trigger domestic Culture shifts.
    let renaissance = make_board(true, false, 3, 80, 28);
    assert!(sci.culture_trade_threats(&renaissance, 0).is_empty());
    assert_eq!(sci.culture_defense_urgency(&renaissance, 0), 0.0);
    assert_eq!(
        sci.culture_route_bonus(&renaissance, 0, 1, GrandStrategy::Science),
        0.0
    );

    // 1b. Renaissance BBG at >= 30% pressure & >= 12 foreign tourists wakes
    //     domestic-bar defense strictly for bar-holding seats (>= 75% bar),
    //     leaving trade denial, route redirection, non-bar seats, stock GS,
    //     Barbarian-active boards, and frozen rivals untouched.
    let bbg_ren_bar = make_board(true, false, 3, 80, 32);
    assert!(sci.culture_defense_urgency(&bbg_ren_bar, 0) >= 0.30);
    assert!(sci.culture_trade_threats(&bbg_ren_bar, 0).is_empty());
    assert_eq!(
        sci.culture_route_bonus(&bbg_ren_bar, 0, 1, GrandStrategy::Science),
        0.0
    );
    let bbg_ren_non_bar = make_board(true, false, 3, 68, 32);
    assert_eq!(sci.culture_defense_urgency(&bbg_ren_non_bar, 0), 0.0);
    let stock_ren_bar = make_board(false, false, 3, 80, 32);
    assert_eq!(sci.culture_defense_urgency(&stock_ren_bar, 0), 0.0);
    let bbg_ren_barbs = make_board(true, true, 3, 80, 32);
    assert_eq!(sci.culture_defense_urgency(&bbg_ren_barbs, 0), 0.0);
    assert_eq!(frozen.culture_defense_urgency(&bbg_ren_bar, 0), 0.0);

    // 2. Industrial+ at 46% pressure with >= 75% domestic share wakes trade
    //    denial, domestic urgency, and international trade-route redirection
    //    ahead of the stock 50% threshold in both BBG and stock GS.
    for bbg in [true, false] {
        let board = make_board(bbg, false, 4, 80, 46);
        assert_eq!(sci.culture_trade_threats(&board, 0), BTreeSet::from([1]));
        assert!(sci.culture_defense_urgency(&board, 0) >= 0.45);
        assert!(sci.culture_route_bonus(&board, 0, 1, GrandStrategy::Science) < -50.0);

        // Below 75% of the domestic tourist bar (68/100), domestic defense
        // stays quiet rather than pulling a non-bar seat off its lane.
        let low_bar = make_board(bbg, false, 4, 68, 46);
        assert_eq!(sci.culture_defense_urgency(&low_bar, 0), 0.0);

        // Parity: Barbarian-active boards and frozen rivals remain silent at 46%.
        let with_barbs = make_board(bbg, true, 4, 80, 46);
        assert!(sci.culture_trade_threats(&with_barbs, 0).is_empty());
        assert_eq!(sci.culture_defense_urgency(&with_barbs, 0), 0.0);
        assert_eq!(
            sci.culture_route_bonus(&with_barbs, 0, 1, GrandStrategy::Science),
            0.0
        );
        assert!(frozen.culture_trade_threats(&board, 0).is_empty());
        assert_eq!(frozen.culture_defense_urgency(&board, 0), 0.0);
        assert_eq!(
            frozen.culture_route_bonus(&board, 0, 1, GrandStrategy::Science),
            0.0
        );
    }

    // 3. An existing Research Alliance keeps its trade route open through 52%
    //    and redirects once the Culture leader reaches >= 55% on a large
    //    No-Barbarians planning board.
    let mut allied = make_board(false, false, 4, 80, 52);
    allied.players[0].alliances.insert(
        1,
        crate::game::AllianceState {
            kind: "research".into(),
            level: 1,
            points: 1.0,
            ends: allied.turn + 20,
        },
    );
    assert_eq!(
        sci.culture_route_bonus(&allied, 0, 1, GrandStrategy::Science),
        0.0
    );
    Arc::make_mut(&mut allied.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(56);
    assert!(sci.culture_route_bonus(&allied, 0, 1, GrandStrategy::Science) < -50.0);
    assert_eq!(
        frozen.culture_route_bonus(&allied, 0, 1, GrandStrategy::Science),
        0.0
    );
}

#[test]
fn base_and_rf_skip_missing_gs_environmentalism_and_refining() {
    let mut g = board();
    let mut rules = (*g.rules).clone();
    rules.civics.remove("environmentalism");
    rules.techs.remove("refining");
    rules.techs.remove("buttress");
    if let Some(oil) = rules.resources.get_mut("oil") {
        oil.tech = Some("steel".into());
    }
    g.rules = std::sync::Arc::new(rules.into());
    g.players[0].civics.insert(crate::name!("humanism"));
    g.players[0].civics.insert(crate::name!("conservation"));
    g.players[0].civics.insert(crate::name!("cold_war"));
    g.players[0]
        .civics
        .insert(crate::name!("cultural_heritage"));
    g.players[0].government = Some("democracy".into());

    let mut cult = AdvancedAi::targeting(VictoryTarget::Culture);
    cult.enable_culture_cold_war_window();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    assert_ne!(cult.culture_civic_goal(&g, 0), Some("environmentalism"));
    assert_eq!(
        cult.culture_post_cold_war_tourism_civic(&g, 0, GrandStrategy::Culture, &plan),
        None
    );

    // Naval goal must skip nonexistent `refining` and proceed to `electricity` once `steam_power` is known.
    g.players[0]
        .techs
        .insert(crate::name!("celestial_navigation"));
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    g.players[0].techs.insert(crate::name!("cartography"));
    g.players[0].techs.insert(crate::name!("square_rigging"));
    g.players[0].techs.insert(crate::name!("industrialization"));
    g.players[0].techs.insert(crate::name!("rifling"));
    g.players[0].techs.insert(crate::name!("steam_power"));
    let naval_goal = crate::ai::BasicAi::water_research_goal(&g, 0);
    assert_ne!(naval_goal, Some("refining"));
}

#[test]
fn all_victories_disabled_falls_back_to_expansion_not_recovery() {
    let mut g = board();
    g.victory_conditions = crate::game::VictoryConditions {
        science: false,
        culture: false,
        domination: false,
        religious: false,
        diplomatic: false,
        score: false,
    };
    let ai = AdvancedAi::new();
    assert_eq!(
        ai.rival_victory_pressure(&g, 0).strategy,
        GrandStrategy::Expansion
    );
    assert_ne!(ai.victory_focus(&g, 0).strategy, GrandStrategy::Recovery);
}

#[test]
fn custom_turn_limit_above_speed_cap_does_not_slow_opening_expansion() {
    let mut g = board();
    g.game_speed = civvis_rules::setup::GameSpeed::Online;
    g.max_turns = 250;
    let stock_band = AdvancedAi::expansion_band_turn(&g);
    g.max_turns = 1500;
    let inflated_band = AdvancedAi::expansion_band_turn(&g);
    assert_eq!(
        inflated_band, stock_band,
        "Turn Limit 1500 on Online speed must not stretch opening expansion beyond stock speed cap"
    );
}

#[test]
fn zero_city_states_deprioritizes_amani_for_diplomacy() {
    let mut g = board();
    for i in 0..g.players.len() {
        if g.players[i].is_city_state() {
            g.players[i].alive = false;
        }
    }
    let order = AdvancedAi::governor_priority(&g, GrandStrategy::Diplomacy);
    assert_eq!(order[0], "pingala");
    assert_eq!(*order.last().unwrap(), "amani");
}

#[test]
fn nzinga_mbande_kongo_is_not_blocked_as_mvemba() {
    let mut g = board();
    g.players[0].civ = "Kongo".into();
    assert!(
        g.seats_mvemba(0),
        "default Kongo without leader identity stays Mvemba"
    );
    std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_NZINGA_MBANDE".into());
    assert!(
        !g.seats_mvemba(0),
        "Leader Pass Nzinga Mbande must not be treated as Mvemba"
    );
}

#[test]
fn cpl_practice_earliest_culture_prioritizes_opera_ballet_hegemony_and_early_defense() {
    let mut g = Game::new_with(crate::game::GameOptions {
        base_ruleset: civvis_rules::setup::BaseRuleset::CplPractice,
        barbarians: false,
        ..crate::game::GameOptions::new(8, 56, 36, 42_101, 250, 0)
    });
    g.victory_conditions.culture = true;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    let cid = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    crate::game::install_test_district(&mut g, cid, "theater_square");
    g.cities.get_mut(&cid).unwrap().buildings.extend([
        crate::name!("amphitheater"),
        crate::name!("broadcast_center"),
    ]);
    g.grant_great_work(0, "writing", 2, "Writer A");
    g.grant_great_work(0, "writing", 2, "Writer B");
    g.players[0].civics.insert(crate::name!("humanism"));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_cold_war_window();

    // With 2+ housed Great Works of Writing under CPL 150-Tourism rules,
    // `opera_ballet` (+100% Writing Tourism) is prioritized right after Humanism.
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("opera_ballet"));

    // Once earlier milestones are completed, `cultural_hegemony` (+25% empire
    // Tourism) is prioritized ahead of Cold War / Professional Sports.
    for civic in [
        "opera_ballet",
        "conservation",
        "cultural_heritage",
        "environmentalism",
        "space_race",
        "social_media",
    ] {
        g.players[0].civics.insert(Name::new(civic));
    }
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("cultural_hegemony"));

    // On an 8-player CPL Practice board (`tourism_tourism_to_move_citizen = 150`),
    // trade-threat thresholds wake in Renaissance (`world_era >= 3`) at 38% / 15 tourists.
    let defender = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(defender.culture_trade_threat_thresholds(&g), (3, 15, 38));
    g.world_era = 3;
    g.record_contact(0, 1);
    let rival_stats = Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default();
    rival_stats.foreign_tourists = Some(16);
    let bar_stats = Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(2)
        .or_default();
    bar_stats.domestic_tourists = Some(40);
    assert!(
        defender.culture_trade_threats(&g, 0).contains(&1),
        "8-player 150-Tourism CPL board must flag a 40% / 16-tourist Renaissance contender"
    );
}

fn recovering(g: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: g.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    }
}

#[test]
fn culture_carries_on_in_a_distant_war_but_defends_a_city_in_danger() {
    let mut g = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let mut plan = recovering(&g);
    ai.keep_culture_plan(&g, 0, &mut plan);
    assert_eq!(plan.strategy, GrandStrategy::Recovery);
    g.players[0].civics.insert(crate::name!("nationalism"));
    g.at_war.insert((0, 1));
    g.board_written();
    let cid = g.player_city_ids(0)[0];
    let mut town = plan.clone();
    town.threatened_city = Some(cid);
    ai.keep_culture_plan(&g, 0, &mut plan);
    assert_eq!(plan.strategy, GrandStrategy::Culture);
    assert_eq!(plan.target_player, Some(1));
    assert_eq!(plan.target_city, town.target_city);

    // A warning still holds the city's queue. An actual attack keeps
    // the empire in Recovery too.
    for (last_attacked, expected) in [
        (0, GrandStrategy::Culture),
        (g.turn - 3, GrandStrategy::Recovery),
        (g.turn - 4, GrandStrategy::Culture),
    ] {
        g.cities.get_mut(&cid).unwrap().last_attacked = last_attacked;
        g.board_written();
        let mut turn = town.clone();
        ai.keep_culture_plan(&g, 0, &mut turn);
        assert_eq!(turn.strategy, expected);
        assert_eq!(turn.threatened_city, Some(cid));
    }
}

#[test]
fn an_active_military_counter_keeps_its_strategy_and_target() {
    let mut g = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    g.players[0].civics.insert(crate::name!("nationalism"));
    let mut plan = recovering(&g);
    plan.strategy = GrandStrategy::Conquest;
    let target = plan.target_city;
    ai.keep_culture_plan(&g, 0, &mut plan);
    assert_eq!(plan.strategy, GrandStrategy::Conquest);
    assert_eq!(plan.target_city, target);
}

#[test]
fn a_live_or_frozen_seat_keeps_the_assessed_plan() {
    let mut g = board();
    g.players[0].civics.insert(crate::name!("nationalism"));
    let unaffected = |ai: &AdvancedAi, game: &Game| {
        let mut plan = recovering(game);
        ai.keep_culture_plan(game, 0, &mut plan);
        assert_eq!(plan.strategy, GrandStrategy::Recovery);
        assert!(!ai.racing_for_visitors(game, 0));
    };
    let mut live = AdvancedAi::targeting(VictoryTarget::Culture);
    live.set_keeps_its_assignment();
    unaffected(&live, &g);
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Culture);
    frozen.set_rival_rules_frozen();
    unaffected(&frozen, &g);
    unaffected(&AdvancedAi::targeting(VictoryTarget::Science), &g);
    let mut lost = AdvancedAi::targeting(VictoryTarget::Culture);
    lost.lane_lost = true;
    unaffected(&lost, &g);
    let mut team = g.clone();
    team.players[0].team = Some(0);
    team.players[2].team = Some(0);
    unaffected(&AdvancedAi::targeting(VictoryTarget::Culture), &team);
    let mut bbg = g.clone();
    bbg.base_ruleset = crate::setup::BaseRuleset::Bbg;
    unaffected(&AdvancedAi::targeting(VictoryTarget::Culture), &bbg);
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let pos = g.cities[&g.player_city_ids(0)[0]].pos;
    Arc::make_mut(&mut g.host_observed).insert(pos);
    unaffected(&ai, &g);
    Arc::make_mut(&mut g.host_observed).clear();
    g.victory_conditions.culture = false;
    unaffected(&ai, &g);
}

fn tourism_markets(governments: &[&str]) -> Game {
    let mut g = Game::new_full(governments.len() + 1, 45, 30, 79_217, 250, 0, false);
    g.current = 0;
    g.turn = 140;
    g.players[0].government = Some("merchant_republic".to_owned());
    g.players[0].civics.extend([
        crate::name!("exploration"),
        crate::name!("class_struggle"),
        crate::name!("suffrage"),
    ]);
    for (index, government) in governments.iter().enumerate() {
        let rival = index + 1;
        g.record_contact(0, rival);
        g.players[rival].government = Some((*government).to_owned());
        Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(rival)
            .or_default()
            .domestic_tourists = Some(if rival == 1 { 200 } else { 100 });
    }
    g.open_government(0);
    g
}

#[test]
fn four_markets_can_outweigh_the_leading_defender() {
    let mut g = tourism_markets(&[
        "communism",
        "democracy",
        "democracy",
        "democracy",
        "democracy",
    ]);
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(
        ai.culture_government_match(&g, 0, GrandStrategy::Culture)
            .as_deref(),
        Some("communism")
    );
    ai.strategic_government(&mut g, 0, GrandStrategy::Culture);
    assert_eq!(g.players[0].government.as_deref(), Some("democracy"));
}

#[test]
fn a_split_field_can_reward_waiting_for_a_better_match() {
    let mut g = tourism_markets(&[
        "communism",
        "democracy",
        "democracy",
        "monarchy",
        "theocracy",
    ]);
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.strategic_government(&mut g, 0, GrandStrategy::Culture);
    assert_eq!(
        g.players[0].government.as_deref(),
        Some("merchant_republic")
    );
    g.players[4].government = Some("democracy".to_owned());
    g.board_written();
    g.open_government(0);
    ai.strategic_government(&mut g, 0, GrandStrategy::Culture);
    assert_eq!(
        g.players[0].government.as_deref(),
        Some("democracy"),
        "equal losses justify the extra policy slots"
    );
}

#[test]
fn only_living_markets_in_contact_can_outweigh_the_defender() {
    let mut g = tourism_markets(&[
        "communism",
        "democracy",
        "democracy",
        "democracy",
        "democracy",
    ]);
    g.players[0].met.remove(&2);
    g.players[0].met.remove(&3);
    g.players[4].alive = false;
    g.board_written();
    AdvancedAi::targeting(VictoryTarget::Culture).strategic_government(
        &mut g,
        0,
        GrandStrategy::Culture,
    );
    assert_eq!(g.players[0].government.as_deref(), Some("communism"));
}

#[test]
fn a_match_does_not_justify_anarchy_or_a_locked_government() {
    let g = tourism_markets(&[
        "communism",
        "democracy",
        "democracy",
        "democracy",
        "democracy",
    ]);
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let mut locked = g.clone();
    locked.players[0].civics.remove(&crate::name!("suffrage"));
    let mut used = g.clone();
    used.players[0]
        .past_governments
        .insert("democracy".to_owned());
    for mut game in [locked, used] {
        ai.strategic_government(&mut game, 0, GrandStrategy::Culture);
        assert_eq!(
            game.players[0].government.as_deref(),
            Some("merchant_republic")
        );
    }
}

#[test]
fn a_frozen_culture_seat_keeps_matching_the_leader() {
    let mut g = tourism_markets(&[
        "communism",
        "democracy",
        "democracy",
        "democracy",
        "democracy",
    ]);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.set_rival_rules_frozen();
    ai.strategic_government(&mut g, 0, GrandStrategy::Culture);
    assert_eq!(g.players[0].government.as_deref(), Some("communism"));
}
