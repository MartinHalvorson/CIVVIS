use super::super::{GrandStrategy, StrategicPlan, VictoryTarget};
use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::Ai;
use crate::game::{HostMenuEntry, HostResearchQuote};
use crate::reasoning::Journal;
use std::collections::BTreeMap;
use std::sync::Arc;

const TAG: &str = "duel-war-learns-the-castle-3";

/// Version 2's board: a walled live-duel capital at peace with nothing of
/// the rival's in sight. Castles has 250 Science to go at about 44 a turn
/// (six turns); the rival fields 1.2 times our power.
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
    quote_research(&mut g, castles, 250.0);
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

/// The host lists `tech` as researchable with `cost` Science to go.
fn quote_research(g: &mut Game, tech: Name, cost: f64) {
    Arc::make_mut(&mut g.host_research_eligibility)
        .entry(0)
        .or_default()
        .insert(tech, true);
    Arc::make_mut(&mut g.host_research_quotes)
        .entry(0)
        .or_default()
        .insert(
            tech,
            HostResearchQuote {
                cost: Some(cost),
                progress: Some(0.0),
            },
        );
}

/// The same capital with no walls: the host reads no wall points.
fn unwalled_duel_at_peace() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let (mut g, ai, plan, city) = walled_duel_at_peace();
    let center = g.cities.get_mut(&city).unwrap();
    center
        .buildings
        .retain(|building| *building != crate::name!("walls"));
    center.wall_hp = 0;
    g.observed_city_max_wall_hp = Arc::new(BTreeMap::from([(city, 0)]));
    (g, ai, plan, city)
}

fn building(name: Name) -> Item {
    Item::Building { building: name }
}

/// The host quotes `item` in the capital at `turns`.
fn quote_build(g: &mut Game, city: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: Some(110.0),
                turns: Some(turns),
            },
        );
}

fn version_3() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_duel_war_learns_the_castle_3();
    ai
}

#[cfg(any())]
fn duel_war_learns_the_castle_3_is_opt_in() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.duel_war_learns_the_castle_3);
}

#[cfg(any())]
fn at_peace_the_rival_s_power_alone_calls_castles() {
    // 104831Z: Castles in reach from t100, nothing of the rival's near the
    // capital until the war at t141.
    let (mut g, mut ai, plan, _) = walled_duel_at_peace();
    ai.enable_duel_war_learns_the_castle_2();
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        None,
        "version 2 alone"
    );
    ai.enable_duel_war_learns_the_castle_3();
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        Some(crate::name!("castles"))
    );
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("castles"));
}

#[cfg(any())]
fn version_3_alone_carries_version_2_at_war_and_under_the_watch() {
    for case in ["war", "watch"] {
        let (mut g, _, _, _) = walled_duel_at_peace();
        match case {
            "war" => {
                g.at_war.insert((0, 1));
            }
            _ => {
                g.spawn_test_unit("trebuchet", 1, (17, 10));
            }
        }
        assert_eq!(
            version_3().native_duel_capital_wall_research(&g, 0),
            Some(crate::name!("castles")),
            "{case}"
        );
    }
}

#[cfg(any())]
fn a_weaker_rival_no_reading_or_another_board_calls_nothing() {
    for case in [
        "weaker",
        "no reading",
        "science lane open",
        "six turns of slack",
    ] {
        let (mut g, _, _, _) = walled_duel_at_peace();
        match case {
            "weaker" => {
                g.observed_military_power = Arc::new(BTreeMap::from([(0, 1000.0), (1, 900.0)]));
            }
            "no reading" => {
                g.observed_military_power = Arc::new(BTreeMap::new());
            }
            "science lane open" => {
                g.victory_conditions =
                    crate::game::VictoryConditions::parse("domination,score,science").unwrap();
            }
            _ => {
                // Castles nine turns off: past the eight the limits allow.
                quote_research(&mut g, crate::name!("castles"), 44.0 * 9.0);
            }
        }
        assert_eq!(
            version_3().native_duel_capital_wall_research(&g, 0),
            None,
            "{case}"
        );
    }
}

