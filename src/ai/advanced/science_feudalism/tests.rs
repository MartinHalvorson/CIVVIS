//! Exercise the civic choice, the host's menus and an actual Builder completion.

use super::*;
use crate::game::{Action, HostMenuEntry, HostPolicyWindow, Item};
use std::sync::Arc;

fn board() -> (Game, StrategicPlan, u32) {
    let (mut g, cities) = crate::ai::industrial_zones::tests::producer_empire("FEUD", 629_054, 3);
    g.turn = 54;
    g.current = 0;
    let player = &mut g.players[0];
    player.civ = "Rome".into();
    player.government = Some("oligarchy".into());
    player.civic = None;
    player.civics.extend([
        crate::name!("craftsmanship"),
        crate::name!("foreign_trade"),
        crate::name!("early_empire"),
        crate::name!("state_workforce"),
        crate::name!("political_philosophy"),
        crate::name!("mysticism"),
        crate::name!("games_recreation"),
        crate::name!("defensive_tactics"),
    ]);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: g.turn,
    };
    (g, plan, cities[0])
}

fn scientist() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_government_ladder_3();
    ai.enable_science_feudalism_for_builders();
    ai
}

#[test]
fn the_builder_wave_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "science-feudalism-for-builders",
        |ai| ai.science_feudalism_for_builders,
    );
}

#[test]
fn the_first_open_civic_after_defensive_tactics_can_serve_the_builders() {
    let (mut g, plan, _) = board();
    let mut ai = scientist();
    let pick = |ai: &AdvancedAi, mut g: Game| {
        ai.advanced_research(&mut g, 0, &plan);
        g.players[0].civic.clone()
    };
    ai.disable_science_feudalism_for_builders();
    let ordinary = pick(&ai, g.clone());
    assert!(ordinary.is_some());
    assert_ne!(ordinary.as_deref(), Some("feudalism"));
    ai.enable_science_feudalism_for_builders();
    assert_eq!(pick(&ai, g.clone()).as_deref(), Some("feudalism"));

    // A veto by the host comes before the preference, even when the
    // simulator's civic tree would let the seat start Feudalism.
    Arc::make_mut(&mut g.host_civic_eligibility)
        .entry(0)
        .or_default()
        .insert(crate::name!("feudalism"), false);
    assert_eq!(pick(&ai, g.clone()), ordinary);
    g.players[0].civic = Some("drama_poetry".into());
    assert_eq!(pick(&ai, g).as_deref(), Some("drama_poetry"));
}

#[test]
fn other_lanes_emergencies_and_the_second_government_keep_their_priorities() {
    let (g, mut plan, cid) = board();
    let mut ai = scientist();
    let menu = g.available_civics(0);
    assert_eq!(
        ai.science_feudalism_goal(&g, 0, &plan, &menu),
        Some("feudalism")
    );
    plan.threatened_city = Some(cid);
    assert_eq!(ai.science_feudalism_goal(&g, 0, &plan, &menu), None);
    plan.threatened_city = None;
    plan.strategy = GrandStrategy::Recovery;
    assert_eq!(ai.science_feudalism_goal(&g, 0, &plan, &menu), None);
    plan.strategy = GrandStrategy::Science;
    for case in ["early", "small", "monarchy", "disabled", "lost", "other"] {
        let mut g = g.clone();
        ai = scientist();
        match case {
            "early" => {
                g.players[0]
                    .civics
                    .remove(&crate::name!("political_philosophy"));
            }
            "small" => {
                for id in g.player_city_ids(0).into_iter().skip(2) {
                    g.mirror_set_city_owner(id, 1);
                }
            }
            "monarchy" => {
                g.players[0].civics.insert(crate::name!("divine_right"));
            }
            "disabled" => g.victory_conditions.science = false,
            "lost" => ai.lane_lost = true,
            "other" => ai.victory_target = Some(VictoryTarget::Culture),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.science_feudalism_goal(&g, 0, &plan, &menu),
            None,
            "{case}"
        );
    }
}

fn completing_builder() -> (Game, u32) {
    let (mut g, _, cid) = board();
    g.players[0].civics.insert(crate::name!("feudalism"));
    let item = Item::Unit {
        unit: crate::name!("builder"),
    };
    let cost = g.item_cost_for_city(0, cid, &item);
    let city = g.cities.get_mut(&cid).unwrap();
    city.queue = vec![item];
    city.production = cost - 1.0;
    (g, cid)
}

