use super::super::{GrandStrategy, StrategicPlan, VictoryTarget};
use super::*;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A three-major game at war with player 1, which fields three times our
/// power: our walled capital at (6, 10) and a walled second city at (20, 10),
/// each making 60 Production and 120 Science. Every ancestor of Castles is
/// known and nothing is being researched.
fn walled_at_war() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new(3, 30, 20, 261211, 250, 0);
    for pid in 0..3 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    g.found_city_for(0, (6, 10), None);
    g.found_city_for(0, (20, 10), None);
    let mut adjustments = BTreeMap::new();
    for cid in g.player_city_ids(0) {
        let city = g.cities.get_mut(&cid).unwrap();
        city.buildings.push(crate::name!("walls"));
        city.wall_hp = 100;
        adjustments.insert(
            cid,
            crate::rules::Yields {
                production: 60.0,
                science: 120.0,
                ..Default::default()
            },
        );
    }
    g.observed_city_yield_adjustments = Arc::new(adjustments);
    g.turn = 130;
    g.at_war.insert((0, 1));
    let castles = crate::name!("castles");
    let held: Vec<_> = g.rules.tech_ancestors[castles.as_str()]
        .iter()
        .map(|tech| Name::new(tech))
        .collect();
    g.players[0].techs.extend(held);
    g.players[0].research = None;
    g.observed_military_power = Arc::new(BTreeMap::from([(0, 100.0), (1, 300.0), (2, 50.0)]));
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
    };
    (g, ai, plan)
}

fn capital(g: &Game) -> u32 {
    g.player_city_ids(0)
        .into_iter()
        .find(|cid| g.cities[cid].is_capital)
        .unwrap()
}

fn second(g: &Game) -> u32 {
    g.player_city_ids(0)
        .into_iter()
        .find(|cid| !g.cities[cid].is_capital)
        .unwrap()
}

#[cfg(any())]
fn a_stronger_major_at_war_calls_castles_for_the_capital() {
    let (mut g, mut ai, plan) = walled_at_war();
    assert_eq!(ai.war_castle_research(&g, 0), None, "off");
    ai.enable_war_learns_the_castle();
    let castles = crate::name!("castles");
    let (cid, _, tech) = ai.war_castle_city(&g, 0).unwrap();
    assert_eq!((cid, tech), (capital(&g), castles));
    assert_eq!(ai.war_castle_research(&g, 0), Some(castles));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("castles"));
}

#[cfg(any())]
fn peace_or_a_weaker_rival_asks_for_nothing() {
    for case in ["peace", "weaker", "minor"] {
        let (mut g, mut ai, _) = walled_at_war();
        ai.enable_war_learns_the_castle();
        match case {
            "peace" => g.at_war.clear(),
            "weaker" => {
                g.observed_military_power =
                    Arc::new(BTreeMap::from([(0, 100.0), (1, 80.0), (2, 50.0)]));
            }
            _ => {
                g.at_war.clear();
                g.at_war.insert((0, 1));
                g.players[1].is_minor = true;
            }
        }
        assert_eq!(ai.war_castle_city(&g, 0), None, "{case}");
        assert_eq!(ai.war_castle_research(&g, 0), None, "{case}");
    }
}

#[cfg(any())]
fn an_unwalled_capital_hands_the_tier_to_the_threatened_front() {
    let (mut g, mut ai, _) = walled_at_war();
    ai.enable_war_learns_the_castle();
    let home = capital(&g);
    let front = second(&g);
    let front_pos = g.cities[&front].pos;
    let center = g.cities.get_mut(&home).unwrap();
    center.buildings.retain(|b| *b != crate::name!("walls"));
    // No soldier of theirs near the second city: no front.
    assert_eq!(ai.war_castle_city(&g, 0), None);
    // Pick real map tiles 8 and 9 hexes from the second city and outside our cities' sight.
    let at_eight = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|&pos| g.wdist(pos, front_pos) == 8 && !g.player_can_see(0, pos))
        .expect("a fogged tile eight hexes from the second city");
    let at_nine = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|&pos| g.wdist(pos, front_pos) == 9 && !g.player_can_see(0, pos))
        .expect("a fogged tile nine hexes from the second city");
    // A rival warrior eight tiles out in fog is unseen: no front.
    let uid = g.spawn_unit("warrior", 1, at_eight);
    assert_eq!(ai.war_castle_city(&g, 0), None);
    // Once a friendly scout spots that warrior eight tiles out, it makes the front.
    let scout = g.spawn_unit("scout", 0, g.nbrs(at_eight)[0]);
    assert!(g.player_can_see(0, at_eight));
    let (cid, _, tech) = ai.war_castle_city(&g, 0).unwrap();
    assert_eq!((cid, tech), (front, crate::name!("castles")));
    // Nine tiles out is beyond the front radius even when spotted.
    g.remove_unit(uid);
    g.remove_unit(scout);
    g.spawn_unit("warrior", 1, at_nine);
    g.spawn_unit("scout", 0, g.nbrs(at_nine)[0]);
    assert!(g.player_can_see(0, at_nine));
    assert_eq!(ai.war_castle_city(&g, 0), None);
}

#[cfg(any())]
fn medieval_walls_ask_for_siege_tactics_and_renaissance_walls_for_nothing() {
    let (mut g, mut ai, _) = walled_at_war();
    ai.enable_war_learns_the_castle();
    let home = capital(&g);
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .push(crate::name!("medieval_walls"));
    let (cid, wall, tech) = ai.war_castle_city(&g, 0).unwrap();
    assert_eq!(cid, home);
    assert_eq!(tech, crate::name!("siege_tactics"));
    assert_eq!(
        wall,
        Item::Building {
            building: crate::name!("renaissance_walls")
        }
    );
    // Without Castles, Siege Tactics is not yet legal.
    assert_eq!(ai.war_castle_research(&g, 0), None);
    g.cities
        .get_mut(&home)
        .unwrap()
        .buildings
        .push(crate::name!("renaissance_walls"));
    // The capital is done: the second city has no rival soldier near it.
    assert_eq!(ai.war_castle_city(&g, 0), None);
}

#[cfg(any())]
fn a_known_far_or_illegal_castles_or_a_finishing_tech_keeps_the_slot() {
    for case in ["known", "far", "illegal", "finishing", "already"] {
        let (mut g, mut ai, _) = walled_at_war();
        ai.enable_war_learns_the_castle();
        match case {
            "known" => {
                g.players[0].techs.insert(crate::name!("castles"));
            }
            "far" => {
                // Eight turns of research allowed; Science falls to 1 a city.
                let mut adjustments = BTreeMap::new();
                for cid in g.player_city_ids(0) {
                    adjustments.insert(
                        cid,
                        crate::rules::Yields {
                            production: 60.0,
                            science: 1.0,
                            ..Default::default()
                        },
                    );
                }
                g.observed_city_yield_adjustments = Arc::new(adjustments);
            }
            "illegal" => {
                g.players[0].techs.remove(&crate::name!("construction"));
            }
            "finishing" => {
                g.players[0].research = Some("pottery".to_string());
                g.players[0].research_progress = g.tech_cost("pottery") - 1.0;
            }
            _ => {
                g.players[0].research = Some("castles".to_string());
            }
        }
        assert_eq!(ai.war_castle_research(&g, 0), None, "{case}");
    }
}

#[cfg(any())]
fn the_gene_is_opt_in() {
    let (g, ai, _) = walled_at_war();
    assert!(!ai.war_learns_the_castle);
    assert_eq!(ai.war_castle_city(&g, 0), None);
}
