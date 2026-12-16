use super::*;
use crate::game::{HostMenuEntry, VictoryConditions};
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

fn monument() -> Item {
    Item::Building {
        building: crate::name!("monument"),
    }
}

fn quote(g: &mut Game, cid: u32, item: &Item, turns: Option<f64>) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: Some(56.0),
                turns,
            },
        );
}

fn board() -> (Game, AdvancedAi, StrategicPlan, [u32; 4], [Item; 2]) {
    let mut g = Game::new_full(2, 40, 24, 95_344, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    let ids = [(5, 5), (15, 5), (25, 5), (15, 14)].map(|p| g.found_city_for(0, p, None));
    g.found_city_for(1, (27, 17), None);
    g.players[0].civ = "Gran Colombia".into();
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].gold_per_turn = 12.0;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".into();
    g.turn = 40;
    g.victory_conditions = VictoryConditions {
        domination: true,
        score: true,
        culture: false,
        science: false,
        religious: false,
        diplomatic: false,
    };
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        1,
        Yields {
            science: 80.0,
            ..Yields::default()
        },
    );
    for id in ids {
        let c = g.cities.get_mut(&id).unwrap();
        c.pop = 4;
        c.production = 0.0;
        c.queue.clear();
    }
    g.cities
        .get_mut(&ids[3])
        .unwrap()
        .buildings
        .push(crate::name!("monument"));
    let campus = [ids[0], ids[1]].map(|cid| BasicAi::first_campus_item(&g, 0, cid).unwrap());
    quote(&mut g, ids[0], &campus[0], Some(7.0));
    quote(&mut g, ids[1], &campus[1], Some(5.0));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 9,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, ids, campus)
}

fn head(g: &mut Game, cid: u32, item: Item) {
    g.cities.get_mut(&cid).unwrap().queue = vec![item];
}

#[test]
fn only_one_fresh_monument_becomes_the_fastest_quoted_campus() {
    let (mut g, ai, plan, ids, campus) = board();
    let idle = ai.native_duel_first_campus_queues(&g, 0, &plan);
    assert_eq!(idle.idle.len(), 4);
    head(&mut g, ids[0], monument());
    head(&mut g, ids[1], monument());
    ai.claim_native_duel_first_campus(&mut g, 0, &plan, &idle);
    assert_eq!(g.cities[&ids[0]].queue.first(), Some(&monument()));
    assert_eq!(g.cities[&ids[1]].queue.first(), Some(&campus[1]));
    ai.claim_native_duel_first_campus(&mut g, 0, &plan, &idle);
    assert_eq!(g.cities[&ids[0]].queue.first(), Some(&monument()));
}

#[test]
fn a_walking_settler_allows_one_quicker_campus_without_the_broad_claim() {
    let (mut g, mut ai, plan, ids, campus) = board();
    ai.enable_first_campus_before_the_settler();
    assert!(!ai.campus_claims_the_free_slot);
    assert!(!ai.campus_claims_the_free_slot_2);
    let at = g.cities[&ids[3]].pos;
    g.spawn_unit("settler", 0, at);
    let fresh = AdvancedAi::early_settler_item();
    let opening = ai.native_duel_first_campus_queues(&g, 0, &plan);
    for cid in [ids[0], ids[1]] {
        quote(&mut g, cid, &fresh, Some(9.0));
        head(&mut g, cid, fresh.clone());
    }
    ai.claim_native_duel_first_campus(&mut g, 0, &plan, &opening);
    assert_eq!(g.cities[&ids[0]].queue.first(), Some(&fresh));
    assert_eq!(g.cities[&ids[1]].queue.first(), Some(&campus[1]));

    let accepted = ai.native_duel_first_campus_queues(&g, 0, &plan);
    assert_eq!(accepted.active, Some((ids[1], campus[1].clone())));
    g.cities
        .get_mut(&ids[1])
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&campus[1]), 9.0);
    head(&mut g, ids[1], fresh);
    ai.claim_native_duel_first_campus(&mut g, 0, &plan, &accepted);
    assert_eq!(g.cities[&ids[1]].queue.first(), Some(&campus[1]));
    assert_eq!(g.item_invested_production(ids[1], &campus[1]), 9.0);
}

