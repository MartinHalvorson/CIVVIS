//! Focused tests for the Spy that guards our own Spaceport.

use super::*;

/// A Science seat with a Spaceport in its second city, a rival, and one idle
/// Spy of ours in each city named.
fn board(posts: &[usize]) -> (Game, AdvancedAi, StrategicPlan, [u32; 3], Vec<u32>) {
    let mut g = Game::new_full(2, 40, 24, 414_400, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let home = g.found_city_for(0, (3, 8), None);
    let pad = g.found_city_for(0, (8, 8), None);
    let rival = g.found_city_for(1, (14, 8), None);
    g.current = 0;
    g.turn = 130;
    g.record_contact(0, 1);
    for cid in [home, pad, rival] {
        g.players[0].explored.insert(g.cities[&cid].pos);
    }
    spaceport(&mut g, pad, (9, 8));
    let cities = [home, pad, rival];
    let spies = posts
        .iter()
        .map(|post| spy(&mut g, cities[*post]))
        .collect();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };
    (g, ai, plan, cities, spies)
}

fn spaceport(g: &mut Game, city: u32, pos: Pos) {
    let tile = g.map.tiles.get_mut(&pos).unwrap();
    tile.owner_city = Some(city);
    tile.district = Some(crate::name!("spaceport"));
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pos);
}

fn spy(g: &mut Game, city: u32) -> u32 {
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
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    id
}

const HOME: usize = 0;
const PAD: usize = 1;
const RIVAL: usize = 2;

#[test]
fn an_idle_spy_at_home_goes_before_one_abroad() {
    let (g, ai, plan, cities, spies) = board(&[RIVAL, HOME]);
    let post = ai.spaceport_guard_post(&g, 0, &plan, &BTreeSet::new());
    assert_eq!(post, Some((spies[1], cities[PAD])));
    let (g, ai, plan, cities, spies) = board(&[RIVAL]);
    let post = ai.spaceport_guard_post(&g, 0, &plan, &BTreeSet::new());
    assert_eq!(post, Some((spies[0], cities[PAD])));
}

#[test]
fn nobody_goes_when_the_pad_is_held_or_there_is_none() {
    let none = BTreeSet::new();
    let (g, ai, plan, ..) = board(&[HOME, PAD]);
    assert_eq!(ai.spaceport_guard_post(&g, 0, &plan, &none), None);
    let (mut g, ai, plan, cities, _) = board(&[HOME]);
    g.cities
        .get_mut(&cities[PAD])
        .unwrap()
        .districts
        .remove(crate::name!("spaceport"));
    assert_eq!(ai.spaceport_guard_post(&g, 0, &plan, &none), None);
}

#[test]
fn a_busy_spy_a_racers_spy_and_another_lane_stay() {
    let none = BTreeSet::new();
    let (mut g, ai, mut plan, _, spies) = board(&[HOME]);
    plan.strategy = GrandStrategy::Culture;
    assert_eq!(ai.spaceport_guard_post(&g, 0, &plan, &none), None);
    plan.strategy = GrandStrategy::Science;
    g.spies.get_mut(&spies[0]).unwrap().ready_turn = g.turn + 3;
    assert_eq!(ai.spaceport_guard_post(&g, 0, &plan, &none), None);
    let (g, ai, plan, ..) = board(&[RIVAL]);
    let racers = BTreeSet::from([1]);
    assert_eq!(ai.spaceport_guard_post(&g, 0, &plan, &racers), None);
}

#[test]
fn the_pad_building_for_the_race_comes_first() {
    let (mut g, ai, plan, cities, spies) = board(&[RIVAL]);
    spaceport(&mut g, cities[HOME], (3, 9));
    g.cities.get_mut(&cities[PAD]).unwrap().pop = 9;
    g.cities.get_mut(&cities[HOME]).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_moon_landing"),
    }];
    let post = ai.spaceport_guard_post(&g, 0, &plan, &BTreeSet::new());
    assert_eq!(post, Some((spies[0], cities[HOME])));
}

