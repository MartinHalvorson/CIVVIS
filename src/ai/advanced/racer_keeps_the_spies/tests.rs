use std::collections::BTreeSet;
use std::sync::Arc;

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{StrategicPlan, VictoryTarget};
use crate::game::HostUnitFacts;

/// Three majors at peace and mutually known, seat 0 ours. Seat 1, the space
/// racer, holds Rocketry and a second city; seat 2 is the war plan's rival.
fn board() -> (Game, u32, u32, u32) {
    let mut g = Game::new_full(3, 30, 20, 79_208, 250, 0, false);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .expect("each fixture major begins with a Settler");
        let position = g.units[&settler].pos;
        g.found_city_for(pid, position, None);
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    let capital = g.player_city_ids(1)[0];
    let centre = g.cities[&capital].pos;
    let site = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| {
            let tile = &g.map.tiles[pos];
            tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.cities.values().all(|city| g.wdist(city.pos, *pos) >= 5)
        })
        .min_by_key(|pos| (g.wdist(centre, *pos), *pos))
        .expect("the fixture map has room for a second city");
    let second = g.found_city_for(1, site, None);
    g.current = 0;
    g.turn = 150;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    for cid in g.cities.keys().copied().collect::<Vec<_>>() {
        let centre = g.cities[&cid].pos;
        g.players[0].explored.insert(centre);
    }
    g.players[1].techs.insert(crate::name!("rocketry"));
    let rival = g.player_city_ids(2)[0];
    (g, capital, second, rival)
}

/// A Spaceport on a free owned land tile of `cid`, seen by seat 0.
fn give_pad(g: &mut Game, cid: u32) -> Pos {
    let centre = g.cities[&cid].pos;
    let pad = g
        .wdisk(centre, 1)
        .into_iter()
        .find(|pos| {
            *pos != centre
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.district.is_none() && !g.rules.is_water(tile))
        })
        .expect("the fixture city has a free land neighbour");
    let tile = g.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(cid);
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    tile.improvement = None;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.players[0].explored.insert(pad);
    pad
}

/// A level-0 Spy of seat 0 standing in `city`, free to act, its sources
/// there already gained.
fn idle_spy(g: &mut Game, city: u32) -> u32 {
    let id = g.next_id;
    g.next_id += 1;
    g.spies.insert(
        id,
        crate::game::Spy {
            id,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(city),
            ready_turn: g.turn,
            mission: None,
            sources_city: Some(city),
            sources_until: g.turn + 20,
            captured_by: None,
        },
    );
    id
}

fn conquest_on(target: usize) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(target),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
    }
}

/// The live arming the gene joins: the Rocketry-trigger network.
fn stock() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_space_denial_spies_from_rocketry();
    ai
}

fn keeps() -> AdvancedAi {
    let mut ai = stock();
    ai.enable_racer_keeps_the_spies();
    ai
}

fn mission(g: &Game, spy: u32) -> Option<String> {
    g.spies[&spy]
        .mission
        .as_ref()
        .map(|mission| mission.kind.clone())
}

#[test]
fn racer_keeps_the_spies_is_opt_in() {
    opt_in_off_in_both_controllers("racer-keeps-the-spies", |ai| ai.racer_keeps_the_spies);
}

#[test]
fn the_racers_are_read_only_under_the_gene() {
    let (g, _, _, _) = board();
    assert_eq!(stock().racer_spy_racers(&g, 0), BTreeSet::new());
    assert_eq!(keeps().racer_spy_racers(&g, 0), BTreeSet::from([1]));
}

/// Native evidence for a second racer close enough to post to, but not yet
/// entitled to the Rocketry trigger for training or disrupting.
fn rocket_watch_board() -> (Game, u32, u32) {
    let (mut g, first_racer, _, approaching) = board();
    let position = g.cities[&approaching].pos;
    Arc::make_mut(&mut g.host_observed).insert(position);
    g.players[2]
        .techs
        .extend([crate::name!("radio"), crate::name!("chemistry")]);
    let techs = g.players[2].techs.len();
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        2,
        crate::game::ObservedPublicEmpireStats {
            techs: Some(techs),
            ..Default::default()
        },
    );
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        2,
        crate::rules::Yields {
            science: 175.0,
            ..Default::default()
        },
    );
    (g, first_racer, approaching)
}

#[test]
fn the_first_rocket_does_not_empty_the_next_racers_post() {
    let (mut g, first, next) = rocket_watch_board();
    let first_spy = idle_spy(&mut g, first);
    let second_spy = idle_spy(&mut g, next);
    let mut ai = keeps();
    assert_eq!(ai.racer_spy_racers(&g, 0), BTreeSet::from([1]));
    ai.enable_denial_spies_cover_every_racer();
    let watches = ai.racer_spy_racers(&g, 0);
    assert_eq!(watches, BTreeSet::from([1, 2]));
    assert_eq!(ai.denial_spy_racers(&g, 0), BTreeSet::from([1]));
    let co_leaders = ai.racer_cover_co_leaders(&g, &watches);
    assert_eq!(
        AdvancedAi::racer_cover_target(&g, first_spy, Some(1), &co_leaders, &[], &BTreeSet::new()),
        Some(1)
    );
    assert_eq!(
        AdvancedAi::racer_cover_target(&g, second_spy, Some(1), &co_leaders, &[], &BTreeSet::new()),
        Some(2)
    );
}