#[test]
fn serfdom_is_installed_in_time_and_the_window_ends() {
    let (mut g, cid) = completing_builder();
    let ai = scientist();
    let before = g.builder_charges(0);
    assert_eq!(ai.builder_charge_window_card(&g, 0), Some("serfdom"));
    ai.strategic_policies(&mut g, 0, GrandStrategy::Science);
    assert!(g.has_policy(0, "serfdom"));
    for _ in 0..g.players.len() {
        g.apply(g.current, &Action::EndTurn).unwrap();
        if g.current == 0 {
            break;
        }
    }
    let unit = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "builder")
        .unwrap();
    assert_eq!(g.units[&unit].charges, before + 2);
    assert_eq!(ai.builder_charge_window_card(&g, 0), None);
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("builder"),
    }];
    g.players[0].civics.insert(crate::name!("divine_right"));
    assert!(!ai.science_times_serfdom(&g, 0));
}

#[test]
fn use_the_host_timer_and_protect_active_cards() {
    let (mut g, cid) = completing_builder();
    let ai = scientist();
    let key = Game::production_block_key(&g.cities[&cid].queue[0]);
    let turn = g.turn;
    for (open, turns, wanted) in [
        (false, Some(1.0), None),
        (true, None, None),
        (true, Some(3.0), None),
        (true, Some(2.0), Some("serfdom")),
    ] {
        g.host_policy_windows
            .insert(0, HostPolicyWindow { turn, open });
        Arc::make_mut(&mut g.host_buildable)
            .entry(cid)
            .or_default()
            .insert(
                key.clone(),
                HostMenuEntry {
                    cost: Some(40.0),
                    turns,
                },
            );
        assert_eq!(ai.builder_charge_window_card(&g, 0), wanted);
    }
    let god_king = crate::name!("god_king");
    assert!(!ai.builder_window_can_replace(&g, 0, &god_king));
    g.players[0].pantheon = Some("divine_spark".into());
    assert!(ai.builder_window_can_replace(&g, 0, &god_king));
    assert!(!ai.builder_window_can_replace(&g, 0, &crate::name!("natural_philosophy")));
    let other = g
        .player_city_ids(0)
        .into_iter()
        .find(|id| *id != cid)
        .unwrap();
    g.cities.get_mut(&other).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    assert!(!ai.builder_window_can_replace(&g, 0, &crate::name!("colonization")));
}

#[test]
fn large_no_barbarians_auto_arms_science_and_adaptive_feudalism_with_parity() {
    let make_board = |barb: bool| {
        let mut options = crate::game::GameOptions::new(8, 76, 48, 629_091, 250, 0);
        options.barbarians = barb;
        let mut g = Game::new_with(options);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.found_city_for(0, (10, 10), None);
        g.found_city_for(0, (16, 10), None);
        g.found_city_for(0, (22, 10), None);
        g.turn = 54;
        g.current = 0;
        let player = &mut g.players[0];
        player.government = Some("classical_republic".into());
        player.civic = None;
        player.civics.extend([
            crate::name!("craftsmanship"),
            crate::name!("foreign_trade"),
            crate::name!("early_empire"),
            crate::name!("state_workforce"),
            crate::name!("political_philosophy"),
            crate::name!("mysticism"),
            crate::name!("games_recreation"),
            crate::name!("defensive_tactics"),
        ]);
        g
    };

    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: 54,
    };

    let g = make_board(false);
    let menu = g.available_civics(0);

    // Explicit Science and adaptive seats auto-arm Feudalism without the opt-in flag.
    let mut sci = AdvancedAi::targeting(VictoryTarget::Science);
    sci.enable_government_ladder_3();
    assert!(!sci.science_feudalism_for_builders);
    assert_eq!(
        sci.science_feudalism_goal(&g, 0, &plan, &menu),
        Some("feudalism")
    );
    let mut adaptive = AdvancedAi::new();
    adaptive.enable_government_ladder_3();
    assert_eq!(
        adaptive.science_feudalism_goal(&g, 0, &plan, &menu),
        Some("feudalism")
    );

    // Non-Science assigned lanes remain untouched.
    let cult = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(cult.science_feudalism_goal(&g, 0, &plan, &menu), None);

    // Parity: Barbarian-active boards and frozen rivals remain opt-in only.
    let with_barbs = make_board(true);
    let barb_menu = with_barbs.available_civics(0);
    assert_eq!(
        sci.science_feudalism_goal(&with_barbs, 0, &plan, &barb_menu),
        None
    );
    let mut frozen = sci.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.science_feudalism_goal(&g, 0, &plan, &menu), None);
}
