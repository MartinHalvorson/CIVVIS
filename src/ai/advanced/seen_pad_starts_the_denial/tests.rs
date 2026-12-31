use std::collections::BTreeSet;
use std::sync::Arc;

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::{GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::HostUnitFacts;
use crate::Pos;

/// Three majors at peace and mutually known, seat 0 ours. Seat 1, the space
/// racer, holds Rocketry and a second city; seat 2 is another rival. Every
/// city centre is explored.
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
    g.turn = 140;
    g.at_war.clear();
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    for cid in g.cities.keys().copied().collect::<Vec<_>>() {
        let centre = g.cities[&cid].pos;
        g.players[0].explored.insert(centre);
    }
    g.players[1].techs.insert(crate::name!("rocketry"));
    let rival = g.player_city_ids(2)[0];
    // The racer out-researches us, so we do not lead its race.
    set_science(&mut g, 0, 120.0);
    set_science(&mut g, 1, 340.0);
    set_science(&mut g, 2, 150.0);
    (g, capital, second, rival)
}

/// The host's Science a turn for `seat`.
fn set_science(g: &mut Game, seat: usize, science: f64) {
    let derived = AdvancedAi::seat_science_per_turn(g, seat)
        - g.observed_yield_adjustments
            .get(&seat)
            .map_or(0.0, |adjustment| adjustment.science);
    Arc::make_mut(&mut g.observed_yield_adjustments)
        .entry(seat)
        .or_default()
        .science = science - derived;
}

/// A completed Spaceport on a free owned land tile of `cid`, seen by seat 0.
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

/// A level-0 Spy of seat 0 standing in `city`, free to act (a levelled Spy
/// owes a promotion first). With `sourced` its sources there are already
/// gained; without, the board offers it the Gain Sources training.
fn spy(g: &mut Game, city: u32, sourced: bool) -> u32 {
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
            sources_city: sourced.then_some(city),
            sources_until: if sourced { g.turn + 20 } else { 0 },
            captured_by: None,
        },
    );
    id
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

/// A Religion seat: the gene reads the same in every lane.
fn religion_plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
    }
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    if gene {
        ai.enable_seen_pad_starts_the_denial();
    }
    ai
}

fn mission(g: &Game, spy: u32) -> Option<String> {
    g.spies[&spy]
        .mission
        .as_ref()
        .map(|mission| mission.kind.clone())
}

fn racers(ai: &AdvancedAi, g: &Game) -> Vec<usize> {
    ai.seen_pad_racers(g, 0)
        .into_iter()
        .map(|entry| entry.racer)
        .collect()
}

#[test]
fn seen_pad_starts_the_denial_is_opt_in() {
    opt_in_off_in_both_controllers("seen-pad-starts-the-denial", |ai| {
        ai.seen_pad_starts_the_denial
    });
}

#[test]
fn a_spy_goes_to_the_racers_seen_pad_before_its_first_launch() {
    // Germany 095636Z: a Spy ran Listening Posts in Ulm, no pad, while
    // Dortmund's pad stood; here the Spy stands in another rival's city.
    let run = |gene: bool| {
        let (mut g, _, second, rival) = board();
        give_pad(&mut g, second);
        let agent = spy(&mut g, rival, true);
        let mut ai = seat(gene);
        ai.advanced_spies(&mut g, 0, &religion_plan());
        (g.spies[&agent].city, second, g.players[0].counters.clone())
    };
    let (city, second, _) = run(false);
    assert_ne!(city, Some(second), "gene off: no post to the pad");
    let (city, second, counters) = run(true);
    assert_eq!(city, Some(second), "the Spy goes to the seen pad");
    assert_eq!(counters.get("seen_pad_posts"), Some(&1));
}

#[test]
fn a_green_spy_at_the_seen_pad_disrupts_before_it_trains() {
    let run = |gene: bool| {
        let (mut g, _, second, _) = board();
        give_pad(&mut g, second);
        let agent = spy(&mut g, second, false);
        let mut ai = seat(gene);
        ai.advanced_spies(&mut g, 0, &religion_plan());
        mission(&g, agent)
    };
    assert_ne!(
        run(false).as_deref(),
        Some("disrupt_rocketry"),
        "gene off: a green Spy trains before the first launch"
    );
    assert_eq!(run(true).as_deref(), Some("disrupt_rocketry"));
}