#[test]
fn the_rocket_watch_needs_reliable_techs_a_live_spy_and_no_landed_project() {
    let mut ai = keeps();
    ai.enable_denial_spies_cover_every_racer();
    let (mut g, first, _) = rocket_watch_board();
    assert!(!ai.racer_spy_racers(&g, 0).contains(&2));
    idle_spy(&mut g, first);
    assert!(ai.racer_spy_racers(&g, 0).contains(&2));
    let mut redacted = g.clone();
    Arc::make_mut(&mut redacted.observed_public_empire_stats)
        .get_mut(&2)
        .unwrap()
        .techs = Some(43);
    assert!(!ai.racer_spy_racers(&redacted, 0).contains(&2));
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".into());
    assert!(!ai.racer_spy_racers(&g, 0).contains(&2));
}

#[test]
fn a_forecast_without_a_confirmed_racer_uses_the_spare_not_the_incumbent() {
    let mut ai = keeps();
    ai.enable_denial_spies_cover_every_racer();
    let (mut g, incumbent, _) = rocket_watch_board();
    g.players[1].techs.remove(&crate::name!("rocketry"));
    assert!(ai.denial_spy_racers(&g, 0).is_empty());
    let senior = idle_spy(&mut g, incumbent);
    g.spies.get_mut(&senior).unwrap().level = 1;
    let junior = idle_spy(&mut g, incumbent);
    assert!(ai.racer_spy_racers(&g, 0).is_empty(), "both agents free");
    let target = g.cities[&incumbent].pos;
    g.spies.get_mut(&senior).unwrap().mission = Some(crate::game::SpyMission {
        kind: "listening_post".to_string(),
        city: incumbent,
        target,
        started: g.turn,
        ends: g.turn + 1,
    });
    assert_eq!(ai.racer_spy_racers(&g, 0), BTreeSet::from([2]));
    // The host drops a traveling agent from its unit list. When the first
    // agent's watch expires, it must not chase its now-invisible teammate.
    g.spies.remove(&junior);
    g.turn += 1;
    g.spies.get_mut(&senior).unwrap().mission = None;
    assert!(ai.racer_spy_racers(&g, 0).is_empty());
}

#[test]
fn a_spy_in_the_war_targets_city_goes_to_the_racer_before_a_pad_is_seen() {
    // 050758Z's shape: Conquest on England (seat 2), Gaul (seat 1) holds
    // Rocketry and no pad of it is on the board.
    let run = |mut ai: AdvancedAi| {
        let (mut g, capital, _, rival) = board();
        let spy = idle_spy(&mut g, rival);
        ai.advanced_spies(&mut g, 0, &conquest_on(2));
        (g.spies[&spy].city, mission(&g, spy), capital, rival)
    };
    let (city, _, _, rival) = run(stock());
    assert_eq!(city, Some(rival), "stock: the Spy works the war target");
    let (city, op, capital, _) = run(keeps());
    assert_eq!(
        city,
        Some(capital),
        "the gene: it goes to the racer's capital"
    );
    assert_eq!(op, None, "and starts nothing on the way");
}

#[test]
fn a_spy_at_home_goes_to_the_racer_rather_than_the_war_target() {
    let run = |mut ai: AdvancedAi| {
        let (mut g, capital, second, _) = board();
        let home = g.player_city_ids(0)[0];
        let spy = idle_spy(&mut g, home);
        ai.advanced_spies(&mut g, 0, &conquest_on(2));
        (g.spies[&spy].city, capital, second)
    };
    let (city, capital, second) = run(stock());
    assert!(
        city != Some(capital) && city != Some(second),
        "stock: the Conquest posting is not the racer ({city:?})"
    );
    let (city, capital, _) = run(keeps());
    assert_eq!(city, Some(capital));
}

#[test]
fn a_seen_pad_outranks_the_capital() {
    let (mut g, _, second, rival) = board();
    give_pad(&mut g, second);
    let spy = idle_spy(&mut g, rival);
    keeps().advanced_spies(&mut g, 0, &conquest_on(2));
    assert_eq!(g.spies[&spy].city, Some(second));
}

#[test]
fn visible_construction_breaks_the_population_guess_before_the_first_project() {
    let (mut g, capital, second, rival) = board();
    let third = third_city(&mut g, capital);
    g.cities.get_mut(&third).unwrap().pop = 15;
    let spy = idle_spy(&mut g, rival);
    let post = |g: &Game, mut ai: AdvancedAi| {
        let mut board = g.clone();
        ai.advanced_spies(&mut board, 0, &conquest_on(2));
        assert_eq!(mission(&board, spy), None);
        board.spies[&spy].city
    };
    Arc::make_mut(&mut g.host_visible_spaceport_foundations).insert(second);
    assert_eq!(post(&g, searches()), Some(capital), "capital still first");
    Arc::make_mut(&mut g.host_inbound_spy_posts).insert(capital);
    assert_eq!(post(&g, keeps()), Some(third), "search off");
    assert_eq!(post(&g, searches()), Some(second));
    land(&mut g, 1, 1);
    assert_eq!(
        post(&g, searches()),
        Some(third),
        "look for the finished pad"
    );
}

#[test]
fn construction_never_displaces_a_known_pad_or_doubles_up_a_post() {
    let (mut g, capital, second, rival) = board();
    let third = third_city(&mut g, capital);
    let _first = idle_spy(&mut g, capital);
    Arc::make_mut(&mut g.host_visible_spaceport_foundations).insert(second);
    let spy = idle_spy(&mut g, rival);
    let post = |g: &Game, ai: AdvancedAi| {
        AdvancedAi::racer_spy_post(
            g,
            spy,
            Some(rival),
            Some(1),
            &BTreeSet::from([1]),
            &g.legal_spy_actions(0, spy),
            ai.racer_spy_search(),
            &BTreeSet::new(),
        )
    };
    assert_eq!(post(&g, searches()), Some(second));
    let mut found = searches();
    found.racer_spy_found_pads.insert(third);
    assert_eq!(post(&g, found), Some(third));
    Arc::make_mut(&mut g.host_inbound_spy_posts).insert(second);
    assert_eq!(post(&g, searches()), Some(third));
    Arc::make_mut(&mut g.host_inbound_spy_posts).clear();
    give_pad(&mut g, third);
    assert_eq!(post(&g, searches()), Some(third));
}

