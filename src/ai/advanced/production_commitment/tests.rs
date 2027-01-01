use super::super::tests::{strategic_wonder_fixture, wonder_plan};
use super::*;

// At Antium 181 production had been sitting in a Settler for 24 turns.
// Both it and the broken Spaceport were quoted at one turn.
#[test]
fn a_stopped_ship_keeps_the_idle_queue_for_repairs_before_resuming_a_settler() {
    use std::sync::Arc;
    let (mut g, mut ai, city, repair, mut plan) = stopped_ship();
    let c = g.cities.get_mut(&city).unwrap();
    c.queue.clear();
    c.pop = 6;
    let center = c.pos;
    Arc::make_mut(&mut g.host_observed).insert(center);
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&city)
        .unwrap()
        .insert(
            "unit:settler".into(),
            crate::game::HostMenuEntry {
                cost: Some(205.0),
                turns: Some(1.0),
            },
        );
    Arc::make_mut(&mut g.host_saved_work)
        .entry(city)
        .or_default()
        .insert("unit:settler".into(), 181.0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0].techs.insert(crate::name!("offworld_mission"));
    plan.desired_cities = 13;
    ai.enable_banked_settler_resumes();
    g.board_written();

    let mut underway = g.clone();
    Arc::make_mut(&mut underway.observed_public_empire_stats)
        .get_mut(&0)
        .unwrap()
        .science_victory_points_per_turn = Some(1.0);
    underway.board_written();
    ai.claim_banked_settler(&mut underway, 0, &plan);
    let settler = AdvancedAi::early_settler_item();
    assert_eq!(underway.cities[&city].queue.first(), Some(&settler));

    let mut rival = ai.clone();
    rival.set_rival_rules_frozen();
    let mut frozen = g.clone();
    rival.claim_banked_settler(&mut frozen, 0, &plan);
    assert_eq!(frozen.cities[&city].queue.first(), Some(&settler));

    let mut refused = g.clone();
    Arc::make_mut(&mut refused.blocked_production)
        .entry(city)
        .or_default()
        .insert("district:spaceport".into());
    refused.board_written();
    ai.claim_banked_settler(&mut refused, 0, &plan);
    assert_eq!(refused.cities[&city].queue.first(), Some(&settler));

    ai.claim_banked_settler(&mut g, 0, &plan);
    ai.claim_pillaged_repairs(&mut g, 0);
    assert_eq!(g.cities[&city].queue.first(), Some(&repair));
    assert_eq!(AdvancedAi::banked_settler_work(&g, city), 181.0);
}

#[test]
fn the_pad_tie_requires_a_visible_stop_and_no_investment_or_emergency() {
    use std::sync::Arc;
    let (base, ai, city, repair, _) = stopped_ship();
    let mut stable = base.clone();
    stable.cities.get_mut(&city).unwrap().queue = vec![Item::Building {
        building: crate::name!("stable"),
    }];
    let menu = Arc::make_mut(&mut stable.host_buildable)
        .get_mut(&city)
        .unwrap();
    menu.insert("building:stable".into(), menu["building:barracks"]);
    assert_eq!(ai.stopped_ship_pad_repair(&stable, 0, city), Some(repair));

    let stays = |mut g: Game| {
        g.board_written();
        assert_eq!(ai.stopped_ship_pad_repair(&g, 0, city), None);
    };
    for (traveled, goal, rate) in [
        (Some(1.0), Some(25.0), Some(1.0)),
        (Some(1.0), Some(25.0), None),
        (Some(0.0), Some(25.0), Some(0.0)),
        (Some(25.0), Some(25.0), Some(0.0)),
        (Some(1.0), None, Some(0.0)),
    ] {
        let mut g = base.clone();
        let facts = Arc::make_mut(&mut g.observed_public_empire_stats)
            .get_mut(&0)
            .unwrap();
        facts.science_victory_points = traveled;
        facts.science_victory_points_needed = goal;
        facts.science_victory_points_per_turn = rate;
        stays(g);
    }
    let mut g = base.clone();
    g.players[0].science_projects.clear();
    stays(g);
    let mut g = base.clone();
    g.cities.get_mut(&city).unwrap().production = 1.0;
    stays(g);
    let mut g = base.clone();
    Arc::make_mut(&mut g.host_saved_work)
        .entry(city)
        .or_default()
        .insert("building:barracks".into(), 1.0);
    stays(g);
    let mut g = base.clone();
    g.cities.get_mut(&city).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("modern_armor"),
    }];
    stays(g);
    let mut g = base.clone();
    g.cities.get_mut(&city).unwrap().hp = CITY_MAX_HP / 2;
    stays(g);
    let mut g = base.clone();
    g.cities.get_mut(&city).unwrap().last_attacked = g.turn;
    stays(g);
    for (key, turns) in [
        ("district:spaceport", Some(2.0)),
        ("district:spaceport", None),
        ("building:barracks", None),
    ] {
        let mut g = base.clone();
        let menu = Arc::make_mut(&mut g.host_buildable).get_mut(&city).unwrap();
        menu.get_mut(key).unwrap().turns = turns;
        stays(g);
    }
    let mut g = base.clone();
    Arc::make_mut(&mut g.blocked_production)
        .entry(city)
        .or_default()
        .insert("district:spaceport".into());
    stays(g);
    let mut g = base;
    g.cities.get_mut(&city).unwrap().queue.push(Item::Unit {
        unit: crate::name!("spy"),
    });
    stays(g);
}

