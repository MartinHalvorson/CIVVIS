use super::*;
use crate::game::{Action, DealItems};
use std::sync::Arc;

fn board() -> Game {
    let mut g = Game::new_full(3, 30, 20, 79_212, 250, 0, false);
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

#[cfg(any())]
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
    ai.government_capacity_fallback = true;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: g.turn,
        rush: false,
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

#[cfg(any())]
fn culture_researches_a_government_its_chooser_will_adopt() {
    let mut g = board();
    let withheld = [
        "conservation",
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
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_government_ladder_2();
    ai.government_capacity_fallback = false;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
        rush: false,
    };
    assert!(g.available_civics(0).contains(&crate::name!("suffrage")));
    let mut capacity = g.clone();
    ai.government_capacity_fallback = true;
    ai.advanced_research(&mut capacity, 0, &plan);
    assert_eq!(capacity.players[0].civic.as_deref(), Some("class_struggle"));
    ai.government_capacity_fallback = false;
    let mut matching = g.clone();
    matching.players[2].government = Some("communism".to_string());
    ai.advanced_research(&mut matching, 0, &plan);
    assert_eq!(
        matching.players[0].civic.as_deref(),
        Some("class_struggle"),
        "matching the leading Culture defender remains an eligible goal"
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].civic.as_deref(), Some("suffrage"));
    g.players[0].civics.insert(crate::name!("suffrage"));
    ai.strategic_government(&mut g, 0, GrandStrategy::Recovery);
    assert_eq!(g.players[0].government.as_deref(), Some("democracy"));
}

#[cfg(any())]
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
    assert_eq!(ai.culture_civic_goal(&g, 0), Some("professional_sports"));
}

#[cfg(any())]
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
        rush: false,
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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
        rush: false,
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

#[cfg(any())]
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

#[cfg(any())]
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
        rush: false,
    };
    ai.advanced_production(&mut g, 0, &plan, false);
    assert_eq!(g.cities[&cid].queue.first(), Some(&recovery));
}

#[cfg(any())]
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

/// `culture-threat-early`: the registry row ships off, its toggles are twins,
/// and off the defence keeps version one's 50-percent bar exactly.
#[cfg(any())]
fn culture_threat_early_ships_off_and_keeps_the_halfway_bar_off() {
    let gene = crate::ai::GENES
        .iter()
        .find(|gene| gene.tag == "culture-threat-early")
        .unwrap();
    assert!(gene.opt_in());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!ai.culture_threat_early, "the gene ships off");
    assert!(!AdvancedAi::legacy().culture_threat_early);
    assert_eq!(ai.culture_threat_pressure(), CULTURE_THREAT_PRESSURE);
    assert_eq!(CULTURE_THREAT_PRESSURE, 50);
    (gene.enable)(&mut ai);
    assert!(ai.culture_threat_early);
    assert_eq!(ai.culture_threat_pressure(), CULTURE_THREAT_PRESSURE_EARLY);
    assert_eq!(CULTURE_THREAT_PRESSURE_EARLY, 30);
    (gene.disable)(&mut ai);
    assert!(!ai.culture_threat_early);
    assert_eq!(ai.culture_threat_pressure(), 50);
}

/// A rival at 35 percent of the bar is a threat only with the gene on; one
/// at 29 percent is a threat to neither, and the urgency follows the bar.
#[cfg(any())]
fn early_threshold_admits_a_thirty_five_percent_rival_and_off_keeps_fifty() {
    let mut g = board();
    // Player 1's pressure is 100 * foreign / max(other domestic) = foreign / 100.
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(35);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(
        ai.culture_trade_threats(&g, 0).is_empty(),
        "off, 35 percent is below the halfway bar"
    );
    assert_eq!(ai.culture_defense_urgency(&g, 0), 0.0);
    assert!(ai.culture_defense_cards(&g, 0).is_empty());
    ai.enable_culture_threat_early();
    assert_eq!(ai.culture_trade_threats(&g, 0), BTreeSet::from([1]));
    assert_eq!(ai.culture_defense_urgency(&g, 0), 0.35);
    assert_eq!(
        ai.culture_defense_cards(&g, 0),
        vec!["future_counter_culture"]
    );
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(29);
    assert!(ai.culture_trade_threats(&g, 0).is_empty());
    assert_eq!(ai.culture_defense_urgency(&g, 0), 0.0);
    // The same guards as version one: an unmet or dead rival is no threat.
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(35);
    g.players[0].met.remove(&1);
    assert!(ai.culture_trade_threats(&g, 0).is_empty());
    g.record_contact(0, 1);
    g.players[1].alive = false;
    assert!(ai.culture_trade_threats(&g, 0).is_empty());
}

