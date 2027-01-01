use super::*;
use crate::game::GameOptions;
use crate::rules::space_race::SPACE_RACE;
use crate::setup::BaseRuleset;
use crate::{rules::Yields, Pos};
use std::sync::Arc;

fn board() -> (Game, u32, u32) {
    let (mut g, first, second) = board_of(BaseRuleset::Civ6);
    let launched = &mut g.players[0].science_projects;
    launched.extend(SPACE_RACE.into_iter().map(str::to_owned));
    (g, first, second)
}

/// Two cities of ours with a Spaceport each, and nothing launched yet.
fn board_of(base_ruleset: BaseRuleset) -> (Game, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset,
        ..GameOptions::new(2, 24, 16, 71, 0, 0)
    });
    g.victory_conditions = crate::game::VictoryConditions::parse("science").unwrap();
    let mut cities = Vec::new();
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.current = pid;
        g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
        cities.push(g.player_city_ids(pid)[0]);
    }
    g.current = 0;
    g.cities.get_mut(&cities[1]).unwrap().owner = 0;
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    // Two Lagrange stations at 30 Aluminum each.
    aluminum(&mut g, 60.0);
    for &city in &cities {
        g.cities.get_mut(&city).unwrap().pop = 12;
        pad(&mut g, city);
        production(&mut g, city, 50.0);
    }
    (g, cities[0], cities[1])
}

fn aluminum(g: &mut Game, held: f64) {
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), held);
}

fn pad(g: &mut Game, city: u32) -> Pos {
    let center = g.cities[&city].pos;
    let pos = g.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != center)
        .unwrap();
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.terrain = crate::name!("plains");
    tile.feature = None;
    tile.hills = false;
    tile.resource = None;
    tile.district = Some(crate::name!("spaceport"));
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pos);
    pos
}

fn production(g: &mut Game, city: u32, value: f64) {
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        city,
        Yields {
            production: value,
            ..Default::default()
        },
    );
}

fn project(name: &str) -> Item {
    Item::Project {
        project: Name::new(name),
    }
}

#[test]
fn assigned_domination_never_resumes_a_completed_science_launch_chain() {
    let (mut g, first, second) = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.lane_lost = true;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };

    assert!(!ai.science_endgame_committed(&g, 0));
    assert!(!ai.science_endgame_lane_committed(&g, 0));
    ai.space_race_production(&mut g, 0, &plan);
    assert!(g.cities[&first].queue.is_empty());
    assert!(g.cities[&second].queue.is_empty());
    let laser = project("terrestrial_laser_station");
    assert!(g.can_produce(0, first, &laser));
    assert!(ai.production_value(&g, 0, first, &laser, &plan, &ai.counts(&g, 0)) < 0.0);
}

