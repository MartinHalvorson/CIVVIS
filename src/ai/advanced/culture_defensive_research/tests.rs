use super::*;

use crate::game::{HostMenuEntry, HostResearchQuote};
use std::collections::BTreeMap;
use std::sync::Arc;

fn native_walled_duel() -> (Game, AdvancedAi, StrategicPlan, u32, u32, u32) {
    native_walled_duel_with_city_states(0)
}

fn native_walled_duel_with_city_states(
    city_states: usize,
) -> (Game, AdvancedAi, StrategicPlan, u32, u32, u32) {
    let mut g = Game::new(2, 26, 20, 104312, 250, city_states);
    for pid in [0, 1] {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.map.clear_rivers();
    let home = (11, 10);
    g.found_city_for(0, home, None);
    let city = g.player_city_ids(0)[0];
    let center = g.cities.get_mut(&city).unwrap();
    center.buildings.push(crate::name!("walls"));
    center.wall_hp = 100;
    g.observed_city_max_wall_hp = Arc::new(BTreeMap::from([(city, 100)]));
    g.observed_city_yield_adjustments = Arc::new(BTreeMap::from([(
        city,
        crate::rules::Yields {
            production: 30.0,
            science: 44.0,
            ..Default::default()
        },
    )]));
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.turn = 94;
    g.at_war.insert((0, 1));
    g.host_observed = Arc::new(g.wdisk(home, 8).into_iter().collect());
    let gun = g.spawn_test_unit("bombard", 1, (17, 10));
    let taker = g.spawn_test_unit("warrior", 1, (15, 10));
    let castles = crate::name!("castles");
    let held: Vec<_> = g.rules.tech_ancestors[castles.as_str()]
        .iter()
        .map(|tech| Name::new(tech))
        .collect();
    g.players[0].techs.extend(held);
    g.host_research_eligibility =
        Arc::new(BTreeMap::from([(0, BTreeMap::from([(castles, true)]))]));
    g.host_research_quotes = Arc::new(BTreeMap::from([(
        0,
        BTreeMap::from([(
            castles,
            HostResearchQuote {
                cost: Some(156.0),
                progress: Some(61.0),
            },
        )]),
    )]));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (g, ai, plan, city, gun, taker)
}

fn duel_wall() -> Item {
    Item::Building {
        building: crate::name!("medieval_walls"),
    }
}

fn quote_duel_wall(g: &mut Game, cid: u32, wall_turns: f64) {
    g.players[0].techs.insert(crate::name!("castles"));
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(&duel_wall()),
            HostMenuEntry {
                cost: Some(110.0),
                turns: Some(wall_turns),
            },
        );
}

#[cfg(any())]
fn native_duel_researches_the_host_quoted_wall_tier_ahead_of_far_air() {
    let (mut g, mut ai, plan, _, _, _) = native_walled_duel();
    ai.enable_air_surge_2();
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("castles"));
}

#[cfg(any())]
fn native_duel_does_not_preempt_for_uncertain_or_slow_capital_fortifications() {
    let (g, ai, _, cid, gun, taker) = native_walled_duel();
    for case in [
        "peace",
        "unseen siege",
        "unsupported gun",
        "spent gun",
        "missing wall readback",
        "missing quote",
        "not legal",
        "cannot build in time",
        "score almost due",
        "another lobby",
        "non-native",
        "already researching",
    ] {
        let mut board = g.clone();
        match case {
            "peace" => board.at_war.clear(),
            "unseen siege" => {
                let tile = board.units[&gun].pos;
                Arc::make_mut(&mut board.host_observed).remove(&tile);
            }
            "unsupported gun" => board.remove_unit(taker),
            "spent gun" => board.units.get_mut(&gun).unwrap().hp = 17,
            "missing wall readback" => Arc::make_mut(&mut board.observed_city_max_wall_hp).clear(),
            "missing quote" => Arc::make_mut(&mut board.host_research_quotes).clear(),
            "not legal" => {
                Arc::make_mut(&mut board.host_research_eligibility)
                    .get_mut(&0)
                    .unwrap()
                    .insert(crate::name!("castles"), false);
            }
            "cannot build in time" => {
                Arc::make_mut(&mut board.observed_city_yield_adjustments)
                    .get_mut(&cid)
                    .unwrap()
                    .production = 0.0;
            }
            "score almost due" => board.max_turns = board.turn + 2,
            "another lobby" => board.victory_conditions.science = true,
            "non-native" => board.host_observed = Arc::new(Default::default()),
            "already researching" => board.players[0].research = Some("machinery".into()),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.native_duel_capital_wall_research(&board, 0),
            None,
            "{case}"
        );
    }
}

