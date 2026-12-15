use super::*;
use std::collections::BTreeSet;

/// `disrupt-before-the-sources`' own fixture: seat 1, the space racer, has
/// landed its Earth Satellite and stands a seen Spaceport; a green Spy of
/// seat 0 stands in its capital offered Gain Sources and Disrupt Rocketry.
fn racer_with_a_pad() -> (Game, u32, u32) {
    racer_with_a_pad_count(2, 30, 20)
}

fn racer_with_a_pad_count(majors: usize, width: i32, height: i32) -> (Game, u32, u32) {
    let mut g = Game::new_full(majors, width, height, 41_830, 250, 0, false);
    for pid in 0..2 {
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
    g.current = 0;
    g.turn = 150;
    g.at_war.clear();
    g.record_contact(0, 1);
    let capital = g.player_city_ids(1)[0];
    let centre = g.cities[&capital].pos;
    g.players[0].explored.insert(centre);
    g.players[1].techs.insert(crate::name!("rocketry"));
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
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
    tile.owner_city = Some(capital);
    tile.district = Some(crate::name!("spaceport"));
    tile.pillaged = false;
    tile.improvement = None;
    g.cities
        .get_mut(&capital)
        .unwrap()
        .districts
        .insert(crate::name!("spaceport"), pad);
    g.players[0].explored.insert(pad);
    let spy = g.next_id;
    g.next_id += 1;
    g.spies.insert(
        spy,
        crate::game::Spy {
            id: spy,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(capital),
            ready_turn: g.turn,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    (g, capital, spy)
}

fn conquest_on(target: usize) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(target),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
        rush: false,
    }
}

/// The live arming the gene joins: the Rocketry-trigger network and the
/// racer's Spies.
fn live() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_space_denial_spies_from_rocketry();
    ai.enable_racer_keeps_the_spies();
    ai
}

fn mission(g: &Game, spy: u32) -> Option<String> {
    g.spies[&spy]
        .mission
        .as_ref()
        .map(|mission| mission.kind.clone())
}

fn land(g: &mut Game, projects: &[&str]) {
    for project in projects {
        g.players[1].science_projects.insert(project.to_string());
    }
}

/// Withheld before the match point, released at it; never with the gene off.
#[cfg(any())]
fn disrupt_is_held_until_the_racers_third_project() {
    let (mut g, _, spy) = racer_with_a_pad();
    let off = AdvancedAi::new();
    let mut on = AdvancedAi::new();
    on.enable_disrupt_waits_for_the_match_point();
    assert!(!off.disrupt_held_for_the_match_point(&g, spy));
    assert!(on.disrupt_held_for_the_match_point(&g, spy));
    let legal = g.legal_spy_actions(0, spy);
    let disrupts = |legal: &[Action]| {
        legal.iter().any(
            |action| matches!(action, Action::SpyMission { mission, .. } if mission == "disrupt_rocketry"),
        )
    };
    assert!(disrupts(&legal), "fixture: Disrupt is offered");
    assert!(!disrupts(&on.withhold_early_disrupts(
        &g,
        spy,
        legal.clone()
    )));
    assert!(disrupts(&off.withhold_early_disrupts(
        &g,
        spy,
        legal.clone()
    )));
    assert_eq!(on.disrupt_from_stages(), MATCH_POINT_STAGES);
    assert_eq!(
        off.disrupt_from_stages(),
        super::super::disrupt_before_the_sources::DISRUPT_FROM_STAGES
    );

    land(&mut g, &["launch_moon_landing", "launch_mars_colony"]);
    assert!(!on.disrupt_held_for_the_match_point(&g, spy));
    let legal = g.legal_spy_actions(0, spy);
    assert!(disrupts(&on.withhold_early_disrupts(&g, spy, legal)));
}

