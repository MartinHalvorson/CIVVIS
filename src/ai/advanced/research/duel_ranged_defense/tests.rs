use super::*;
use crate::game::{HostResearchQuote, VictoryConditions};
use crate::rules::Yields;
use std::{collections::BTreeMap, sync::Arc};

const HOME: crate::Pos = (14, 10);
fn tech() -> Name {
    crate::name!("machinery")
}
fn incumbent() -> Name {
    crate::name!("military_tactics")
}

fn native_peacetime_column() -> (Game, AdvancedAi, StrategicPlan, u32, u32, u32) {
    column_among(2)
}

fn column_among(majors: usize) -> (Game, AdvancedAi, StrategicPlan, u32, u32, u32) {
    let mut g = Game::new(majors, 38, 24, 104312, 250, 0);
    for pid in 0..majors {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    g.found_city_for(0, HOME, None);
    let city = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.observed_city_yield_adjustments = Arc::new(BTreeMap::from([(
        city,
        Yields {
            science: 22.0,
            ..Default::default()
        },
    )]));
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.turn = 90;
    g.host_observed = Arc::new(g.wdisk(HOME, WATCH_TILES).into_iter().collect());
    let gun = g.spawn_test_unit("field_cannon", 1, (20, 10));
    let taker = g.spawn_test_unit("musketman", 1, (19, 10));
    let first = g.spawn_test_unit("archer", 0, (13, 10));
    for tile in [(14, 10), (15, 10)] {
        g.spawn_test_unit("archer", 0, tile);
    }
    let held: Vec<_> = g.rules.tech_ancestors[tech().as_str()]
        .iter()
        .map(|tech| Name::new(tech))
        .collect();
    g.players[0].techs.extend(held);
    g.players[0].techs.insert(crate::name!("masonry"));
    g.players[0].gold = 149.0;
    g.players[0].research = Some(incumbent().to_string());
    g.players[0].research_progress = 70.0;
    g.host_research_eligibility = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([(tech(), true), (incumbent(), true)]),
    )]));
    g.host_research_quotes = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([
            (
                tech(),
                HostResearchQuote {
                    cost: Some(120.0),
                    progress: Some(71.0),
                },
            ),
            (
                incumbent(),
                HostResearchQuote {
                    cost: Some(120.0),
                    progress: Some(70.0),
                },
            ),
        ]),
    )]));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, ai, plan, gun, taker, first)
}

#[cfg(any())]
fn a_visible_prewar_column_prompts_the_short_native_archer_upgrade() {
    let (mut g, ai, plan, _, _, _) = native_peacetime_column();
    assert!(!g.is_at_war(0, 1));
    assert_eq!(ai.native_duel_ranged_defense_goal(&g, 0), Some(tech()));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some(tech().as_str()));
    assert_eq!(g.players[0].research_progress, 71.0);
    assert_eq!(g.host_remaining_research_cost(0, incumbent()), Some(50.0));
    assert_eq!(ai.native_duel_ranged_defense_goal(&g, 0), None);
}

#[cfg(any())]
fn nubias_pitati_line_prompts_research_at_its_own_upgrade_price() {
    let (mut g, ai, plan, _, _, _) = native_peacetime_column();
    g.players[0].civ = "Nubia".to_string();
    for id in g.player_unit_ids(0) {
        let pos = g.units[&id].pos;
        g.remove_unit(id);
        g.spawn_test_unit("pitati_archer", 0, pos);
    }
    let target = crate::name!("crossbowman");
    let (pitati_gold, resources) = g
        .unit_upgrade_price_to(0, crate::name!("pitati_archer"), target)
        .unwrap();
    let (archer_gold, _) = g
        .unit_upgrade_price_to(0, crate::name!("archer"), target)
        .unwrap();
    assert_eq!(resources, 0.0);
    assert!(pitati_gold < archer_gold);
    g.players[0].gold = pitati_gold - 1.0;
    assert_eq!(ai.native_duel_ranged_defense_goal(&g, 0), None);

    // Enough for Nubia's actual Archer successor, not a generic Archer.
    g.players[0].gold = pitati_gold;
    assert_eq!(ai.native_duel_ranged_defense_goal(&g, 0), Some(tech()));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some(tech().as_str()));
    assert_eq!(g.host_remaining_research_cost(0, incumbent()), Some(50.0));
}

