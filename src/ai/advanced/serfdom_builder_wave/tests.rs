//! Focused unit tests for `serfdom-builder-wave`.

use super::*;
use crate::ai::Ai;
use crate::game::{Action, Item};

fn three_city_board() -> (Game, StrategicPlan, Vec<u32>) {
    let (mut g, cities) = crate::ai::industrial_zones::tests::producer_empire("SBW", 814_203, 3);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 45;
    g.current = 0;
    let player = &mut g.players[0];
    player.civ = "Rome".into();
    player.government = Some("classical_republic".into());
    player.civic = None;
    player.civic_progress = 0.0;
    player.gold = 320.0;
    player.gold_per_turn = 18.0;
    player.civics.extend([
        crate::name!("code_of_laws"),
        crate::name!("craftsmanship"),
        crate::name!("foreign_trade"),
        crate::name!("early_empire"),
        crate::name!("state_workforce"),
        crate::name!("political_philosophy"),
        crate::name!("mysticism"),
    ]);
    for &cid in &cities {
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 4;
        city.loyalty = 100.0;
        city.hp = 200;
        city.queue.clear();
    }
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
    };
    (g, plan, cities)
}

fn prepare_high_yield_unimproved_tiles(g: &mut Game, cid: u32, count: usize) -> Vec<Pos> {
    let center = g.cities[&cid].pos;
    let mut picked = Vec::new();
    for pos in g.map.disk(center, 2) {
        if pos == center || picked.len() >= count {
            continue;
        }
        let Some(tile) = g.map.tiles.get_mut(&pos) else {
            continue;
        };
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.owner_city = Some(cid);
        if !g.cities[&cid].owned_tiles.contains(&pos) {
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
        picked.push(pos);
    }
    g.players[0].techs.insert(crate::name!("mining"));
    g.board_written();
    assert_eq!(picked.len(), count);
    picked
}

fn silk_city_state_board() -> (Game, usize, u32) {
    let mut g = Game::new_full(2, 40, 24, 774_261, 250, 1, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 48;
    g.current = 0;
    let minor = g.players.iter().find(|p| p.is_city_state()).unwrap().id;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let host = g.player_city_ids(minor)[0];
    let center = g.cities[&host].pos;
    let far = (0..40)
        .flat_map(|x| (0..24).map(move |y| (x, y)))
        .filter(|at| g.map.tiles.contains_key(at))
        .max_by_key(|at| g.wdist(*at, center))
        .unwrap();
    let home = g.found_city_for(0, far, None);
    g.cities.get_mut(&home).unwrap().pop = 6;
    g.record_contact(0, minor);
    g.record_contact(1, minor);

    g.players[0].techs.insert(crate::name!("irrigation"));
    let plot = g.nbrs(center)[0];
    let tile = g.map.tiles.get_mut(&plot).unwrap();
    tile.owner_city = Some(host);
    tile.resource = Some(crate::name!("silk"));
    tile.improvement = Some(crate::name!("plantation"));
    if !g.cities[&host].owned_tiles.contains(&plot) {
        g.cities.get_mut(&host).unwrap().owned_tiles.push(plot);
    }
    g.players[0].envoys.retain(|(at, _)| *at != minor);
    g.players[1].envoys.retain(|(at, _)| *at != minor);
    g.players[0].envoys.push((minor, 2));
    g.players[1].envoys.push((minor, 2));
    g.players[0].envoys_free = 1;
    g.board_written();
    (g, minor, home)
}

#[test]
fn off_by_default_is_exact_noop_across_civics_policies_gold_and_envoys() {
    super::super::test_support::opt_in_off_in_both_controllers("serfdom-builder-wave", |ai| {
        ai.serfdom_builder_wave
    });

    let (mut g, plan, cities) = three_city_board();
    prepare_high_yield_unimproved_tiles(&mut g, cities[0], 4);
    let menu = g.available_civics(0);
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(off.serfdom_wave_civic_goal(&g, 0, &plan, &menu), None);

    let mut feud_g = g.clone();
    feud_g.players[0].civics.extend([
        crate::name!("games_recreation"),
        crate::name!("defensive_tactics"),
        crate::name!("feudalism"),
    ]);
    assert_eq!(off.builder_charge_window_card(&feud_g, 0), None);
    assert!(!off.serfdom_wave_builder_purchase(&mut feud_g, 0, &plan));

    let (mut envoy_g, minor, _) = silk_city_state_board();
    assert!(!off.serfdom_wave_luxury_envoy(&mut envoy_g, 0));
    assert_eq!(envoy_g.suzerain_of(minor), None);

    // Frozen rival chair remains an exact no-op even if the flag is set.
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_serfdom_builder_wave();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.serfdom_wave_civic_goal(&g, 0, &plan, &menu), None);
    assert_eq!(frozen.builder_charge_window_card(&feud_g, 0), None);
    assert!(!frozen.serfdom_wave_builder_purchase(&mut feud_g, 0, &plan));
    assert!(!frozen.serfdom_wave_luxury_envoy(&mut envoy_g, 0));
}

#[test]
fn cross_lane_feudalism_civic_chain_steps_and_respects_safety_and_lane_guards() {
    let (mut g, plan, cities) = three_city_board();
    // Boost Empire Culture above the 18.0 drama_poetry detour floor so a
    // Science/Diplomacy seat steps straight into `games_recreation`.
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cities[0],
        crate::rules::Yields {
            culture: 22.0,
            ..crate::rules::Yields::default()
        },
    );
    g.board_written();
    assert!(g.empire_reading(0).culture >= 20.0);

    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.enable_serfdom_builder_wave();

    // Step 1: games_recreation
    let avail1 = g.available_civics(0);
    assert_eq!(
        sci.serfdom_wave_civic_goal(&g, 0, &plan, &avail1),
        Some("games_recreation")
    );
    let mut g_adopt = g.clone();
    sci.advanced_research(&mut g_adopt, 0, &plan);
    assert_eq!(
        g_adopt.players[0].civic.as_deref(),
        Some("games_recreation")
    );

    // Low-culture guard (< max(3*4, 18) = 18.0) without Feudalism boost takes drama_poetry first.
    let mut low_cult = g.clone();
    std::sync::Arc::make_mut(&mut low_cult.observed_city_yield_adjustments).clear();
    low_cult.board_written();
    if low_cult.empire_reading(0).culture < 18.0 {
        let low_avail = low_cult.available_civics(0);
        assert_eq!(
            sci.serfdom_wave_civic_goal(&low_cult, 0, &plan, &low_avail),
            Some("drama_poetry")
        );
        // Once Feudalism is boosted (6 farms), skip the drama_poetry detour even on low Culture.
        low_cult.players[0]
            .boosted_civics
            .insert(crate::name!("feudalism"));
        assert_eq!(
            sci.serfdom_wave_civic_goal(&low_cult, 0, &plan, &low_avail),
            Some("games_recreation")
        );
    }

    // Culture target takes drama_poetry before games_recreation even with high Culture.
    let mut cult = AdvancedAi::targeting(VictoryTarget::Culture);
    cult.enable_serfdom_builder_wave();
    assert_eq!(
        cult.serfdom_wave_civic_goal(&g, 0, &plan, &avail1),
        Some("drama_poetry")
    );

    // Step 2: defensive_tactics
    g.players[0].civics.insert(crate::name!("games_recreation"));
    let avail2 = g.available_civics(0);
    assert_eq!(
        sci.serfdom_wave_civic_goal(&g, 0, &plan, &avail2),
        Some("defensive_tactics")
    );

    // Step 3: feudalism
    g.players[0]
        .civics
        .insert(crate::name!("defensive_tactics"));
    let avail3 = g.available_civics(0);
    assert_eq!(
        sci.serfdom_wave_civic_goal(&g, 0, &plan, &avail3),
        Some("feudalism")
    );

    // Guards: war, Recovery, threatened city, past turn 76 Online, Religion lane,
    // stored civic progress > 0, low city HP, and < 3 cities (when unboosted & before defensive_tactics).
    let mut at_war = g.clone();
    at_war.at_war.insert((0, 1));
    assert_eq!(
        sci.serfdom_wave_civic_goal(&at_war, 0, &plan, &avail3),
        None
    );

    let rec_plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        ..plan.clone()
    };
    assert_eq!(sci.serfdom_wave_civic_goal(&g, 0, &rec_plan, &avail3), None);

    let threat_plan = StrategicPlan {
        threatened_city: Some(cities[0]),
        ..plan.clone()
    };
    assert_eq!(
        sci.serfdom_wave_civic_goal(&g, 0, &threat_plan, &avail3),
        None
    );

    let mut late = g.clone();
    late.turn = 77;
    assert_eq!(sci.serfdom_wave_civic_goal(&late, 0, &plan, &avail3), None);

    let mut rel = AdvancedAi::targeting(VictoryTarget::Religion);
    rel.enable_serfdom_builder_wave();
    assert_eq!(rel.serfdom_wave_civic_goal(&g, 0, &plan, &avail3), None);

    let mut ongoing = g.clone();
    ongoing.players[0].civic = Some("recorded_history".into());
    ongoing.players[0].civic_progress = 8.0;
    assert_eq!(
        sci.serfdom_wave_civic_goal(&ongoing, 0, &plan, &avail3),
        None
    );

    let mut damaged = g.clone();
    damaged.cities.get_mut(&cities[1]).unwrap().hp = 140;
    assert_eq!(
        sci.serfdom_wave_civic_goal(&damaged, 0, &plan, &avail3),
        None
    );

    let mut two_cities = g.clone();
    two_cities.players[0]
        .civics
        .remove(&crate::name!("defensive_tactics"));
    two_cities.players[0]
        .boosted_civics
        .remove(&crate::name!("feudalism"));
    for id in two_cities.player_city_ids(0).into_iter().skip(2) {
        two_cities.mirror_set_city_owner(id, 1);
    }
    assert_eq!(two_cities.player_city_ids(0).len(), 2);
    let two_avail = two_cities.available_civics(0);
    assert_eq!(
        sci.serfdom_wave_civic_goal(&two_cities, 0, &plan, &two_avail),
        None
    );
}