#[test]
fn a_second_spy_takes_the_racers_next_city() {
    let (mut g, capital, second, rival) = board();
    let first = idle_spy(&mut g, rival);
    let home = g.player_city_ids(0)[0];
    let other = idle_spy(&mut g, home);
    keeps().advanced_spies(&mut g, 0, &conquest_on(2));
    let posted: BTreeSet<Option<u32>> =
        [first, other].iter().map(|spy| g.spies[spy].city).collect();
    assert_eq!(posted, BTreeSet::from([Some(capital), Some(second)]));
}

#[test]
fn no_capture_risk_operation_outside_the_racers_cities() {
    // The racer's cities are unknown to us, so the Spy cannot be posted
    // there; it still does not gamble its slot on the war target.
    let run = |mut ai: AdvancedAi| {
        let (mut g, capital, second, rival) = board();
        for cid in [capital, second] {
            let centre = g.cities[&cid].pos;
            g.players[0].explored.remove(&centre);
        }
        let spy = idle_spy(&mut g, rival);
        ai.advanced_spies(&mut g, 0, &conquest_on(2));
        (g.spies[&spy].city, mission(&g, spy), rival)
    };
    let (_, op, _) = run(stock());
    assert!(
        op.as_deref().is_some_and(AdvancedAi::racer_spy_risky),
        "stock: the table runs a capture-risk operation ({op:?})"
    );
    let (city, op, rival) = run(keeps());
    assert_eq!(city, Some(rival), "nowhere to go");
    assert!(
        !op.as_deref().is_some_and(AdvancedAi::racer_spy_risky),
        "the gene withholds it ({op:?})"
    );
}

#[test]
fn in_the_racers_city_a_safe_operation_until_the_disruption() {
    let run = |mut ai: AdvancedAi, pad: bool| {
        let (mut g, capital, _, _) = board();
        if pad {
            give_pad(&mut g, capital);
        }
        let spy = idle_spy(&mut g, capital);
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        (g.spies[&spy].city, mission(&g, spy), capital)
    };
    let (_, op, _) = run(stock(), false);
    assert!(
        op.as_deref().is_some_and(AdvancedAi::racer_spy_risky),
        "stock: the war on the racer runs {op:?}"
    );
    let (city, op, capital) = run(keeps(), false);
    assert_eq!(city, Some(capital), "the Spy stays");
    assert!(
        op.is_none() || matches!(op.as_deref(), Some("listening_post" | "gain_sources")),
        "no pad yet: only a safe operation ({op:?})"
    );
    let (_, op, _) = run(keeps(), true);
    assert_eq!(op.as_deref(), Some("disrupt_rocketry"));
}

#[test]
fn a_spy_in_the_leaders_city_is_not_posted() {
    let (mut g, capital, _, rival) = board();
    let spy = idle_spy(&mut g, rival);
    let legal = g.legal_spy_actions(0, spy);
    let racers = BTreeSet::from([1]);
    assert!(AdvancedAi::racer_spy_post(
        &g,
        spy,
        Some(rival),
        Some(1),
        &racers,
        &legal,
        None,
        &racers
    )
    .is_some());
    assert_eq!(
        AdvancedAi::racer_spy_post(&g, spy, Some(rival), None, &racers, &legal, None, &racers),
        None,
        "no racer, no post"
    );
    let inside = idle_spy(&mut g, capital);
    let legal = g.legal_spy_actions(0, inside);
    assert_eq!(
        AdvancedAi::racer_spy_post(
            &g,
            inside,
            Some(capital),
            Some(1),
            &racers,
            &legal,
            None,
            &racers
        ),
        None,
        "the leader's city keeps its Spy"
    );
}

#[test]
fn the_leader_is_the_racer_with_the_most_projects() {
    let (mut g, _, _, _) = board();
    g.players[2].techs.insert(crate::name!("rocketry"));
    g.players[2]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert_eq!(
        AdvancedAi::racer_spy_leader(&g, &BTreeSet::from([1, 2])),
        Some(2)
    );
    assert_eq!(
        AdvancedAi::racer_spy_leader(&g, &BTreeSet::from([1])),
        Some(1)
    );
    assert_eq!(AdvancedAi::racer_spy_leader(&g, &BTreeSet::new()), None);
}

#[test]
fn tied_project_counts_still_use_production_without_a_chaser() {
    let (mut g, _, _, _) = board();
    land(&mut g, 1, 2);
    land(&mut g, 2, 2);
    two_racers(&mut g, 400.0, 260.0);
    set_production(&mut g, 1, 300.0);
    set_production(&mut g, 2, 460.0);
    assert_eq!(
        AdvancedAi::racer_spy_leader(&g, &BTreeSet::from([1, 2])),
        Some(2)
    );
}

