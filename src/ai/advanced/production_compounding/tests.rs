use super::*;
use crate::ai::advanced::{StrategicPlan, VictoryTarget};
use crate::game::{install_test_district, Action};

fn workshop_fixture() -> (Game, u32, Item) {
    let mut game = Game::new(2, 32, 24, 5_417, 250, 0);
    game.game_speed = crate::setup::GameSpeed::Online;
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = game.player_city_ids(0)[0];
    game.players[0].techs.insert(crate::name!("apprenticeship"));
    game.cities.get_mut(&cid).unwrap().pop = 6;
    install_test_district(&mut game, cid, "industrial_zone");
    let item = Item::Building {
        building: crate::name!("workshop"),
    };
    assert!(game.can_produce(0, cid, &item));
    (game, cid, item)
}

fn horizon(ai: &AdvancedAi, game: &Game, cid: u32, item: &Item, regional: f64) -> f64 {
    ai.industrial_investment_horizon(
        game,
        0,
        cid,
        item,
        &game.rules.buildings["workshop"],
        regional,
        GrandStrategy::Science,
    )
}

#[test]
fn profitable_workshop_keeps_full_priority_in_every_named_lane() {
    let (mut game, cid, item) = workshop_fixture();
    game.turn = 180;
    let template = AdvancedAi::targeting(VictoryTarget::Science);
    let build = template.production_build_turns(&game, 0, cid, &item);
    let payback = game.item_remaining_cost_for_city(0, cid, &item) / 3.0;
    game.max_turns = game.turn + (build + payback).ceil() as u32 + 1;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };
    for target in VictoryTarget::ALL {
        let mut named = AdvancedAi::targeting(target);
        named.chain_payback_window = false;
        named.chain_payback_window_2 = false;
        let mut adaptive = named.clone();
        adaptive.victory_target = None;
        assert_eq!(horizon(&named, &game, cid, &item, 0.0), 1.0);
        let counts = named.counts(&game, 0);
        assert!(
            named.production_value(&game, 0, cid, &item, &plan, &counts)
                > adaptive.production_value(&game, 0, cid, &item, &plan, &counts),
            "{} must retain its profitable production premium",
            target.as_str()
        );
    }
}

#[test]
fn completion_time_and_remaining_clock_limit_the_investment() {
    let (mut game, cid, item) = workshop_fixture();
    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let build = ai.production_build_turns(&game, 0, cid, &item);
    game.turn = 200;
    game.max_turns = game.turn + build.floor() as u32;
    assert_eq!(horizon(&ai, &game, cid, &item, 0.0), 0.0);
    game.max_turns += 5;
    let partial = horizon(&ai, &game, cid, &item, 0.0);
    assert!(partial > 0.0 && partial < 1.0, "{partial}");
    game.turn = game.max_turns;
    assert_eq!(horizon(&ai, &game, cid, &item, 0.0), 0.0);
}

#[test]
fn regional_production_shortens_payback() {
    let (mut game, cid, item) = workshop_fixture();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let build = ai.production_build_turns(&game, 0, cid, &item);
    game.turn = 200;
    game.max_turns = game.turn + build.ceil() as u32 + 8;
    let local = horizon(&ai, &game, cid, &item, 0.0);
    // Existing reach already discounts overlap and uncertain remote yields.
    let regional = ai.yield_value(
        Yields {
            production: 3.0,
            ..Yields::default()
        },
        GrandStrategy::Science,
    ) * 42.0;
    assert!(horizon(&ai, &game, cid, &item, regional) > local);
}

#[test]
fn unlimited_games_keep_investing_after_the_stock_turn_limit() {
    let (mut game, cid, item) = workshop_fixture();
    game.max_turns = 0;
    game.turn = 900;
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(horizon(&ai, &game, cid, &item, 0.0) > 0.0);
}

#[test]
fn science_reservation_actually_queues_the_winning_production_investment() {
    let (mut game, cid, workshop) = workshop_fixture();
    install_test_district(&mut game, cid, "campus");
    game.players[0].techs.insert(crate::name!("writing"));
    game.turn = 100;
    let library = Item::Building {
        building: crate::name!("library"),
    };
    assert!(game.can_produce(0, cid, &library));
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };
    let investment = game.item_cost_for_city(0, cid, &workshop) - 1.0;
    game.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert("building:workshop".to_string(), investment);
    assert_eq!(
        ai.research_or_industrial_foundation(&game, 0, cid, library.clone(), &plan),
        workshop
    );
    ai.reserve_targeted_research_buildings(&mut game, 0, &plan);
    assert_eq!(
        game.cities[&cid].queue.first(),
        Some(&workshop),
        "the early reservation must execute the production scorer's decision"
    );

    // Once the industrial debt is paid, the same reservation returns to the
    // Library. It never substitutes an unrelated district or repeatable project.
    let city = game.cities.get_mut(&cid).unwrap();
    city.queue.clear();
    city.buildings.push(crate::name!("workshop"));
    city.production_progress.clear();
    ai.reserve_targeted_research_buildings(&mut game, 0, &plan);
    assert_eq!(game.cities[&cid].queue.first(), Some(&library));
}

#[test]
fn adaptive_research_reservation_retains_its_screened_policy() {
    let (mut game, cid, workshop) = workshop_fixture();
    install_test_district(&mut game, cid, "campus");
    game.players[0].techs.insert(crate::name!("writing"));
    let library = Item::Building {
        building: crate::name!("library"),
    };
    let investment = game.item_cost_for_city(0, cid, &workshop) - 1.0;
    game.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert("building:workshop".to_string(), investment);
    let ai = AdvancedAi::new();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
    };
    assert_eq!(
        ai.research_or_industrial_foundation(&game, 0, cid, library.clone(), &plan),
        library
    );
}