/// The green Spy `disrupt-before-the-sources` sends to Disrupt gains sources
/// instead before the match point, and disrupts at it.
#[cfg(any())]
fn the_green_spy_waits_for_the_match_point() {
    let (g, _, spy) = racer_with_a_pad();
    let mut ai = live();
    ai.enable_disrupt_before_the_sources();
    ai.enable_disrupt_waits_for_the_match_point();
    let mut early = g.clone();
    ai.advanced_spies(&mut early, 0, &conquest_on(1));
    assert_ne!(mission(&early, spy).as_deref(), Some("disrupt_rocketry"));

    let mut late = g.clone();
    land(&mut late, &["launch_moon_landing", "launch_mars_colony"]);
    ai.advanced_spies(&mut late, 0, &conquest_on(1));
    assert_eq!(mission(&late, spy).as_deref(), Some("disrupt_rocketry"));
}

#[cfg(any())]
fn native_long_shot_holds_only_before_mars_and_without_source_preparation() {
    use crate::game::{HostSpyTarget, HostUnitFacts};
    use std::sync::Arc;

    let (mut g, city, spy) = racer_with_a_pad_count(6, 74, 46);
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions.science = true;
    let at = g.cities[&city].pos;
    g.host_observed = Arc::new([at].into_iter().collect());
    let target = |success, fail| HostSpyTarget {
        observed_turn: None,
        turns: None,
        pos: at,
        success: Some(success),
        fail: Some(fail),
    };
    let setup_menu = |g: &mut Game, odds, fail, training| {
        let mut quotes = [
            ("disrupt_rocketry".into(), target(odds, fail)),
            ("listening_post".into(), target(1.0, 0.0)),
        ]
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
        if training {
            quotes.insert("gain_sources".into(), target(1.0, 0.0));
        }
        Arc::make_mut(&mut g.host_unit_facts).insert(
            spy,
            HostUnitFacts {
                spy_targets: Some(quotes),
                ..Default::default()
            },
        );
    };
    let off = live();
    let mut on = live();
    on.enable_disrupt_waits_for_the_sources();
    // Rustavi had only Satellite; the mission improvement from Gain
    // Sources was real, but the 37.1% attempt was still needlessly early.
    setup_menu(&mut g, 0.371_094, 0.363_281, false);
    assert!(!on.disrupt_held_for_the_match_point(&g, spy));
    let other_city_pos = g
        .player_unit_ids(2)
        .into_iter()
        .find_map(|id| (g.units[&id].kind == "settler").then_some(g.units[&id].pos))
        .unwrap();
    let other_city = g.found_city_for(2, other_city_pos, None);
    g.players[2]
        .science_projects
        .insert("launch_earth_satellite".into());
    g.players[2]
        .science_projects
        .insert("launch_moon_landing".into());
    let mut second = g.spies[&spy].clone();
    let other_id = g.next_id;
    g.next_id += 1;
    second.id = other_id;
    second.city = Some(other_city);
    g.spies.insert(other_id, second);
    Arc::make_mut(&mut g.host_unit_facts).insert(
        other_id,
        HostUnitFacts {
            spy_missions: Some(["disrupt_rocketry".to_string()].into()),
            spy_targets: Some(
                [("disrupt_rocketry".to_string(), target(0.496_094, 0.335_938))].into(),
            ),
            ..Default::default()
        },
    );
    assert!(on.disrupt_held_for_the_match_point(&g, spy));
    g.players[1].science_projects.clear();
    assert!(!on.disrupt_held_for_the_match_point(&g, spy));
    land(&mut g, &["launch_earth_satellite", "launch_moon_landing"]);
    assert!(on.disrupt_held_for_the_match_point(&g, spy));
    assert!(!off.disrupt_held_for_the_match_point(&g, spy));
    let legal = ["disrupt_rocketry", "siphon_funds", "listening_post"]
        .into_iter()
        .map(|mission| Action::SpyMission {
            spy,
            mission: mission.into(),
            target: at,
        })
        .collect();
    let safe = on.withhold_early_disrupts(&g, spy, legal);
    assert!(matches!(&safe[..], [Action::SpyMission {mission, ..}] if mission == "listening_post"));

    // A stronger offer such as the concurrent Canadian mission is not
    // filtered by this narrow fallback.
    setup_menu(&mut g, 0.496_094, 0.335_938, false);
    assert!(!on.disrupt_held_for_the_match_point(&g, spy));
    setup_menu(&mut g, 0.625, 0.277_344, false);
    assert!(!on.disrupt_held_for_the_match_point(&g, spy));
    setup_menu(&mut g, 0.156_25, 0.332_031, true);
    assert!(!on.disrupt_held_for_the_match_point(&g, spy));
    setup_menu(&mut g, 0.156_25, 0.332_031, false);
    land(&mut g, &["launch_mars_colony"]);
    assert!(!on.disrupt_held_for_the_match_point(&g, spy));
}