#[test]
fn slots_held_by_captured_agents_are_journalled_once() {
    let headline = "Spy slots held by captured agents";
    let count = |ai: &AdvancedAi| {
        ai.base
            .journal
            .since(0)
            .thoughts
            .iter()
            .filter(|thought| thought.headline == headline)
            .count()
    };
    let (mut g, _, _, _) = board();
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    assert_eq!(g.spy_capacity(0), 1, "fixture: one slot");
    let persist = g.standard_duration(RACER_SPY_SLOT_PERSIST_TURNS);
    let mut ai = keeps();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai.racer_spy_note_held_slots(&g, 0, 0, 1, false);
    assert_eq!(count(&ai), 0, "a city may still train one");
    let start = g.turn;
    for turn in start..start + persist {
        g.turn = turn;
        ai.racer_spy_note_held_slots(&g, 0, 0, 1, true);
    }
    assert_eq!(
        count(&ai),
        0,
        "a Spy in transit also leaves the export for a turn or two"
    );
    g.turn = start + persist;
    ai.racer_spy_note_held_slots(&g, 0, 0, 1, true);
    assert_eq!(
        count(&ai),
        1,
        "every city refused below capacity, turn after turn"
    );
    g.turn += 1;
    ai.racer_spy_note_held_slots(&g, 0, 0, 1, true);
    assert_eq!(count(&ai), 1, "not repeated inside the note window");
    let mut broken = keeps();
    broken.base.journal = crate::reasoning::Journal::recording();
    for turn in (start..start + 4 * persist).step_by(2) {
        g.turn = turn;
        broken.racer_spy_note_held_slots(&g, 0, 0, 1, true);
    }
    assert_eq!(count(&broken), 0, "a broken run starts again");
    let mut off = stock();
    off.base.journal = crate::reasoning::Journal::recording();
    for turn in start..=start + persist {
        g.turn = turn;
        off.racer_spy_note_held_slots(&g, 0, 0, 1, true);
    }
    assert_eq!(count(&off), 0, "gene off: nothing");
}

/// Seat 2 joins the race too; the Science a turn of each racer is set.
fn two_racers(g: &mut Game, first: f64, second: f64) {
    g.players[2].techs.insert(crate::name!("rocketry"));
    for (seat, science) in [(1, first), (2, second)] {
        let derived = AdvancedAi::seat_science_per_turn(g, seat)
            - g.observed_yield_adjustments
                .get(&seat)
                .map_or(0.0, |adjustment| adjustment.science);
        Arc::make_mut(&mut g.observed_yield_adjustments)
            .entry(seat)
            .or_default()
            .science = science - derived;
    }
}

fn land(g: &mut Game, seat: usize, projects: usize) {
    for project in [
        "launch_earth_satellite",
        "launch_moon_landing",
        "launch_mars_colony",
        "exoplanet_expedition",
    ]
    .iter()
    .take(projects)
    {
        g.players[seat].science_projects.insert(project.to_string());
    }
}

#[test]
fn a_racer_one_project_behind_with_the_science_edge_leads() {
    // 100910Z at turn 201: the Mapuche (seat 1) three projects at 202 a turn,
    // Greece (seat 2) two at 267.
    let (mut g, _, _, _) = board();
    greece_leads(&mut g);
    let racers = BTreeSet::from([1, 2]);
    assert_eq!(AdvancedAi::racer_spy_leader(&g, &racers), Some(2));
    // Turn 195: one behind at 209 against 198 is no edge.
    two_racers(&mut g, 198.0, 209.0);
    assert_eq!(AdvancedAi::racer_spy_leader(&g, &racers), Some(1));
    // Two behind never counts level.
    g.players[2].science_projects.clear();
    land(&mut g, 2, 1);
    two_racers(&mut g, 100.0, 400.0);
    assert_eq!(AdvancedAi::racer_spy_leader(&g, &racers), Some(1));
}

#[test]
fn two_launched_expeditions_are_told_apart_by_the_turns_they_need() {
    // 100910Z at turn 231: both launched; the Mapuche at 7 of 25, 1 a turn,
    // Greece at 13 of 25, 5 a turn. Science is set against Greece here.
    let (mut g, _, _, _) = board();
    two_racers(&mut g, 400.0, 300.0);
    land(&mut g, 1, 4);
    land(&mut g, 2, 4);
    for (seat, points, speed) in [(1, 7.0, 1.0), (2, 13.0, 5.0)] {
        let stats = Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(seat)
            .or_default();
        stats.science_victory_points = Some(points);
        stats.science_victory_points_needed = Some(25.0);
        stats.science_victory_points_per_turn = Some(speed);
    }
    assert_eq!(
        AdvancedAi::racer_spy_leader(&g, &BTreeSet::from([1, 2])),
        Some(2)
    );
}

#[test]
fn a_spy_at_a_racer_that_no_longer_leads_moves_to_the_leader() {
    let (mut g, capital, _, rival) = board();
    greece_leads(&mut g);
    let spy = idle_spy(&mut g, capital);
    keeps().advanced_spies(&mut g, 0, &conquest_on(1));
    assert_eq!(
        g.spies[&spy].city,
        Some(rival),
        "Greece leads: the Spy follows"
    );
}

#[test]
fn a_spy_offered_the_disruption_where_it_stands_stays_for_it() {
    let (mut g, capital, _, _) = board();
    greece_leads(&mut g);
    give_pad(&mut g, capital);
    let spy = idle_spy(&mut g, capital);
    keeps().advanced_spies(&mut g, 0, &conquest_on(1));
    assert_eq!(g.spies[&spy].city, Some(capital));
    assert_eq!(mission(&g, spy).as_deref(), Some("disrupt_rocketry"));
}

#[test]
fn a_listening_post_at_a_former_leader_does_not_hold_the_spy() {
    let run = |operation: &str| {
        let (mut g, capital, _, rival) = board();
        greece_leads(&mut g);
        let spy = idle_spy(&mut g, capital);
        Arc::make_mut(&mut g.host_unit_facts).insert(
            spy,
            HostUnitFacts {
                spy_operation: Some(operation.to_string()),
                ..Default::default()
            },
        );
        // The live seat's patience (a host-only gene): a running order is
        // left alone.
        let mut ai = keeps();
        ai.enable_spy_mission_patience();
        ai.spy_orders_until.insert(spy, g.turn + 5);
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        (g.spies[&spy].city, capital, rival)
    };
    let (city, _, rival) = run("listening_post");
    assert_eq!(city, Some(rival), "a Listening Post gives way");
    let (city, capital, _) = run("disrupt_rocketry");
    assert_eq!(city, Some(capital), "a running disruption finishes");
    assert!(
        !AdvancedAi::racer_spy_moves_on(&board().0, 1, None, &BTreeSet::from([1]), None),
        "never with the gene off"
    );
}

