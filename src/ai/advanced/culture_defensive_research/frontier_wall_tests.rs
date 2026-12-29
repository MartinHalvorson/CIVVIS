use super::*;
use crate::ai::VictoryTarget;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn wall() -> Item {
    Item::Building {
        building: crate::name!("medieval_walls"),
    }
}

fn monument() -> Item {
    Item::Building {
        building: crate::name!("monument"),
    }
}

fn quote(g: &mut Game, cid: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: Some(110.0),
                turns: Some(turns),
            },
        );
}

fn frontier_duel() -> (Game, AdvancedAi, u32, u32, u32, u32) {
    let mut g = Game::new(2, 34, 20, 155359, 250, 0);
    for player in [0, 1] {
        for unit in g.player_unit_ids(player) {
            g.remove_unit(unit);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let capital = g.found_city_for(0, (6, 10), Some("Tenochtitlan".into()));
    let frontier = g.found_city_for(0, (13, 10), Some("Teotihuacan".into()));
    for city in [capital, frontier] {
        let center = g.cities.get_mut(&city).unwrap();
        center.buildings.push(crate::name!("walls"));
        center.wall_hp = 100;
        Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
        Arc::make_mut(&mut g.observed_city_strength).insert(city, 69.0);
        quote(&mut g, city, &wall(), 3.0);
    }
    g.difficulty = "deity".into();
    g.map_script = crate::setup::MapScript::Pangaea;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    g.turn = 131;
    g.at_war.insert((0, 1));
    g.host_observed = Arc::new(g.wdisk((13, 10), 8).into_iter().collect());
    g.players[0].techs.insert(crate::name!("castles"));
    let tank = g.spawn_test_unit("tank", 1, (17, 9));
    let infantry = g.spawn_test_unit("infantry", 1, (15, 10));
    (
        g,
        AdvancedAi::targeting(VictoryTarget::Domination),
        capital,
        frontier,
        tank,
        infantry,
    )
}

#[cfg(any())]
fn a_new_frontier_wall_survives_later_queue_writers_without_replacing_paid_walls() {
    let (mut g, ai, capital, frontier, _, _) = frontier_duel();
    g.cities.get_mut(&capital).unwrap().queue.push(wall());
    g.cities.get_mut(&capital).unwrap().production = 50.0;
    let rear = g.found_city_for(0, (9, 6), Some("Xochicalco".into()));
    let rear_city = g.cities.get_mut(&rear).unwrap();
    rear_city.buildings.push(crate::name!("walls"));
    rear_city.queue.push(wall());
    rear_city.production = 40.0;
    rear_city.wall_hp = 100;
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(rear, 100);
    quote(&mut g, rear, &wall(), 3.0);

    let primary = ai.redirect_unsafe_city_queue_for_defense(&mut g, 0, None);
    assert_eq!(primary, Some((capital, wall())));
    assert!(ai
        .claim_native_duel_frontier_wall(&mut g.clone(), 0, Some(frontier), &BTreeMap::new())
        .is_none());
    let secondary = ai.claim_native_duel_frontier_wall(&mut g, 0, Some(capital), &BTreeMap::new());
    assert_eq!(secondary, Some((frontier, wall())));

    // A later governor writes a routine queue on the planning board. At
    // final dispatch the earlier, native-quoted wall is still authoritative.
    g.cities.get_mut(&frontier).unwrap().queue = vec![Item::Building {
        building: crate::name!("monument"),
    }];
    ai.reapply_confirmed_defense_queue(&mut g, 0, primary.as_ref());
    ai.reapply_confirmed_defense_queue(&mut g, 0, secondary.as_ref());
    assert_eq!(g.cities[&capital].queue.first(), Some(&wall()));
    assert_eq!(g.cities[&frontier].queue.first(), Some(&wall()));
    assert_eq!(g.cities[&rear].queue.first(), Some(&wall()));
    assert_eq!(g.cities[&capital].production, 50.0);
    assert_eq!(g.cities[&rear].production, 40.0);
}

#[cfg(any())]
fn frontier_wall_requires_visible_credible_armored_pair_and_dry_reach() {
    let (g, ai, _, frontier, tank, infantry) = frontier_duel();
    let mut control = g.clone();
    assert_eq!(
        ai.claim_native_duel_frontier_wall(&mut control, 0, None, &BTreeMap::new()),
        Some((frontier, wall()))
    );
    let infantry_pos = g.units[&infantry].pos;
    let tank_pos = g.units[&tank].pos;
    for case in [
        "one",
        "hidden",
        "weak",
        "water",
        "damaged",
        "peace",
        "frozen immortal",
        "slow",
        "frozen diplomatic",
    ] {
        let mut control = g.clone();
        let mut test_ai = ai.clone();
        match case {
            "one" => control.remove_unit(infantry),
            "hidden" => {
                Arc::make_mut(&mut control.host_observed).remove(&tank_pos);
            }
            "weak" => {
                control.units.get_mut(&infantry).unwrap().hp = 40;
            }
            "water" => {
                control.map.tiles.get_mut(&infantry_pos).unwrap().terrain = crate::name!("coast");
            }
            "damaged" => {
                control.cities.get_mut(&frontier).unwrap().wall_hp = 99;
            }
            "peace" => control.at_war.clear(),
            "frozen immortal" => {
                control.difficulty = "immortal".into();
                test_ai.set_rival_rules_frozen();
            }
            "slow" => quote(&mut control, frontier, &wall(), 5.0),
            "frozen diplomatic" => {
                control.victory_conditions.diplomatic = true;
                test_ai.set_rival_rules_frozen();
            }
            _ => unreachable!(),
        }
        assert_eq!(
            test_ai.claim_native_duel_frontier_wall(&mut control, 0, None, &BTreeMap::new()),
            None,
            "{case}"
        );
    }

    // Live planning seats protect frontier cities against armored threats on
    // general maps, difficulties, speeds, and victory rules.
    let mut general = g.clone();
    general.difficulty = "emperor".into();
    general.map_script = crate::setup::MapScript::Continents;
    general.game_speed = crate::setup::GameSpeed::Quick;
    general.victory_conditions = crate::game::VictoryConditions::default();
    assert_eq!(
        ai.claim_native_duel_frontier_wall(&mut general, 0, None, &BTreeMap::new()),
        Some((frontier, wall()))
    );
}

#[cfg(any())]
fn a_paid_one_turn_civilian_or_a_faster_defender_finishes_first() {
    let (g, ai, _, frontier, _, _) = frontier_duel();
    for (item, eta) in [
        (
            Item::Building {
                building: crate::name!("monument"),
            },
            1.0,
        ),
        (
            Item::Unit {
                unit: crate::name!("archer"),
            },
            2.0,
        ),
        (
            Item::Unit {
                unit: crate::name!("trebuchet"),
            },
            2.0,
        ),
    ] {
        let mut control = g.clone();
        quote(&mut control, frontier, &item, eta);
        let city = control.cities.get_mut(&frontier).unwrap();
        city.queue.push(item.clone());
        city.production = 20.0;
        assert_eq!(
            ai.claim_native_duel_frontier_wall(&mut control, 0, None, &BTreeMap::new()),
            None
        );
        assert_eq!(control.cities[&frontier].queue.first(), Some(&item));
    }
}

#[cfg(any())]
fn a_faster_paid_gun_still_vetoes_the_new_wall_after_the_adapter_pauses_it() {
    let (mut g, mut ai, _, frontier, _, _) = frontier_duel();
    let gun = Item::Unit {
        unit: crate::name!("bombard"),
    };
    quote(&mut g, frontier, &gun, 2.0);
    let city = g.cities.get_mut(&frontier).unwrap();
    city.queue.push(gun);
    city.production = 65.0;
    // This is the exact adapter sequence: observe the host, pause foreign
    // production on the clone, then start the planner on that clone.
    ai.observe_native_frontier_wall_production(&g, 0);
    assert!(ai.native_frontier_wall_should_keep_host_queue(&g, 0, frontier));
    assert!(!ai.native_frontier_wall_should_keep_host_queue(&g, 0, frontier + 100));
    assert!(g.pause_city_production(frontier));
    let observed = ai.take_frontier_wall_production(&g, 0);
    assert_eq!(observed.get(&frontier), Some(&2.0));
    assert!(ai.take_frontier_wall_production(&g, 0).is_empty());
    assert_eq!(
        ai.claim_native_duel_frontier_wall(&mut g.clone(), 0, None, &BTreeMap::new()),
        Some((frontier, wall()))
    );
    assert_eq!(
        ai.claim_native_duel_frontier_wall(&mut g, 0, None, &observed),
        None
    );
}

#[cfg(any())]
fn a_launch_keeps_its_queue_when_the_armor_comes() {
    let (g, ai, _, frontier, _, _) = frontier_duel();
    let head = |item: &Item| {
        let mut board = g.clone();
        quote(&mut board, frontier, item, 3.0);
        board.cities.get_mut(&frontier).unwrap().queue = vec![item.clone()];
        board
    };
    let launch = Item::Project {
        project: crate::name!("launch_earth_satellite"),
    };
    let mut board = head(&launch);
    assert_eq!(
        ai.claim_native_duel_frontier_wall(&mut board, 0, None, &BTreeMap::new()),
        None
    );
    assert_eq!(board.cities[&frontier].queue.first(), Some(&launch));

    // Three turns of a Monument wait for the wall.
    let mut board = head(&monument());
    assert_eq!(
        ai.claim_native_duel_frontier_wall(&mut board, 0, None, &BTreeMap::new()),
        Some((frontier, wall()))
    );
}

/// The claim starts the wall once. The next turn's general pass would take the
/// queue back for the work it displaced.
#[cfg(any())]
fn a_wall_begun_for_the_armor_holds_against_civilian_work() {
    let (g, ai, _, frontier, tank, _) = frontier_duel();
    assert!(ai.frontier_wall_still_wanted(&g, 0, frontier));
    assert!(ai.defence_holds_under_fire(&g, 0, frontier, &wall(), &monument()));

    let mut gone = g.clone();
    gone.remove_unit(tank);
    assert!(!ai.frontier_wall_still_wanted(&gone, 0, frontier));

    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert!(!frozen.defence_holds_under_fire(&g, 0, frontier, &wall(), &monument()));
}
