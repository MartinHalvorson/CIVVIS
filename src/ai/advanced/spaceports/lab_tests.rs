use super::*;
use crate::game::{install_test_district, HostMenuEntry};
use crate::setup::GameSpeed;
use std::sync::Arc;

fn lab() -> Item {
    Item::Building {
        building: crate::name!("research_lab"),
    }
}

fn race() -> (AdvancedAi, Game, u32, u32) {
    let mut g = Game::new(2, 32, 24, 71_003, 320, 0);
    g.game_speed = GameSpeed::Online;
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0].techs.insert(crate::name!("chemistry"));
    g.turn = 172;
    let first = g.found_city_for(0, (5, 5), None);
    let next = g.found_city_for(0, (15, 5), None);
    let slower = g.found_city_for(0, (24, 5), None);
    for cid in [first, next, slower] {
        g.cities.get_mut(&cid).unwrap().pop = 12;
        for pos in g.cities[&cid].owned_tiles.clone() {
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
            tile.improvement = None;
        }
    }
    install_test_district(&mut g, first, "spaceport");
    g.cities.get_mut(&first).unwrap().queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    install_test_district(&mut g, next, "campus");
    let cost = g.item_cost_for_city(0, next, &lab());
    let city = g.cities.get_mut(&next).unwrap();
    city.buildings
        .extend([crate::name!("library"), crate::name!("university")]);
    city.queue = vec![lab()];
    city.production = cost * 0.8;
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        next,
        Yields {
            production: 50.0,
            ..Yields::default()
        },
    );
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.spaceport_surplus_veto = true;
    (ai, g, first, next)
}

#[test]
fn the_lab_finishes_without_losing_the_best_pad_site() {
    let (ai, mut g, _, next) = race();
    assert_eq!(ai.science_spaceport_target(&g, 0), 2);
    ai.science_spaceport_production(&mut g, 0);
    assert_eq!(g.cities[&next].queue, vec![lab()]);
    assert_eq!(AdvancedAi::science_spaceport_commitments(&g, 0), 1);

    let city = g.cities.get_mut(&next).unwrap();
    city.queue.clear();
    city.production = 0.0;
    city.buildings.push(crate::name!("research_lab"));
    ai.science_spaceport_production(&mut g, 0);
    assert!(AdvancedAi::city_queues_spaceport(&g, next));
}

#[test]
fn no_delay_for_an_opening_pad_an_early_lab_or_after_the_satellite() {
    let (mut ai, mut g, _, next) = race();
    assert!(ai.finish_lab_before_second_pad(&g, 0, next));
    ai.spaceport_surplus_veto = false;
    ai.science_spaceport_production(&mut g, 0);
    assert!(AdvancedAi::city_queues_spaceport(&g, next));

    let (ai, mut g, first, next) = race();
    g.cities.get_mut(&next).unwrap().production = 1.0;
    assert!(!ai.finish_lab_before_second_pad(&g, 0, next));
    g.cities.get_mut(&next).unwrap().production = g.item_cost_for_city(0, next, &lab()) * 0.8;
    g.cities.get_mut(&first).unwrap().queue.clear();
    assert!(!ai.finish_lab_before_second_pad(&g, 0, next));
    g.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    ai.science_spaceport_production(&mut g, 0);
    assert!(AdvancedAi::city_queues_spaceport(&g, next));
}

#[test]
fn live_lab_needs_work_and_a_short_host_quote_at_the_game_speed() {
    let (ai, mut g, first, next) = race();
    let pos = g.cities[&first].pos;
    Arc::make_mut(&mut g.host_observed).insert(pos);
    g.cities.get_mut(&next).unwrap().production = 0.0;
    let cost = g.item_cost_for_city(0, next, &lab());
    Arc::make_mut(&mut g.host_saved_work)
        .entry(next)
        .or_default()
        .insert(Game::item_progress_key(&lab()), cost * 0.6);
    assert!(!ai.finish_lab_before_second_pad(&g, 0, next));
    for (turns, hold) in [
        (0.0, false),
        (3.0, true),
        (4.0, false),
        (f64::NAN, false),
        (6.0, false),
    ] {
        Arc::make_mut(&mut g.host_buildable)
            .entry(next)
            .or_default()
            .insert(
                Game::production_block_key(&lab()),
                HostMenuEntry {
                    cost: Some(cost),
                    turns: Some(turns),
                },
            );
        assert_eq!(ai.finish_lab_before_second_pad(&g, 0, next), hold);
    }
    g.game_speed = GameSpeed::Standard;
    assert!(ai.finish_lab_before_second_pad(&g, 0, next));
    Arc::make_mut(&mut g.host_saved_work).clear();
    assert!(!ai.finish_lab_before_second_pad(&g, 0, next));
}