#[test]
fn settler_window_keeps_committed_or_faster_work_and_never_takes_a_defender() {
    for case in [
        "off",
        "no walker",
        "paid",
        "fast",
        "equal",
        "incoming",
        "defender",
        "old head",
    ] {
        let (mut g, mut ai, plan, ids, campus) = board();
        let city = ids[1];
        if case != "off" {
            ai.enable_first_campus_before_the_settler();
        }
        if case != "no walker" {
            let at = g.cities[&ids[3]].pos;
            g.spawn_unit("settler", 0, at);
        }
        let fresh = AdvancedAi::early_settler_item();
        if case == "old head" {
            head(&mut g, city, fresh.clone());
        }
        let opening = ai.native_duel_first_campus_queues(&g, 0, &plan);
        let choice = if case == "defender" {
            Item::Unit {
                unit: crate::name!("archer"),
            }
        } else {
            fresh.clone()
        };
        head(&mut g, city, choice.clone());
        quote(
            &mut g,
            city,
            &fresh,
            Some(match case {
                "fast" => 2.0,
                "equal" => 5.0,
                _ => 9.0,
            }),
        );
        if case == "paid" {
            g.cities.get_mut(&city).unwrap().production = 9.0;
        }
        if case == "incoming" {
            g.at_war.insert((0, 1));
        }
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &opening);
        assert_eq!(g.cities[&city].queue.first(), Some(&choice), "{case}");
        assert!(!g.cities[&city].queue.contains(&campus[1]));
    }
}

#[test]
fn protects_existing_progress_settlers_defenders_and_threatened_cities() {
    for item in [
        monument(),
        Item::Building {
            building: crate::name!("walls"),
        },
        Item::Unit {
            unit: crate::name!("archer"),
        },
        Item::Unit {
            unit: crate::name!("settler"),
        },
        Item::Building {
            building: crate::name!("granary"),
        },
    ] {
        let (mut g, ai, plan, ids, _) = board();
        head(&mut g, ids[0], item.clone());
        let idle = ai.native_duel_first_campus_queues(&g, 0, &plan);
        assert!(!idle.idle.contains(&ids[0]));
        // Even a queue that became newly committed in this plan is held.
        g.cities.get_mut(&ids[0]).unwrap().production = 10.0;
        let formerly_idle = NativeDuelFirstCampusQueues {
            idle: ids.to_vec(),
            active: None,
        };
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &formerly_idle);
        assert_eq!(g.cities[&ids[0]].queue.first(), Some(&item));
    }
    let (mut g, ai, mut plan, ids, _) = board();
    let idle = ai.native_duel_first_campus_queues(&g, 0, &plan);
    for (threat, recent) in [(Some(ids[0]), 0), (None, g.turn - 1)] {
        plan.threatened_city = threat;
        g.cities.get_mut(&ids[0]).unwrap().last_attacked = recent;
        head(&mut g, ids[0], monument());
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &idle);
        assert_eq!(g.cities[&ids[0]].queue.first(), Some(&monument()));
    }
}

#[test]
fn requires_a_positive_short_native_quote_and_no_other_campus() {
    for turns in [None, Some(0.0), Some(9.0), Some(f64::NAN)] {
        let (mut g, ai, plan, ids, campus) = board();
        let idle = ai.native_duel_first_campus_queues(&g, 0, &plan);
        quote(&mut g, ids[0], &campus[0], turns);
        head(&mut g, ids[0], monument());
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &idle);
        assert_eq!(g.cities[&ids[0]].queue.first(), Some(&monument()));
    }
    let (mut g, ai, plan, ids, _) = board();
    crate::game::install_test_district(&mut g, ids[3], "campus");
    assert!(ai
        .native_duel_first_campus_queues(&g, 0, &plan)
        .idle
        .is_empty());
}