#[test]
fn the_guard_travels_and_then_stands_on_the_pad() {
    let (mut g, mut ai, plan, cities, spies) = board(&[HOME]);
    ai.advanced_spies(&mut g, 0, &plan);
    assert_eq!(g.spies[&spies[0]].city, Some(cities[PAD]));
    g.turn = g.spies[&spies[0]].ready_turn.max(g.turn + 1);
    ai.spy_orders_until.clear();
    ai.advanced_spies(&mut g, 0, &plan);
    let mission = g.spies[&spies[0]].mission.as_ref().expect("on guard");
    assert_eq!(mission.kind, "counterspy");
    assert_eq!(mission.target, (9, 8));
}

/// A home guard and a pillaged launch pad two tiles east of the center.
fn disrupted(nearby: bool, turns: Option<f64>) -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let (mut g, mut ai, plan, cities, spies) = board(&[PAD]);
    let cid = cities[PAD];
    let pad = (10, 8);
    let next = (9, 8);
    g.map.tiles.get_mut(&next).unwrap().district = None;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .remove(crate::name!("spaceport"));
    spaceport(&mut g, cid, pad);
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    if nearby {
        let campus = crate::name!("campus");
        g.map.tiles.get_mut(&next).unwrap().district = Some(campus);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .districts
            .insert(campus, next);
    }
    g.cities.get_mut(&cid).unwrap().queue.clear();
    std::sync::Arc::make_mut(&mut g.host_observed).extend([pad, next, (8, 8)]);
    std::sync::Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            "district:spaceport".into(),
            crate::game::HostMenuEntry {
                cost: Some(900.0),
                turns,
            },
        );
    g.board_written();
    ai.enable_pillaged_districts_repair_first();
    (g, ai, plan, cid, spies[0])
}

#[test]
fn the_guard_can_cover_a_pad_under_repair_from_a_legal_neighbor() {
    for (frozen, blind, blocked, expected) in [
        (false, false, false, (9, 8)),
        (true, false, false, (8, 8)),
        (false, true, false, (8, 8)),
        (false, false, true, (8, 8)),
    ] {
        let (mut g, mut ai, plan, _, spy) = disrupted(true, Some(2.0));
        ai.rival_rules_frozen = frozen;
        if blind {
            std::sync::Arc::make_mut(&mut g.host_observed).clear();
        }
        if blocked {
            g.map.tiles.get_mut(&(9, 8)).unwrap().pillaged = true;
            g.board_written();
        }
        ai.advanced_spies(&mut g, 0, &plan);
        let post = g.spies[&spy].mission.as_ref().unwrap();
        assert_eq!(post.kind, "counterspy");
        assert_eq!(post.target, expected);
    }
}

#[test]
fn the_guard_is_free_to_take_the_reopened_pad_next_turn() {
    for started in [false, true] {
        let (mut g, mut ai, plan, city, spy) = disrupted(false, Some(1.0));
        if started {
            g.cities.get_mut(&city).unwrap().queue = vec![Item::Repair {
                repair: crate::name!("district"),
                pos: (10, 8),
            }];
        }
        ai.advanced_spies(&mut g, 0, &plan);
        assert!(g.spies[&spy].mission.is_none());
        assert!(!ai.spy_orders_until.contains_key(&spy));
        g.turn += 1;
        g.map.tiles.get_mut(&(10, 8)).unwrap().pillaged = false;
        g.cities.get_mut(&city).unwrap().queue.clear();
        g.board_written();
        ai.advanced_spies(&mut g, 0, &plan);
        let post = g.spies[&spy].mission.as_ref().unwrap();
        assert_eq!(post.kind, "counterspy");
        assert_eq!(post.target, (10, 8));
    }
}

#[test]
fn a_distant_post_stands_without_a_quick_repair_or_with_citywide_guard() {
    for (turns, occupied, surveillance) in [
        (None, false, false),
        (Some(2.0), false, false),
        (Some(1.0), true, false),
        (Some(1.0), false, true),
    ] {
        let (mut g, mut ai, plan, city, spy) = disrupted(false, turns);
        if occupied {
            g.cities.get_mut(&city).unwrap().queue = vec![Item::Unit {
                unit: crate::name!("builder"),
            }];
        }
        if surveillance {
            g.spies
                .get_mut(&spy)
                .unwrap()
                .promotions
                .insert("surveillance".into());
        }
        ai.advanced_spies(&mut g, 0, &plan);
        assert_eq!(g.spies[&spy].mission.as_ref().unwrap().target, (8, 8));
    }
}