#[cfg(any())]
fn a_near_parity_duel_needs_the_gun_close_to_range() {
    let (mut g, ai, _, _, gun, _) = native_walled_duel();
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 100.0), (1, 120.0)]);
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None);
    g.remove_unit(gun);
    g.spawn_test_unit("bombard", 1, (14, 10));
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
}

#[cfg(any())]
fn a_close_siege_interrupts_only_banked_research_with_time_left() {
    let (mut g, ai, plan, _, gun, _) = native_walled_duel();
    let castles = crate::name!("castles");
    let radio = crate::name!("radio");
    g.players[0].research = Some(radio.to_string());
    g.players[0].research_progress = 140.0;
    Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .insert(
            radio,
            HostResearchQuote {
                cost: Some(340.0),
                progress: Some(140.0),
            },
        );
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        None,
        "the farther watch only fills an idle research slot"
    );
    g.remove_unit(gun);
    g.spawn_test_unit("artillery", 1, (13, 10));
    let mut near_completion = g.clone();
    near_completion.players[0].research_progress = 310.0;
    Arc::make_mut(&mut near_completion.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .get_mut(&radio)
        .unwrap()
        .progress = Some(310.0);
    ai.advanced_research(&mut near_completion, 0, &plan);
    assert_eq!(
        near_completion.players[0].research.as_deref(),
        Some("radio")
    );
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), Some(castles));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("castles"));
    assert_eq!(g.host_research_quotes[&0][&radio].progress, Some(140.0));
    assert_eq!(g.players[0].research_progress, 61.0);
}

#[cfg(any())]
fn closing_battery_and_mobile_escort_give_the_wall_a_head_start() {
    let (mut g, ai, plan, city, gun, taker) = native_walled_duel();
    g.remove_unit(gun);
    g.remove_unit(taker);
    let center = g.cities[&city].pos;
    g.host_observed = Arc::new(g.wdisk(center, 10).into_iter().collect());
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 900.0), (1, 1300.0)]);
    g.players[0].research = Some("radio".into());
    g.players[0].research_progress = 140.0;
    Arc::make_mut(&mut g.host_research_quotes)
        .get_mut(&0)
        .unwrap()
        .insert(
            crate::name!("radio"),
            HostResearchQuote {
                cost: Some(340.0),
                progress: Some(140.0),
            },
        );
    g.spawn_test_unit("artillery", 1, (16, 10));
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None);
    g.spawn_test_unit("artillery", 1, (16, 11));
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        None,
        "even a battery needs a credible city taker"
    );
    g.spawn_test_unit("tank", 1, (20, 9));
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("castles"));
}

fn native_armored_approach() -> (Game, AdvancedAi, u32, [u32; 2]) {
    let (mut g, ai, _, city, gun, taker) = native_walled_duel();
    g.remove_unit(gun);
    g.remove_unit(taker);
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.observed_military_power = Arc::new(BTreeMap::from([(0, 953.0), (1, 1551.0)]));
    g.observed_city_strength = Arc::new(BTreeMap::from([(city, 76.0)]));
    let armor = [
        g.spawn_test_unit("tank", 1, (14, 10)),
        g.spawn_test_unit("tank", 1, (15, 10)),
    ];
    (g, ai, city, armor)
}

fn native_prewar_armor() -> (Game, AdvancedAi, u32, usize, [u32; 4]) {
    let (mut g, ai, _, city, gun, taker) = native_walled_duel_with_city_states(1);
    for unit in [gun, taker] {
        g.remove_unit(unit);
    }
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.at_war.clear();
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    let minor = 2;
    g.found_city_for(minor, (19, 10), None);
    let minor_city = g.city_at((19, 10)).unwrap();
    g.players[minor].civics.insert(crate::name!("early_empire"));
    g.players[1].envoys.push((minor, 5));
    let column = [(16, 10), (17, 10), (17, 9), (18, 9)].map(|pos| {
        g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(minor_city);
        g.spawn_test_unit("cuirassier", 1, pos)
    });
    g.observed_city_strength = Arc::new(BTreeMap::from([(city, 46.0)]));
    g.observed_military_power = Arc::new(BTreeMap::from([(0, 970.0), (1, 791.0)]));
    g.host_observed = Arc::new(g.wdisk(g.cities[&city].pos, 8).into_iter().collect());
    quote_duel_wall(&mut g, city, 4.0);
    (g, ai, city, minor, column)
}