#[test]
fn take_turn_slots_serfdom_first_and_buys_five_charge_builder_on_free_window() {
    let (mut g, _, cities) = three_city_board();
    prepare_high_yield_unimproved_tiles(&mut g, cities[0], 4);
    g.players[0].civics.extend([
        crate::name!("drama_poetry"),
        crate::name!("games_recreation"),
        crate::name!("defensive_tactics"),
    ]);
    // Fill all four Classical Republic policy slots beforehand so the deck is closed,
    // then complete Feudalism this turn so a free policy window opens (`policy_change_cost == 0.0`).
    for card in [
        "urban_planning",
        "caravansaries",
        "charismatic_leader",
        "discipline",
    ] {
        let _ = g.apply(
            0,
            &Action::SlotPolicy {
                policy: Name::new(card),
            },
        );
    }
    assert!(!g.has_open_policy_slot(0));
    g.players[0].policy_clock.changed = Some(g.turn - 5);
    g.players[0].policy_clock.opened = Some(g.turn - 5);
    g.players[0].policy_clock.civic = None;
    assert!(g.policy_change_cost(0) > 0.0);

    g.players[0].civics.insert(crate::name!("feudalism"));
    g.open_government(0);
    assert_eq!(g.policy_change_cost(0), 0.0);
    assert!(!g.has_policy(0, "serfdom"));

    // Clear existing builders so the wave buys cleanly in cities[0].
    let old_builders: Vec<u32> = g
        .player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.units[uid].kind == "builder")
        .collect();
    for uid in old_builders {
        g.units.remove(&uid);
    }
    // Occupy open trade route capacity so idle-trader Gold spend does not race the test's assertions.
    let cap_pos = g.cities[&cities[1]].pos;
    for _ in 0..g.trade_capacity(0).max(1) {
        g.spawn_unit("trader", 0, cap_pos);
    }
    g.players[0].gold = 220.0;
    g.players[0].gold_per_turn = 20.0;
    g.board_written();

    let log_start = g.log.len();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_serfdom_builder_wave();
    ai.take_turn(&mut g, 0);

    let actions: Vec<Action> = g
        .log
        .since(log_start)
        .filter(|(actor, _)| *actor == 0)
        .map(|(_, action)| action.clone())
        .collect();

    let slot_idx = actions
        .iter()
        .position(|a| matches!(a, Action::SlotPolicy { policy } if policy.as_str() == "serfdom"))
        .expect("ai.take_turn must slot Serfdom during the free policy window");
    let buy_idx = actions
        .iter()
        .position(|a| {
            matches!(
                a,
                Action::Buy { unit, currency, .. }
                    if unit.as_str() == "builder" && currency == "gold"
            )
        })
        .expect("ai.take_turn must Gold-buy the Builder on the same turn");

    assert!(
        slot_idx < buy_idx,
        "Serfdom must be slotted BEFORE Action::Buy {{ unit: builder }} (slot={slot_idx}, buy={buy_idx})"
    );
    assert!(
        g.has_policy(0, "serfdom"),
        "Serfdom must stay slotted through the end of the turn without redundant unslotting"
    );

    let spawned_builders: Vec<&crate::game::Unit> = g
        .units
        .values()
        .filter(|u| u.owner == 0 && u.kind == "builder")
        .collect();
    assert_eq!(spawned_builders.len(), 1);
    assert!(
        spawned_builders[0].charges >= 5,
        "Gold-purchased Builder must spawn with >= 5 charges under Serfdom, got {}",
        spawned_builders[0].charges
    );
}