#[test]
fn all_pads_start_lasers_in_one_pass_and_keep_invested_terrestrial_work() {
    let (mut g, a, b) = board();
    let terrestrial = project(LASERS[1]);
    g.apply(
        0,
        &Action::Produce {
            city: b,
            item: terrestrial.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&b).unwrap().production = 100.0;
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(g.cities[&a].queue.first(), Some(&project(LASERS[0])));
    assert_eq!(g.cities[&b].queue.first(), Some(&terrestrial));
    assert_eq!(g.cities[&b].production, 100.0);
}

/// The colony of the older rule sets goes up in three parts that do not wait
/// for each other: every pad works on one of its own.
#[test]
fn the_parts_of_a_colony_go_up_side_by_side() {
    for base in [BaseRuleset::RiseAndFall, BaseRuleset::Standard] {
        let (mut g, first, second) = board_of(base);
        // The first city is much the faster one: it has the first choice.
        production(&mut g, first, 150.0);
        let ai = AdvancedAi::new();
        let head = |g: &Game, city: u32| match g.cities[&city].queue.first() {
            Some(Item::Project { project }) => project.as_str().to_string(),
            other => format!("{other:?}"),
        };
        let launched = |g: &mut Game, names: &[&str]| {
            let done = names.iter().map(|name| name.to_string());
            g.players[0].science_projects.extend(done);
        };
        // The satellite and the Moon come one after the other, on one pad.
        assert_eq!(AdvancedAi::open_launches(&g, 0), ["launch_earth_satellite"]);
        launched(&mut g, &["launch_earth_satellite"]);
        assert_eq!(AdvancedAi::open_launches(&g, 0), ["launch_moon_landing"]);
        launched(&mut g, &["launch_moon_landing"]);
        // The parts we have the technology for are open together.
        let parts = MARS_PARTS;
        assert_eq!(AdvancedAi::open_launches(&g, 0), parts);
        g.players[0].techs.remove(&crate::name!("nuclear_fusion"));
        assert_eq!(AdvancedAi::open_launches(&g, 0), parts[..2]);
        for tech in ["robotics", "nanotechnology"] {
            g.players[0].techs.remove(&Name::new(tech));
        }
        assert_eq!(AdvancedAi::open_launches(&g, 0), parts[..1], "the next one");
        g.players[0].techs = g.rules.techs.keys().copied().collect();

        assert!(ai.schedule_science_endgame(&mut g, 0));
        let started = [head(&g, first), head(&g, second)];
        assert_eq!(started, [parts[0], parts[1]], "{base:?}");
        // The same again changes nothing. With a part up, its pad starts the
        // one that waits and leaves the slower city what it has begun.
        ai.schedule_science_endgame(&mut g, 0);
        assert_eq!([head(&g, first), head(&g, second)], started);
        launched(&mut g, &parts[..1]);
        g.cities.get_mut(&first).unwrap().queue.clear();
        assert!(ai.schedule_science_endgame(&mut g, 0));
        assert_eq!([head(&g, first), head(&g, second)], [parts[2], parts[1]]);
        assert_eq!(AdvancedAi::science_drive_desired_pads(&g, 0), 2);
        // Only the last part goes over to the city that has it up sooner.
        launched(&mut g, &parts[2..]);
        g.cities.get_mut(&first).unwrap().queue.clear();
        assert!(ai.schedule_science_endgame(&mut g, 0));
        assert_eq!(head(&g, first), parts[1], "{base:?}");
        assert_ne!(head(&g, second), parts[1], "{base:?}");
    }
}

#[test]
fn faster_launch_city_reclaims_a_slow_assignment_without_duplicate_work() {
    let (mut g, a, b) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    production(&mut g, a, 5.0);
    production(&mut g, b, 150.0);
    let launch = project("exoplanet_expedition");
    g.apply(
        0,
        &Action::Produce {
            city: a,
            item: launch.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&a).unwrap().production = 10.0;
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(g.cities[&b].queue.first(), Some(&launch));
    assert_ne!(g.cities[&a].queue.first(), Some(&launch));
    assert_eq!(
        g.cities[&a].production_progress["project:exoplanet_expedition"],
        10.0
    );
}

#[test]
fn nearly_finished_launch_is_not_moved_to_a_higher_production_city() {
    let (mut g, a, b) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    production(&mut g, a, 5.0);
    production(&mut g, b, 150.0);
    let launch = project("exoplanet_expedition");
    g.apply(
        0,
        &Action::Produce {
            city: a,
            item: launch.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&a).unwrap().production = g.item_cost_for_city(0, a, &launch) - 1.0;
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(g.cities[&a].queue.first(), Some(&launch));
    assert_ne!(g.cities[&b].queue.first(), Some(&launch));
}

#[test]
fn pillaged_pad_does_not_hold_a_legal_launch_hostage() {
    let (mut g, a, b) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    let launch = project("exoplanet_expedition");
    g.apply(
        0,
        &Action::Produce {
            city: a,
            item: launch.clone(),
        },
    )
    .unwrap();
    let pos = *g.cities[&a]
        .districts
        .get(crate::name!("spaceport"))
        .unwrap();
    g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(g.cities[&b].queue.first(), Some(&launch));
    assert_ne!(g.cities[&a].queue.first(), Some(&launch));
}

#[test]
fn laser_research_runs_while_expedition_is_still_under_construction() {
    let (mut g, _, _) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    g.players[0].techs.remove(&crate::name!("offworld_mission"));
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("offworld_mission")
    );
    g.players[0].techs.remove(&crate::name!("smart_materials"));
    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("smart_materials")
    );
}

#[test]
fn launched_flight_keeps_accelerating_even_at_the_turn_limit() {
    let (mut g, a, b) = board();
    g.max_turns = 100;
    g.turn = 99;
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.science_production(&mut g, 0);
    for city in [a, b] {
        assert_eq!(g.cities[&city].queue.first(), Some(&project(LASERS[0])));
    }
}

#[test]
fn frozen_controller_keeps_its_original_dispatch() {
    let (mut g, a, b) = board();
    assert!(!AdvancedAi::legacy().schedule_science_endgame(&mut g, 0));
    assert!(g.cities[&a].queue.is_empty());
    assert!(g.cities[&b].queue.is_empty());
}

#[test]
fn host_menu_can_offer_only_terrestrial_lasers() {
    let (mut g, a, _) = board();
    Arc::make_mut(&mut g.host_buildable).insert(
        a,
        [(
            "project:terrestrial_laser_station".to_string(),
            crate::game::HostMenuEntry {
                cost: Some(600.0),
                turns: Some(3.0),
            },
        )]
        .into_iter()
        .collect(),
    );
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(g.cities[&a].queue.first(), Some(&project(LASERS[1])));
}

/// Both lasers on the host's menu of a pad city, each quoted at `turns`.
fn laser_menu(g: &mut Game, city: u32, turns: f64) {
    Arc::make_mut(&mut g.host_buildable).insert(
        city,
        LASERS
            .into_iter()
            .map(|laser| {
                (
                    format!("project:{laser}"),
                    crate::game::HostMenuEntry {
                        cost: Some(300.0),
                        turns: Some(turns),
                    },
                )
            })
            .collect(),
    );
}

fn short_of_power(g: &mut Game, city: u32) {
    let district = crate::name!("industrial_zone");
    let pos = g.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| *p != g.cities[&city].pos && g.map.tiles[p].district.is_none())
        .unwrap();
    g.map.tiles.get_mut(&pos).unwrap().district = Some(district);
    let live = g.cities.get_mut(&city).unwrap();
    live.districts.insert(district, pos);
    live.buildings.push(crate::name!("factory"));
    g.host_laser_power_shortfalls.insert(city);
    laser_menu(g, city, 3.0);
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&city)
        .unwrap()
        .insert(
            format!("project:{LOGISTICS}"),
            crate::game::HostMenuEntry {
                cost: Some(166.0),
                turns: Some(2.0),
            },
        );
}