#[test]
fn the_every_pad_post_does_not_pull_a_spy_out_of_the_leaders_city() {
    // Greece (seat 2) leads with no pad of it seen; the Mapuche's pad is on
    // the board. The every-pad re-post would send the Spy back to it.
    let run = |mut ai: AdvancedAi| {
        let (mut g, capital, _, rival) = board();
        greece_leads(&mut g);
        give_pad(&mut g, capital);
        let spy = idle_spy(&mut g, rival);
        ai.enable_science_denial_every_pad();
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        (g.spies[&spy].city, capital, rival)
    };
    let (city, capital, _) = run(stock());
    assert_eq!(city, Some(capital), "stock every-pad: to the seen pad");
    let (city, _, rival) = run(keeps());
    assert_eq!(city, Some(rival), "the gene: it stays with the leader");
}

/// The host's Production a turn for `seat`.
fn set_production(g: &mut Game, seat: usize, production: f64) {
    let derived = AdvancedAi::racer_spy_production(g, seat)
        - g.observed_yield_adjustments
            .get(&seat)
            .map_or(0.0, |adjustment| adjustment.production);
    Arc::make_mut(&mut g.observed_yield_adjustments)
        .entry(seat)
        .or_default()
        .production = production - derived;
}

#[test]
fn level_racers_are_told_apart_by_production_not_science() {
    // 192420Z-cont1 at turn 205: France (seat 1) and Hungary (seat 2) both
    // on two projects; Hungary makes more Science (298 against 264), France
    // more Production (606 against 449) and launches first.
    let (mut g, _, _, _) = board();
    two_racers(&mut g, 264.0, 298.0);
    land(&mut g, 1, 2);
    land(&mut g, 2, 2);
    set_production(&mut g, 1, 606.0);
    set_production(&mut g, 2, 449.0);
    let racers = BTreeSet::from([1, 2]);
    assert_eq!(AdvancedAi::racer_spy_leader(&g, &racers), Some(1));
    // One project behind, the Science edge makes Hungary level and its
    // Production then decides (100910Z's Greece out-built the Mapuche too).
    g.players[2].science_projects.clear();
    land(&mut g, 2, 1);
    two_racers(&mut g, 200.0, 260.0);
    set_production(&mut g, 1, 606.0);
    set_production(&mut g, 2, 700.0);
    assert_eq!(AdvancedAi::racer_spy_leader(&g, &racers), Some(2));
    // Without the edge, Production alone never lifts a racer a project behind.
    two_racers(&mut g, 200.0, 240.0);
    set_production(&mut g, 1, 606.0);
    set_production(&mut g, 2, 700.0);
    assert_eq!(AdvancedAi::racer_spy_leader(&g, &racers), Some(1));
}

/// 100910Z at turn 201: the Mapuche (seat 1) on three projects at 202
/// Science and 362 Production, Greece (seat 2) on two at 267 and 428. The
/// Science edge makes Greece level and its Production makes it the leader.
fn greece_leads(g: &mut Game) {
    two_racers(g, 202.0, 267.0);
    land(g, 1, 3);
    land(g, 2, 2);
    set_production(g, 1, 362.0);
    set_production(g, 2, 428.0);
}

/// The searching seat: `racer-keeps-the-spies` with the search on top.
fn searches() -> AdvancedAi {
    let mut ai = keeps();
    ai.enable_racer_spies_search_for_the_pad();
    ai
}

/// The racer's pad in its second city, out of seat 0's sight.
fn hidden_pad(g: &mut Game, cid: u32) {
    let pad = give_pad(g, cid);
    g.players[0].explored.remove(&pad);
}

#[test]
fn racer_spies_search_for_the_pad_is_opt_in() {
    opt_in_off_in_both_controllers("racer-spies-search-for-the-pad", |ai| {
        ai.racer_spies_search_for_the_pad
    });
}

#[test]
fn a_spy_in_a_padless_leader_city_searches_once_a_project_lands() {
    let run = |ai: AdvancedAi, landed: usize| {
        let (mut g, capital, second, _) = board();
        hidden_pad(&mut g, second);
        land(&mut g, 1, landed);
        let spy = idle_spy(&mut g, capital);
        let mut ai = ai;
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        (g.spies[&spy].city, capital, second, ai)
    };
    let (city, capital, _, _) = run(keeps(), 1);
    assert_eq!(city, Some(capital), "stock: the Spy waits in the capital");
    let (city, capital, _, _) = run(searches(), 0);
    assert_eq!(
        city,
        Some(capital),
        "no project landed: no pad to search for yet"
    );
    let (city, capital, second, ai) = run(searches(), 1);
    assert_eq!(city, Some(second), "the search moves on to the pad's city");
    assert!(
        ai.racer_spy_searched.contains_key(&capital),
        "the capital is recorded as searched"
    );
}

