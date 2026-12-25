use super::*;
use crate::game::HostResearchQuote;
use crate::rules::Yields;
use std::sync::Arc;

const FRONT: crate::Pos = (24, 10);
const BORDER: crate::Pos = (31, 10);

fn ready() -> (Game, AdvancedAi, u32) {
    let mut game = Game::new_full(6, 48, 24, 4063, 250, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.clear_mirror_cities();
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
    }
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 55;
    let home = game.found_city_for(0, (12, 10), None);
    let front = game.found_city_for(0, FRONT, None);
    game.cities
        .get_mut(&front)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    game.found_city_for(1, BORDER, None);
    game.record_contact(0, 1);
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    game.host_observed = Arc::new(game.wdisk(FRONT, 8).into_iter().collect());
    Arc::make_mut(&mut game.observed_military_power).extend([(0, 100.0), (1, 200.0)]);
    Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        home,
        Yields {
            science: 18.0,
            ..Default::default()
        },
    );
    game.spawn_test_unit("archer", 0, FRONT);
    game.spawn_test_unit("archer", 0, (23, 10));
    for name in [
        "mining",
        "pottery",
        "animal_husbandry",
        "archery",
        "masonry",
        "writing",
        "currency",
        "bronze_working",
        "iron_working",
        "wheel",
    ] {
        game.players[0].techs.insert(Name::new(name));
    }
    let target = crate::name!("machinery");
    let step = crate::name!("engineering");
    let other = crate::name!("horseback_riding");
    Arc::make_mut(&mut game.host_research_quotes).insert(
        0,
        [
            (
                target,
                HostResearchQuote {
                    cost: Some(150.0),
                    progress: Some(60.0),
                },
            ),
            (
                step,
                HostResearchQuote {
                    cost: Some(100.0),
                    progress: Some(40.0),
                },
            ),
        ]
        .into(),
    );
    Arc::make_mut(&mut game.host_research_eligibility)
        .insert(0, [(target, false), (step, true), (other, true)].into());
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_frontier_walls_before_the_surprise();
    (game, ai, front)
}

#[cfg(any())]
fn prepare_the_ranged_upgrade_through_a_legal_prerequisite_in_peace() {
    let (mut g, ai, _) = ready();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 5,
        assessed_turn: g.turn,
    };
    let goal = crate::name!("machinery");
    assert_eq!(ai.frontier_archers_goal(&g, 0), Some(goal));
    assert_eq!(ai.wartime_arms_continuity_goal(&g, 0, &plan), None);
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("engineering"));
    g.players[0].research = None;
    g.players[0].techs.insert(crate::name!("engineering"));
    Arc::make_mut(&mut g.host_research_eligibility)
        .get_mut(&0)
        .unwrap()
        .insert(goal, true);
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("machinery"));
}

#[cfg(any())]
fn a_real_local_threat_must_reach_a_walled_city() {
    let (g, ai, front) = ready();
    for n in 0..8 {
        let mut other = g.clone();
        match n {
            0 => {
                other.players[1]
                    .observed_diplomatic_state
                    .insert(0, "NEUTRAL".into());
            }
            1 => {
                other.players[0].friends_until.insert(1, 100);
            }
            2 => {
                other.at_war.insert((0, 1));
            }
            3 => {
                Arc::make_mut(&mut other.observed_military_power).insert(1, 199.0);
            }
            4 => {
                Arc::make_mut(&mut other.observed_military_power).remove(&1);
            }
            5 => {
                other.cities.get_mut(&front).unwrap().buildings.clear();
            }
            6 => {
                other.host_observed = Default::default();
            }
            _ => {
                Arc::make_mut(&mut other.host_observed).remove(&BORDER);
                other.players[0].remembered_cities.clear();
            }
        }
        assert_eq!(ai.frontier_archers_goal(&other, 0), None, "case {n}");
    }
}

#[cfg(any())]
fn keep_the_opening_the_current_research_and_the_available_time() {
    let (g, ai, _) = ready();
    assert_eq!(
        AdvancedAi::targeting(VictoryTarget::Science).frontier_archers_goal(&g, 0),
        None
    );
    for n in 0..7 {
        let mut other = g.clone();
        match n {
            0 => {
                other.players[0].techs.remove(&crate::name!("currency"));
            }
            1 => {
                other.players[0].research = Some("horseback_riding".into());
            }
            2 => {
                other.players[0].techs.insert(crate::name!("machinery"));
            }
            3 => {
                other.remove_unit(other.player_unit_ids(0)[0]);
            }
            4 => {
                other.host_research_quotes = Default::default();
            }
            5 => {
                other.max_turns = other.turn + 1;
            }
            _ => {
                Arc::make_mut(&mut other.host_research_quotes)
                    .get_mut(&0)
                    .unwrap()
                    .get_mut(&crate::name!("engineering"))
                    .unwrap()
                    .cost = Some(2000.0);
            }
        }
        assert_eq!(ai.frontier_archers_goal(&other, 0), None, "case {n}");
    }
}

#[cfg(any())]
fn keep_the_next_melee_tier_and_the_route_to_education() {
    let (mut g, ai, _) = ready();
    let tech = crate::name!("apprenticeship");
    Arc::make_mut(&mut g.host_research_eligibility)
        .get_mut(&0)
        .unwrap()
        .insert(tech, true);
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 10.0);
    assert_eq!(ai.frontier_archers_goal(&g, 0), None);
    g.players[0].strategic_resources.clear();
    Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .insert(
            tech,
            HostResearchQuote {
                cost: Some(150.0),
                progress: Some(140.0),
            },
        );
    assert_eq!(ai.frontier_archers_goal(&g, 0), None);
    Arc::make_mut(&mut g.host_research_eligibility)
        .get_mut(&0)
        .unwrap()
        .insert(tech, false);
    g.players[0].techs.insert(tech);
    assert_eq!(ai.frontier_archers_goal(&g, 0), None);
}

#[cfg(any())]
fn replacement_archers_count_for_the_same_upgrade_across_victory_targets() {
    let (mut game, _, _) = ready();
    game.players[0].civ = "Nubia".into();
    for id in game.player_unit_ids(0) {
        let pos = game.units[&id].pos;
        game.remove_unit(id);
        game.spawn_test_unit("pitati_archer", 0, pos);
    }
    for target in VictoryTarget::ALL {
        let mut ai = AdvancedAi::targeting(target);
        ai.enable_frontier_walls_before_the_surprise();
        assert_eq!(
            ai.frontier_archers_goal(&game, 0),
            Some(crate::name!("machinery"))
        );
    }
}

#[cfg(any())]
fn the_research_budget_tracks_technology_prices_on_each_speed() {
    use crate::setup::GameSpeed;
    let (mut g, ai, _) = ready();
    let goal = crate::name!("machinery");
    g.players[0].techs.insert(crate::name!("engineering"));
    for (speed, limit) in [(GameSpeed::Online, 25.0), (GameSpeed::Standard, 50.0)] {
        g.game_speed = speed;
        let science = AdvancedAi::war_science_per_turn(&g, 0);
        for (extra, expected) in [(0.0, Some(goal)), (1.0, None)] {
            Arc::make_mut(&mut g.host_research_quotes)
                .get_mut(&0)
                .unwrap()
                .insert(
                    goal,
                    HostResearchQuote {
                        cost: Some(limit * science + extra),
                        progress: Some(0.0),
                    },
                );
            assert_eq!(
                ai.frontier_archers_goal(&g, 0),
                expected,
                "{speed:?} +{extra}"
            );
        }
    }
}