#[test]
fn nothing_when_the_science_victory_is_off() {
    let (mut g, _, second, rival) = board();
    give_pad(&mut g, second);
    g.victory_conditions.science = false;
    let agent = spy(&mut g, rival, true);
    let mut ai = seat(true);
    assert!(ai.seen_pad_racers(&g, 0).is_empty());
    ai.advanced_spies(&mut g, 0, &religion_plan());
    assert_ne!(g.spies[&agent].city, Some(second));
}

#[test]
fn nothing_against_a_racer_we_lead() {
    let ai = seat(true);
    let (mut g, _, second, _) = board();
    give_pad(&mut g, second);
    assert_eq!(racers(&ai, &g), [1], "they out-research us: answered");
    // We have landed a project and they have not.
    let (mut ahead, _, second, _) = board();
    give_pad(&mut ahead, second);
    land(&mut ahead, 0, 1);
    assert!(racers(&ai, &ahead).is_empty(), "a project ahead: we lead");
    // Level on projects, and our Science a turn is at least theirs.
    let (mut level, _, second, _) = board();
    give_pad(&mut level, second);
    set_science(&mut level, 0, 340.0);
    assert!(
        racers(&ai, &level).is_empty(),
        "level, as much Science: we lead"
    );
    // A project behind them, whatever our Science.
    let (mut behind, _, second, _) = board();
    give_pad(&mut behind, second);
    land(&mut behind, 1, 1);
    set_science(&mut behind, 0, 900.0);
    assert_eq!(racers(&ai, &behind), [1]);
}

#[test]
fn a_racer_with_no_seen_pad_takes_no_spy() {
    let ai = seat(true);
    let (mut g, _, second, _) = board();
    land(&mut g, 1, 2);
    assert!(racers(&ai, &g).is_empty(), "no pad seen");
    let pad = give_pad(&mut g, second);
    assert_eq!(racers(&ai, &g), [1]);
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert!(racers(&ai, &g).is_empty(), "a pillaged pad is not standing");
    g.map.tiles.get_mut(&pad).unwrap().pillaged = false;
    g.players[0].explored.remove(&pad);
    assert!(racers(&ai, &g).is_empty(), "a pad we have not seen");
}

#[test]
fn a_launched_racer_yields_its_pads_to_the_next() {
    // Kongo 065313Z: five of our Disrupt Rocketry runs landed on Kongo's pads
    // after its Exoplanet Expedition had launched.
    let ai = seat(true);
    let (mut g, _, second, rival) = board();
    give_pad(&mut g, second);
    give_pad(&mut g, rival);
    g.players[2].techs.insert(crate::name!("rocketry"));
    land(&mut g, 1, 4);
    land(&mut g, 2, 3);
    assert_eq!(racers(&ai, &g), [2], "the launched racer is passed over");
}

/// Under BBG, both rivals with a pad: seat 1's ship is under way, seat 2 has landed three
/// projects and out-researches it.
fn bbg_flight() -> (Game, u32, u32) {
    let (mut g, _, second, rival) = board();
    g.base_ruleset = crate::setup::BaseRuleset::Bbg;
    give_pad(&mut g, second);
    give_pad(&mut g, rival);
    g.players[2].techs.insert(crate::name!("rocketry"));
    set_science(&mut g, 2, 900.0);
    land(&mut g, 1, 4);
    land(&mut g, 2, 3);
    set_flight(&mut g, 1, 10.0, 4.0);
    (g, second, rival)
}

/// The victory screen's reading of `seat`'s ship, of 50 light-years.
fn set_flight(g: &mut Game, seat: usize, flown: f64, speed: f64) {
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(seat)
        .or_default();
    stats.science_victory_points = Some(flown);
    stats.science_victory_points_per_turn = Some(speed);
    stats.science_victory_points_needed = Some(50.0);
}