#[cfg(any())]
fn ordinary_or_unfunded_research_and_a_near_complete_incumbent_keep_the_slot() {
    let (g, base_ai, _, _, _, _) = native_peacetime_column();
    for variant in 0..7 {
        let mut g = g.clone();
        let mut ai = base_ai.clone();
        match variant {
            0 => g.host_observed = Arc::default(),
            1 => {
                g.victory_conditions.science = true;
                ai.set_rival_rules_frozen();
            }
            2 => g.players[0].gold = 20.0,
            3 => {
                Arc::make_mut(&mut g.host_research_quotes)
                    .get_mut(&0)
                    .unwrap()
                    .get_mut(&incumbent())
                    .unwrap()
                    .progress = Some(109.0)
            }
            4 => {
                Arc::make_mut(&mut g.host_research_quotes)
                    .get_mut(&0)
                    .unwrap()
                    .get_mut(&tech())
                    .unwrap()
                    .progress = Some(0.0)
            }
            5 => {
                *Arc::make_mut(&mut g.host_research_eligibility)
                    .get_mut(&0)
                    .unwrap()
                    .get_mut(&tech())
                    .unwrap() = false
            }
            _ => {
                g.players[0].friends_until.insert(1, 111);
            }
        }
        assert_eq!(
            ai.native_duel_ranged_defense_goal(&g, 0),
            None,
            "variant {variant}"
        );
    }
}

#[cfg(any())]
fn live_planning_seat_prompts_archer_upgrade_on_general_speeds_and_rules() {
    let (mut g, mut ai, _, _, _, _) = native_peacetime_column();
    g.game_speed = crate::setup::GameSpeed::Quick;
    g.players[0].gold = 250.0;
    g.victory_conditions = VictoryConditions::default();
    ai.victory_target = Some(VictoryTarget::Science);
    assert_eq!(ai.native_duel_ranged_defense_goal(&g, 0), Some(tech()));

    ai.set_rival_rules_frozen();
    assert_eq!(ai.native_duel_ranged_defense_goal(&g, 0), None);
}

#[cfg(any())]
fn faraway_hidden_unsupported_or_unanswerable_columns_do_not_interrupt() {
    let (g, ai, _, gun, taker, first) = native_peacetime_column();
    for variant in 0..4 {
        let mut g = g.clone();
        match variant {
            0 => g.units.get_mut(&gun).unwrap().pos = (27, 12),
            1 => {
                let pos = g.units[&gun].pos;
                Arc::make_mut(&mut g.host_observed).remove(&pos);
            }
            2 => g.remove_unit(taker),
            _ => g.remove_unit(first),
        }
        assert_eq!(
            ai.native_duel_ranged_defense_goal(&g, 0),
            None,
            "variant {variant}"
        );
    }
}

/// `stalled-conquest-takes-science` moves a quiet duel to Score, and a seat
/// dealt a victory this lobby lacks holds no live target. The capital still
/// decides the game.
#[cfg(any())]
fn the_archer_upgrade_is_researched_whatever_the_seat_aims_at() {
    let (g, mut ai, _, _, _, _) = native_peacetime_column();
    for target in [
        Some(VictoryTarget::Score),
        Some(VictoryTarget::Science),
        None,
    ] {
        ai.victory_target = target;
        assert_eq!(
            ai.native_duel_ranged_defense_goal(&g, 0),
            Some(tech()),
            "{target:?}"
        );
    }
}

/// Among three civilizations the same column may be a neighbour's garrison: it
/// interrupts research once its owner is hostile and no treaty holds it.
#[cfg(any())]
fn a_peaceful_neighbours_border_garrison_does_not_interrupt() {
    let (mut g, ai, _, _, _, _) = column_among(3);
    assert_eq!(crate::mirror::modeled_major_player_count(&g), 3);
    assert_eq!(ai.native_duel_ranged_defense_goal(&g, 0), None);

    g.players[1]
        .observed_diplomatic_state
        .insert(0, "DENOUNCED".into());
    assert_eq!(ai.native_duel_ranged_defense_goal(&g, 0), Some(tech()));
    g.peace_treaties.insert((0, 1), g.turn + 5);
    assert_eq!(ai.native_duel_ranged_defense_goal(&g, 0), None);
}
