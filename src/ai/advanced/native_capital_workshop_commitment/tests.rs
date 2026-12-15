use super::*;
use crate::game::{HostMenuEntry, VictoryConditions};
use std::sync::Arc;

fn workshop() -> Item {
    Item::Building {
        building: crate::name!("workshop"),
    }
}

fn builder() -> Item {
    Item::Unit {
        unit: crate::name!("builder"),
    }
}

fn three_seat_paid_workshop() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
    let mut g = Game::new_full(3, 40, 24, 115_176, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let city = g.found_city_for(0, (8, 8), None);
    g.found_city_for(1, (23, 7), None);
    g.found_city_for(2, (28, 16), None);
    let industrial = crate::name!("industrial_zone");
    let site = (8, 9);
    g.map.tiles.get_mut(&site).unwrap().district = Some(industrial);
    g.map.tiles.get_mut(&site).unwrap().owner_city = Some(city);
    g.game_speed = GameSpeed::Online;
    g.map_script = MapScript::Pangaea;
    g.difficulty = "deity".to_owned();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.turn = 97;
    g.players[0].gold_per_turn = 5.0;
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    g.host_observed = Arc::new(g.wdisk((8, 8), 6).into_iter().collect());
    {
        let capital = g.cities.get_mut(&city).unwrap();
        capital.districts.insert(industrial, site);
        capital.queue = vec![workshop()];
        capital.production = 26.0;
    }
    Arc::make_mut(&mut g.host_buildable).insert(
        city,
        BTreeMap::from([
            (
                Game::production_block_key(&workshop()),
                HostMenuEntry {
                    cost: Some(97.0),
                    turns: Some(5.0),
                },
            ),
            (
                Game::production_block_key(&builder()),
                HostMenuEntry {
                    cost: Some(76.0),
                    turns: Some(4.0),
                },
            ),
        ]),
    );
    let work = g.spawn_test_unit("builder", 0, (9, 8));
    g.units.get_mut(&work).unwrap().charges = 2;
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, city, work)
}

#[cfg(any())]
fn restore_the_host_paid_workshop_when_an_unpaid_builder_tries_to_take_it() {
    let (mut g, ai, plan, city, _) = three_seat_paid_workshop();
    let hold = ai.observe_native_capital_workshop(&g, 0, &plan).unwrap();
    assert_eq!(hold.invested, 26.0);
    assert_eq!(hold.charges, 2);
    assert!(g
        .apply(
            0,
            &Action::Produce {
                city,
                item: builder()
            }
        )
        .is_ok());
    assert_eq!(g.cities[&city].queue.first(), Some(&builder()));
    ai.keep_native_capital_workshop(&mut g, 0, Some(hold));
    assert_eq!(g.cities[&city].queue.first(), Some(&workshop()));
    assert_eq!(g.item_invested_production(city, &workshop()), 26.0);
}

#[cfg(any())]
fn do_not_reserve_without_real_paid_work_and_local_builder_cover() {
    let (g, ai, plan, city, work) = three_seat_paid_workshop();
    for case in 0..7 {
        let (mut game, mut local_plan) = (g.clone(), plan.clone());
        match case {
            0 => game.cities.get_mut(&city).unwrap().production = 12.0,
            1 => game.units.get_mut(&work).unwrap().charges = 1,
            2 => {
                game.at_war.insert((0, 1));
            }
            3 => local_plan.threatened_city = Some(city),
            4 => game.host_buildable = Arc::default(),
            5 => game.cities.get_mut(&city).unwrap().queue = vec![builder()],
            6 => {
                Arc::make_mut(&mut game.host_buildable)
                    .get_mut(&city)
                    .unwrap()
                    .get_mut(&Game::production_block_key(&workshop()))
                    .unwrap()
                    .turns = Some(6.0);
            }
            _ => unreachable!(),
        }
        assert!(
            ai.observe_native_capital_workshop(&game, 0, &local_plan)
                .is_none(),
            "{case}"
        );
    }
}

#[cfg(any())]
fn preserve_defence_paid_builders_and_a_first_trade_route() {
    let (g, ai, plan, city, _) = three_seat_paid_workshop();
    for (item, paid) in [
        (
            Item::Building {
                building: crate::name!("walls"),
            },
            0.0,
        ),
        (builder(), 10.0),
        (
            Item::Unit {
                unit: crate::name!("trader"),
            },
            0.0,
        ),
        (
            Item::District {
                district: crate::name!("commercial_hub"),
                pos: (9, 8),
            },
            0.0,
        ),
    ] {
        let mut game = g.clone();
        let hold = ai.observe_native_capital_workshop(&game, 0, &plan);
        let cap = game.cities.get_mut(&city).unwrap();
        cap.queue = vec![item.clone()];
        cap.production = paid;
        ai.keep_native_capital_workshop(&mut game, 0, hold);
        assert_eq!(game.cities[&city].queue.first(), Some(&item));
    }
}