#[test]
fn under_bbg_the_ship_under_way_comes_before_every_other_racer() {
    // Macedon, 20261231T135110Z: launched on turn 167, won on 173.
    let ai = seat(true);
    let (mut g, second, _) = bbg_flight();
    assert_eq!(racers(&ai, &g), [1, 2]);

    // Our own ship arrives first: seat 1 is nothing to stop.
    land(&mut g, 0, 4);
    set_flight(&mut g, 0, 30.0, 5.0);
    assert!(!racers(&ai, &g).contains(&1));
    // A ship of ours that stands still wins nothing.
    set_flight(&mut g, 0, 30.0, 0.0);
    assert_eq!(racers(&ai, &g)[0], 1);

    // The ship moves, so the pad our board shows pillaged works again.
    let pad = *g.cities[&second]
        .districts
        .get(crate::name!("spaceport"))
        .expect("seat 1's pad");
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert_eq!(racers(&ai, &g)[0], 1);
}

#[test]
fn a_spy_leaves_the_next_racers_pad_to_stop_the_ship() {
    let ai = seat(true);
    let (mut g, second, rival) = bbg_flight();
    let post = |g: &Game, agent: u32, from: u32| {
        let racers = ai.seen_pad_racers(g, 0);
        let legal = g.legal_spy_actions(0, agent);
        AdvancedAi::seen_pad_post(g, 0, agent, Some(from), &racers, &legal, 0, &[])
    };
    let agent = spy(&mut g, rival, true);
    assert_eq!(post(&g, agent, rival), Some((second, 1)));
    // A second Spy stays: one is at the ship's only pad.
    g.spies.get_mut(&agent).unwrap().city = Some(second);
    let next = spy(&mut g, rival, true);
    assert_eq!(post(&g, next, rival), None);
    assert_eq!(post(&g, agent, second), None);

    let mut ai = seat(true);
    ai.advanced_spies(&mut g, 0, &religion_plan());
    assert_eq!(mission(&g, agent).as_deref(), Some("disrupt_rocketry"));
}

#[test]
fn a_listening_post_of_fifty_turns_is_off_the_menu() {
    let (mut g, capital, _, _) = board();
    let agent = spy(&mut g, capital, true);
    let listens = |g: &Game| {
        let mut legal = g.legal_spy_actions(0, agent);
        AdvancedAi::skip_long_listening_posts(g, agent, &mut legal);
        legal.iter().any(|action| {
            matches!(action, Action::SpyMission { mission, .. } if mission == "listening_post")
        })
    };
    assert!(listens(&g), "eight standard turns");
    let offer = crate::game::HostSpyTarget {
        pos: g.cities[&capital].pos,
        observed_turn: Some(g.turn),
        turns: Some(50),
        ..Default::default()
    };
    Arc::make_mut(&mut g.host_unit_facts).insert(
        agent,
        HostUnitFacts {
            spy_missions: Some(["listening_post".to_string()].into()),
            spy_targets: Some([("listening_post".to_string(), offer)].into()),
            ..Default::default()
        },
    );
    assert!(!listens(&g));
}

#[test]
fn the_racer_ahead_comes_first_and_one_two_behind_not_at_all() {
    let ai = seat(true);
    let (mut g, _, second, rival) = board();
    give_pad(&mut g, second);
    give_pad(&mut g, rival);
    g.players[2].techs.insert(crate::name!("rocketry"));
    land(&mut g, 2, 1);
    // 340 Science a turn is short of 1.25 times 300: no edge.
    set_science(&mut g, 2, 300.0);
    assert_eq!(racers(&ai, &g), [2, 1], "projects first");
    land(&mut g, 2, 2);
    assert_eq!(racers(&ai, &g), [2], "two projects behind: not answered");
    // An idle Spy at home goes to the racer ahead.
    let home = g.player_city_ids(0)[0];
    let agent = spy(&mut g, home, true);
    let racers = ai.seen_pad_racers(&g, 0);
    let legal = g.legal_spy_actions(0, agent);
    assert_eq!(
        AdvancedAi::seen_pad_post(&g, 0, agent, Some(home), &racers, &legal, 0, &[],),
        Some((rival, 2))
    );
}

#[test]
fn a_listening_post_gives_way_to_a_free_seen_pad() {
    let run = |gene: bool| {
        let (mut g, _, second, rival) = board();
        give_pad(&mut g, second);
        let agent = spy(&mut g, rival, true);
        Arc::make_mut(&mut g.host_unit_facts).insert(
            agent,
            HostUnitFacts {
                spy_operation: Some("listening_post".to_string()),
                ..Default::default()
            },
        );
        let mut ai = seat(gene);
        ai.enable_spy_mission_patience();
        ai.spy_orders_until.insert(agent, g.turn + 5);
        ai.advanced_spies(&mut g, 0, &religion_plan());
        (g.spies[&agent].city, rival, second)
    };
    let (city, rival, _) = run(false);
    assert_eq!(city, Some(rival), "gene off: the Listening Post holds it");
    let (city, _, second) = run(true);
    assert_eq!(city, Some(second), "the seen pad takes it");
}