#[test]
fn unguarded_spaceport_trains_one_counterspy_in_safe_non_pad_city() {
    let (mut g, ai, plan, cities, _) = board(&[]);
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    g.cities.get_mut(&cities[HOME]).unwrap().queue = vec![Item::Building {
        building: crate::name!("monument"),
    }];
    g.cities.get_mut(&cities[PAD]).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_moon_landing"),
    }];
    assert!(g.spy_capacity(0) >= 1, "fixture spy slot open");

    // Legacy AI stays unchanged.
    let mut legacy_game = g.clone();
    AdvancedAi::legacy().claim_queue_for_spaceport_guard(&mut legacy_game, 0, &plan);
    assert_eq!(
        legacy_game.cities[&cities[HOME]].queue.first(),
        Some(&Item::Building {
            building: crate::name!("monument"),
        })
    );

    // Planning AI trains 1 Counterspy in HOME (never touching PAD's launch)
    // and keeps it committed during the governor pass.
    ai.claim_queue_for_spaceport_guard(&mut g, 0, &plan);
    let spy_item = Item::Unit {
        unit: crate::name!("spy"),
    };
    assert_eq!(g.cities[&cities[HOME]].queue.first(), Some(&spy_item));
    assert_eq!(
        g.cities[&cities[PAD]].queue.first(),
        Some(&Item::Project {
            project: crate::name!("launch_moon_landing"),
        })
    );
    assert!(ai.denial_spy_queue_committed(&g, 0, cities[HOME], &plan, &spy_item));
}

#[test]
fn spaceport_guard_training_stands_down_when_idle_spy_or_guard_exists_or_builder_head() {
    // An idle Spy can already take the post: do not train another.
    let (mut g, ai, plan, cities, _) = board(&[HOME]);
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    g.players[0].civics.insert(crate::name!("nationalism"));
    ai.claim_queue_for_spaceport_guard(&mut g, 0, &plan);
    assert!(g.cities[&cities[HOME]].queue.is_empty());

    // A Spy already at the pad covers it: stand down.
    let (mut g, ai, plan, cities, _) = board(&[PAD]);
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    g.players[0].civics.insert(crate::name!("nationalism"));
    ai.claim_queue_for_spaceport_guard(&mut g, 0, &plan);
    assert!(g.cities[&cities[HOME]].queue.is_empty());

    // Never displace a Builder at the head of a queue.
    let (mut g, ai, plan, cities, _) = board(&[]);
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    g.cities.get_mut(&cities[HOME]).unwrap().queue = vec![builder.clone()];
    ai.claim_queue_for_spaceport_guard(&mut g, 0, &plan);
    assert_eq!(g.cities[&cities[HOME]].queue.first(), Some(&builder));
}

#[test]
fn planning_space_denial_trains_spy_for_seen_rival_pad_and_respects_flags() {
    let (mut g, mut ai, plan, cities, _) = board(&[]);
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    g.players[0].civics.insert(crate::name!("nationalism"));
    // Place an explored Spaceport in the rival's city.
    let rival_pad = (15, 8);
    spaceport(&mut g, cities[RIVAL], rival_pad);
    g.players[0].explored.insert(rival_pad);
    g.cities.get_mut(&cities[HOME]).unwrap().queue = vec![Item::Building {
        building: crate::name!("monument"),
    }];
    g.cities.get_mut(&cities[PAD]).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_moon_landing"),
    }];

    // Without any Spy-routing denial flag armed, bare controller stays silent.
    assert_eq!(ai.planning_space_denial_spy_target(&g, 0, &plan), 0);
    ai.claim_planning_space_denial_spy(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cities[HOME]].queue.first(),
        Some(&Item::Building {
            building: crate::name!("monument"),
        })
    );

    // With `racer-keeps-the-spies` armed (as on Default and Live) and
    // `science-denial-trains-spies` off, planning seat trains a denial Spy in
    // HOME while leaving PAD's launch untouched, and holds it committed.
    ai.enable_racer_keeps_the_spies();
    assert!(ai.planning_space_denial_spy_target(&g, 0, &plan) >= 2);
    ai.claim_planning_space_denial_spy(&mut g, 0, &plan);
    let spy_item = Item::Unit {
        unit: crate::name!("spy"),
    };
    assert_eq!(g.cities[&cities[HOME]].queue.first(), Some(&spy_item));
    assert_eq!(
        g.cities[&cities[PAD]].queue.first(),
        Some(&Item::Project {
            project: crate::name!("launch_moon_landing"),
        })
    );
    assert!(ai.denial_spy_queue_committed(&g, 0, cities[HOME], &plan, &spy_item));

    // In Recovery, planning Spaceport-denial Spy training stands down.
    let mut rec_plan = plan.clone();
    rec_plan.strategy = GrandStrategy::Recovery;
    assert_eq!(ai.planning_space_denial_spy_target(&g, 0, &rec_plan), 0);
}