/// At Stirling the host had a one-turn Spaceport repair, but a fresh Barracks
/// looked just as close to completion and the governor later chose a Spy.
fn stopped_ship() -> (Game, AdvancedAi, u32, Item, StrategicPlan) {
    use std::sync::Arc;
    let (mut g, city) = strategic_wonder_fixture(6_404, "great_library");
    let center = g.cities[&city].pos;
    let pos = g
        .wdisk(center, 1)
        .into_iter()
        .find(|pos| {
            *pos != center
                && g.map.tiles.get(pos).is_some_and(|t| {
                    t.owner_city == Some(city) && !g.rules.is_water(t) && t.district.is_none()
                })
        })
        .unwrap();
    let pad = crate::name!("spaceport");
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.district = Some(pad);
    tile.pillaged = true;
    let c = g.cities.get_mut(&city).unwrap();
    c.districts.insert(pad, pos);
    c.queue = vec![Item::Building {
        building: crate::name!("barracks"),
    }];
    c.production = 0.0;
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".into());
    let facts = Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(0)
        .or_default();
    facts.science_victory_points = Some(1.0);
    facts.science_victory_points_needed = Some(25.0);
    facts.science_victory_points_per_turn = Some(0.0);
    let menu = Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default();
    for (key, cost) in [("district:spaceport", 900.0), ("building:barracks", 45.0)] {
        menu.insert(
            key.into(),
            crate::game::HostMenuEntry {
                cost: Some(cost),
                turns: Some(1.0),
            },
        );
    }
    Arc::make_mut(&mut g.observed_city_yield_adjustments)
        .entry(city)
        .or_default()
        .production = 250.0;
    g.turn = 157;
    g.board_written();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_pillaged_districts_repair_first();
    let plan = wonder_plan(GrandStrategy::Recovery, g.turn);
    (
        g,
        ai,
        city,
        Item::Repair {
            repair: crate::name!("district"),
            pos,
        },
        plan,
    )
}

#[test]
fn a_one_turn_pad_repair_gets_a_stalled_ship_moving_before_new_construction() {
    let (mut g, ai, city, repair, plan) = stopped_ship();
    assert!(ai.science_endgame_vital_repair(&g, 0, city, &repair));
    assert_eq!(ai.pillaged_repair_item(&g, 0, city), Some(repair.clone()));
    ai.claim_pillaged_repairs(&mut g, 0);
    ai.reconcile_production_commitments(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&repair));
    let count = g.log.len();
    ai.reconcile_production_commitments(&mut g, 0, &plan);
    assert_eq!(g.log.len(), count);
}

