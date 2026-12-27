use super::super::VictoryTarget;
use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Three majors at Deity, all met; player 1 fields three times our power. Two
/// walled cities of ours make 60 Production each, and we know Castles.
fn beside_a_stronger_rival() -> (Game, AdvancedAi) {
    let mut g = Game::new(3, 30, 20, 261227, 250, 0);
    g.difficulty = "deity".into();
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
        city.queue.clear();
        adjustments.insert(
            cid,
            crate::rules::Yields {
                production: 60.0,
                ..Default::default()
            },
        );
    }
    g.observed_city_yield_adjustments = Arc::new(adjustments);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 95;
    let castles = crate::name!("castles");
    let mut held: Vec<_> = g.rules.tech_ancestors[castles.as_str()]
        .iter()
        .map(|tech| Name::new(tech))
        .collect();
    held.push(castles);
    g.players[0].techs.extend(held);
    for other in [1, 2] {
        g.players[0].met.insert(other);
        g.players[other].met.insert(0);
    }
    g.observed_military_power = Arc::new(BTreeMap::from([(0, 100.0), (1, 300.0), (2, 50.0)]));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_walls_rise_before_the_siege();
    (g, ai)
}

fn heads(g: &Game) -> Vec<Option<Item>> {
    g.player_city_ids(0)
        .into_iter()
        .map(|cid| g.cities[&cid].queue.first().cloned())
        .collect()
}

fn castle() -> Option<Item> {
    Some(Item::Building {
        building: crate::name!("medieval_walls"),
    })
}

#[test]
fn walls_rise_before_the_siege_is_opt_in() {
    opt_in_off_in_both_controllers("walls-rise-before-the-siege", |ai| {
        ai.walls_rise_before_the_siege
    });
}

#[test]
fn every_walled_city_starts_its_castle_at_peace() {
    let (mut g, mut ai) = beside_a_stronger_rival();
    let mut off = g.clone();
    ai.claim_walls_rise_before_the_siege(&mut g, 0);
    assert_eq!(heads(&g), vec![castle(), castle()]);
    ai.disable_walls_rise_before_the_siege();
    ai.claim_walls_rise_before_the_siege(&mut off, 0);
    assert_eq!(heads(&off), vec![None, None]);
}

#[test]
fn nothing_rises_without_a_stronger_rival_castles_or_deity() {
    for case in ["weaker", "unmet", "castles", "emperor", "early"] {
        let (mut g, ai) = beside_a_stronger_rival();
        match case {
            "weaker" => {
                g.observed_military_power =
                    Arc::new(BTreeMap::from([(0, 100.0), (1, 80.0), (2, 50.0)]));
            }
            "unmet" => {
                g.players[0].met.clear();
                g.players[1].met.clear();
            }
            "castles" => {
                g.players[0].techs.remove(&crate::name!("castles"));
            }
            "early" => g.turn = 89,
            _ => g.difficulty = "emperor".into(),
        }
        ai.claim_walls_rise_before_the_siege(&mut g, 0);
        assert_eq!(heads(&g), vec![None, None], "{case}");
    }
}

#[test]
fn a_wonder_a_settler_and_an_aid_project_keep_the_queue() {
    let (mut g, ai) = beside_a_stronger_rival();
    let city = g.player_city_ids(0)[0];
    let pos = g.cities[&city].pos;
    for item in [
        Item::Wonder {
            wonder: crate::name!("statue_of_liberty"),
            pos,
        },
        Item::Unit {
            unit: crate::name!("settler"),
        },
        Item::Project {
            project: crate::name!("send_aid"),
        },
    ] {
        g.cities.get_mut(&city).unwrap().queue = vec![item.clone()];
        ai.claim_walls_rise_before_the_siege(&mut g, 0);
        assert_eq!(g.cities[&city].queue.first(), Some(&item));
    }
}