#[test]
fn planning_space_denial_skips_industrial_pre_pad_and_unlaunched_religion_rush() {
    let (mut g, mut ai, plan, cities, _) = board(&[]);
    g.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    g.players[0].civics.insert(crate::name!("nationalism"));
    ai.enable_racer_keeps_the_spies();
    ai.enable_denial_spies_fill_every_slot_3();
    for tech in [
        "pottery",
        "mining",
        "writing",
        "archery",
        "irrigation",
        "masonry",
    ] {
        g.players[1].techs.insert(Name::new(tech));
    }

    // Industrial era with no rival Spaceport or launch does not hijack queues
    // even when denial-spies-fill-every-slot-3 is enabled.
    g.world_era = 4;
    assert_eq!(ai.planning_space_denial_spy_target(&g, 0, &plan), 0);

    // Atomic era with a tech-leading rival trains at most one proactive Spy.
    g.world_era = 6;
    assert_eq!(ai.planning_space_denial_spy_target(&g, 0, &plan), 1);

    // Religion seat skips Spaceport-denial Spy training until a rival actually
    // completes a space launch, so it never derails a Religious Victory rush.
    let rival_pad = (15, 8);
    spaceport(&mut g, cities[RIVAL], rival_pad);
    g.players[0].explored.insert(rival_pad);
    let mut rel_ai = AdvancedAi::targeting(VictoryTarget::Religion);
    rel_ai.enable_racer_keeps_the_spies();
    let mut rel_plan = plan;
    rel_plan.strategy = GrandStrategy::Religion;
    assert_eq!(rel_ai.planning_space_denial_spy_target(&g, 0, &rel_plan), 0);

    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
    assert!(rel_ai.planning_space_denial_spy_target(&g, 0, &rel_plan) >= 2);
}

