use super::super::{GrandStrategy, StrategicPlan, VictoryTarget};
use super::*;
use crate::game::HostResearchQuote;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A walled duel capital at war, with no siege gun or armour in sight: the
/// board the stock duel wall goal waits on. Castles has `left` Science to go
/// at about 44 a turn; the rival fields 4.2 times our power.
fn walled_duel_at_war(left: f64) -> (Game, AdvancedAi, StrategicPlan) {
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
    g.turn = 94;
    g.at_war.insert((0, 1));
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
                cost: Some(left),
                progress: Some(0.0),
            },
        )]),
    )]));
    g.observed_military_power = Arc::new(BTreeMap::from([(0, 100.0), (1, 420.0)]));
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
    (g, ai, plan)
}

#[cfg(any())]
fn off_the_stock_goal_waits_for_a_gun_in_sight() {
    // Three turns away (the stock limit) and six: neither is taken without a
    // siege column in sight.
    for left in [95.0, 250.0] {
        let (g, ai, _) = walled_duel_at_war(left);
        assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None, "{left}");
    }
}

#[cfg(any())]
fn a_stronger_rival_at_war_calls_castles_six_turns_out() {
    let (mut g, mut ai, plan) = walled_duel_at_war(250.0);
    ai.enable_duel_war_learns_the_castle();
    ai.enable_air_surge_2();
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("castles"));
}

#[cfg(any())]
fn castles_past_the_reach_still_waits() {
    let (g, mut ai, _) = walled_duel_at_war(600.0);
    ai.enable_duel_war_learns_the_castle();
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None);
}

#[cfg(any())]
fn a_weaker_rival_peace_or_no_reading_leaves_the_slot_alone() {
    for case in ["weaker", "peace", "no reading"] {
        let (mut g, mut ai, _) = walled_duel_at_war(250.0);
        ai.enable_duel_war_learns_the_castle();
        match case {
            "weaker" => {
                g.observed_military_power = Arc::new(BTreeMap::from([(0, 100.0), (1, 80.0)]));
            }
            "peace" => {
                g.at_war.clear();
            }
            _ => {
                g.observed_military_power = Arc::new(BTreeMap::new());
            }
        }
        assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None, "{case}");
    }
}

#[cfg(any())]
fn a_known_castles_asks_for_nothing() {
    let (mut g, mut ai, _) = walled_duel_at_war(250.0);
    ai.enable_duel_war_learns_the_castle();
    g.players[0].techs.insert(crate::name!("castles"));
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None);
}
