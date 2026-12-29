use super::*;
use crate::game::{
    HostMenuEntry, HostUnitFacts, HostUnitUpgrade, HostUnitUpgradeResource, VictoryConditions,
};
use std::sync::Arc;

fn walls() -> Item {
    Item::Building {
        building: crate::name!("walls"),
    }
}

fn fixture() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(3, 40, 24, 251_055, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    g.found_city_for(0, (16, 10), None);
    let frontier = g.found_city_for(0, (12, 10), None);
    g.found_city_for(1, (7, 10), None);
    g.found_city_for(2, (29, 16), None);
    g.game_speed = GameSpeed::Online;
    g.map_script = MapScript::Pangaea;
    g.difficulty = "deity".into();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.turn = 31;
    g.current = 0;
    g.at_war.insert((0, 1));
    g.players[0].gold = 35.0;
    g.players[0].gold_per_turn = 5.0;
    g.players[0].techs.insert(crate::name!("archery"));
    g.players[0].techs.insert(crate::name!("masonry"));
    g.host_observed = Arc::new(g.wdisk((12, 10), 6).into_iter().collect());
    Arc::make_mut(&mut g.observed_military_power).insert(1, 290.0);
    g.cities.get_mut(&frontier).unwrap().queue = vec![walls()];
    Arc::make_mut(&mut g.host_buildable).insert(
        frontier,
        BTreeMap::from([(
            Game::production_block_key(&walls()),
            HostMenuEntry {
                cost: Some(40.0),
                turns: Some(7.0),
            },
        )]),
    );
    let slinger = g.spawn_test_unit("slinger", 0, (13, 10));
    g.units.get_mut(&slinger).unwrap().hp = 66;
    Arc::make_mut(&mut g.host_unit_facts).insert(
        slinger,
        HostUnitFacts {
            upgrade: Some(HostUnitUpgrade {
                to: Some(crate::name!("archer")),
                cost: Some(30.0),
                resources: Some(HostUnitUpgradeResource {
                    resource: None,
                    cost: 0.0,
                }),
                blocked: None,
            }),
            ..Default::default()
        },
    );
    let attacker = g.spawn_test_unit("warrior", 1, (10, 10));
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Domination),
        frontier,
        slinger,
        attacker,
    )
}

#[cfg(any())]
fn arm_one_local_slinger_before_the_slow_walls() {
    let (mut g, ai, frontier, slinger, _) = fixture();
    assert_eq!(g.host_production_turns(frontier, &walls()), Some(7.0));
    assert!(g.unit_gold_upgrade_offer(0, slinger).is_some());
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 1);
    assert_eq!(g.units[&slinger].kind, crate::name!("archer"));
    assert_eq!(g.players[0].gold, 5.0);
    assert_eq!(g.cities[&frontier].queue.first(), Some(&walls()));
    assert_eq!(ai.upgrades_that_lift_every_city(&mut g, 0), 0);
}

#[cfg(any())]
fn no_exception_for_fast_walls_peace_or_unseen_recon() {
    let (g, ai, frontier, slinger, attacker) = fixture();
    for case in 0..5 {
        let mut test = g.clone();
        let mut runner = ai.clone();
        match case {
            0 => test.at_war.clear(),
            1 => test.units.get_mut(&attacker).unwrap().kind = crate::name!("scout"),
            2 => {
                let enemy_at = test.units[&attacker].pos;
                Arc::make_mut(&mut test.host_observed).remove(&enemy_at);
            }
            3 => {
                Arc::make_mut(&mut test.host_buildable)
                    .get_mut(&frontier)
                    .unwrap()
                    .get_mut(&Game::production_block_key(&walls()))
                    .unwrap()
                    .turns = Some(2.0)
            }
            4 => {
                runner.set_rival_rules_frozen();
                test.victory_conditions =
                    VictoryConditions::parse("science,domination,score").unwrap();
            }
            _ => unreachable!(),
        }
        assert!(
            !runner.upgrade_native_frontier_slinger(&mut test, 0),
            "case {case}"
        );
        assert_eq!(test.units[&slinger].kind, crate::name!("slinger"));
    }
}

#[cfg(any())]
fn keep_the_treasury_and_require_an_authoritative_offer() {
    let (g, ai, _, slinger, _) = fixture();
    for case in 0..5 {
        let mut test = g.clone();
        match case {
            0 => test.players[0].gold = 30.0,
            1 => test.players[0].gold_per_turn = 0.0,
            2 => {
                Arc::make_mut(&mut test.host_unit_facts).remove(&slinger);
            }
            3 => {
                Arc::make_mut(&mut test.host_unit_facts)
                    .get_mut(&slinger)
                    .unwrap()
                    .upgrade
                    .as_mut()
                    .unwrap()
                    .blocked = Some("Must be in friendly territory.".into());
            }
            4 => {
                test.spawn_test_unit("archer", 0, (16, 10));
            }
            _ => unreachable!(),
        }
        assert!(
            !ai.upgrade_native_frontier_slinger(&mut test, 0),
            "case {case}"
        );
        assert_eq!(test.units[&slinger].kind, crate::name!("slinger"));
    }
}

#[cfg(any())]
fn planning_rules_upgrades_frontier_slinger_on_any_map_speed_and_difficulty() {
    let (mut g, ai, _, slinger, _) = fixture();
    g.difficulty = "king".into();
    g.game_speed = GameSpeed::Standard;
    g.map_script = MapScript::Continents;
    g.victory_conditions = VictoryConditions::default();
    let extra_id = g.players.len();
    let mut extra = g.players[2].clone();
    extra.id = extra_id;
    g.players.push(extra);
    assert!(ai.upgrade_native_frontier_slinger(&mut g, 0));
    assert_eq!(g.units[&slinger].kind, crate::name!("archer"));
}