#[cfg(any())]
fn a_host_quoted_prewar_wall_uses_the_allied_column_route_not_global_power() {
    let (mut g, ai, city, _, column) = native_prewar_armor();
    assert_eq!(
        ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, None),
        Some((city, duel_wall()))
    );
    // Verified started construction should finish even after the visible
    // column leaves, rather than repeatedly reconsidering the same wall.
    g.cities.get_mut(&city).unwrap().production = 20.0;
    for unit in column {
        g.remove_unit(unit);
    }
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((city, duel_wall()))
    );
}

#[cfg(any())]
fn prewar_armor_does_not_replace_a_queue_or_anticipate_unobserved_hostilities() {
    let (g, ai, city, minor, column) = native_prewar_armor();
    for case in [
        "rival not suzerain",
        "three cavalry",
        "unobserved cavalry",
        "friendly",
        "paid university",
        "wall slower than four turns",
        "another difficulty",
    ] {
        let mut board = g.clone();
        match case {
            "rival not suzerain" => board.players[1].envoys.retain(|&(pid, _)| pid != minor),
            "three cavalry" => {
                board.remove_unit(column[3]);
            }
            "unobserved cavalry" => {
                let pos = board.units[&column[3]].pos;
                Arc::make_mut(&mut board.host_observed).remove(&pos);
            }
            "friendly" => {
                board.players[1]
                    .observed_diplomatic_state
                    .insert(0, "FRIENDLY".into());
            }
            "paid university" => {
                let home = board.cities.get_mut(&city).unwrap();
                home.queue.push(Item::Building {
                    building: crate::name!("university"),
                });
                home.production = 78.0;
            }
            "wall slower than four turns" => quote_duel_wall(&mut board, city, 5.0),
            "another difficulty" => board.difficulty = "immortal".into(),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.claim_native_duel_capital_wall(&mut board, 0),
            None,
            "{case}"
        );
    }
}

#[cfg(any())]
fn a_native_armor_column_can_unlock_and_claim_the_quick_wall_without_a_gun() {
    let (mut g, ai, city, armor) = native_armored_approach();
    assert!(!AdvancedAi::native_duel_capital_column(&g, city, false));
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
    assert_eq!(ai.claim_native_duel_capital_wall(&mut g, 0), None);
    quote_duel_wall(&mut g, city, 2.0);
    assert_eq!(
        ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, None),
        Some((city, duel_wall()))
    );
    assert_eq!(g.cities[&city].queue.first(), Some(&duel_wall()));

    // The confirmed wall's investment remains protected even once the column
    // is out of the export. No need to re-discover the same threat every turn.
    g.cities.get_mut(&city).unwrap().production = 52.0;
    for unit in armor {
        g.remove_unit(unit);
    }
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((city, duel_wall()))
    );
}

#[cfg(any())]
fn an_armor_warning_needs_real_reachable_local_superiority_and_a_legal_quote() {
    let (mut g, ai, city, armor) = native_armored_approach();
    quote_duel_wall(&mut g, city, 2.0);
    for case in [
        "one tank",
        "hidden tank",
        "wounded tank",
        "further tank",
        "water gap",
        "strong capital",
        "parity",
        "missing native power",
        "peace",
        "other difficulty",
        "other map",
        "without a quote",
        "slow wall",
    ] {
        let mut board = g.clone();
        match case {
            "one tank" => board.remove_unit(armor[1]),
            "hidden tank" => {
                let tile = board.units[&armor[1]].pos;
                Arc::make_mut(&mut board.host_observed).remove(&tile);
            }
            "wounded tank" => board.units.get_mut(&armor[1]).unwrap().hp = 69,
            "further tank" => {
                board.remove_unit(armor[1]);
                board.spawn_test_unit("tank", 1, (16, 10));
            }
            "water gap" => {
                let center = board.cities[&city].pos;
                for tile in board.wdisk(center, 1).into_iter().filter(|p| *p != center) {
                    board.map.tiles.get_mut(&tile).unwrap().terrain = crate::name!("coast");
                }
            }
            "strong capital" => {
                Arc::make_mut(&mut board.observed_city_strength).insert(city, 105.0);
            }
            "parity" => {
                Arc::make_mut(&mut board.observed_military_power).insert(1, 1050.0);
            }
            "missing native power" => Arc::make_mut(&mut board.observed_military_power).clear(),
            "peace" => board.at_war.clear(),
            "other difficulty" => board.difficulty = "immortal".into(),
            "other map" => board.map_script = crate::setup::MapScript::Continents,
            "without a quote" => Arc::make_mut(&mut board.host_buildable).clear(),
            "slow wall" => quote_duel_wall(&mut board, city, 5.0),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.claim_native_duel_capital_wall(&mut board, 0),
            None,
            "{case}"
        );
    }
}