#[test]
fn a_found_pad_is_kept_and_ranks_as_seen() {
    let (mut g, _, second, _) = board();
    hidden_pad(&mut g, second);
    land(&mut g, 1, 1);
    let spy = idle_spy(&mut g, second);
    let mut ai = searches();
    ai.advanced_spies(&mut g, 0, &conquest_on(1));
    assert_eq!(g.spies[&spy].city, Some(second));
    assert_eq!(mission(&g, spy).as_deref(), Some("disrupt_rocketry"));
    assert!(
        ai.racer_spy_found_pads.contains(&second),
        "the pad is found"
    );
    // Pillaged by the disruption, the found pad still holds its Spy.
    let pad = *g.cities[&second]
        .districts
        .get(crate::name!("spaceport"))
        .expect("the fixture pad");
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    let legal = g.legal_spy_actions(0, spy);
    let racers = BTreeSet::from([1]);
    assert_eq!(
        AdvancedAi::racer_spy_post(
            &g,
            spy,
            Some(second),
            Some(1),
            &racers,
            &legal,
            ai.racer_spy_search(),
            &racers
        ),
        None,
        "a found pad keeps its Spy while it is pillaged"
    );
    // A Spy from outside goes to the found pad ahead of the capital.
    let (mut g, _, second, rival) = board();
    hidden_pad(&mut g, second);
    land(&mut g, 1, 1);
    let outside = idle_spy(&mut g, rival);
    let legal = g.legal_spy_actions(0, outside);
    assert_ne!(
        AdvancedAi::racer_spy_post(
            &g,
            outside,
            Some(rival),
            Some(1),
            &racers,
            &legal,
            None,
            &racers
        ),
        Some(second),
        "stock: the capital first"
    );
    assert_eq!(
        AdvancedAi::racer_spy_post(
            &g,
            outside,
            Some(rival),
            Some(1),
            &racers,
            &legal,
            ai.racer_spy_search(),
            &racers
        ),
        Some(second),
        "the found pad first"
    );
}

#[test]
fn the_search_does_not_return_to_a_city_it_searched_lately() {
    // No pad in either city: the Spy searched the second city last turn and
    // stands in the capital, which has none either.
    let (mut g, capital, second, _) = board();
    land(&mut g, 1, 1);
    let spy = idle_spy(&mut g, capital);
    let mut ai = searches();
    ai.racer_spy_searched.insert(second, g.turn - 1);
    ai.advanced_spies(&mut g, 0, &conquest_on(1));
    assert_eq!(
        g.spies[&spy].city,
        Some(capital),
        "nothing left to search: it stays"
    );
    // The memory lapses.
    let (mut g, capital, second, _) = board();
    land(&mut g, 1, 1);
    let spy = idle_spy(&mut g, capital);
    let mut ai = searches();
    ai.racer_spy_searched.insert(
        second,
        g.turn - g.standard_duration(RACER_SPY_SEARCH_MEMORY_TURNS),
    );
    ai.advanced_spies(&mut g, 0, &conquest_on(1));
    assert_eq!(g.spies[&spy].city, Some(second), "the memory lapsed");
}

#[test]
fn a_listening_post_in_a_padless_leader_city_gives_way_to_the_search() {
    let run = |ai: AdvancedAi| {
        let (mut g, capital, second, _) = board();
        hidden_pad(&mut g, second);
        land(&mut g, 1, 1);
        let spy = idle_spy(&mut g, capital);
        Arc::make_mut(&mut g.host_unit_facts).insert(
            spy,
            HostUnitFacts {
                spy_operation: Some("listening_post".to_string()),
                ..Default::default()
            },
        );
        let mut ai = ai;
        ai.enable_spy_mission_patience();
        ai.spy_orders_until.insert(spy, g.turn + 5);
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        (g.spies[&spy].city, capital, second)
    };
    let (city, capital, _) = run(keeps());
    assert_eq!(city, Some(capital), "stock: the Listening Post holds it");
    let (city, _, second) = run(searches());
    assert_eq!(city, Some(second), "the search moves it on");
}

/// A third city for seat 1, at least five tiles from every city, the one
/// farthest from the capital among the sites that fit.
fn third_city(g: &mut Game, capital: u32) -> u32 {
    let centre = g.cities[&capital].pos;
    let site = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| {
            let tile = &g.map.tiles[pos];
            tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.cities.values().all(|city| g.wdist(city.pos, *pos) >= 5)
        })
        .max_by_key(|pos| (g.wdist(centre, *pos), std::cmp::Reverse(*pos)))
        .expect("the fixture map has room for a third city");
    let third = g.found_city_for(1, site, None);
    // Seen, as `board` sees every other city: a Spy is posted only to a
    // city we know.
    let centre = g.cities[&third].pos;
    g.players[0].explored.insert(centre);
    third
}

#[test]
fn the_search_visits_the_least_recently_searched_city_first() {
    // The Spy stands in the racer's capital (no pad). The second city was
    // searched long enough ago that the memory has lapsed; the third, the
    // pad's city, has never been searched. The search goes to the third.
    let (mut g, capital, second, _) = board();
    let third = third_city(&mut g, capital);
    hidden_pad(&mut g, third);
    land(&mut g, 1, 1);
    let spy = idle_spy(&mut g, capital);
    let mut ai = searches();
    ai.racer_spy_searched.insert(
        second,
        g.turn - g.standard_duration(RACER_SPY_SEARCH_MEMORY_TURNS),
    );
    let legal = g.legal_spy_actions(0, spy);
    let racers = BTreeSet::from([1]);
    assert_eq!(
        AdvancedAi::racer_spy_post(
            &g,
            spy,
            Some(capital),
            Some(1),
            &racers,
            &legal,
            ai.racer_spy_search(),
            &racers
        ),
        Some(third),
        "never searched before searched once"
    );
    // With both searched and both lapsed, the older search goes first.
    ai.racer_spy_searched.insert(
        third,
        g.turn - g.standard_duration(RACER_SPY_SEARCH_MEMORY_TURNS) - 3,
    );
    assert_eq!(
        AdvancedAi::racer_spy_post(
            &g,
            spy,
            Some(capital),
            Some(1),
            &racers,
            &legal,
            ai.racer_spy_search(),
            &racers
        ),
        Some(third),
        "the least recently searched first"
    );
    ai.advanced_spies(&mut g, 0, &conquest_on(1));
    assert_eq!(g.spies[&spy].city, Some(third));
}