#[test]
fn large_nobarb_guards_second_spaceport_with_three_spies_and_during_committed_recovery() {
    let mut g = Game::new_full(6, 74, 46, 414_401, 300, 0, false);
    g.barb_pid = None;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let home = g.found_city_for(0, (3, 8), None);
    let pad = g.found_city_for(0, (8, 8), None);
    let rival = g.found_city_for(1, (14, 8), None);
    let pad2 = g.found_city_for(0, (3, 14), None);
    g.current = 0;
    g.turn = 130;
    g.record_contact(0, 1);
    for cid in [home, pad, pad2, rival] {
        g.players[0].explored.insert(g.cities[&cid].pos);
    }
    spaceport(&mut g, pad, (9, 8));
    spaceport(&mut g, pad2, (4, 14));
    let cities = [home, pad, rival];
    let _ = [spy(&mut g, pad), spy(&mut g, home), spy(&mut g, home)];
    g.cities.get_mut(&pad2).unwrap().queue = vec![Item::Project {
        project: crate::name!("terrestrial_laser_station"),
    }];
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };

    // 1. With 3 Spies and 2 pads on a large No-Barbarians board, a second Spy
    //    is posted to the uncovered second Spaceport (never pulling the guard
    //    already standing on PAD).
    let racers = BTreeSet::new();
    let post = ai
        .spaceport_guard_post(&g, 0, &plan, &racers)
        .expect("second Spaceport claims a second Counterspy at 3+ Spies");
    assert_eq!(post.1, pad2);
    assert_ne!(
        g.spies[&post.0].city,
        Some(cities[PAD]),
        "must not pull the existing Counterspy off Spaceport #1"
    );

    // 2. Committed Space Race seat keeps guarding during Recovery turns.
    let mut rec_plan = plan.clone();
    rec_plan.strategy = GrandStrategy::Recovery;
    assert_eq!(
        ai.spaceport_guard_post(&g, 0, &rec_plan, &racers)
            .map(|(_, city)| city),
        Some(pad2)
    );

    // 3. When both pads hold a Spy at 3+ Spies, both spies run Counterspy in
    //    `diplomacy::manage_spies` instead of the second leaving abroad.
    let spy_ids: Vec<u32> = g.spies.keys().copied().collect();
    g.spies.get_mut(&spy_ids[1]).unwrap().city = Some(pad2);
    let mut dip_g = g.clone();
    let mut dip_ai = ai.clone();
    dip_ai.advanced_spies(&mut dip_g, 0, &rec_plan);
    assert_eq!(
        dip_g.spies[&spy_ids[0]]
            .mission
            .as_ref()
            .map(|m| m.kind.as_str()),
        Some("counterspy")
    );
    assert_eq!(
        dip_g.spies[&spy_ids[1]]
            .mission
            .as_ref()
            .map(|m| m.kind.as_str()),
        Some("counterspy"),
        "second Spaceport Counterspy stays on counterspy duty"
    );

    // 4. With only 2 Spies total, keep the 1-pad cap so offensive disruption is
    //    not starved; Barbarian and frozen rivals keep the legacy 1-pad cap too.
    let mut two_spy_g = g.clone();
    two_spy_g.spies.remove(&spy_ids[2]);
    two_spy_g.spies.get_mut(&spy_ids[1]).unwrap().city = Some(cities[HOME]);
    assert_eq!(two_spy_g.spy_agents(0), 2);
    assert_eq!(
        ai.spaceport_guard_post(&two_spy_g, 0, &plan, &racers),
        None,
        "2 Spies keeps the 1-pad cap to preserve an offensive Spy"
    );

    let mut barb_g = g.clone();
    barb_g.spies.get_mut(&spy_ids[1]).unwrap().city = Some(cities[HOME]);
    barb_g.barb_pid = Some(99);
    assert_eq!(ai.spaceport_guard_post(&barb_g, 0, &plan, &racers), None);

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    g.spies.get_mut(&spy_ids[1]).unwrap().city = Some(cities[HOME]);
    assert_eq!(frozen.spaceport_guard_post(&g, 0, &plan, &racers), None);
}

#[test]
fn spare_second_spy_in_covered_spaceport_city_guards_uncovered_second_pad() {
    let mut g = Game::new_full(8, 84, 54, 41_909, 250, 0, false);
    g.barb_pid = None;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    for pid in 0..8 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    let pad1 = g.found_city_for(0, (8, 8), None);
    let pad2 = g.found_city_for(0, (4, 14), None);
    let rival = g.found_city_for(1, (18, 8), None);
    for pid in 2..8 {
        g.found_city_for(pid, (20 + (pid as i32) * 7, 20), None);
    }
    g.current = 0;
    g.turn = 169;
    g.at_war.clear();
    g.record_contact(0, 1);
    for cid in [pad1, pad2, rival] {
        g.players[0].explored.insert(g.cities[&cid].pos);
    }
    spaceport(&mut g, pad1, (9, 8));
    spaceport(&mut g, pad2, (5, 14));
    g.players[0]
        .science_projects
        .insert("exoplanet_expedition".to_string());
    g.players[1]
        .science_projects
        .insert("launch_mars_colony".to_string());

    // Spy 1 already covers pad1; Spy 2 returned idle to pad1 (e.g. capital);
    // Spy 3 is abroad in the rival racer's city. Pad2 is uncovered.
    let guard = spy(&mut g, pad1);
    let spare = spy(&mut g, pad1);
    let _abroad = spy(&mut g, rival);
    g.spies.get_mut(&guard).unwrap().mission = Some(crate::game::SpyMission {
        kind: "counterspy".to_string(),
        city: pad1,
        target: (9, 8),
        started: g.turn,
        ends: g.turn + 8,
    });

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    let racers = BTreeSet::from([1]);
    assert_eq!(
        ai.spaceport_guard_post(&g, 0, &plan, &racers),
        Some((spare, pad2)),
        "spare second Spy in an already-covered pad city moves to cover the unguarded second Spaceport"
    );
}