#[cfg(any())]
fn the_armored_opening_does_not_throw_away_a_paid_faster_defender() {
    let (mut g, ai, city, _) = native_armored_approach();
    quote_duel_wall(&mut g, city, 2.0);
    let counter = Item::Unit {
        unit: crate::name!("pike_and_shot"),
    };
    g.players[0].techs.insert(crate::name!("metal_casting"));
    {
        let c = g.cities.get_mut(&city).unwrap();
        c.queue = vec![counter.clone()];
        c.production = 80.0;
    }
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&city)
        .unwrap()
        .insert(
            Game::production_block_key(&counter),
            HostMenuEntry {
                cost: Some(125.0),
                turns: Some(2.0),
            },
        );
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((city, counter.clone()))
    );
    assert_eq!(
        g.cities[&city].queue.first(),
        Some(&counter),
        "the paid unit takes no longer than the quoted wall"
    );
}

#[cfg(any())]
fn native_duel_builds_only_a_quick_quoted_wall_and_keeps_started_work() {
    let (mut g, ai, _, cid, gun, _) = native_walled_duel();
    assert!(ai.claim_native_duel_capital_wall(&mut g, 0).is_none());
    quote_duel_wall(&mut g, cid, 8.0);
    assert!(ai.claim_native_duel_capital_wall(&mut g, 0).is_none());
    quote_duel_wall(&mut g, cid, 3.0);
    let control = g.clone();
    assert_eq!(
        ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, None),
        Some((cid, duel_wall()))
    );
    assert_eq!(g.cities[&cid].queue.first(), Some(&duel_wall()));
    g.cities.get_mut(&cid).unwrap().production = 20.0;
    g.remove_unit(gun);
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((cid, duel_wall()))
    );

    let mut g = control;
    let archer = Item::Unit {
        unit: crate::name!("archer"),
    };
    g.players[0].techs.insert(crate::name!("archery"));
    {
        let c = g.cities.get_mut(&cid).unwrap();
        c.queue = vec![archer.clone()];
        c.production = 12.0;
    }
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .insert(
            Game::production_block_key(&archer),
            HostMenuEntry {
                cost: Some(30.0),
                turns: Some(1.0),
            },
        );
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((cid, archer.clone()))
    );
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .get_mut(&Game::production_block_key(&archer))
        .unwrap()
        .turns = None;
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((cid, archer))
    );
}

fn native_truce_with_lost_frontier() -> (Game, AdvancedAi, u32, u32) {
    let (mut g, ai, _, capital, gun, guard) = native_walled_duel();
    g.at_war.clear();
    g.remove_unit(gun);
    g.remove_unit(guard);
    let taken = g.found_city_for(1, (15, 10), None);
    g.cities.get_mut(&taken).unwrap().original_owner = 0;
    Arc::make_mut(&mut g.host_observed).remove(&(15, 10));
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".to_owned());
    g.observed_military_power = Arc::new(BTreeMap::from([(0, 308.0), (1, 552.0)]));
    (g, ai, capital, taken)
}

#[cfg(any())]
fn native_truce_uses_the_quoted_wall_window_after_a_nearby_city_is_lost() {
    let (mut g, ai, cid, _) = native_truce_with_lost_frontier();
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
    assert!(ai.claim_native_duel_capital_wall(&mut g, 0).is_none());
    quote_duel_wall(&mut g, cid, 5.0);
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((cid, duel_wall()))
    );
    assert_eq!(g.cities[&cid].queue.first(), Some(&duel_wall()));
}