#[test]
fn public_works_upgrades_card_demand_and_slot_replacement_protects_settlers_and_rationalism() {
    let (mut g, plan, cities) = three_city_board();
    prepare_high_yield_unimproved_tiles(&mut g, cities[0], 3);
    g.players[0]
        .civics
        .extend([crate::name!("feudalism"), crate::name!("civil_engineering")]);
    g.players[0].policy_clock.civic = Some(g.turn);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_serfdom_builder_wave();
    ai.plan = Some(plan);

    assert_eq!(ai.builder_charge_window_card(&g, 0), Some("public_works"));
    assert!(ai.builder_window_can_replace(&g, 0, &crate::name!("urban_planning")));
    assert!(ai.builder_window_can_replace(&g, 0, &crate::name!("caravansaries")));
    assert!(!ai.builder_window_can_replace(&g, 0, &crate::name!("rationalism")));
    assert!(!ai.builder_window_can_replace(&g, 0, &crate::name!("liberalism")));

    // Protect Colonization while any city trains a Settler, allow once clear.
    assert!(ai.builder_window_can_replace(&g, 0, &crate::name!("colonization")));
    g.cities.get_mut(&cities[1]).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    assert!(!ai.builder_window_can_replace(&g, 0, &crate::name!("colonization")));

    // Queued-Builder completion horizon: due within `game_speed.scale(3.0)` turns requests the card
    // even when Gold is 0, while a distant Builder does not.
    let mut queued_g = g;
    queued_g.players[0].gold = 0.0;
    queued_g.cities.get_mut(&cities[1]).unwrap().queue.clear();
    let builder_item = Item::Unit {
        unit: crate::name!("builder"),
    };
    let cost = queued_g.item_cost_for_city(0, cities[0], &builder_item);
    queued_g.cities.get_mut(&cities[0]).unwrap().queue = vec![builder_item];
    queued_g.cities.get_mut(&cities[0]).unwrap().production = (cost - 1.0).max(0.0);
    assert_eq!(
        ai.builder_charge_window_card(&queued_g, 0),
        Some("public_works")
    );
    queued_g.cities.get_mut(&cities[0]).unwrap().production = -10_000.0;
    assert_eq!(ai.builder_charge_window_card(&queued_g, 0), None);
}

