use super::*;
use crate::game::{HostMenuEntry, VictoryConditions};
use crate::rules::Yields;
use std::sync::Arc;

fn fresh_diplomatic_opening() -> (Game, AdvancedAi, StrategicPlan, u32, Item) {
    let mut g = Game::new_full(3, 42, 24, 95_344, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    let capital = g.found_city_for(0, (8, 7), None);
    for pos in [(12, 7), (15, 7)] {
        g.found_city_for(0, pos, None);
    }
    g.found_city_for(1, (26, 10), None);
    g.found_city_for(2, (33, 14), None);
    g.turn = 86;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".to_string();
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.host_observed = Arc::new(g.wdisk((8, 7), 6).into_iter().collect());
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].gold_per_turn = 12.0;
    g.players[0]
        .techs
        .extend([crate::name!("pottery"), crate::name!("writing")]);
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        1,
        Yields {
            science: 90.0,
            ..Yields::default()
        },
    );
    Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        capital,
        Yields {
            production: 25.0,
            ..Yields::default()
        },
    );
    let city = g.cities.get_mut(&capital).unwrap();
    city.pop = 8;
    city.production = 0.0;
    let campus = BasicAi::first_campus_item_with_budget(&g, 0, capital, MAX_CAMPUS_TURNS).unwrap();
    Arc::make_mut(&mut g.host_buildable)
        .entry(capital)
        .or_default()
        .insert(
            Game::production_block_key(&campus),
            HostMenuEntry {
                cost: Some(85.0),
                turns: Some(4.0),
            },
        );
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, capital, campus)
}

fn consulate() -> Item {
    Item::Building {
        building: crate::name!("consulate"),
    }
}

#[cfg(any())]
fn reserve_one_short_first_campus_after_peace_over_fresh_diplomacy() {
    let (g, ai, plan, capital, campus) = fresh_diplomatic_opening();
    let quarter = Item::District {
        district: crate::name!("diplomatic_quarter"),
        pos: (7, 8),
    };
    for item in [consulate(), quarter] {
        let mut game = g.clone();
        game.cities.get_mut(&capital).unwrap().queue = vec![item];
        ai.native_capital_campus_before_diplomacy(&mut game, 0, &plan);
        assert_eq!(game.cities[&capital].queue.first(), Some(&campus));
    }
}

#[cfg(any())]
fn keep_paid_or_military_work_and_reject_unconfirmed_or_unsafe_districts() {
    let (g, ai, default_plan, capital, campus) = fresh_diplomatic_opening();
    for case in 0..8 {
        let (mut game, mut plan) = (g.clone(), default_plan.clone());
        let original = if case == 0 {
            Item::Unit {
                unit: crate::name!("catapult"),
            }
        } else {
            consulate()
        };
        game.cities.get_mut(&capital).unwrap().queue = vec![original.clone()];
        match case {
            0 => {}
            1 => game.cities.get_mut(&capital).unwrap().production = 18.0,
            2 => {
                game.at_war.insert((0, 1));
            }
            3 => plan.threatened_city = Some(capital),
            4 => game.victory_conditions.diplomatic = true,
            5 => {
                let other = game.player_city_ids(0)[1];
                game.cities.get_mut(&other).unwrap().queue = vec![campus.clone()];
            }
            6 => game.host_buildable = Arc::default(),
            7 => {
                Arc::make_mut(&mut game.host_buildable)
                    .get_mut(&capital)
                    .unwrap()
                    .get_mut(&Game::production_block_key(&campus))
                    .unwrap()
                    .turns = Some(10.0);
            }
            _ => unreachable!(),
        }
        ai.native_capital_campus_before_diplomacy(&mut game, 0, &plan);
        assert_eq!(
            game.cities[&capital].queue.first(),
            Some(&original),
            "{case}"
        );
    }
}