#[test]
fn project_power_for_a_finished_station_leaves_the_other_pad_free_to_accelerate() {
    let (mut g, a, b) = board();
    short_of_power(&mut g, a);
    laser_menu(&mut g, b, 2.0);
    assert!(!g.city_is_powered(&g.cities[&a]));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };
    ai.space_race_production(&mut g, 0, &plan);
    assert_eq!(g.cities[&a].queue.first(), Some(&project(LOGISTICS)));
    assert!(g.city_is_powered(&g.cities[&a]));
    assert_eq!(g.cities[&b].queue.first(), Some(&project(LASERS[0])));
    ai.advanced_production(&mut g, 0, &plan);
    assert_eq!(g.cities[&a].queue.first(), Some(&project(LOGISTICS)));
    assert!(!ai.science_endgame_queue_authoritative(&g, 0, b, &project(LOGISTICS)));
    g.host_laser_power_shortfalls.clear();
    ai.science_production(&mut g, 0);
    assert_ne!(g.cities[&a].queue.first(), Some(&project(LOGISTICS)));
}

#[test]
fn the_post_completion_hint_renews_laser_power_only_in_place_of_an_unpowered_station() {
    let (mut g, city, _) = board();
    short_of_power(&mut g, city);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let laser = project(LASERS[1]);
    let logistics = project(LOGISTICS);
    g.cities.get_mut(&city).unwrap().queue = vec![logistics.clone()];
    assert_eq!(ai.powered_laser_hint(&g, 0, city, &laser), logistics);
    for choice in [
        project(LASERS[0]),
        Item::Unit {
            unit: crate::name!("mobile_sam"),
        },
    ] {
        assert_eq!(ai.powered_laser_hint(&g, 0, city, &choice), choice);
    }
    assert_eq!(g.cities[&city].queue, [logistics]);
    g.victory_conditions.science = false;
    assert_eq!(ai.powered_laser_hint(&g, 0, city, &laser), laser);
    g.victory_conditions.science = true;
    laser_menu(&mut g, city, 2.0);
    assert_eq!(ai.powered_laser_hint(&g, 0, city, &laser), laser);
}

#[test]
fn a_proposal_in_an_idle_pad_does_not_hide_the_native_power_loss() {
    let (mut g, city, _) = board();
    short_of_power(&mut g, city);
    g.cities.get_mut(&city).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("trader"),
    }];
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(g.cities[&city].queue.first(), Some(&project(LOGISTICS)));
}

