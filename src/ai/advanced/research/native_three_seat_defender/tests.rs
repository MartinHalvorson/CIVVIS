use super::*;
use crate::game::{HostMenuEntry, HostResearchQuote, VictoryConditions};
use crate::rules::Yields;
use std::sync::Arc;

const HOME: crate::Pos = (14, 10);
const NEAR: crate::Pos = (17, 10);
fn pike_tech() -> Name {
    crate::name!("military_tactics")
}

fn under_pressure() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new(3, 38, 24, 104312, 250, 0);
    for pid in 0..3 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let capital = g.found_city_for(0, HOME, None);
    g.found_city_for(1, (24, 10), None);
    g.found_city_for(2, (4, 10), None);
    g.spawn_test_unit("archer", 0, (16, 10));
    let hostile = g.spawn_test_unit("musketman", 1, NEAR);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.turn = 86;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".to_owned();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = Arc::new(g.wdisk(HOME, WATCH_TILES).into_iter().collect());
    g.observed_city_yield_adjustments = Arc::new(BTreeMap::from([(
        capital,
        Yields {
            science: 4.0,
            production: 7.0,
            ..Yields::default()
        },
    )]));
    g.host_buildable = Arc::new(BTreeMap::from([(
        capital,
        BTreeMap::from([
            ("unit:heavy_chariot".to_string(), HostMenuEntry::default()),
            ("unit:archer".to_string(), HostMenuEntry::default()),
            ("unit:catapult".to_string(), HostMenuEntry::default()),
        ]),
    )]));
    let prereqs: Vec<_> = g.rules.tech_ancestors[pike_tech().as_str()]
        .iter()
        .map(|tech| Name::new(tech))
        .collect();
    g.players[0].techs.extend(prereqs);
    g.host_research_eligibility =
        Arc::new(BTreeMap::from([(0, BTreeMap::from([(pike_tech(), true)]))]));
    g.host_research_quotes = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([(
            pike_tech(),
            HostResearchQuote {
                cost: Some(120.0),
                progress: Some(71.0),
            },
        )]),
    )]));
    (g, AdvancedAi::targeting(VictoryTarget::Domination), hostile)
}

#[cfg(any())]
fn short_resource_free_defender_answers_a_visible_major_land_tier() {
    let (g, ai, _) = under_pressure();
    let picked = ai.native_three_seat_defender_goal(&g, 0).unwrap();
    assert_eq!(picked.tech, pike_tech());
    assert_eq!(picked.unit, crate::name!("pikeman"));
    assert_eq!(picked.current, 28.0);
    assert_eq!(picked.threat, 55.0);
    assert!(picked.research_turns <= 11.0);
}

#[cfg(any())]
fn nowhere_to_find_or_already_somewhere_to_train_a_defender() {
    let (g, ai, hostile) = under_pressure();
    for case in 0..5 {
        let mut game = g.clone();
        match case {
            0 => {
                game.at_war.clear();
            }
            1 => {
                let pos = game.units[&hostile].pos;
                Arc::make_mut(&mut game.host_observed).remove(&pos);
            }
            2 => {
                let capital = AdvancedAi::capital_watch_city(&game, 0).unwrap();
                Arc::make_mut(&mut game.host_buildable)
                    .get_mut(&capital)
                    .unwrap()
                    .insert("unit:crossbowman".into(), HostMenuEntry::default());
            }
            3 => {
                game.host_buildable = Arc::default();
            }
            4 => {
                game.remove_unit(hostile);
                game.spawn_test_unit("pikeman", 1, NEAR);
            }
            _ => unreachable!(),
        }
        assert!(
            ai.native_three_seat_defender_goal(&game, 0).is_none(),
            "{case}"
        );
    }
}

#[cfg(any())]
fn keeps_existing_research_and_requires_a_direct_short_host_quote() {
    let (g, ai, _) = under_pressure();
    for case in 0..6 {
        let mut game = g.clone();
        match case {
            0 => game.players[0].research = Some("construction".to_string()),
            1 => {
                Arc::make_mut(&mut game.host_research_quotes)
                    .get_mut(&0)
                    .unwrap()
                    .get_mut(&pike_tech())
                    .unwrap()
                    .progress = Some(0.0);
            }
            2 => {
                game.host_research_quotes = Arc::default();
            }
            3 => {
                Arc::make_mut(&mut game.host_research_eligibility)
                    .get_mut(&0)
                    .unwrap()
                    .insert(pike_tech(), false);
            }
            4 => game.max_turns = game.turn + 5,
            5 => game.host_observed = Arc::default(),
            _ => unreachable!(),
        }
        assert!(
            ai.native_three_seat_defender_goal(&game, 0).is_none(),
            "{case}"
        );
    }
}

#[cfg(any())]
fn live_planning_seat_picks_resource_free_defender_on_general_maps_speeds_and_lanes() {
    let (mut g, mut ai, _) = under_pressure();
    g.difficulty = "emperor".into();
    g.map_script = MapScript::Continents;
    g.game_speed = GameSpeed::Quick;
    g.victory_conditions = VictoryConditions::default();
    ai.victory_target = Some(VictoryTarget::Science);
    let picked = ai
        .native_three_seat_defender_goal(&g, 0)
        .expect("live Science seat on Emperor Continents Quick answers a 27-CS gap");
    assert_eq!(picked.tech, pike_tech());
    assert_eq!(picked.unit, crate::name!("pikeman"));

    ai.set_rival_rules_frozen();
    assert!(ai.native_three_seat_defender_goal(&g, 0).is_none());
}

/// Three standing Archers and a Machinery already in reach answer the same army
/// better than Pikemen the city has still to train.
#[cfg(any())]
fn standing_archers_bound_for_crossbows_come_before_a_new_defender() {
    let (mut g, ai, _) = under_pressure();
    assert!(ai.native_three_seat_defender_goal(&g, 0).is_some());
    let machinery: Vec<_> = g.rules.tech_ancestors["machinery"]
        .iter()
        .map(|tech| Name::new(tech))
        .collect();
    g.players[0].techs.extend(machinery);
    g.players[0]
        .techs
        .extend([crate::name!("archery"), crate::name!("writing")]);
    for pos in [(15, 10), (13, 10)] {
        g.spawn_test_unit("archer", 0, pos);
    }
    Arc::make_mut(&mut g.observed_city_yield_adjustments)
        .values_mut()
        .for_each(|yields| yields.science = 40.0);
    assert_eq!(ai.standing_archers_machinery_goal(&g, 0), Some("machinery"));
    assert!(ai.native_three_seat_defender_goal(&g, 0).is_none());
}