#[test]
fn ordinary_games_no_contact_low_science_debt_and_rush_keep_existing_priorities() {
    let (g, ai, plan, _, _) = board();
    let mut other = g.clone();
    other.difficulty = "emperor".into();
    assert!(ai
        .native_duel_first_campus_queues(&other, 0, &plan)
        .idle
        .is_empty());
    other = g.clone();
    other.victory_conditions.science = true;
    assert!(ai
        .native_duel_first_campus_queues(&other, 0, &plan)
        .idle
        .is_empty());
    other = g.clone();
    other.players[0].met.remove(&1);
    assert!(ai
        .native_duel_first_campus_queues(&other, 0, &plan)
        .idle
        .is_empty());
    other = g.clone();
    Arc::make_mut(&mut other.observed_yield_adjustments).insert(1, Yields::default());
    assert!(ai
        .native_duel_first_campus_queues(&other, 0, &plan)
        .idle
        .is_empty());
    let mut rush = plan;
    rush.rush = true;
    assert!(ai
        .native_duel_first_campus_queues(&g, 0, &rush)
        .idle
        .is_empty());
}

#[test]
fn an_observed_short_first_campus_keeps_its_paid_head_ahead_of_a_monument() {
    let (mut g, ai, plan, ids, campus) = board();
    let cid = ids[0];
    g.turn = 58;
    head(&mut g, cid, campus[0].clone());
    g.cities.get_mut(&cid).unwrap().production = 11.0;
    quote(&mut g, cid, &campus[0], Some(5.0));
    quote(&mut g, cid, &monument(), Some(2.0));
    let queue = ai.native_duel_first_campus_queues(&g, 0, &plan);
    assert_eq!(queue.active, Some((cid, campus[0].clone())));
    assert!(queue.idle.is_empty());

    // Model the ordinary writer's switch and the two banked native costs.
    let city = g.cities.get_mut(&cid).unwrap();
    city.production_progress
        .insert(Game::item_progress_key(&campus[0]), 11.0);
    city.queue = vec![monument()];
    city.production = 16.0;
    ai.claim_native_duel_first_campus(&mut g, 0, &plan, &queue);
    assert_eq!(g.cities[&cid].queue.first(), Some(&campus[0]));
    assert_eq!(g.cities[&cid].production, 11.0);
    assert_eq!(g.item_invested_production(cid, &monument()), 16.0);
}

#[test]
fn a_confirmed_campus_cannot_displace_walls_units_or_a_new_threat() {
    let (mut g, ai, mut plan, ids, campus) = board();
    let cid = ids[0];
    head(&mut g, cid, campus[0].clone());
    let queue = ai.native_duel_first_campus_queues(&g, 0, &plan);
    assert!(queue.active.is_some());
    for replacement in [
        Item::Building {
            building: crate::name!("walls"),
        },
        Item::Unit {
            unit: crate::name!("archer"),
        },
        Item::Unit {
            unit: crate::name!("settler"),
        },
    ] {
        head(&mut g, cid, replacement.clone());
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &queue);
        assert_eq!(g.cities[&cid].queue.first(), Some(&replacement));
    }
    plan.threatened_city = Some(cid);
    head(&mut g, cid, monument());
    ai.claim_native_duel_first_campus(&mut g, 0, &plan, &queue);
    assert_eq!(g.cities[&cid].queue.first(), Some(&monument()));
}

#[test]
fn no_hold_for_a_paused_campus_a_missing_quote_or_a_second_campus() {
    let (mut g, ai, plan, ids, campus) = board();
    let cid = ids[0];
    g.cities.get_mut(&cid).unwrap().queue = vec![monument(), campus[0].clone()];
    let queues = ai.native_duel_first_campus_queues(&g, 0, &plan);
    assert!(queues.active.is_none());
    assert!(queues.idle.is_empty());
    head(&mut g, cid, campus[0].clone());
    for turns in [None, Some(0.0), Some(9.0), Some(f64::INFINITY)] {
        quote(&mut g, cid, &campus[0], turns);
        assert!(ai
            .native_duel_first_campus_queues(&g, 0, &plan)
            .active
            .is_none());
    }
    quote(&mut g, cid, &campus[0], Some(5.0));
    crate::game::install_test_district(&mut g, ids[3], "campus");
    assert!(ai
        .native_duel_first_campus_queues(&g, 0, &plan)
        .active
        .is_none());
}