/// With the gene on nothing is sold to the threat itself; sales to other
/// buyers and purchases from the threat stay open, and off the filter is
/// exactly version one's.
#[cfg(any())]
fn early_defense_refuses_every_sale_to_the_threat_only() {
    let threats = BTreeSet::from([1]);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let mut deal = QuickDeal {
        partner: 1,
        category: "luxury".into(),
        item: "silk".into(),
        direction: "sell".into(),
        offer: DealItems::default(),
        request: DealItems::default(),
        my_value: 100.0,
        partner_value: 100.0,
    };
    assert!(AdvancedAi::culture_deal_safe(&deal, &threats));
    assert!(
        ai.culture_deal_allowed(&deal, &threats),
        "off: version one sells luxuries"
    );
    ai.enable_culture_threat_early();
    assert!(!ai.culture_deal_allowed(&deal, &threats));
    for (category, item) in [
        ("strategic", "iron"),
        ("gold", "gold"),
        ("diplomatic", "open_borders"),
    ] {
        deal.category = category.into();
        deal.item = item.into();
        assert!(
            !ai.culture_deal_allowed(&deal, &threats),
            "{category}/{item}"
        );
    }
    deal.category = "luxury".into();
    deal.item = "silk".into();
    deal.partner = 2;
    assert!(
        ai.culture_deal_allowed(&deal, &threats),
        "a bystander may buy"
    );
    deal.partner = 1;
    deal.direction = "buy".into();
    assert!(
        ai.culture_deal_allowed(&deal, &threats),
        "buying from the threat is fine"
    );
    deal.direction = "sell".into();
    deal.category = "great_work".into();
    deal.partner = 2;
    assert!(
        !ai.culture_deal_allowed(&deal, &threats),
        "version one's great-work veto still holds for every buyer"
    );
    assert!(
        ai.culture_deal_allowed(&deal, &BTreeSet::new()),
        "no threat, no veto"
    );
}

/// The threat is denounced once, the most pressing first, only with the
/// gene on, and only while the engine calls the denouncement legal.
#[cfg(any())]
fn early_defense_denounces_the_culture_threat_once() {
    let mut g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(ai.culture_trade_threats(&g, 0), BTreeSet::from([1]));
    assert_eq!(ai.culture_threat_denunciation(&mut g, 0), None, "off");
    assert!(g.players[0].denounced_until.is_empty());
    ai.enable_culture_threat_early();
    assert_eq!(ai.culture_threat_denunciation(&mut g, 0), Some(1));
    assert!(g.players[0]
        .denounced_until
        .get(&1)
        .is_some_and(|until| *until > g.turn));
    assert_eq!(
        ai.culture_threat_denunciation(&mut g, 0),
        None,
        "an active denouncement is not repeated"
    );
    // A second threat under a friendship cannot be denounced; nothing else is.
    let mut friends = board();
    Arc::make_mut(&mut friends.observed_public_empire_stats)
        .get_mut(&1)
        .unwrap()
        .foreign_tourists = Some(0);
    Arc::make_mut(&mut friends.observed_public_empire_stats)
        .get_mut(&2)
        .unwrap()
        .foreign_tourists = Some(40);
    friends.players[0]
        .friends_until
        .insert(2, friends.turn + 30);
    assert_eq!(ai.culture_trade_threats(&friends, 0), BTreeSet::from([2]));
    assert_eq!(ai.culture_threat_denunciation(&mut friends, 0), None);
    assert!(friends.players[0].denounced_until.is_empty());
}

/// A threat's own passage proposal is refused with the gene on and valued
/// as version one values it when the gene is off.
#[cfg(any())]
fn early_defense_refuses_the_threats_open_borders_proposal() {
    let g = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
        rush: false,
    };
    let deal = crate::game::DiplomaticDeal {
        id: 1,
        from: 1,
        to: 0,
        give_gold: 0.0,
        request_gold: 0.0,
        open_borders: true,
        friendship: false,
        peace: false,
        alliance: None,
        defensive_pact: false,
        joint_war_target: None,
        promise: None,
        demand: false,
        expires: g.turn + 5,
    };
    let off = ai.incoming_deal_value(&g, 0, &deal, &plan);
    assert!(off > 0.0, "version one accepts passage: {off}");
    ai.enable_culture_threat_early();
    assert_eq!(ai.incoming_deal_value(&g, 0, &deal, &plan), -1_000.0);
    let mut bystander = deal.clone();
    bystander.from = 2;
    assert_eq!(ai.incoming_deal_value(&g, 0, &bystander, &plan), off);
}