#[test]
fn powering_a_station_requires_the_offer_and_preserves_an_orbital_project() {
    let (mut g, a, b) = board();
    short_of_power(&mut g, a);
    short_of_power(&mut g, b);
    g.cities.get_mut(&a).unwrap().queue = vec![project(LASERS[0])];
    laser_menu(&mut g, b, 3.0);
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.science_production(&mut g, 0);
    assert_eq!(g.cities[&a].queue.first(), Some(&project(LASERS[0])));
    assert_ne!(g.cities[&b].queue.first(), Some(&project(LOGISTICS)));
}

/// Live Deity civvis-t7-20261125T052420Z t196: the host offered the Lagrange
/// station to all three pad cities on a stock of Aluminum that paid for one,
/// took the first order and refused the others, which lost the turn.
#[test]
fn a_host_menu_starts_one_lagrange_station_a_turn() {
    let (mut g, a, b) = board();
    laser_menu(&mut g, a, 2.0);
    laser_menu(&mut g, b, 2.0);
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    let mut heads = [a, b].map(|city| g.cities[&city].queue.first().cloned());
    heads.sort_by_key(|head| head != &Some(project(LASERS[0])));
    assert_eq!(
        heads,
        [Some(project(LASERS[0])), Some(project(LASERS[1]))],
        "one Lagrange station, and the Terrestrial one for the other pad"
    );
}

/// `Project_ResourceCosts`: `PROJECT_ORBITAL_LASER` takes 30 Aluminum as it
/// starts. A pad the stockpile cannot supply builds the Terrestrial station,
/// which costs none, and a station in progress is never dropped for lack of
/// the Aluminum it has already taken.
#[test]
fn pads_without_aluminum_for_a_lagrange_station_build_the_terrestrial_one() {
    for (held, lagrange) in [(0.0, 0), (29.0, 0), (30.0, 1), (59.0, 1), (60.0, 2)] {
        let (mut g, a, b) = board();
        aluminum(&mut g, held);
        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        for pass in 0..2 {
            ai.science_production(&mut g, 0);
            let heads = [a, b].map(|city| g.cities[&city].queue.first().cloned());
            let of = |laser: &str| {
                heads
                    .iter()
                    .filter(|head| **head == Some(project(laser)))
                    .count()
            };
            assert_eq!(of(LASERS[0]), lagrange, "{held} Aluminum, pass {pass}");
            assert_eq!(of(LASERS[1]), 2 - lagrange, "{held} Aluminum, pass {pass}");
        }
    }
}

#[test]
fn a_lagrange_station_already_paid_for_keeps_its_queue() {
    let (mut g, a, b) = board();
    for city in [a, b] {
        g.apply(
            0,
            &Action::Produce {
                city,
                item: project(LASERS[0]),
            },
        )
        .unwrap();
        laser_menu(&mut g, city, 2.0);
    }
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(g.cities[&a].queue.first(), Some(&project(LASERS[0])));
    assert_eq!(g.cities[&b].queue.first(), Some(&project(LASERS[0])));
}

/// A pad the host offers only the Lagrange station is not left idle by the
/// ration: the order goes out as it did.
#[test]
fn a_pad_offered_only_the_lagrange_station_still_asks_for_it() {
    let (mut g, a, b) = board();
    for city in [a, b] {
        Arc::make_mut(&mut g.host_buildable).insert(
            city,
            [(
                format!("project:{}", LASERS[0]),
                crate::game::HostMenuEntry {
                    cost: Some(300.0),
                    turns: Some(2.0),
                },
            )]
            .into_iter()
            .collect(),
        );
    }
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(g.cities[&a].queue.first(), Some(&project(LASERS[0])));
    assert_eq!(g.cities[&b].queue.first(), Some(&project(LASERS[0])));
}

#[test]
fn host_completion_time_overrides_native_yield_estimates() {
    let (mut g, a, b) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    production(&mut g, a, 500.0);
    production(&mut g, b, 5.0);
    for (city, turns) in [(a, 10.0), (b, 2.0)] {
        Arc::make_mut(&mut g.host_buildable).insert(
            city,
            [(
                "project:exoplanet_expedition".to_string(),
                crate::game::HostMenuEntry {
                    cost: Some(2100.0),
                    turns: Some(turns),
                },
            )]
            .into_iter()
            .collect(),
        );
    }
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(
        g.cities[&b].queue.first(),
        Some(&project("exoplanet_expedition"))
    );
    assert!(g.cities[&a].queue.is_empty());
}