#[cfg(any())]
fn native_truce_requires_actual_lost_frontier_and_host_strength() {
    let (g, ai, _, taken) = native_truce_with_lost_frontier();
    for case in [
        "founded by opponent",
        "no live board",
        "far",
        "friendly",
        "near parity",
        "no quote",
    ] {
        let mut board = g.clone();
        match case {
            "founded by opponent" => board.cities.get_mut(&taken).unwrap().original_owner = 1,
            "no live board" => board.host_observed = Arc::default(),
            "far" => board.cities.get_mut(&taken).unwrap().pos = (18, 10),
            "friendly" => {
                board.players[1]
                    .observed_diplomatic_state
                    .insert(0, "FRIENDLY".to_owned());
            }
            "near parity" => {
                Arc::make_mut(&mut board.observed_military_power).insert(1, 400.0);
            }
            "no quote" => board.host_research_quotes = Arc::default(),
            _ => unreachable!(),
        }
        assert_eq!(
            ai.native_duel_capital_wall_research(&board, 0),
            None,
            "{case}"
        );
    }
}

#[cfg(any())]
fn native_truce_wall_leaves_a_paid_defender_its_queue() {
    let (mut g, ai, cid, _) = native_truce_with_lost_frontier();
    quote_duel_wall(&mut g, cid, 4.0);
    let defender = Item::Unit {
        unit: crate::name!("archer"),
    };
    g.players[0].techs.insert(crate::name!("archery"));
    {
        let c = g.cities.get_mut(&cid).unwrap();
        c.queue = vec![defender.clone()];
        c.production = 12.0;
    }
    Arc::make_mut(&mut g.host_buildable)
        .get_mut(&cid)
        .unwrap()
        .insert(
            Game::production_block_key(&defender),
            HostMenuEntry {
                cost: Some(30.0),
                turns: Some(3.0),
            },
        );
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((cid, defender))
    );
}

fn threatened_culture() -> (Game, StrategicPlan) {
    let mut g = Game::new(2, 24, 16, 774_4071, 250, 0);
    g.players[0].civ = "Greece".to_string();
    let home = g.units[&g.player_unit_ids(0)[0]].pos;
    g.found_city_for(0, home, None);
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    g.spawn_test_unit("hoplite", 0, home);
    g.spawn_test_unit("hoplite", 0, home);
    g.players[0]
        .techs
        .extend([crate::name!("mining"), crate::name!("bronze_working")]);
    g.at_war.insert((0, 1));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: Some(g.player_city_ids(0)[0]),
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (g, plan)
}

#[cfg(any())]
fn besieged_culture_unlocks_walls_before_pikeman_prerequisites() {
    let (mut g, plan) = threatened_culture();
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0).as_deref(),
        Some("military_tactics")
    );
    g.players[0].research = None;
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("masonry"));
    g.players[0].techs.insert(crate::name!("masonry"));
    assert!(g.can_produce(
        0,
        plan.threatened_city.unwrap(),
        &crate::game::Item::Building {
            building: crate::name!("walls"),
        }
    ));
    g.players[0].research = None;
    ai.advanced_research(&mut g, 0, &plan);
    assert_ne!(g.players[0].research.as_deref(), Some("masonry"));
}

#[cfg(any())]
fn wall_unlock_requires_an_unwalled_culture_city_in_a_defensive_war() {
    let (mut g, mut plan) = threatened_culture();
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_some());
    assert!(AdvancedAi::targeting(VictoryTarget::Science)
        .defensive_walls_research_goal(&g, 0, &plan)
        .is_none());
    plan.strategy = GrandStrategy::Expansion;
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_none());
    plan.strategy = GrandStrategy::Recovery;
    let city = plan.threatened_city.take().unwrap();
    // A power-deficit recovery is the warning; the city need not already
    // be in the attacker's one-turn capture radius.
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_some());
    plan.threatened_city = Some(city);
    g.at_war.clear();
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_none());
    g.at_war.insert((0, 1));
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_none());
}

fn exposed_domination() -> (Game, StrategicPlan, u32) {
    let (mut g, mut plan) = threatened_culture();
    plan.strategy = GrandStrategy::Expansion;
    plan.threatened_city = None;
    g.players[1].is_barbarian = true;
    let city = g.player_city_ids(0)[0];
    let center = g.cities[&city].pos;
    let near = g
        .nbrs(center)
        .into_iter()
        .find(|p| {
            g.map
                .get(*p)
                .is_some_and(|t| g.rules.is_passable(t) && !g.rules.is_water(t))
        })
        .unwrap();
    let attacker = g.spawn_test_unit("knight", 1, near);
    let visible = g.player_vision_frame(0);
    assert!(AdvancedAi::imminent_city_attack(&g, 0, city, &visible));
    (g, plan, attacker)
}