#[test]
fn the_racers_unseen_cities_are_its_public_count_less_our_board() {
    let (mut g, _, _, _) = board();
    assert_eq!(
        AdvancedAi::racer_unseen_cities(&g, 1),
        0,
        "no public figure off the live adapter"
    );
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(6);
    assert_eq!(
        AdvancedAi::racer_unseen_cities(&g, 1),
        4,
        "six public, two on our board"
    );
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(1);
    assert_eq!(
        AdvancedAi::racer_unseen_cities(&g, 1),
        0,
        "never below zero"
    );
    land(&mut g, 1, 1);
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .city_count = Some(5);
    assert_eq!(keeps().racer_spy_unseen_cities(&g, 0), Some((1, 3)));
    assert_eq!(stock().racer_spy_unseen_cities(&g, 0), None, "gene off");
}

/// The host's own operation menu for `spy`.
fn host_offers(g: &mut Game, spy: u32, missions: &[&str]) {
    Arc::make_mut(&mut g.host_unit_facts).insert(
        spy,
        HostUnitFacts {
            spy_missions: Some(missions.iter().map(|mission| mission.to_string()).collect()),
            ..Default::default()
        },
    );
}

/// The live arming: the gene with `science-denial-every-pad` beside it.
fn keeps_every_pad() -> AdvancedAi {
    let mut ai = keeps();
    ai.enable_science_denial_every_pad();
    ai
}

#[test]
fn a_host_offer_the_board_cannot_run_does_not_hold_the_spy() {
    // Live 075931Z t179-209: Byzantium (here Greece, seat 2) led; our last
    // Spy stood in Australia's Melbourne (seat 1's capital), where the host
    // offered Disrupt Rocketry on every pass while the only pad within reach
    // read pillaged on our board from its turn-169 sighting. It ran nine
    // Listening Posts and never moved.
    let run = |stale: bool| {
        let (mut g, capital, _, rival) = board();
        greece_leads(&mut g);
        let pad = give_pad(&mut g, capital);
        g.map.tiles.get_mut(&pad).unwrap().pillaged = stale;
        let spy = idle_spy(&mut g, capital);
        host_offers(&mut g, spy, &["listening_post", "disrupt_rocketry"]);
        let mut ai = keeps_every_pad();
        ai.base.journal = crate::reasoning::Journal::recording();
        ai.advanced_spies(&mut g, 0, &conquest_on(1));
        let left = ai
            .base
            .journal
            .since(0)
            .thoughts
            .iter()
            .filter(|thought| thought.headline.starts_with("A Spy leaves"))
            .map(|thought| format!("{} | {}", thought.headline, thought.detail))
            .collect::<Vec<_>>();
        (g.spies[&spy].city, mission(&g, spy), capital, rival, left)
    };
    let (city, _, _, rival, left) = run(true);
    assert_eq!(city, Some(rival), "the stale offer: the Spy goes to Greece");
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(
        left[0].contains("racer-keeps-the-spies: ") && left[0].contains("reads pillaged"),
        "{}",
        left[0]
    );
    let (city, mission, capital, _, left) = run(false);
    assert_eq!(city, Some(capital), "a standing pad: it stays");
    assert_eq!(mission.as_deref(), Some("disrupt_rocketry"), "and disrupts");
    assert!(left.is_empty());
}

#[test]
fn a_host_offer_the_every_pad_filing_can_run_still_holds_the_spy() {
    // The board filed the standing pad under the racer's second city; the
    // host offers the disruption from its capital, where the Spy stands.
    let (mut g, capital, second, _) = board();
    greece_leads(&mut g);
    let pad = give_pad(&mut g, capital);
    g.cities
        .get_mut(&capital)
        .unwrap()
        .districts
        .remove(crate::name!("spaceport"));
    g.cities
        .get_mut(&second)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.map.tiles.get_mut(&pad).unwrap().owner_city = Some(second);
    let spy = idle_spy(&mut g, capital);
    host_offers(&mut g, spy, &["listening_post", "disrupt_rocketry"]);
    let legal = g.legal_spy_actions(0, spy);
    assert!(
        !legal.iter().any(
            |action| matches!(action, Action::SpyMission { mission, .. } if mission == "disrupt_rocketry")
        ),
        "the fixture board does not offer it from the capital"
    );
    let racers = BTreeSet::from([1, 2]);
    assert!(AdvancedAi::racer_spy_disrupt_runnable(
        &g, spy, &legal, &racers
    ));
    assert!(
        !AdvancedAi::racer_spy_disrupt_runnable(&g, spy, &legal, &BTreeSet::new()),
        "with every-pad off nothing files it"
    );
    keeps_every_pad().advanced_spies(&mut g, 0, &conquest_on(1));
    assert_eq!(g.spies[&spy].city, Some(capital));
    assert_eq!(mission(&g, spy).as_deref(), Some("disrupt_rocketry"));
}