#[cfg(any())]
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
        rush: false,
    };
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].civic.as_deref(), Some("conservation"));
    assert!(
        !ai.lane_lost,
        "low accumulated tourism is not a verdict on an assigned Culture finish"
    );
}

#[cfg(any())]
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
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("archaeological_museum"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_government_ladder_2();
    ai.government_capacity_fallback = true;
    let mut plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
        rush: false,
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

#[cfg(any())]
fn housed_museum_works_unlock_heritage_before_a_later_government() {
    for kind in ["art", "artifact"] {
        let g = heritage_ready_board(kind, 3);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_government_ladder_2();
        ai.government_capacity_fallback = true;
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 1,
            assessed_turn: g.turn,
            rush: false,
        };
        let mut baseline = g.clone();
        ai.advanced_research(&mut baseline, 0, &plan);
        assert_eq!(
            baseline.players[0].civic.as_deref(),
            Some("corporate_libertarianism")
        );
        ai.enable_culture_cold_war_window();
        let mut treatment = g.clone();
        ai.advanced_research(&mut treatment, 0, &plan);
        assert_eq!(
            treatment.players[0].civic.as_deref(),
            Some("cultural_heritage")
        );
        treatment.players[0]
            .civics
            .insert(crate::name!("cultural_heritage"));
        ai.strategic_policies(&mut treatment, 0, GrandStrategy::Culture);
        assert!(treatment.players[0]
            .policies
            .contains(&crate::name!("heritage_tourism")));
        treatment.players[0].civic = None;
        ai.advanced_research(&mut treatment, 0, &plan);
        assert_eq!(
            treatment.players[0].civic.as_deref(),
            Some("corporate_libertarianism")
        );
        let mut science = AdvancedAi::targeting(VictoryTarget::Science);
        science.enable_government_ladder_2();
        science.government_capacity_fallback = true;
        let mut control = g.clone();
        science.advanced_research(&mut control, 0, &plan);
        science.enable_culture_cold_war_window();
        let mut enabled = g.clone();
        science.advanced_research(&mut enabled, 0, &plan);
        assert_eq!(control.players[0].civic, enabled.players[0].civic);
    }
}

#[cfg(any())]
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
    assert_eq!(ai.culture_heritage_unlock_goal(&early, 0), None);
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

#[cfg(any())]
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

#[cfg(any())]
fn music_censorship_reads_global_bar_and_not_low_early_pressure_or_small_own_domestic() {
    let mut g = board();
    g.players[0].civics.insert(crate::name!("space_race"));
    g.players[1].civics.insert(crate::name!("cold_war"));
    // Player 2 holds a large global domestic bar (400), our domestic is small (60),
    // and player 1 has 50 foreign tourists (12.5% of global bar, 83% of our domestic).
    // Even with a visible Rock Band beside our capital, player 1 is far from winning.
    for (pid, domestic, foreign) in [(0, 60, 0), (1, 60, 50), (2, 400, 0)] {
        let stats = Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(pid)
            .or_default();
        stats.domestic_tourists = Some(domestic);
        stats.foreign_tourists = Some(foreign);
    }
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    g.spawn_unit("rock_band", 1, home);
    assert!(
        !AdvancedAi::culture_visible_band_threat(&g, 0, &BTreeSet::from([1])),
        "visible Rock Band must compare against the global bar (400), not our own small domestic count (60)"
    );

    // Under culture-threat-early, a 35% pressure rival with Cold War gets
    // passive Future Counter-Culture, not the -1 Amenity Music Censorship tax.
    for (pid, domestic, foreign) in [(0, 100, 0), (1, 60, 35), (2, 80, 0)] {
        let stats = Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(pid)
            .or_default();
        stats.domestic_tourists = Some(domestic);
        stats.foreign_tourists = Some(foreign);
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_culture_threat_early();
    assert_eq!(
        ai.culture_defense_cards(&g, 0),
        vec!["future_counter_culture"],
        "35% early pressure must not pay Music Censorship's empire-wide Amenity penalty"
    );
}