#[cfg(any())]
fn exposed_domination_unlocks_walls_before_waiting_for_damage_or_recovery() {
    let (mut g, plan, _) = exposed_domination();
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_eq!(g.cities[&g.player_city_ids(0)[0]].hp, 200);
    g.players[0].research = None;
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("masonry"));
}

#[cfg(any())]
fn domination_recovery_keeps_the_existing_major_war_wall_unlock() {
    let (g, plan) = threatened_culture();
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_eq!(
        ai.defensive_walls_research_goal(&g, 0, &plan),
        Some(crate::name!("masonry"))
    );
}

#[cfg(any())]
fn domination_wall_warning_requires_visible_competitive_attack_on_unwalled_city() {
    let (mut g, plan, attacker) = exposed_domination();
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let city = g.player_city_ids(0)[0];
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_some());
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_none());
    g.cities.get_mut(&city).unwrap().buildings.clear();
    g.remove_unit(attacker);
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_none());
}

#[cfg(any())]
fn defensive_wall_goal_does_not_discard_in_progress_research() {
    let (mut g, plan, _) = exposed_domination();
    g.players[0].research = Some("iron_working".into());
    g.players[0].research_progress = 17.0;
    AdvancedAi::targeting(VictoryTarget::Domination).advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("iron_working"));
    assert_eq!(g.players[0].research_progress, 17.0);
}

#[cfg(any())]
fn weak_or_distant_hostile_does_not_force_wall_research() {
    let (mut g, plan, attacker) = exposed_domination();
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let near = g.units[&attacker].pos;
    g.remove_unit(attacker);
    let weak = g.spawn_test_unit("scout", 1, near);
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_none());
    g.remove_unit(weak);
    let center = g.cities[&g.player_city_ids(0)[0]].pos;
    let far = *g
        .map
        .tiles
        .keys()
        .find(|p| g.wdist(center, **p) > 8)
        .unwrap();
    g.spawn_test_unit("knight", 1, far);
    assert!(ai.defensive_walls_research_goal(&g, 0, &plan).is_none());
}

#[cfg(any())]
fn reachable_approach_warns_before_the_one_turn_attack_envelope() {
    let (mut g, plan, attacker) = exposed_domination();
    let city = g.player_city_ids(0)[0];
    let center = g.cities[&city].pos;
    g.remove_unit(attacker);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = Some(crate::name!("forest"));
    }
    let approach = *g
        .map
        .tiles
        .keys()
        .find(|p| g.wdist(center, **p) == 3)
        .unwrap();
    let attacker = g.spawn_test_unit("knight", 1, approach);
    let observer = g
        .nbrs(approach)
        .into_iter()
        .find(|p| g.wdist(center, *p) > 3)
        .unwrap();
    g.spawn_test_unit("scout", 0, observer);
    let visible = g.player_vision_frame(0);
    assert!(g.sees(&visible, approach));
    assert!(g.unit_visible_to(attacker, 0));
    assert!(
        crate::game::effective_strength(
            g.unit_strength(&g.units[&attacker], false),
            g.units[&attacker].hp
        ) >= g.city_strength(city) * IMMINENT_ATTACK_STRENGTH_RATIO
    );
    assert!(!AdvancedAi::imminent_city_attack(&g, 0, city, &visible));
    assert!(g
        .route_distance(attacker, center, 1)
        .is_some_and(|steps| steps <= 4));
    assert_eq!(
        AdvancedAi::targeting(VictoryTarget::Domination)
            .defensive_walls_research_goal(&g, 0, &plan),
        Some(crate::name!("masonry"))
    );
}

fn exposed_queue() -> (Game, AdvancedAi, u32, u32) {
    let (mut g, _, attacker) = exposed_domination();
    g.players[1].is_barbarian = false;
    g.players[0].techs.insert(crate::name!("masonry"));
    let city = g.player_city_ids(0)[0];
    g.cities.get_mut(&city).unwrap().queue = vec![crate::game::Item::Building {
        building: crate::name!("monument"),
    }];
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.base.garrison_under_fire = true;
    (g, ai, city, attacker)
}