#[test]
fn pad_search_and_outside_posts_prioritize_capital_and_high_pop_core_cities() {
    // Seat 1 has three cities: capital (unsearched), a nearby low-pop frontier
    // city `second`, and a farther high-pop industrial core city `third`.
    let (mut g, capital, second, rival) = board();
    let third = third_city(&mut g, capital);
    g.cities.get_mut(&capital).unwrap().pop = 14;
    g.cities.get_mut(&second).unwrap().pop = 3;
    g.cities.get_mut(&third).unwrap().pop = 11;
    land(&mut g, 1, 1);

    // 1. A Spy searching from `second` (which has no pad) must go straight to
    // the unsearched capital ahead of any other city, and once the capital is
    // searched it must pick high-pop `third` over closer low-pop towns.
    let spy = idle_spy(&mut g, second);
    let ai = searches();
    let legal = g.legal_spy_actions(0, spy);
    let racers = BTreeSet::from([1]);
    assert_eq!(
        AdvancedAi::racer_spy_post(
            &g,
            spy,
            Some(second),
            Some(1),
            &racers,
            &legal,
            ai.racer_spy_search(),
            &racers
        ),
        Some(capital),
        "searching Spy checks the unsearched capital first"
    );

    // 2. When the capital is already held by another Spy of ours, a Spy
    // posting from outside picks the highest-population core city (`third`,
    // pop 11) over the closer 3-pop frontier city (`second`).
    let _cap_spy = idle_spy(&mut g, capital);
    let outside = idle_spy(&mut g, rival);
    let outside_legal = g.legal_spy_actions(0, outside);
    assert_eq!(
        AdvancedAi::racer_spy_post(
            &g,
            outside,
            Some(rival),
            Some(1),
            &racers,
            &outside_legal,
            ai.racer_spy_search(),
            &racers
        ),
        Some(third),
        "second Spy prefers high-pop core city over closer 3-pop frontier town"
    );
}

#[test]
fn a_waiting_spy_can_steal_a_work_before_the_hosts_culture_finish() {
    let (mut g, capital, _, _) = board();
    let spy = idle_spy(&mut g, capital);
    let pos = g.cities[&capital].pos;
    // The mirror filed a neighboring Theater Square under this city. The
    // mission's odds and duration go with the district in the host menu.
    let neighbors = g.nbrs(pos);
    let (guessed, quoted) = (neighbors[0], neighbors[1]);
    for target in [guessed, quoted] {
        let tile = g.map.tiles.get_mut(&target).unwrap();
        tile.district = Some(crate::name!("theater_square"));
        tile.owner_city = Some(capital);
        tile.pillaged = false;
        Arc::make_mut(&mut g.host_observed).insert(target);
    }
    g.cities
        .get_mut(&capital)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), guessed);
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    let rival = stats.entry(1).or_default();
    rival.foreign_tourists = Some(78);
    rival.culture_tourists_required = Some(128);
    rival.culture_turns_to_victory = Some(11.0);
    stats.entry(0).or_default().domestic_tourists = Some(127);
    let menu = [
        ("listening_post", 50, 1.0),
        ("great_work_heist", 4, 0.496094),
    ];
    let targets = menu.map(|(op, turns, odds)| {
        let quote = crate::game::HostSpyTarget {
            pos: if op == "great_work_heist" {
                quoted
            } else {
                pos
            },
            turns: Some(turns),
            success: Some(odds),
            observed_turn: Some(g.turn),
            ..Default::default()
        };
        (op.to_string(), quote)
    });
    Arc::make_mut(&mut g.host_unit_facts).insert(
        spy,
        HostUnitFacts {
            spy_missions: Some(targets.iter().map(|(kind, _)| kind.clone()).collect()),
            spy_targets: Some(targets.into_iter().collect()),
            ..Default::default()
        },
    );
    let heist_target = |game: &Game| {
        game.legal_spy_actions(0, spy)
            .into_iter()
            .find_map(|action| match action {
                Action::SpyMission {
                    mission, target, ..
                } if mission == "great_work_heist" => Some(target),
                _ => None,
            })
    };
    assert_eq!(heist_target(&g), Some(quoted));
    let selected = |mut g: Game| {
        let mut ai = keeps();
        ai.enable_culture_reads_the_engine_clock();
        ai.advanced_spies(&mut g, 0, &conquest_on(2));
        mission(&g, spy)
    };
    assert_eq!(selected(g.clone()).as_deref(), Some("great_work_heist"));
    for clock in [None, Some(-1.0), Some(4.0), Some(65.0)] {
        let mut other = g.clone();
        Arc::make_mut(&mut other.observed_public_empire_stats)
            .get_mut(&1)
            .unwrap()
            .culture_turns_to_victory = clock;
        assert_eq!(selected(other).as_deref(), Some("listening_post"));
    }
    for (op, odds, turns) in [
        ("listening_post", Some(1.0), Some(4)),
        ("great_work_heist", None, Some(4)),
        ("great_work_heist", Some(0.25), Some(4)),
        ("great_work_heist", Some(0.75), None),
        ("great_work_heist", Some(0.75), Some(0)),
    ] {
        let mut other = g.clone();
        let quote = Arc::make_mut(&mut other.host_unit_facts)
            .get_mut(&spy)
            .unwrap()
            .spy_targets
            .as_mut()
            .unwrap()
            .get_mut(op)
            .unwrap();
        quote.success = odds;
        quote.turns = turns;
        assert_eq!(selected(other).as_deref(), Some("listening_post"));
    }
    let mut legal = g.legal_spy_actions(0, spy);
    let launch = Action::SpyMission {
        spy,
        mission: "disrupt_rocketry".into(),
        target: pos,
    };
    legal.push(launch.clone());
    let mut ai = keeps();
    ai.enable_culture_reads_the_engine_clock();
    assert_eq!(
        ai.racer_spy_operation(&g, spy, &BTreeSet::from([1]), &legal),
        Some(&launch)
    );
    let mut disabled = g.clone();
    disabled.victory_conditions.culture = false;
    assert_eq!(selected(disabled).as_deref(), Some("listening_post"));
    let mut fog = g.clone();
    Arc::make_mut(&mut fog.host_observed).remove(&quoted);
    assert_eq!(heist_target(&fog), Some(guessed));
    assert_eq!(selected(fog).as_deref(), Some("listening_post"));
    let mut stale = g.clone();
    stale.turn += 1;
    assert_eq!(heist_target(&stale), Some(guessed));
    assert_eq!(selected(stale).as_deref(), Some("listening_post"));
}