#[test]
fn urgent_zero_copy_luxury_crew_buys_before_feudalism_and_respects_reserves_and_nearby_builders() {
    let (mut g, mut plan, cities) = three_city_board();
    // Clear random map resources so only `cities[1]` owns an unimproved 0-copy luxury.
    for tile in g.map.tiles.values_mut() {
        tile.resource = None;
    }
    // Pre-Feudalism: no Serfdom unlocked, pop 2 city with an unimproved 0-copy visible Silk tile.
    g.cities.get_mut(&cities[1]).unwrap().pop = 2;
    g.cities.get_mut(&cities[0]).unwrap().pop = 6;
    g.cities.get_mut(&cities[2]).unwrap().pop = 6;
    g.players[0].techs.insert(crate::name!("irrigation"));

    let lux_pos = g
        .map
        .disk(g.cities[&cities[1]].pos, 2)
        .into_iter()
        .find(|&p| p != g.cities[&cities[1]].pos && g.map.tiles.contains_key(&p))
        .unwrap();
    {
        let tile = g.map.tiles.get_mut(&lux_pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.owner_city = Some(cities[1]);
        tile.resource = Some(crate::name!("silk"));
    }
    if !g.cities[&cities[1]].owned_tiles.contains(&lux_pos) {
        g.cities
            .get_mut(&cities[1])
            .unwrap()
            .owned_tiles
            .push(lux_pos);
    }
    let old_builders: Vec<u32> = g
        .player_unit_ids(0)
        .into_iter()
        .filter(|uid| g.units[uid].kind == "builder")
        .collect();
    for uid in old_builders {
        g.units.remove(&uid);
    }
    g.board_written();
    assert!(AdvancedAi::serfdom_wave_luxury_value(&g, 0, &cities) >= 2.0);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_serfdom_builder_wave();

    // Refuses during major war.
    let mut war_g = g.clone();
    war_g.at_war.insert((0, 1));
    assert!(!ai.serfdom_wave_builder_purchase(&mut war_g, 0, &plan));

    // Refuses when recurring Gold per turn is negative or Gold barely misses the mobilization reserve.
    let mut deficit_g = g.clone();
    deficit_g.players[0].gold_per_turn = -1.0;
    assert!(!ai.serfdom_wave_builder_purchase(&mut deficit_g, 0, &plan));

    let price = g
        .unit_purchase_cost(0, cities[1], "builder", "gold")
        .unwrap();
    let mut tight_g = g.clone();
    tight_g.players[0].gold = price + 20.0; // Leaves < 65 Online mobilization reserve
    assert!(!ai.serfdom_wave_builder_purchase(&mut tight_g, 0, &plan));

    // Refuses when an owned Builder already stands within 3 tiles.
    let mut near_builder_g = g.clone();
    near_builder_g.spawn_unit("builder", 0, lux_pos);
    // Add 3 more cities so the empire Builder cap (cities.div_ceil(3) >= 2) isn't what blocks it.
    for idx in 0..3 {
        let cid = near_builder_g.found_city_for(0, (2 + idx * 5, 2), None);
        near_builder_g.cities.get_mut(&cid).unwrap().queue.clear();
    }
    near_builder_g.board_written();
    assert!(!ai.serfdom_wave_builder_purchase(&mut near_builder_g, 0, &plan));

    // Refuses when threatened_city is set.
    plan.threatened_city = Some(cities[0]);
    assert!(!ai.serfdom_wave_builder_purchase(&mut g.clone(), 0, &plan));
    plan.threatened_city = None;

    // Buys the urgent 0-copy luxury Builder in cities[1] when peaceful and above reserve!
    assert!(ai.serfdom_wave_builder_purchase(&mut g, 0, &plan));
    let bought = g
        .units
        .values()
        .find(|u| u.owner == 0 && u.kind == "builder")
        .expect("urgent luxury_crew Builder bought");
    assert_eq!(bought.pos, g.cities[&cities[1]].pos);
}

#[test]
fn one_envoy_connected_zero_copy_luxury_flips_suzerain_and_refuses_ineligible_cases() {
    let (g, minor, home) = silk_city_state_board();
    assert_eq!(g.suzerain_of(minor), None);
    assert_eq!(g.resource_access_count(0, "silk"), 0);
    assert!(g.connected_resource_count(minor, "silk") > 0);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_serfdom_builder_wave();

    // Refuses when rival leads 3 > 2 (1 envoy only ties at 3-3, does not become Suzerain).
    let mut rival_leads = g.clone();
    rival_leads.players[1].envoys.retain(|(at, _)| *at != minor);
    rival_leads.players[1].envoys.push((minor, 3));
    rival_leads.board_written();
    assert!(!ai.serfdom_wave_luxury_envoy(&mut rival_leads, 0));

    // Refuses when seat already owns a copy of Silk (`resource_access_count > 0`).
    let mut already_owned = g.clone();
    let home_adj = already_owned.nbrs(already_owned.cities[&home].pos)[0];
    {
        let tile = already_owned.map.tiles.get_mut(&home_adj).unwrap();
        tile.owner_city = Some(home);
        tile.resource = Some(crate::name!("silk"));
        tile.improvement = Some(crate::name!("plantation"));
    }
    if !already_owned.cities[&home].owned_tiles.contains(&home_adj) {
        already_owned
            .cities
            .get_mut(&home)
            .unwrap()
            .owned_tiles
            .push(home_adj);
    }
    already_owned.board_written();
    assert!(already_owned.resource_access_count(0, "silk") > 0);
    assert!(!ai.serfdom_wave_luxury_envoy(&mut already_owned, 0));

    // Refuses when city-state only holds 1 envoy or is at war with seat 0.
    let mut one_envoy = g.clone();
    one_envoy.players[0].envoys.retain(|(at, _)| *at != minor);
    one_envoy.players[0].envoys.push((minor, 1));
    one_envoy.board_written();
    assert!(!ai.serfdom_wave_luxury_envoy(&mut one_envoy, 0));

    let mut war_cs = g.clone();
    war_cs.at_war.insert((0, minor));
    assert!(!ai.serfdom_wave_luxury_envoy(&mut war_cs, 0));

    // At 2 vs 2 with 0 copies of connected Silk, sends 1 envoy and immediately flips Suzerain!
    let mut live = g;
    assert!(ai.serfdom_wave_luxury_envoy(&mut live, 0));
    assert_eq!(live.envoys_at(0, minor), 3);
    assert_eq!(live.players[0].envoys_free, 0);
    assert_eq!(live.suzerain_of(minor), Some(0));
    assert!(live.resource_access_count(0, "silk") > 0);
}
