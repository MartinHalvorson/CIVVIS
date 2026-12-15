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
        rush: false,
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

#[cfg(any())]
fn seen_pad_starts_the_denial_is_opt_in() {
    opt_in_off_in_both_controllers("seen-pad-starts-the-denial", |ai| {
        ai.seen_pad_starts_the_denial
    });
}

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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
        AdvancedAi::seen_pad_post(
            &g,
            0,
            agent,
            Some(home),
            &racers,
            &BTreeSet::new(),
            &legal,
            0,
            &[],
        ),
        Some((rival, 2))
    );
}

#[cfg(any())]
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

#[cfg(any())]
fn a_held_pad_and_a_culture_racers_city_keep_their_spies() {
    let ai = seat(true);
    let (mut g, _, second, rival) = board();
    give_pad(&mut g, second);
    let first = spy(&mut g, second, true);
    let other = spy(&mut g, rival, true);
    let racers = ai.seen_pad_racers(&g, 0);
    let none = BTreeSet::new();
    let legal = g.legal_spy_actions(0, first);
    assert_eq!(
        AdvancedAi::seen_pad_post(&g, 0, first, Some(second), &racers, &none, &legal, 0, &[]),
        None,
        "a Spy at the pad stays to disrupt it"
    );
    let legal = g.legal_spy_actions(0, other);
    assert_eq!(
        AdvancedAi::seen_pad_post(&g, 0, other, Some(rival), &racers, &none, &legal, 0, &[]),
        None,
        "the pad is held: no second Spy"
    );
    g.spies.remove(&first);
    assert_eq!(
        AdvancedAi::seen_pad_post(&g, 0, other, Some(rival), &racers, &none, &legal, 0, &[]),
        Some((second, 1))
    );
    assert_eq!(
        AdvancedAi::seen_pad_post(
            &g,
            0,
            other,
            Some(rival),
            &racers,
            &BTreeSet::from([2]),
            &legal,
            0,
            &[],
        ),
        None,
        "a culture racer's city keeps its Spy for the heist"
    );
}

#[cfg(any())]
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
    let none = BTreeSet::new();
    let pick = |g: &Game, legal: &[Action], cover: &[usize], min_stages| {
        AdvancedAi::seen_pad_post(
            g,
            0,
            agent,
            Some(home),
            &racers,
            &none,
            legal,
            min_stages,
            cover,
        )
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
fn the_only_spy_searching_the_leader_is_not_pulled_to_the_slower_pad() {
    let (mut g, agent, lead_city, _) = launch_leader_search_board();
    g.spies.get_mut(&agent).unwrap().city = Some(lead_city);
    launch_leader_search_seat().advanced_spies(&mut g, 0, &religion_plan());
    let city = g.spies[&agent].city.expect("the Spy keeps searching");
    assert_eq!(g.cities[&city].owner, 1);
    assert_eq!(g.players[0].counters.get("racer_spy_searches"), Some(&1));
}

#[cfg(any())]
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

#[cfg(any())]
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
        AdvancedAi::seen_pad_post(
            g,
            0,
            agent,
            Some(home),
            &racers,
            &BTreeSet::new(),
            legal,
            0,
            cover,
        )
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

fn foundation_spy_fixture(
    parented: bool,
    sources_success: f64,
) -> (Game, u32, u32, StrategicPlan, AdvancedAi) {
    let (mut g, _, city, _) = board();
    if parented {
        Arc::make_mut(&mut g.host_visible_spaceport_foundations).insert(city);
    }
    let agent = spy(&mut g, city, false);
    g.spies.get_mut(&agent).unwrap().level = 2;
    g.spies.get_mut(&agent).unwrap().promotions = ["linguist", "quartermaster"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let centre = g.cities[&city].pos;
    let campus = g.nbrs(centre)[0];
    let facts = HostUnitFacts {
        spy_missions: Some(
            ["steal_tech_boost", "gain_sources"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        ),
        spy_targets: Some(
            [
                ("gain_sources", centre, sources_success),
                ("steal_tech_boost", campus, 0.90),
            ]
            .into_iter()
            .map(|(name, pos, success)| {
                (
                    name.to_owned(),
                    crate::game::HostSpyTarget {
                        observed_turn: None,
                        turns: None,
                        pos,
                        success: Some(success),
                        fail: Some(0.0),
                    },
                )
            })
            .collect(),
        ),
        ..Default::default()
    };
    Arc::make_mut(&mut g.host_unit_facts).insert(agent, facts);
    let mut plan = religion_plan();
    plan.strategy = GrandStrategy::Science;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_seen_pad_starts_the_denial();
    ai.enable_spies_steal_the_lead();
    ai.enable_racer_keeps_the_spies();
    ai.enable_space_denial_spies_from_rocketry();
    (g, city, agent, plan, ai)
}

#[cfg(any())]
fn a_posted_science_spy_prepares_in_the_visible_prelaunch_window() {
    let (mut g, city, agent, plan, mut ai) = foundation_spy_fixture(true, 1.0);
    assert!(!g.cities[&city]
        .districts
        .contains_key(crate::name!("spaceport")));
    ai.advanced_spies(&mut g, 0, &plan);
    assert_eq!(g.spies[&agent].city, Some(city));
    assert_eq!(mission(&g, agent).as_deref(), Some("gain_sources"));
    assert_eq!(
        g.players[0].counters.get("seen_foundation_preparation"),
        Some(&1)
    );
}

#[cfg(any())]
fn no_visible_parent_or_no_sure_quote_preserves_the_steal() {
    for (parent, sure) in [(false, 1.0), (true, 0.95)] {
        let (mut g, _, agent, plan, mut ai) = foundation_spy_fixture(parent, sure);
        ai.advanced_spies(&mut g, 0, &plan);
        assert_eq!(mission(&g, agent).as_deref(), Some("steal_tech_boost"));
        assert!(!g.players[0]
            .counters
            .contains_key("seen_foundation_preparation"));
    }
}

#[cfg(any())]
fn an_active_rocket_target_or_busy_spy_takes_no_foundation_preparation() {
    let (mut g, city, agent, _, ai) = foundation_spy_fixture(true, 1.0);
    let centre = g.cities[&city].pos;
    let gain = Action::SpyMission {
        spy: agent,
        mission: "gain_sources".to_owned(),
        target: centre,
    };
    let disrupt = Action::SpyMission {
        spy: agent,
        mission: "disrupt_rocketry".to_owned(),
        target: centre,
    };
    assert!(ai
        .visible_pad_foundation_preparation(&g, 0, agent, &[gain.clone(), disrupt])
        .is_none());
    g.spies.get_mut(&agent).unwrap().ready_turn = g.turn + 1;
    assert!(ai
        .visible_pad_foundation_preparation(&g, 0, agent, &[gain])
        .is_none());
}

#[cfg(any())]
fn no_foundation_preparation_after_satellite_or_when_we_lead() {
    let (mut g, city, agent, _, ai) = foundation_spy_fixture(true, 1.0);
    let gain = Action::SpyMission {
        spy: agent,
        mission: "gain_sources".to_owned(),
        target: g.cities[&city].pos,
    };
    land(&mut g, 1, 1);
    assert!(ai
        .visible_pad_foundation_preparation(&g, 0, agent, std::slice::from_ref(&gain))
        .is_none());
    g.players[1].science_projects.clear();
    set_science(&mut g, 0, 400.0);
    assert!(ai
        .visible_pad_foundation_preparation(&g, 0, agent, &[gain])
        .is_none());
}