#[test]
fn a_major_war_releases_the_active_campus() {
    let (mut g, ai, plan, ids, campus) = board();
    head(&mut g, ids[0], campus[0].clone());
    assert!(ai
        .native_duel_first_campus_queues(&g, 0, &plan)
        .active
        .is_some());
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    assert!(ai
        .native_duel_first_campus_queues(&g, 0, &plan)
        .active
        .is_none());
}

#[test]
fn a_prolonged_war_can_defer_only_a_spare_unpaid_settler_in_a_safe_city() {
    for case in [
        "rear",
        "short",
        "off",
        "no walker",
        "walker gone",
        "damaged",
        "hit",
        "front",
        "paid",
        "equal",
        "defender",
        "walls",
        "monument",
    ] {
        let (mut g, mut ai, mut plan, ids, campus) = board();
        let cid = ids[1];
        g.at_war.extend([(0, 1), (1, 0)]);
        if case != "off" {
            ai.enable_first_campus_before_the_settler();
        }
        ai.major_war_since = Some(if case == "short" { 31 } else { 30 });
        plan.strategy = GrandStrategy::Recovery;
        plan.threatened_city = Some(if case == "front" { cid } else { ids[2] });
        let walker = g.spawn_test_unit("settler", 0, g.cities[&ids[3]].pos);
        if case == "no walker" {
            g.remove_unit(walker);
        }
        let queues = ai.native_duel_first_campus_queues(&g, 0, &plan);
        let fresh = AdvancedAi::early_settler_item();
        let item = match case {
            "defender" => Item::Unit {
                unit: crate::name!("archer"),
            },
            "walls" => Item::Building {
                building: crate::name!("walls"),
            },
            "monument" => monument(),
            _ => fresh.clone(),
        };
        quote(
            &mut g,
            cid,
            &fresh,
            Some(if case == "equal" { 5.0 } else { 6.0 }),
        );
        head(&mut g, cid, item.clone());
        match case {
            "walker gone" => {
                g.remove_unit(walker);
            }
            "damaged" => g.cities.get_mut(&cid).unwrap().hp -= 5,
            "hit" => g.cities.get_mut(&cid).unwrap().last_attacked = g.turn - 1,
            "paid" => g.cities.get_mut(&cid).unwrap().production = 7.0,
            _ => (),
        }
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &queues);
        let expected = if case == "rear" { &campus[1] } else { &item };
        assert_eq!(g.cities[&cid].queue.first(), Some(expected), "{case}");
    }
}

#[test]
fn an_active_wartime_campus_cannot_displace_a_monument_or_military() {
    let (mut g, mut ai, plan, ids, campus) = board();
    g.at_war.extend([(0, 1), (1, 0)]);
    ai.enable_first_campus_before_the_settler();
    ai.major_war_since = Some(20);
    g.spawn_test_unit("settler", 0, g.cities[&ids[3]].pos);
    let cid = ids[1];
    head(&mut g, cid, campus[1].clone());
    let queues = ai.native_duel_first_campus_queues(&g, 0, &plan);
    assert_eq!(queues.active, Some((cid, campus[1].clone())));
    for item in [
        monument(),
        Item::Unit {
            unit: crate::name!("archer"),
        },
    ] {
        head(&mut g, cid, item.clone());
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &queues);
        assert_eq!(g.cities[&cid].queue.first(), Some(&item));
    }
}

#[test]
fn only_an_unpaid_extra_trader_yields_to_the_first_campus() {
    for (existing_route, paid, should_hold) in
        [(true, 0.0, true), (false, 0.0, false), (true, 13.0, false)]
    {
        let (mut g, ai, plan, ids, campus) = board();
        let cid = ids[0];
        head(&mut g, cid, campus[0].clone());
        let queue = ai.native_duel_first_campus_queues(&g, 0, &plan);
        assert!(queue.active.is_some());
        if existing_route {
            g.routes.push(crate::game::TradeRoute {
                origin: ids[1],
                dest: ids[2],
                owner: 0,
                ends: 75,
            });
        }
        head(
            &mut g,
            cid,
            Item::Unit {
                unit: crate::name!("trader"),
            },
        );
        g.cities.get_mut(&cid).unwrap().production = paid;
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &queue);
        assert_eq!(
            g.cities[&cid].queue.first() == Some(&campus[0]),
            should_hold
        );
    }
}