#[test]
fn a_held_pad_keeps_its_spy() {
    let ai = seat(true);
    let (mut g, _, second, rival) = board();
    give_pad(&mut g, second);
    let first = spy(&mut g, second, true);
    let other = spy(&mut g, rival, true);
    let racers = ai.seen_pad_racers(&g, 0);
    let legal = g.legal_spy_actions(0, first);
    assert_eq!(
        AdvancedAi::seen_pad_post(&g, 0, first, Some(second), &racers, &legal, 0, &[]),
        None,
        "a Spy at the pad stays to disrupt it"
    );
    let legal = g.legal_spy_actions(0, other);
    assert_eq!(
        AdvancedAi::seen_pad_post(&g, 0, other, Some(rival), &racers, &legal, 0, &[]),
        None,
        "the pad is held: no second Spy"
    );
    g.spies.remove(&first);
    assert_eq!(
        AdvancedAi::seen_pad_post(&g, 0, other, Some(rival), &racers, &legal, 0, &[]),
        Some((second, 1))
    );
}

#[test]
fn native_seen_pad_posts_fill_an_uncovered_equal_racer_before_a_second_post() {
    let (mut g, primary_home, primary_pad, other_pad) = board();
    give_pad(&mut g, primary_pad);
    give_pad(&mut g, other_pad);
    land(&mut g, 1, 3);
    land(&mut g, 2, 3);
    let home = g.player_city_ids(0)[0];
    g.host_observed = Arc::new([g.cities[&home].pos].into());
    let agent = spy(&mut g, home, true);
    let ai = seat(true);
    let racers = ai.seen_pad_racers(&g, 0);
    assert_eq!(racers.iter().map(|r| r.racer).collect::<Vec<_>>(), [1, 2]);
    let both = [
        Action::AssignSpy {
            spy: agent,
            city: primary_pad,
        },
        Action::AssignSpy {
            spy: agent,
            city: other_pad,
        },
    ];
    let pick = |g: &Game, legal: &[Action], cover: &[usize], min_stages| {
        AdvancedAi::seen_pad_post(g, 0, agent, Some(home), &racers, legal, min_stages, cover)
    };
    let preferred = Some((primary_pad, 1));
    assert_eq!(pick(&g, &both, &[1, 2], 0), preferred);
    Arc::make_mut(&mut g.host_inbound_spy_posts).insert(primary_home);
    assert_eq!(pick(&g, &both, &[1, 2], 0), Some((other_pad, 2)));
    assert_eq!(pick(&g, &both, &[], 0), preferred, "gene off");
    assert_eq!(
        pick(&g, &both[..1], &[1, 2], 0),
        preferred,
        "no legal second post"
    );
    g.players[2].science_projects.remove("launch_mars_colony");
    assert_eq!(
        pick(&g, &both, &[1, 2], 0),
        preferred,
        "different launch stage"
    );
    land(&mut g, 2, 3);
    Arc::make_mut(&mut g.host_inbound_spy_posts).insert(other_pad);
    assert_eq!(
        pick(&g, &both, &[1, 2], 0),
        preferred,
        "both already covered"
    );
    Arc::make_mut(&mut g.host_inbound_spy_posts).remove(&other_pad);
    g.host_observed = Arc::new(BTreeSet::new());
    assert_eq!(
        pick(&g, &both, &[1, 2], 0),
        preferred,
        "model behavior unchanged"
    );
}

#[test]
fn a_racer_a_project_behind_with_the_science_edge_comes_first() {
    // Russia 122122Z at t150: its Satellite landed, a project behind Vietnam,
    // at 377 Science a turn against Vietnam's 276. Russia won.
    let ai = seat(true);
    let (mut g, _, second, rival) = board();
    give_pad(&mut g, second);
    give_pad(&mut g, rival);
    g.players[2].techs.insert(crate::name!("rocketry"));
    land(&mut g, 2, 1);
    set_science(&mut g, 2, 270.0);
    assert_eq!(racers(&ai, &g), [1, 2], "340 is 1.25 times 270");
    // Level on projects, Science decides.
    land(&mut g, 1, 1);
    assert_eq!(racers(&ai, &g), [1, 2]);
}