#[cfg(any())]
fn the_capital_claims_its_next_tier_at_peace_and_says_why() {
    let (mut g, mut ai, _, city) = walled_duel_at_peace();
    let medieval = building(crate::name!("medieval_walls"));
    g.players[0].techs.insert(crate::name!("castles"));
    quote_build(&mut g, city, &medieval, 4.0);
    ai.enable_duel_war_learns_the_castle_2();
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        None,
        "version 2 alone"
    );
    let mut ai = version_3();
    let journal = Journal::recording();
    ai.attach_journal(journal.handle());
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((city, medieval.clone()))
    );
    assert_eq!(g.cities[&city].queue.first(), Some(&medieval));
    assert!(journal.since(0).thoughts.iter().any(|thought| thought
        .detail
        .contains("duel-war-learns-the-castle-3: at peace")));
}

#[cfg(any())]
fn an_unwalled_capital_learns_masonry_and_raises_ancient_walls() {
    // 155633Z: Masonry at t47, the capital unwalled until t147.
    let (mut g, mut ai, plan, city) = unwalled_duel_at_peace();
    let masonry = crate::name!("masonry");
    g.players[0].techs.remove(&masonry);
    quote_research(&mut g, masonry, 40.0);
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), None, "off");
    ai.enable_duel_war_learns_the_castle_2();
    assert_eq!(
        ai.native_duel_capital_wall_research(&g, 0),
        None,
        "version 2"
    );
    let ai = version_3();
    assert_eq!(ai.native_duel_capital_wall_research(&g, 0), Some(masonry));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("masonry"));

    g.players[0].techs.insert(masonry);
    let walls = building(crate::name!("walls"));
    quote_build(&mut g, city, &walls, 2.0);
    assert_eq!(
        AdvancedAi::targeting(VictoryTarget::Domination).claim_native_duel_capital_wall(&mut g, 0),
        None,
        "off"
    );
    assert_eq!(
        ai.claim_native_duel_capital_wall(&mut g, 0),
        Some((city, walls.clone()))
    );
    assert_eq!(g.cities[&city].queue.first(), Some(&walls));
}

#[cfg(any())]
fn the_ancient_tier_needs_a_host_reading_and_an_unwalled_centre() {
    let (g, _, _, city) = unwalled_duel_at_peace();
    let ai = version_3();
    assert_eq!(
        ai.duel_castle_3_ancient_wall(&g, city),
        Some((
            city,
            building(crate::name!("walls")),
            crate::name!("masonry")
        ))
    );
    let mut unread = g.clone();
    unread.observed_city_max_wall_hp = Arc::new(BTreeMap::new());
    assert_eq!(
        ai.duel_castle_3_ancient_wall(&unread, city),
        None,
        "no reading"
    );
    // Live turn 30 at Online speed opens the tier; the opening keeps its
    // Settlers.
    let mut early = g.clone();
    early.turn = 29;
    assert_eq!(ai.duel_castle_3_ancient_wall(&early, city), None, "turn 29");
    early.turn = 30;
    assert!(
        ai.duel_castle_3_ancient_wall(&early, city).is_some(),
        "turn 30"
    );
    let (walled, _, _, _) = walled_duel_at_peace();
    assert_eq!(ai.duel_castle_3_ancient_wall(&walled, city), None, "walled");
    assert_eq!(
        AdvancedAi::targeting(VictoryTarget::Domination).duel_castle_3_ancient_wall(&g, city),
        None,
        "off"
    );
    assert!(ai.duel_castle_tier_tech(crate::name!("masonry")));
    assert!(!AdvancedAi::new().duel_castle_tier_tech(crate::name!("masonry")));
    assert!(AdvancedAi::new().duel_castle_tier_tech(crate::name!("siege_tactics")));
}