fn paused_wonder() -> (Game, AdvancedAi, u32, Item, StrategicPlan) {
    let (mut g, city) = strategic_wonder_fixture(6_404, "great_library");
    let item = Item::Wonder {
        wonder: crate::name!("great_library"),
        pos: g.wonder_sites(city, "great_library")[0],
    };
    g.apply(
        0,
        &Action::Produce {
            city,
            item: item.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&city).unwrap().production = g.item_cost_for_city(0, city, &item) / 2.0;
    g.apply(
        0,
        &Action::Produce {
            city,
            item: Item::Unit {
                unit: crate::name!("warrior"),
            },
        },
    )
    .unwrap();
    assert!(g.item_invested_production(city, &item) > 0.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.base.book_pos = 4;
    let plan = wonder_plan(GrandStrategy::Science, g.turn);
    (g, ai, city, item, plan)
}

fn finish_turn(g: &mut Game) {
    let turn = g.turn;
    for _ in 0..32 {
        let pid = g.current;
        g.apply(pid, &Action::EndTurn).unwrap();
        if g.turn != turn {
            return;
        }
    }
    panic!("turn did not advance");
}

#[test]
fn interrupted_wonder_resumes_after_defender_finishes_and_then_completes() {
    let (mut g, mut ai, city, wonder, plan) = paused_wonder();
    let defender = g.cities[&city].queue[0].clone();
    let defenders = g.player_unit_ids(0).len();
    g.cities.get_mut(&city).unwrap().production = g.item_cost_for_city(0, city, &defender);
    finish_turn(&mut g);
    assert!(g.player_unit_ids(0).len() > defenders);
    assert!(g.cities[&city].queue.is_empty());
    // The main governor must recover a banked wonder even though the current
    // Science preference would not start this wonder from scratch.
    ai.advanced_production(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&wonder));
    g.cities.get_mut(&city).unwrap().production = g.item_cost_for_city(0, city, &wonder);
    finish_turn(&mut g);
    assert!(g.cities[&city]
        .wonders
        .contains_key(&crate::name!("great_library")));
    assert_eq!(g.item_invested_production(city, &wonder), 0.0);
    let counts = ai.counts_without_city_queue(&g, 0, city);
    assert!(!ai.resume_city_production(&mut g, 0, city, &plan, &counts));
}

#[test]
fn overflow_does_not_turn_every_item_into_a_commitment() {
    let (mut g, _, city, wonder, _) = paused_wonder();
    let fresh = Item::Unit {
        unit: crate::name!("builder"),
    };
    g.cities.get_mut(&city).unwrap().queue.clear();
    g.cities.get_mut(&city).unwrap().production = 10_000.0;
    assert_eq!(g.item_invested_production(city, &fresh), 0.0);
    assert_eq!(g.item_remaining_cost_for_city(0, city, &fresh), 0.0);
    assert!(g.item_invested_production(city, &wonder) > 0.0);
}

#[test]
fn resumption_preserves_defense_and_recovery_reservations() {
    let (g, ai, city, _, plan) = paused_wonder();
    let counts = ai.counts(&g, 0);
    let mut busy = g.clone();
    assert!(!ai.resume_city_production(&mut busy, 0, city, &plan, &counts));
    for threat in [true, false] {
        let mut crisis = g.clone();
        crisis.cities.get_mut(&city).unwrap().queue.clear();
        let mut urgent = plan.clone();
        if threat {
            urgent.threatened_city = Some(city);
        } else {
            urgent.strategy = GrandStrategy::Recovery;
        }
        assert!(!ai.resume_city_production(&mut crisis, 0, city, &urgent, &counts));
        assert!(crisis.cities[&city].queue.is_empty());
    }
}

#[test]
fn host_rejected_investments_do_not_stick_even_when_review_is_disabled() {
    let (mut g, _, city, wonder, plan) = paused_wonder();
    g.apply(
        0,
        &Action::Produce {
            city,
            item: wonder.clone(),
        },
    )
    .unwrap();
    let mut blocked = BTreeMap::new();
    blocked.insert(
        city,
        [Game::production_block_key(&wonder)].into_iter().collect(),
    );
    g.replace_blocked_production(blocked);
    for margin in [1.0, 100.0] {
        let mut board = g.clone();
        let mut ai = AdvancedAi::new();
        ai.preempt_margin = margin;
        ai.advanced_production(&mut board, 0, &plan);
        assert_ne!(board.cities[&city].queue.first(), Some(&wonder));
        assert!(board.cities[&city]
            .queue
            .first()
            .is_some_and(|item| board.can_produce(0, city, item)));
    }
}

#[test]
fn resumption_rejects_an_unavailable_wonder_and_does_not_retry_it() {
    let (mut g, ai, city, wonder, plan) = paused_wonder();
    g.cities.get_mut(&city).unwrap().queue.clear();
    let mut blocked = BTreeMap::new();
    blocked.insert(
        city,
        [Game::production_block_key(&wonder)].into_iter().collect(),
    );
    g.replace_blocked_production(blocked);
    let counts = ai.counts(&g, 0);
    let before = g.log.len();
    for _ in 0..3 {
        assert!(!ai.resume_city_production(&mut g, 0, city, &plan, &counts));
    }
    assert_eq!(g.log.len(), before);
}

#[test]
fn both_governors_get_the_same_idle_resumption_pass() {
    let (g, _, city, wonder, plan) = paused_wonder();
    for mut ai in [
        AdvancedAi::new(),
        AdvancedAi::targeting(VictoryTarget::Science),
    ] {
        let mut board = g.clone();
        board.cities.get_mut(&city).unwrap().queue.clear();
        board.cities.get_mut(&city).unwrap().production = 0.0;
        ai.reconcile_production_commitments(&mut board, 0, &plan);
        assert_eq!(board.cities[&city].queue.first(), Some(&wonder));
        // Further reviews must not restart or double-credit saved progress.
        let progress = board.cities[&city].production;
        ai.advanced_production(&mut board, 0, &plan);
        ai.reconcile_production_commitments(&mut board, 0, &plan);
        assert_eq!(board.cities[&city].production, progress);
        assert_eq!(board.cities[&city].queue.first(), Some(&wonder));
    }
}

#[test]
fn the_complete_turn_pipeline_resumes_saved_work_for_both_governors() {
    let (g, _, city, wonder, plan) = paused_wonder();
    for mut ai in [
        AdvancedAi::new(),
        AdvancedAi::targeting(VictoryTarget::Science),
    ] {
        let mut board = g.clone();
        board.cities.get_mut(&city).unwrap().queue.clear();
        board.cities.get_mut(&city).unwrap().production = 0.0;
        ai.base.book_pos = 4;
        ai.plan = Some(plan.clone());
        ai.plan_observed_turn(&mut board, 0);
        assert_eq!(board.cities[&city].queue.first(), Some(&wonder));
    }
}

#[test]
fn ordinary_saved_work_finishes_the_nearest_useful_payoff() {
    let (mut g, ai, city, _, plan) = paused_wonder();
    let near = Item::Unit {
        unit: crate::name!("warrior"),
    };
    let far = Item::Unit {
        unit: crate::name!("builder"),
    };
    let near_investment = g.item_cost_for_city(0, city, &near) - 1.0;
    let c = g.cities.get_mut(&city).unwrap();
    c.queue.clear();
    c.production = 0.0;
    c.production_progress.clear();
    c.production_progress
        .insert("unit:warrior".into(), near_investment);
    c.production_progress.insert("unit:builder".into(), 1.0);
    let counts = ai.counts(&g, 0);
    for item in [&near, &far] {
        assert!(g.can_produce(0, city, item));
        assert!(ai.production_value(&g, 0, city, item, &plan, &counts) > 0.0);
    }
    assert!(ai.resume_city_production(&mut g, 0, city, &plan, &counts));
    assert_eq!(g.cities[&city].queue.first(), Some(&near));
    assert_eq!(g.cities[&city].production, near_investment);
    assert_eq!(g.item_invested_production(city, &far), 1.0);
}

#[test]
fn an_investment_does_not_override_the_completion_deadline() {
    let (mut g, ai, city, wonder, plan) = paused_wonder();
    let Item::Wonder { wonder: name, pos } = wonder else {
        unreachable!()
    };
    // The host keeps a city's work on a wonder per wonder type, so the same
    // wonder on another plot carries it.
    let other_site = Item::Wonder {
        wonder: name,
        pos: (pos.0 + 1, pos.1),
    };
    assert_eq!(
        g.item_invested_production(city, &other_site),
        g.item_invested_production(city, &wonder)
    );
    g.cities.get_mut(&city).unwrap().queue.clear();
    g.cities.get_mut(&city).unwrap().production = 0.0;
    g.max_turns = g.turn + 1;
    let counts = ai.counts(&g, 0);
    assert!(!ai.resume_city_production(&mut g, 0, city, &plan, &counts));
    assert!(g.cities[&city].queue.is_empty());
}

#[test]
fn the_complete_turn_pipeline_replaces_a_blocked_queue_for_both_governors() {
    let (mut g, _, city, wonder, plan) = paused_wonder();
    g.apply(
        0,
        &Action::Produce {
            city,
            item: wonder.clone(),
        },
    )
    .unwrap();
    let mut blocked = BTreeMap::new();
    blocked.insert(
        city,
        [Game::production_block_key(&wonder)].into_iter().collect(),
    );
    g.replace_blocked_production(blocked);
    for mut ai in [
        AdvancedAi::new(),
        AdvancedAi::targeting(VictoryTarget::Science),
    ] {
        let mut board = g.clone();
        ai.base.book_pos = 4;
        ai.plan = Some(plan.clone());
        ai.plan_observed_turn(&mut board, 0);
        let replacement = board.cities[&city].queue.first().unwrap();
        assert_ne!(replacement, &wonder);
        assert!(board.can_produce(0, city, replacement));
    }
}

#[test]
fn a_rival_starting_the_same_wonder_does_not_cancel_our_investment() {
    let (mut g, ai, city, wonder, plan) = paused_wonder();
    let founder = g
        .player_unit_ids(1)
        .into_iter()
        .find(|uid| g.units[uid].kind == "settler")
        .unwrap();
    let rival = g.found_city_for(1, g.units[&founder].pos, None);
    let Item::Wonder { wonder: name, .. } = &wonder else {
        unreachable!()
    };
    g.cities.get_mut(&rival).unwrap().queue = vec![Item::Wonder {
        wonder: *name,
        pos: g.cities[&rival].pos,
    }];
    g.cities.get_mut(&city).unwrap().queue.clear();
    g.cities.get_mut(&city).unwrap().production = 0.0;
    let counts = ai.counts(&g, 0);
    assert!(ai.production_value(&g, 0, city, &wonder, &plan, &counts) > 0.0);
    assert!(ai.resume_city_production(&mut g, 0, city, &plan, &counts));
    assert_eq!(g.cities[&city].queue.first(), Some(&wonder));
}

fn host_bombard_queue() -> (Game, AdvancedAi, u32, Item, StrategicPlan) {
    let (mut g, ai, city, _, plan) = paused_wonder();
    let bombard = Item::Unit {
        unit: crate::name!("bombard"),
    };
    g.players[0].techs.insert(crate::name!("metal_casting"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("niter"), 3.0);
    g.cities.get_mut(&city).unwrap().queue = vec![bombard.clone()];
    g.cities
        .get_mut(&city)
        .unwrap()
        .strategic_resource_commitments
        .clear();
    g.replace_host_menus(
        [(
            city,
            [
                (
                    Game::production_block_key(&bombard),
                    crate::game::HostMenuEntry::default(),
                ),
                (
                    Game::production_block_key(&Item::Unit {
                        unit: crate::name!("builder"),
                    }),
                    crate::game::HostMenuEntry::default(),
                ),
            ]
            .into_iter()
            .collect(),
        )]
        .into_iter()
        .collect(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    assert!(
        !g.can_produce(0, city, &bombard),
        "local start gate requires niter already spent by host"
    );
    (g, ai, city, bombard, plan)
}

#[test]
fn host_confirmed_active_bombard_survives_spent_niter() {
    let (mut g, ai, city, bombard, plan) = host_bombard_queue();
    assert!(!ai.replace_unbuildable_city_production(&mut g, 0, city, &plan));
    assert_eq!(g.cities[&city].queue.first(), Some(&bombard));
}

#[test]
fn explicit_refusal_overrides_host_positive_queue_menu() {
    let (mut g, ai, city, bombard, plan) = host_bombard_queue();
    g.replace_blocked_production(
        [(
            city,
            [Game::production_block_key(&bombard)].into_iter().collect(),
        )]
        .into_iter()
        .collect(),
    );
    assert!(ai.replace_unbuildable_city_production(&mut g, 0, city, &plan));
    assert_ne!(g.cities[&city].queue.first(), Some(&bombard));
}

#[test]
fn absent_host_menu_keeps_local_queue_legality() {
    let (mut g, ai, city, bombard, plan) = host_bombard_queue();
    g.replace_host_menus(BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    assert!(ai.replace_unbuildable_city_production(&mut g, 0, city, &plan));
    assert_ne!(g.cities[&city].queue.first(), Some(&bombard));
}

#[test]
fn governor_does_not_devalue_host_confirmed_bombard_after_resource_payment() {
    let (mut g, mut ai, city, bombard, mut plan) = host_bombard_queue();
    ai.victory_target = Some(VictoryTarget::Domination);
    plan.strategy = GrandStrategy::Conquest;
    g.cities.get_mut(&city).unwrap().production = 20.0;
    ai.advanced_production(&mut g, 0, &plan);
    assert_eq!(g.cities[&city].queue.first(), Some(&bombard));
}

#[test]
fn live_paid_strategic_unit_survives_when_host_drops_it_from_buildable() {
    let (mut g, ai, city, bombard, plan) = host_bombard_queue();
    // Reproduce live Civ VI after queuing a strategic-resource unit: the host
    // deducts upfront Niter (leaving 3 < cost) and drops the unit from
    // `host_buildable`, while still actively building it at `queue[0]`.
    let pos = g.cities[&city].pos;
    std::sync::Arc::make_mut(&mut g.host_observed).insert(pos);
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .get_mut(&city)
        .unwrap()
        .remove(&Game::production_block_key(&bombard));
    assert!(!g.can_produce(0, city, &bombard));
    assert!(AdvancedAi::production_commitment_is_legal(
        &g, 0, city, &bombard
    ));
    assert!(!ai.replace_unbuildable_city_production(&mut g, 0, city, &plan));
    assert_eq!(g.cities[&city].queue.first(), Some(&bombard));
}

#[test]
fn live_paid_strategic_unit_still_yields_to_refusal_and_obsolescence() {
    let (mut g, ai, city, bombard, plan) = host_bombard_queue();
    let pos = g.cities[&city].pos;
    std::sync::Arc::make_mut(&mut g.host_observed).insert(pos);
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .get_mut(&city)
        .unwrap()
        .remove(&Game::production_block_key(&bombard));

    let mut refused = g.clone();
    refused.replace_blocked_production(
        [(
            city,
            [Game::production_block_key(&bombard)].into_iter().collect(),
        )]
        .into_iter()
        .collect(),
    );
    assert!(!AdvancedAi::production_commitment_is_legal(
        &refused, 0, city, &bombard
    ));
    assert!(ai.replace_unbuildable_city_production(&mut refused, 0, city, &plan));
    assert_ne!(refused.cities[&city].queue.first(), Some(&bombard));

    let mut obsolete = g;
    obsolete.players[0]
        .techs
        .insert(crate::name!("guidance_systems"));
    assert!(!AdvancedAi::production_commitment_is_legal(
        &obsolete, 0, city, &bombard
    ));
    assert!(ai.replace_unbuildable_city_production(&mut obsolete, 0, city, &plan));
    assert_ne!(obsolete.cities[&city].queue.first(), Some(&bombard));
}

#[test]
fn simulated_game_without_host_observed_keeps_strict_resource_gate() {
    let (mut g, ai, city, bombard, plan) = host_bombard_queue();
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .get_mut(&city)
        .unwrap()
        .remove(&Game::production_block_key(&bombard));
    assert!(g.host_observed.is_empty());
    assert!(!AdvancedAi::production_commitment_is_legal(
        &g, 0, city, &bombard
    ));
    assert!(ai.replace_unbuildable_city_production(&mut g, 0, city, &plan));
    assert_ne!(g.cities[&city].queue.first(), Some(&bombard));
}