#[test]
fn next_pad_starts_on_the_same_turn_as_the_first_launch() {
    let (mut g, a, b) = board();
    g.players[0].science_projects.clear();
    let pos = *g.cities[&b]
        .districts
        .get(crate::name!("spaceport"))
        .unwrap();
    g.cities
        .get_mut(&b)
        .unwrap()
        .districts
        .remove(crate::name!("spaceport"));
    g.map.tiles.get_mut(&pos).unwrap().district = None;
    AdvancedAi::targeting(VictoryTarget::Science).science_production(&mut g, 0);
    assert_eq!(
        g.cities[&a].queue.first(),
        Some(&project("launch_earth_satellite"))
    );
    assert!(
        matches!(g.cities[&b].queue.first(), Some(Item::District { district, .. }) if district == "spaceport")
    );
}

#[test]
fn actual_research_dispatch_skips_old_optional_branches_for_the_launch() {
    let (mut g, _, _) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    g.players[0].techs.remove(&crate::name!("smart_materials"));
    g.players[0].techs.remove(&crate::name!("offworld_mission"));
    g.players[0].techs.remove(&crate::name!("irrigation"));
    g.players[0].research = None;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };
    AdvancedAi::targeting(VictoryTarget::Science).advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("smart_materials"));
}

#[test]
fn queued_launch_keeps_science_production_committed_during_recovery() {
    let (mut g, city, _) = board();
    g.players[0].science_projects.clear();
    g.apply(
        0,
        &Action::Produce {
            city,
            item: project("launch_earth_satellite"),
        },
    )
    .unwrap();

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(ai.science_endgame_production_committed(&g, 0));
}

#[test]
fn committed_late_launch_research_preempts_optional_wartime_upgrades() {
    let (mut g, _, _) = board();
    g.players[0].techs.remove(&crate::name!("offworld_mission"));
    let ai = AdvancedAi::targeting(VictoryTarget::Science);

    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("offworld_mission")
    );
    assert!(ai.science_endgame_research_preempts_wartime(&g, 0, Some("offworld_mission")));
    assert!(!ai.science_endgame_research_preempts_wartime(&g, 0, Some("robotics")));
}

#[test]
fn completed_expedition_keeps_late_research_after_a_lane_switch() {
    let (mut g, _, _) = board();
    g.players[0].techs.remove(&Name::new("offworld_mission"));
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);

    assert!(ai.science_endgame_committed(&g, 0));
    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("offworld_mission")
    );
    assert!(ai.science_endgame_research_preempts_wartime(&g, 0, Some("offworld_mission")));
}

#[test]
fn queued_expedition_keeps_late_research_after_a_lane_switch() {
    let (mut g, city, _) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    g.players[0].techs.remove(&Name::new("offworld_mission"));
    g.apply(
        0,
        &Action::Produce {
            city,
            item: project("exoplanet_expedition"),
        },
    )
    .unwrap();
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);

    assert!(ai.science_endgame_committed(&g, 0));
    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("offworld_mission")
    );
    assert!(ai.science_endgame_research_preempts_wartime(&g, 0, Some("offworld_mission")));
}

#[test]
fn completed_expedition_keeps_late_research_without_victory_planning() {
    let (mut g, _, _) = board();
    g.players[0].techs.remove(&Name::new("offworld_mission"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.victory_planning = false;

    assert!(!ai.science_endgame_committed(&g, 0));
    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("offworld_mission")
    );
    assert!(ai.science_endgame_research_preempts_wartime(&g, 0, Some("offworld_mission")));
}

#[test]
fn completed_expedition_keeps_laser_sprint_without_victory_planning() {
    let (mut g, a, b) = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.victory_planning = false;

    assert!(!ai.science_endgame_committed(&g, 0));
    assert!(ai.science_endgame_lane_committed(&g, 0));
    let assessed_turn = g.turn;
    ai.space_race_production(
        &mut g,
        0,
        &StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 2,
            assessed_turn,
        },
    );
    for city in [a, b] {
        assert_eq!(g.cities[&city].queue.first(), Some(&project(LASERS[0])));
    }
}

#[test]
fn generic_production_keeps_a_fresh_laser_commitment() {
    let (mut g, a, b) = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let assessed_turn = g.turn;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn,
    };

    ai.space_race_production(&mut g, 0, &plan);
    for city in [a, b] {
        assert_eq!(g.cities[&city].queue.first(), Some(&project(LASERS[0])));
    }

    ai.advanced_production(&mut g, 0, &plan);
    for city in [a, b] {
        assert_eq!(
            g.cities[&city].queue.first(),
            Some(&project(LASERS[0])),
            "generic production must preserve the laser commitment in city {city}"
        );
    }
}