#[test]
fn repayable_workshop_precedes_discretionary_spy_in_the_real_queue() {
    let (mut game, cid, workshop) = workshop_fixture();
    game.turn = 100;
    game.players[0]
        .civics
        .insert(crate::name!("diplomatic_service"));
    let spy = Item::Unit {
        unit: crate::name!("spy"),
    };
    assert!(game.can_produce(0, cid, &spy));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
    };
    let counts = ai.counts(&game, 0);
    assert!(
        ai.production_value(&game, 0, cid, &spy, &plan, &counts)
            > ai.production_value(&game, 0, cid, &workshop, &plan, &counts),
        "reproduce the old discretionary score winning"
    );
    ai.advanced_production(&mut game, 0, &plan);
    assert_eq!(
        game.cities[&cid].queue.first(),
        Some(&workshop),
        "the actual queue must invest instead of merely raising a score"
    );
}

#[test]
fn every_named_lane_reserves_only_a_safe_repayable_idle_investment() {
    let (mut game, cid, workshop) = workshop_fixture();
    game.turn = 100;
    for target in VictoryTarget::ALL {
        let ai = AdvancedAi::targeting(target);
        let mut plan = StrategicPlan {
            strategy: target.strategy(),
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 1,
            assessed_turn: game.turn,
        };
        assert_eq!(
            ai.profitable_industrial_foundation(&game, 0, cid, &plan),
            Some(workshop.clone())
        );
        plan.threatened_city = Some(cid);
        assert!(ai
            .profitable_industrial_foundation(&game, 0, cid, &plan)
            .is_none());
        plan.threatened_city = None;
        game.cities.get_mut(&cid).unwrap().last_attacked = game.turn;
        assert!(ai
            .profitable_industrial_foundation(&game, 0, cid, &plan)
            .is_none());
        game.cities.get_mut(&cid).unwrap().last_attacked = 0;
        game.cities.get_mut(&cid).unwrap().queue.push(Item::Unit {
            unit: crate::name!("warrior"),
        });
        assert!(ai
            .profitable_industrial_foundation(&game, 0, cid, &plan)
            .is_none());
        game.cities.get_mut(&cid).unwrap().queue.clear();
        game.max_turns = game.turn + 1;
        assert!(ai
            .profitable_industrial_foundation(&game, 0, cid, &plan)
            .is_none());
        game.max_turns = 250;
    }
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    install_test_district(&mut game, cid, "spaceport");
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: game.turn,
    };
    assert!(
        ai.profitable_industrial_foundation(&game, 0, cid, &plan)
            .is_none(),
        "a launch city's project priority is preserved"
    );
}

#[test]
fn production_foundation_includes_harbor_and_water_mill_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "production-foundation-includes-harbor-and-water-mill",
        |ai| ai.production_foundation_includes_harbor_and_water_mill,
    );
}

#[test]
fn expanded_production_foundation_reserves_water_mill_and_shipyard() {
    let mut game = Game::new(2, 32, 24, 5_419, 250, 0);
    game.game_speed = crate::setup::GameSpeed::Online;
    game.players[0].civ = "Rome".to_string();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = game.player_city_ids(0)[0];
    let center = game.cities[&cid].pos;
    game.players[0].techs.insert(crate::name!("wheel"));
    game.map.tiles.get_mut(&center).unwrap().river_edges = [true; 6];
    game.cities.get_mut(&cid).unwrap().pop = 5;
    game.turn = 40;
    game.board_written();

    let water_mill = Item::Building {
        building: crate::name!("water_mill"),
    };
    assert!(game.can_produce(0, cid, &water_mill));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: game.turn,
    };

    let off = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(
        off.profitable_industrial_foundation(&game, 0, cid, &plan)
            .is_none(),
        "off: Water Mill is not reserved by profitable_industrial_foundation"
    );
    let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
    on.enable_production_foundation_includes_harbor_and_water_mill();
    assert_eq!(
        on.profitable_industrial_foundation(&game, 0, cid, &plan),
        Some(water_mill.clone()),
        "on: repayable Water Mill is reserved on an idle river city"
    );

    // Complete Water Mill and install a Harbor + Lighthouse on adjacent coast for Shipyard.
    game.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("water_mill"));
    game.players[0].techs.extend([
        crate::name!("celestial_navigation"),
        crate::name!("mass_production"),
    ]);
    let ring1: Vec<crate::Pos> = game.nbrs(center).to_vec();
    let harbor_pos = ring1[0];
    let coast_pos = ring1[1];
    for pos in [harbor_pos, coast_pos] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("coast");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = Some(cid);
        let city = game.cities.get_mut(&cid).unwrap();
        if !city.owned_tiles.contains(&pos) {
            city.owned_tiles.push(pos);
        }
    }
    game.map.tiles.get_mut(&harbor_pos).unwrap().district = Some(crate::name!("harbor"));
    let city = game.cities.get_mut(&cid).unwrap();
    city.districts.insert(crate::name!("harbor"), harbor_pos);
    city.buildings.push(crate::name!("lighthouse"));
    game.turn = 90;
    game.board_written();

    let shipyard = Item::Building {
        building: crate::name!("shipyard"),
    };
    assert!(game.can_produce(0, cid, &shipyard));
    assert!(
        off.profitable_industrial_foundation(&game, 0, cid, &plan)
            .is_none(),
        "off: Shipyard is ignored because printed spec.yields.production is 0"
    );
    assert_eq!(
        on.profitable_industrial_foundation(&game, 0, cid, &plan),
        Some(shipyard),
        "on: Shipyard prices Harbor adjacency + coast Production and is reserved"
    );
}