#[cfg(any())]
fn a_ready_native_rome_spy_can_disrupt_a_covered_pad_before_mars() {
    use crate::game::{HostSpyTarget, HostUnitFacts};
    use std::sync::Arc;

    let (mut g, city, spy) = racer_with_a_pad_count(6, 74, 46);
    land(&mut g, &["launch_moon_landing"]);
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions.science = true;
    g.spies.get_mut(&spy).unwrap().level = 2;
    let at = g.cities[&city].pos;
    let pad = *g.cities[&city]
        .districts
        .get(crate::name!("spaceport"))
        .expect("the fixture has a Spaceport");
    g.host_observed = Arc::new([at, pad].into_iter().collect());
    let quote = |pos, success, fail| HostSpyTarget {
        observed_turn: None,
        turns: None,
        pos,
        success: Some(success),
        fail: Some(fail),
    };
    let set_menu = |g: &mut Game, spot, success, fail, can_prepare| {
        let mut menu = [("disrupt_rocketry".into(), quote(spot, success, fail))]
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>();
        if can_prepare {
            menu.insert("gain_sources".into(), quote(at, 1.0, 0.0));
        }
        Arc::make_mut(&mut g.host_unit_facts).insert(
            spy,
            HostUnitFacts {
                spy_targets: Some(menu),
                ..Default::default()
            },
        );
    };
    let mut ai = live();
    ai.enable_disrupt_waits_for_the_match_point();
    ai.enable_disrupt_waits_for_the_sources();
    ai.enable_seen_pad_starts_the_denial();
    set_menu(&mut g, pad, 0.738_281, 0.207_031, false);
    assert!(ai
        .seen_pad_racers(&g, 0)
        .iter()
        .any(|r| r.pads.contains(&city)));
    assert!(!ai.disrupt_held_for_the_match_point(&g, spy));
    let action = Action::SpyMission {
        spy,
        mission: "disrupt_rocketry".into(),
        target: pad,
    };
    assert!(matches!(
        ai.withhold_early_disrupts(&g, spy, vec![action]).as_slice(),
        [Action::SpyMission { spy: id, mission, target }]
            if *id == spy && mission == "disrupt_rocketry" && *target == pad
    ));
    assert_eq!(ai.disrupt_from_stages(), MATCH_POINT_STAGES);

    for (spot, success, fail, can_prepare) in [
        (pad, 0.625, 0.277_344, false),
        (pad, 0.738_281, 0.10, false),
        (at, 0.738_281, 0.207_031, false),
        (pad, 0.738_281, 0.207_031, true),
    ] {
        set_menu(&mut g, spot, success, fail, can_prepare);
        assert!(ai.disrupt_held_for_the_match_point(&g, spy));
    }
    set_menu(&mut g, pad, 0.738_281, 0.207_031, false);
    g.spies.get_mut(&spy).unwrap().level = 1;
    assert!(!ai.disrupt_held_for_the_match_point(&g, spy));
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert!(ai.disrupt_held_for_the_match_point(&g, spy));
}