#[test]
fn completed_launch_hands_every_pad_to_lasers_on_the_next_decision() {
    let (mut g, a, b) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    let launch = project("exoplanet_expedition");
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.science_production(&mut g, 0);
    let city = [a, b]
        .into_iter()
        .find(|cid| g.cities[cid].queue.first() == Some(&launch))
        .unwrap();
    g.cities.get_mut(&city).unwrap().production = g.item_cost_for_city(0, city, &launch) - 1.0;
    g.apply(0, &Action::EndTurn).unwrap();
    while g.current != 0 && !g.is_finished() {
        g.apply(g.current, &Action::EndTurn).unwrap();
    }
    assert!(g.players[0]
        .science_projects
        .contains("exoplanet_expedition"));
    // The turn cut the stockpile to its capacity, which holds one station's.
    aluminum(&mut g, 60.0);
    ai.science_production(&mut g, 0);
    for city in [a, b] {
        assert_eq!(g.cities[&city].queue.first(), Some(&project(LASERS[0])));
    }
}

#[test]
fn repeated_parallel_lasers_never_arrive_after_the_old_one_queue_dispatch() {
    let (mut g, a, b) = board();
    g.victory_conditions = crate::game::VictoryConditions::parse("science").unwrap();
    for cid in [a, b] {
        production(&mut g, cid, 360.0);
    }
    let finish = |mut game: Game, modern: bool| {
        let ai = if modern {
            AdvancedAi::targeting(VictoryTarget::Science)
        } else {
            AdvancedAi::legacy()
        };
        // Retain the original science_production path as the local control.
        for _ in 1..=60 {
            if game.current == 0 {
                ai.science_production(&mut game, 0);
            }
            game.apply(game.current, &Action::EndTurn).unwrap();
            if game.is_finished() {
                assert_eq!(game.winner, Some(0));
                return game.turn;
            }
        }
        panic!("the prepared flight should arrive within the scenario budget");
    };
    let old = finish(g.clone(), false);
    let new = finish(g, true);
    eprintln!("Prepared two-pad flight: old arrival turn {old}, optimized {new}");
    // Equal here: a pad left without a build keeps its Production for its next
    // laser, as in the game, so the old dispatch loses nothing by the wait.
    assert!(
        new <= old,
        "parallel dispatch must never arrive after the one-queue dispatch"
    );
}