fn launch_leader_search_board() -> (Game, u32, u32, u32) {
    let (mut g, _, lead_city, slower_pad) = board();
    give_pad(&mut g, slower_pad);
    land(&mut g, 1, 3);
    land(&mut g, 2, 2);
    // The slower rival can show us a pad, but the only legal path to the
    // leader's unseen pad starts by searching its observed cities.
    let home = g.player_city_ids(0)[0];
    let agent = spy(&mut g, home, true);
    (g, agent, lead_city, slower_pad)
}

fn launch_leader_search_seat() -> AdvancedAi {
    let mut ai = seat(true);
    ai.enable_racer_keeps_the_spies();
    ai.enable_denial_spies_cover_every_racer();
    ai.enable_racer_spies_search_for_the_pad();
    ai.enable_science_denial_every_pad();
    ai
}

#[test]
fn the_first_spy_searches_the_uncovered_leader_before_a_slower_seen_pad() {
    let (g, agent, _, slower_pad) = launch_leader_search_board();
    let mut control = g.clone();
    let mut old_priority = launch_leader_search_seat();
    old_priority.disable_racer_spies_search_for_the_pad();
    old_priority.advanced_spies(&mut control, 0, &religion_plan());
    assert_eq!(control.spies[&agent].city, Some(slower_pad));

    let mut g = g;
    launch_leader_search_seat().advanced_spies(&mut g, 0, &religion_plan());
    let city = g.spies[&agent].city.expect("the Spy was posted");
    assert_eq!(g.cities[&city].owner, 1);
    assert_eq!(g.players[0].counters.get("racer_cover_posts"), Some(&1));
}

#[test]
fn the_only_spy_searching_the_leader_is_not_pulled_to_the_slower_pad() {
    let (mut g, agent, lead_city, _) = launch_leader_search_board();
    g.spies.get_mut(&agent).unwrap().city = Some(lead_city);
    launch_leader_search_seat().advanced_spies(&mut g, 0, &religion_plan());
    let city = g.spies[&agent].city.expect("the Spy keeps searching");
    assert_eq!(g.cities[&city].owner, 1);
    assert_eq!(g.players[0].counters.get("racer_spy_searches"), Some(&1));
}

#[test]
fn visible_slower_pad_still_takes_a_spare_spy_or_one_without_a_legal_search() {
    let (g, agent, lead_city, slower_pad) = launch_leader_search_board();
    let mut covered = g.clone();
    spy(&mut covered, lead_city, true);
    launch_leader_search_seat().advanced_spies(&mut covered, 0, &religion_plan());
    assert_eq!(covered.spies[&agent].city, Some(slower_pad));

    let mut unlocated = g.clone();
    for cid in unlocated.player_city_ids(1) {
        unlocated.players[0]
            .explored
            .remove(&unlocated.cities[&cid].pos);
    }
    launch_leader_search_seat().advanced_spies(&mut unlocated, 0, &religion_plan());
    assert_eq!(unlocated.spies[&agent].city, Some(slower_pad));

    let mut launched = g;
    land(&mut launched, 1, 4);
    launch_leader_search_seat().advanced_spies(&mut launched, 0, &religion_plan());
    assert_eq!(launched.spies[&agent].city, Some(slower_pad));
}