#[cfg(any())]
fn exposed_domination_queue_defends_without_being_the_named_threat() {
    let (mut g, ai, city, _) = exposed_queue();
    let claim = ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, None);
    assert_eq!(claim.as_ref().map(|(city, _)| *city), Some(city));
    assert!(AdvancedAi::active_queue_answers_siege(
        &g,
        &g.cities[&city].queue[0]
    ));
}

#[cfg(any())]
fn walled_original_capital_recruits_before_a_stronger_visible_attacker_arrives() {
    let (mut g, ai, city, old_attacker) = exposed_queue();
    g.remove_unit(old_attacker);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let center = g.cities[&city].pos;
    let approach = *g
        .map
        .tiles
        .keys()
        .find(|pos| g.wdist(center, **pos) == 5)
        .unwrap();
    let attacker = g.spawn_test_unit("knight", 1, approach);
    let observer = g.nbrs(approach)[0];
    g.spawn_test_unit("scout", 0, observer);
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    let full_walls = g.city_max_wall_hp(&g.cities[&city]);
    g.cities.get_mut(&city).unwrap().wall_hp = full_walls;
    assert!(g.cities[&city].is_capital);
    assert_eq!(g.cities[&city].wall_hp, full_walls);
    let visible = g.player_vision_frame(0);
    assert!(g.unit_visible_to(attacker, 0));
    assert!(g
        .route_distance(attacker, center, 1)
        .is_some_and(|steps| steps <= 6));
    assert!(AdvancedAi::strong_attacker_approaches_city(
        &g, 0, city, &visible, 6
    ));
    assert!(!AdvancedAi::strong_attacker_approaches_city(
        &g, 0, city, &visible, 4
    ));
    let claim = ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, None);
    assert_eq!(claim.as_ref().map(|(cid, _)| *cid), Some(city));
    assert!(matches!(
        g.cities[&city].queue.first(),
        Some(crate::game::Item::Unit { .. })
    ));
}

#[cfg(any())]
fn exposed_queue_requires_a_strong_enemy_in_an_active_major_war() {
    let (mut g, ai, city, attacker) = exposed_queue();
    g.at_war.clear();
    assert!(ai
        .redirect_unsafe_city_queue_for_defense(&mut g, 0, None)
        .is_none());
    g.at_war.insert((0, 1));
    let near = g.units[&attacker].pos;
    g.remove_unit(attacker);
    g.spawn_test_unit("scout", 1, near);
    assert!(ai
        .redirect_unsafe_city_queue_for_defense(&mut g, 0, None)
        .is_none());
    assert_eq!(
        g.cities[&city].queue[0],
        crate::game::Item::Building {
            building: crate::name!("monument")
        }
    );
}

#[cfg(any())]
fn exposed_queue_does_not_retask_a_walled_noncapital_or_non_domination_city() {
    let (mut g, mut ai, city, _) = exposed_queue();
    ai.victory_target = Some(VictoryTarget::Science);
    assert!(ai
        .redirect_unsafe_city_queue_for_defense(&mut g, 0, None)
        .is_none());
    ai.victory_target = Some(VictoryTarget::Domination);
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    // This control represents intact walls, not outer defenses already
    // destroyed by the adjacent attacker.
    let full_walls = g.city_max_wall_hp(&g.cities[&city]);
    g.cities.get_mut(&city).unwrap().wall_hp = full_walls;
    g.cities.get_mut(&city).unwrap().is_capital = false;
    assert!(ai
        .redirect_unsafe_city_queue_for_defense(&mut g, 0, None)
        .is_none());
}

/// The rival's army does not turn back when a quiet duel moves our target
/// from Domination to Score, so the exposed city keeps its early warning.
#[cfg(any())]
fn a_duel_that_turned_to_the_tally_still_warns_an_exposed_city() {
    let (mut g, mut ai, city, _) = exposed_queue();
    ai.retarget(VictoryTarget::Score);
    assert!(
        ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, None)
            .is_none(),
        "another victory is open"
    );
    let lobby = &mut g.victory_conditions;
    (lobby.domination, lobby.score) = (true, true);
    (lobby.science, lobby.culture) = (false, false);
    (lobby.religious, lobby.diplomatic) = (false, false);
    let claim = ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, None);
    assert_eq!(claim.map(|(claimed, _)| claimed), Some(city));
    assert!(AdvancedAi::active_queue_answers_siege(
        &g,
        &g.cities[&city].queue[0]
    ));
}