#[test]
fn repairing_an_almost_finished_launch_beats_restarting_it_elsewhere() {
    let (mut g, a, b) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    let launch = project("exoplanet_expedition");
    g.apply(
        0,
        &Action::Produce {
            city: a,
            item: launch.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&a).unwrap().production = g.item_cost_for_city(0, a, &launch) - 1.0;
    let pos = *g.cities[&a]
        .districts
        .get(crate::name!("spaceport"))
        .unwrap();
    g.map.tiles.get_mut(&pos).unwrap().pillaged = true;
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.science_production(&mut g, 0);
    ai.repair_stalled_science_project_queues(&mut g, 0);
    assert!(matches!(
        g.cities[&a].queue.first(),
        Some(Item::Repair { .. })
    ));
    assert_ne!(g.cities[&b].queue.first(), Some(&launch));
    assert!(g.cities[&a].production_progress["project:exoplanet_expedition"] > 0.0);
}

#[test]
fn third_pad_prepares_while_mars_is_still_being_built() {
    let (mut g, a, _) = board();
    let pos = g
        .map
        .tiles
        .iter()
        .find_map(|(pos, tile)| {
            (tile.owner_city.is_none()
                && g.rules.is_passable(tile)
                && !g.rules.is_water(tile)
                && g.cities.values().all(|city| g.wdist(*pos, city.pos) >= 6))
            .then_some(*pos)
        })
        .unwrap();
    let third = g.found_city_for(0, pos, None);
    g.cities.get_mut(&third).unwrap().pop = 12;
    g.players[0].science_projects.remove("launch_mars_colony");
    g.players[0].science_projects.remove("exoplanet_expedition");
    let mars = project("launch_mars_colony");
    g.apply(
        0,
        &Action::Produce {
            city: a,
            item: mars.clone(),
        },
    )
    .unwrap();
    g.cities.get_mut(&a).unwrap().production = g.item_cost_for_city(0, a, &mars) - 1.0;
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.science_production(&mut g, 0);
    assert_eq!(g.cities[&a].queue.first(), Some(&mars));
    assert!(
        matches!(g.cities[&third].queue.first(), Some(Item::District { district, .. }) if district == "spaceport")
    );
}

#[test]
fn older_space_projects_do_not_override_another_explicit_victory_target() {
    let (mut g, _, _) = board();
    g.players[0].science_projects.remove("exoplanet_expedition");
    g.players[0].techs.remove(&crate::name!("smart_materials"));
    for target in [VictoryTarget::Culture, VictoryTarget::Diplomacy] {
        let ai = AdvancedAi::targeting(target);
        assert_eq!(ai.science_endgame_research_goal(&g, 0), None);
        assert!(!ai.schedule_science_endgame(&mut g, 0));
    }
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".into());
    assert!(AdvancedAi::targeting(VictoryTarget::Culture).science_endgame_committed(&g, 0));
}

#[test]
fn science_research_runs_ahead_of_launch_construction() {
    let (mut g, first, _) = board();
    g.players[0].science_projects.clear();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    for tech in [
        "satellites",
        "nanotechnology",
        "smart_materials",
        "offworld_mission",
    ] {
        g.players[0].techs.remove(&Name::new(tech));
    }
    assert_eq!(ai.science_endgame_research_goal(&g, 0), None);
    ai.enable_science_victory_drive_2();
    g.turn = 140;
    let city = g.cities.get_mut(&first).unwrap();
    city.hp = 40;
    city.last_attacked = 139;
    assert_eq!(ai.science_endgame_research_goal(&g, 0), None);
    g.cities.get_mut(&first).unwrap().last_attacked = 0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };
    for tech in [
        "satellites",
        "nanotechnology",
        "smart_materials",
        "offworld_mission",
    ] {
        let goal = ai.science_endgame_research_goal(&g, 0);
        assert_eq!(goal, Some(tech));
        assert!(ai.science_endgame_research_preempts_wartime(&g, 0, goal));
        g.players[0].research = None;
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(g.players[0].research.as_deref(), Some(tech));
        g.players[0].techs.insert(Name::new(tech));
    }
    assert_eq!(ai.science_endgame_research_goal(&g, 0), None);
}

#[test]
fn besieged_pad_keeps_active_siege_defense_ahead_of_laser_station() {
    let (mut g, a, b) = board();
    // Place an enemy at war beside city `a` and damage its walls so
    // `besieged_city_item` is active (Game 4 p3 Xi'an t257-259).
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let a_pos = g.cities[&a].pos;
    g.cities
        .get_mut(&a)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.cities.get_mut(&a).unwrap().wall_hp = 20;
    g.cities.get_mut(&a).unwrap().hp = 120;
    let enemy_pos = g
        .nbrs(a_pos)
        .into_iter()
        .find(|p| {
            g.map
                .get(*p)
                .is_some_and(|t| !g.rules.is_water(t) && g.rules.is_passable(t))
        })
        .unwrap();
    g.spawn_unit("modern_armor", 1, enemy_pos);
    let repair_walls = project("repair_outer_defenses");
    g.cities.get_mut(&a).unwrap().queue = vec![repair_walls.clone()];

    // Planning seat preserves the besieged city's active defense while safe
    // pad `b` still launches its laser station.
    let mut planning = AdvancedAi::targeting(VictoryTarget::Science);
    planning.enable_defence_holds_under_fire();
    planning.science_production(&mut g, 0);
    assert_eq!(g.cities[&a].queue.first(), Some(&repair_walls));
    assert!(
        matches!(
            g.cities[&b].queue.first(),
            Some(Item::Project { project }) if LASERS.contains(&project.as_str())
        ),
        "safe pad should still build laser station, got {:?}",
        g.cities[&b].queue.first()
    );

    // Frozen/legacy seat retains its historical laser overwrite behavior.
    let mut frozen_g = g.clone();
    frozen_g.cities.get_mut(&a).unwrap().queue = vec![repair_walls];
    let mut frozen = AdvancedAi::legacy();
    frozen.victory_target = Some(VictoryTarget::Science);
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.science_production(&mut frozen_g, 0);
    assert!(
        matches!(
            frozen_g.cities[&a].queue.first(),
            Some(Item::Project { project }) if LASERS.contains(&project.as_str())
        ),
        "frozen seat should keep historical behavior, got {:?}",
        frozen_g.cities[&a].queue.first()
    );
}