#[cfg(any())]
fn a_native_recruit_uses_only_its_observed_sources_completion_window() {
    use crate::game::{HostSpyTarget, HostUnitFacts};
    use std::sync::Arc;

    let (mut g, city, spy) = racer_with_a_pad_count(6, 74, 46);
    g.difficulty = "deity".into();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.map_script = crate::setup::MapScript::Continents;
    g.victory_conditions.science = true;
    let at = g.cities[&city].pos;
    let pad = *g.cities[&city]
        .districts
        .get(crate::name!("spaceport"))
        .expect("the fixture has a Spaceport");
    g.host_observed = Arc::new([at, pad].into_iter().collect());
    assert_eq!(g.spies[&spy].level, 0);
    let mut ai = live();
    ai.enable_disrupt_waits_for_the_match_point();
    ai.enable_disrupt_waits_for_the_sources();
    ai.enable_seen_pad_starts_the_denial();

    let finished = g.turn + 1;
    Arc::make_mut(&mut g.host_unit_facts).insert(
        spy,
        HostUnitFacts {
            spy_operation: Some("gain_sources".into()),
            spy_operation_ends: Some(finished),
            ..Default::default()
        },
    );
    ai.remember_host_spy_preparations(&g, 0);
    assert!(ai.disrupt_held_for_the_match_point(&g, spy));

    g.turn = finished;
    let menu = |success, fail| HostUnitFacts {
        spy_targets: Some(
            [(
                "disrupt_rocketry".into(),
                HostSpyTarget {
                    observed_turn: None,
                    turns: None,
                    pos: pad,
                    success: Some(success),
                    fail: Some(fail),
                },
            )]
            .into_iter()
            .collect(),
        ),
        ..Default::default()
    };
    Arc::make_mut(&mut g.host_unit_facts).insert(spy, menu(0.625, 0.277_344));
    ai.remember_host_spy_preparations(&g, 0);
    assert!(ai.disrupt_held_for_the_match_point(&g, spy));

    Arc::make_mut(&mut g.host_unit_facts).insert(spy, menu(0.738_281, 0.207_031));
    assert!(!ai.disrupt_held_for_the_match_point(&g, spy));

    let mut unprepared = live();
    unprepared.enable_disrupt_waits_for_the_match_point();
    unprepared.enable_disrupt_waits_for_the_sources();
    unprepared.enable_seen_pad_starts_the_denial();
    unprepared.remember_host_spy_preparations(&g, 0);
    assert!(unprepared.disrupt_held_for_the_match_point(&g, spy));
    ai.host_spy_preparations.insert(spy, (city + 1, g.turn));
    assert!(ai.disrupt_held_for_the_match_point(&g, spy));
    ai.host_spy_preparations.insert(spy, (city, g.turn));
    g.players[1]
        .science_projects
        .remove("launch_earth_satellite");
    assert!(ai.disrupt_held_for_the_match_point(&g, spy));
    land(&mut g, &["launch_earth_satellite", "launch_moon_landing"]);
    assert!(!unprepared.disrupt_held_for_the_match_point(&g, spy));

    Arc::make_mut(&mut g.host_unit_facts).insert(spy, menu(0.625, 0.277_344));
    assert!(!ai.disrupt_held_for_the_match_point(&g, spy));
    assert!(unprepared.disrupt_held_for_the_match_point(&g, spy));

    Arc::make_mut(&mut g.host_unit_facts).insert(spy, menu(0.371_094, 0.363_281));
    assert!(ai.disrupt_held_for_the_match_point(&g, spy));
    Arc::make_mut(&mut g.host_unit_facts).insert(spy, menu(0.625, 0.277_344));
    g.map.tiles.get_mut(&pad).unwrap().pillaged = true;
    assert!(ai.disrupt_held_for_the_match_point(&g, spy));
    g.map.tiles.get_mut(&pad).unwrap().pillaged = false;
    g.turn += 1;
    ai.remember_host_spy_preparations(&g, 0);
    assert!(ai.disrupt_held_for_the_match_point(&g, spy));
    assert!(ai.host_spy_preparations.is_empty());
}
