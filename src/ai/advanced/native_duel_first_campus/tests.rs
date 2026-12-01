use super::*;
use crate::game::{HostMenuEntry, VictoryConditions};
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

fn monument() -> Item {
    Item::Building {
        building: crate::name!("monument"),
    }
}

fn quote(g: &mut Game, cid: u32, item: &Item, turns: Option<f64>) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            HostMenuEntry {
                cost: Some(56.0),
                turns,
            },
        );
}

fn board() -> (Game, AdvancedAi, StrategicPlan, [u32; 4], [Item; 2]) {
    let mut g = Game::new_full(2, 40, 24, 95_344, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
    }
    let ids = [(5, 5), (15, 5), (25, 5), (15, 14)].map(|p| g.found_city_for(0, p, None));
    g.found_city_for(1, (34, 17), None);
    g.players[0].civ = "Gran Colombia".into();
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].techs.insert(crate::name!("writing"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].gold_per_turn = 12.0;
    g.game_speed = GameSpeed::Online;
    g.difficulty = "deity".into();
    g.turn = 40;
    g.victory_conditions = VictoryConditions {
        domination: true,
        score: true,
        culture: false,
        science: false,
        religious: false,
        diplomatic: false,
    };
    g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        1,
        Yields {
            science: 80.0,
            ..Yields::default()
        },
    );
    for id in ids {
        let c = g.cities.get_mut(&id).unwrap();
        c.pop = 4;
        c.production = 0.0;
        c.queue.clear();
    }
    g.cities
        .get_mut(&ids[3])
        .unwrap()
        .buildings
        .push(crate::name!("monument"));
    let campus = [ids[0], ids[1]].map(|cid| BasicAi::first_campus_item(&g, 0, cid).unwrap());
    quote(&mut g, ids[0], &campus[0], Some(7.0));
    quote(&mut g, ids[1], &campus[1], Some(5.0));
    let ai = AdvancedAi::targeting(VictoryTarget::Domination);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 9,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan, ids, campus)
}

fn head(g: &mut Game, cid: u32, item: Item) {
    g.cities.get_mut(&cid).unwrap().queue = vec![item];
}

#[test]
fn only_one_fresh_monument_becomes_the_fastest_quoted_campus() {
    let (mut g, ai, plan, ids, campus) = board();
    let idle = ai.native_duel_first_campus_idle(&g, 0, &plan);
    assert_eq!(idle.len(), 4);
    head(&mut g, ids[0], monument());
    head(&mut g, ids[1], monument());
    ai.claim_native_duel_first_campus(&mut g, 0, &plan, &idle);
    assert_eq!(g.cities[&ids[0]].queue.first(), Some(&monument()));
    assert_eq!(g.cities[&ids[1]].queue.first(), Some(&campus[1]));
    ai.claim_native_duel_first_campus(&mut g, 0, &plan, &idle);
    assert_eq!(g.cities[&ids[0]].queue.first(), Some(&monument()));
}

#[test]
fn protects_existing_progress_settlers_defenders_and_threatened_cities() {
    for item in [
        monument(),
        Item::Building {
            building: crate::name!("walls"),
        },
        Item::Unit {
            unit: crate::name!("archer"),
        },
        Item::Unit {
            unit: crate::name!("settler"),
        },
        Item::Building {
            building: crate::name!("granary"),
        },
    ] {
        let (mut g, ai, plan, ids, _) = board();
        head(&mut g, ids[0], item.clone());
        let idle = ai.native_duel_first_campus_idle(&g, 0, &plan);
        assert!(!idle.contains(&ids[0]));
        // Even a queue that became newly committed in this plan is held.
        g.cities.get_mut(&ids[0]).unwrap().production = 10.0;
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &ids);
        assert_eq!(g.cities[&ids[0]].queue.first(), Some(&item));
    }
    let (mut g, ai, mut plan, ids, _) = board();
    let idle = ai.native_duel_first_campus_idle(&g, 0, &plan);
    for (threat, recent) in [(Some(ids[0]), 0), (None, g.turn - 1)] {
        plan.threatened_city = threat;
        g.cities.get_mut(&ids[0]).unwrap().last_attacked = recent;
        head(&mut g, ids[0], monument());
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &idle);
        assert_eq!(g.cities[&ids[0]].queue.first(), Some(&monument()));
    }
}

#[test]
fn requires_a_positive_short_native_quote_and_no_other_campus() {
    for turns in [None, Some(0.0), Some(9.0), Some(f64::NAN)] {
        let (mut g, ai, plan, ids, campus) = board();
        let idle = ai.native_duel_first_campus_idle(&g, 0, &plan);
        quote(&mut g, ids[0], &campus[0], turns);
        head(&mut g, ids[0], monument());
        ai.claim_native_duel_first_campus(&mut g, 0, &plan, &idle);
        assert_eq!(g.cities[&ids[0]].queue.first(), Some(&monument()));
    }
    let (mut g, ai, plan, ids, _) = board();
    crate::game::install_test_district(&mut g, ids[3], "campus");
    assert!(ai.native_duel_first_campus_idle(&g, 0, &plan).is_empty());
}

#[test]
fn ordinary_games_no_contact_low_science_debt_and_rush_keep_existing_priorities() {
    let (g, ai, plan, _, _) = board();
    let mut other = g.clone();
    other.difficulty = "emperor".into();
    assert!(ai
        .native_duel_first_campus_idle(&other, 0, &plan)
        .is_empty());
    other = g.clone();
    other.victory_conditions.science = true;
    assert!(ai
        .native_duel_first_campus_idle(&other, 0, &plan)
        .is_empty());
    other = g.clone();
    other.players[0].met.remove(&1);
    assert!(ai
        .native_duel_first_campus_idle(&other, 0, &plan)
        .is_empty());
    other = g.clone();
    Arc::make_mut(&mut other.observed_yield_adjustments).insert(1, Yields::default());
    assert!(ai
        .native_duel_first_campus_idle(&other, 0, &plan)
        .is_empty());
    let mut rush = plan;
    rush.rush = true;
    assert!(ai.native_duel_first_campus_idle(&g, 0, &rush).is_empty());
}
