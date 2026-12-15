use super::super::{GrandStrategy, StrategicPlan, VictoryTarget};
use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::{HostMenuEntry, HostResearchQuote, Item};
use std::collections::BTreeMap;
use std::sync::Arc;

const TAG: &str = "duel-war-learns-the-castle-2";

/// A walled live-duel capital at peace, with nothing of the rival's in
/// sight: version 1's board without the war. Castles has 250 Science to go
/// at about 44 a turn (six turns); the rival fields 1.2 times our power.
fn walled_duel_at_peace() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new(2, 26, 20, 104312, 250, 0);
    for pid in [0, 1] {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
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
    g.turn = 130;
    g.host_observed = Arc::new(g.wdisk(home, 8).into_iter().collect());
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
                cost: Some(250.0),
                progress: Some(0.0),
            },
        )]),
    )]));
    g.observed_military_power = Arc::new(BTreeMap::from([(0, 1000.0), (1, 1200.0)]));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, city)
}

fn medieval_walls() -> Item {
    Item::Building {
        building: crate::name!("medieval_walls"),
    }
}

/// Castles learned and the host quoting the Medieval Walls at `turns`.
fn castles_learned(g: &mut Game, city: u32, turns: f64) {
    g.players[0].techs.insert(crate::name!("castles"));
    Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            Game::production_block_key(&medieval_walls()),
            HostMenuEntry {
                cost: Some(110.0),
                turns: Some(turns),
            },
        );
}

#[cfg(any())]
fn duel_war_learns_the_castle_2_is_opt_in() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.duel_war_learns_the_castle_2);
}

#[cfg(any())]
fn a_rival_engine_near_the_capital_calls_castles_at_peace() {
    let (mut g, mut ai, plan, _) = walled_duel_at_peace();
    g.spawn_test_unit("trebuchet", 1, (17, 10));
    // Off, and with version 1 alone, peace leaves the slot to the beeline.
    ai.enable_duel_war_learns_the_castle();
    ai.enable_air_surge_2();
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None);
    ai.enable_duel_war_learns_the_castle_2();
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("castles"));
}

#[cfg(any())]
fn a_party_of_two_soldiers_calls_it_and_one_does_not() {
    let (mut g, mut ai, _, _) = walled_duel_at_peace();
    ai.enable_duel_war_learns_the_castle_2();
    g.spawn_test_unit("swordsman", 1, (15, 10));
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None);
    g.spawn_test_unit("swordsman", 1, (15, 11));
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
}

#[cfg(any())]
fn a_weaker_rival_a_far_engine_or_an_unseen_one_leaves_the_slot_alone() {
    for case in ["weaker", "far", "unseen", "no reading"] {
        let (mut g, mut ai, _, _) = walled_duel_at_peace();
        ai.enable_duel_war_learns_the_castle_2();
        let engine = if case == "far" { (21, 10) } else { (17, 10) };
        g.spawn_test_unit("trebuchet", 1, engine);
        match case {
            "weaker" => {
                g.observed_military_power = Arc::new(BTreeMap::from([(0, 1000.0), (1, 900.0)]));
            }
            "unseen" => {
                g.host_observed = Arc::new(g.wdisk((11, 10), 2).into_iter().collect());
            }
            "no reading" => {
                g.observed_military_power = Arc::new(BTreeMap::new());
            }
            _ => {}
        }
        assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None, "{case}");
    }
}

#[cfg(any())]
fn at_war_version_2_reads_as_version_1() {
    let (mut g, mut ai, _, _) = walled_duel_at_peace();
    ai.enable_duel_war_learns_the_castle_2();
    g.at_war.insert((0, 1));
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
    g.observed_military_power = Arc::new(BTreeMap::from([(0, 1000.0), (1, 900.0)]));
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None);
}

#[cfg(any())]
fn the_capital_claims_its_walls_at_peace_under_the_watch() {
    let (mut g, mut ai, _, city) = walled_duel_at_peace();
    g.spawn_test_unit("trebuchet", 1, (17, 10));
    castles_learned(&mut g, city, 6.0);
    // Off, peace claims nothing.
    assert_eq!(ai.claim_native_duel_capital_wall(&mut g, 0), None);
    ai.enable_duel_war_learns_the_castle_2();
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((city, medieval_walls()))
    );
    assert_eq!(g.cities[&city].queue.first(), Some(&medieval_walls()));
}

#[cfg(any())]
fn walls_past_eight_turns_or_without_the_watch_are_not_claimed() {
    for case in ["slow", "no watch"] {
        let (mut g, mut ai, _, city) = walled_duel_at_peace();
        ai.enable_duel_war_learns_the_castle_2();
        if case != "no watch" {
            g.spawn_test_unit("trebuchet", 1, (17, 10));
        }
        castles_learned(&mut g, city, if case == "slow" { 9.0 } else { 6.0 });
        assert_eq!(ai.claim_native_duel_capital_wall(&mut g, 0), None, "{case}");
    }
}

#[cfg(any())]
fn the_limits_are_version_1_s() {
    assert_eq!(DUEL_CASTLE_2_RESEARCH_TURNS, 8.0);
    assert_eq!(DUEL_CASTLE_2_BUILD_TURNS, 8.0);
    assert_eq!(DUEL_CASTLE_2_POWER_RATIO, 1.0);
}