#[test]
fn planning_science_drive_locks_post_rocketry_research_before_moon_landing() {
    let (mut g, _, _) = board();
    g.players[0].science_projects.clear();
    for tech in [
        "satellites",
        "nanotechnology",
        "smart_materials",
        "offworld_mission",
    ] {
        g.players[0].techs.remove(&Name::new(tech));
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive();
    assert!(!ai.science_victory_drive_2);
    assert_eq!(
        ai.science_endgame_research_goal(&g, 0),
        Some("satellites"),
        "planning science-victory-drive locks post-Rocketry space techs before Moon Landing"
    );
    assert!(ai.science_endgame_research_preempts_wartime(&g, 0, Some("satellites")));

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.science_endgame_research_goal(&g, 0),
        None,
        "frozen rival seat retains pre-Moon deferral"
    );
}

#[test]
fn domination_keeps_endgame_laser_schedule_once_exoplanet_is_launched() {
    let mut g = Game::new_with(GameOptions {
        barbarians: false,
        ..GameOptions::new(6, 74, 46, 71, 0, 0)
    });
    g.victory_conditions = crate::game::VictoryConditions::parse("science").unwrap();
    let mut cities = Vec::new();
    for pid in 0..2 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.current = pid;
        g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
        cities.push(g.player_city_ids(pid)[0]);
    }
    g.current = 0;
    g.cities.get_mut(&cities[1]).unwrap().owner = 0;
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0].civics = g.rules.civics.keys().copied().collect();
    g.players[0]
        .science_projects
        .extend(SPACE_RACE.into_iter().map(str::to_owned));
    aluminum(&mut g, 60.0);
    for &city in &cities {
        g.cities.get_mut(&city).unwrap().pop = 12;
        pad(&mut g, city);
        production(&mut g, city, 50.0);
    }
    let (a, b) = (cities[0], cities[1]);
    let mut dom = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };
    // Even if `science_drive` stood down after Exoplanet launched, a large
    // No-Barbarians planning Domination seat that already committed its
    // Spaceport to Exoplanet keeps running Laser Stations.
    let mut live_g = g.clone();
    dom.space_race_production(&mut live_g, 0, &plan);
    assert!(
        matches!(
            live_g.cities[&a].queue.first(),
            Some(Item::Project { project }) if LASERS.contains(&project.as_str())
        ) && matches!(
            live_g.cities[&b].queue.first(),
            Some(Item::Project { project }) if LASERS.contains(&project.as_str())
        ),
        "committed Domination Exoplanet flight schedules Laser Stations on standing pads"
    );

    dom.set_rival_rules_frozen();
    assert!(!dom.schedule_science_endgame(&mut g, 0));
}

#[test]
fn large_nobarb_adaptive_seat_keeps_started_launch_chain_committed_during_recovery_with_parity() {
    let make_board = |barbarians: bool| {
        let mut g = Game::new_with(GameOptions {
            barbarians,
            ..GameOptions::new(8, 84, 54, 71, 0, 0)
        });
        g.victory_conditions = crate::game::VictoryConditions::parse("science").unwrap();
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.current = 0;
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let city = g.player_city_ids(0)[0];
        g.players[0].techs = g.rules.techs.keys().copied().collect();
        g.players[0].civics = g.rules.civics.keys().copied().collect();
        g.cities.get_mut(&city).unwrap().pop = 12;
        pad(&mut g, city);
        production(&mut g, city, 50.0);
        g.players[0]
            .science_projects
            .insert("launch_earth_satellite".to_owned());
        g
    };

    let g = make_board(false);
    let with_barbs = make_board(true);
    let adaptive = AdvancedAi::new();
    assert!(
        adaptive.science_endgame_production_committed(&g, 0),
        "adaptive large No-Barbarians seat that completed Earth Satellite stays committed to Moon/Mars during Recovery"
    );
    assert!(
        !adaptive.science_endgame_production_committed(&with_barbs, 0),
        "Barbarian-enabled board preserves previous adaptive commitment scope"
    );
    let mut frozen = AdvancedAi::new();
    frozen.set_rival_rules_frozen();
    assert!(
        !frozen.science_endgame_production_committed(&g, 0),
        "frozen rival preserves previous commitment scope"
    );
}