#[test]
fn uncovered_native_mars_leader_gets_the_ready_spy_before_a_covered_moon_racer() {
    let (mut g, moon_home, moon_pad, mars_pad) = board();
    give_pad(&mut g, moon_pad);
    give_pad(&mut g, mars_pad);
    land(&mut g, 1, 2);
    land(&mut g, 2, 3);
    let home = g.player_city_ids(0)[0];
    g.host_observed = Arc::new([g.cities[&home].pos].into());
    let agent = spy(&mut g, home, true);
    let racers = [
        SeenPadRacer {
            racer: 1,
            pads: BTreeSet::from([moon_pad]),
        },
        SeenPadRacer {
            racer: 2,
            pads: BTreeSet::from([mars_pad]),
        },
    ];
    let legal = [
        Action::AssignSpy {
            spy: agent,
            city: moon_pad,
        },
        Action::AssignSpy {
            spy: agent,
            city: mars_pad,
        },
    ];
    let pick = |g: &Game, legal: &[Action], cover: &[usize]| {
        AdvancedAi::seen_pad_post(g, 0, agent, Some(home), &racers, legal, 0, cover)
    };
    let stock = Some((moon_pad, 1));
    assert_eq!(
        pick(&g, &legal, &[2, 1]),
        stock,
        "first Moon operative still matters"
    );
    Arc::make_mut(&mut g.host_inbound_spy_posts).insert(moon_home);
    assert_eq!(pick(&g, &legal, &[2, 1]), Some((mars_pad, 2)));
    assert_eq!(pick(&g, &legal, &[]), stock, "coverage off");
    assert_eq!(pick(&g, &legal[..1], &[2, 1]), stock, "no legal Mars pad");
    Arc::make_mut(&mut g.host_inbound_spy_posts).insert(mars_pad);
    assert_eq!(pick(&g, &legal, &[2, 1]), stock, "leader covered");
    Arc::make_mut(&mut g.host_inbound_spy_posts).remove(&mars_pad);
    land(&mut g, 2, 4);
    assert_eq!(
        pick(&g, &legal, &[2, 1]),
        stock,
        "too late to stop the launch"
    );
}

#[test]
fn public_spaceport_and_tech_count_activate_denial_spies_under_observed_view() {
    // On a large No-Barbarians board under fair-play observed-player-v1
    // (rival.techs redacted/empty), a visible explored Spaceport and public
    // World Rankings tech count activate science_threats, denial_spy_racers,
    // and seen_pad_racers even without opt-in flags or higher rival Science/t.
    let mut g = Game::new_full(8, 96, 60, 420_007, 250, 0, false);
    g.barb_pid = None;
    g.turn = 140;
    for seat_id in 0..8 {
        if g.player_city_ids(seat_id).is_empty() {
            let x = 6 + (seat_id as i32) * 10;
            g.found_city_for(seat_id, (x, 12), None);
        }
    }
    for seat_id in 1..8 {
        g.players[0].met.insert(seat_id);
        g.players[seat_id].met.insert(0);
    }
    let rival_city = g.player_city_ids(1)[0];
    give_pad(&mut g, rival_city);
    // Simulate fair-play observed view: rival.techs is empty, public stats hold
    // their World Rankings tech count (45 vs our 30).
    g.players[1].techs.clear();
    g.players[0]
        .techs
        .extend(g.rules.techs.keys().take(30).copied());
    Arc::make_mut(&mut g.observed_public_empire_stats).insert(
        1,
        crate::game::ObservedPublicEmpireStats {
            techs: Some(45),
            ..Default::default()
        },
    );
    // Give player 0 higher Science/t than player 1, but NO Spaceport yet.
    set_science(&mut g, 0, 500.0);
    set_science(&mut g, 1, 300.0);
    g.board_written();

    let mut ai = AdvancedAi {
        victory_planning: true,
        ..Default::default()
    };
    ai.enable_science_threat_denial();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    // 1. science_threats reads public World Rankings tech count (15 tech lead).
    let threats = ai.science_threats(&g, 0);
    assert!(
        threats.iter().any(|t| t.rival == 1 && t.tech_lead == 15),
        "expected public tech_lead=15 in science_threats, got {threats:?}"
    );

    // 2. denial_spy_racers admits rival 1 from its visible explored Spaceport
    //    even though rival.techs is empty under observed-player-v1.
    assert!(
        ai.denial_spy_racers(&g, 0).contains(&1),
        "visible Spaceport must activate denial_spy_racers on large No-Barbarians board"
    );
    assert!(
        !frozen.denial_spy_racers(&g, 0).contains(&1),
        "frozen rival keeps legacy opt-in gating"
    );

    // 3. seen_pad_racers answers rival 1 even though player 0 has higher
    //    Science/t, because rival 1 already stands a Spaceport while player 0
    //    has none and leads in public techs.
    assert_eq!(
        racers(&ai, &g),
        [1],
        "planning seat without a Spaceport must still disrupt a rival's visible Spaceport"
    );
    assert!(
        racers(&frozen, &g).is_empty(),
        "frozen rival stays inert when seen_pad_starts_the_denial is off"
    );
}
