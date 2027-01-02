use super::*;
use crate::game::{install_test_district, GameOptions, TradeRoute};
use crate::setup::{BaseRuleset, GameSpeed};

/// A city with a Commercial Hub, a Campus and a Market that runs `project`, and a second city
/// that it trades with.
fn trading_city(ruleset: BaseRuleset, project: &str) -> (Game, u32, u32) {
    let mut g = Game::new_with(GameOptions {
        base_ruleset: ruleset,
        ..GameOptions::new(2, 32, 20, 22_025, 250, 0)
    });
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = true;
        tile.resource = None;
        tile.improvement = None;
    }
    let [home, other] = [(6, 6), (12, 6)]
        .map(|(x, y)| g.found_city_for(0, crate::hex::offset_to_axial(x, y), None));
    g.found_city_for(1, crate::hex::offset_to_axial(25, 10), None);
    for district in ["commercial_hub", "campus", "theater_square"] {
        install_test_district(&mut g, home, district);
    }
    for tile in g.map.tiles.values_mut() {
        if tile.district.is_none() {
            tile.improvement = Some(crate::name!("mine"));
        }
    }
    g.players[0]
        .techs
        .extend(["currency", "writing", "banking", "mining"].map(Name::new));
    let city = g.cities.get_mut(&home).unwrap();
    city.pop = 10;
    city.buildings.push(crate::name!("market"));
    city.queue = vec![Item::Project {
        project: Name::new(project),
    }];
    g.game_speed = GameSpeed::Online;
    g.turn = 60;
    g.board_written();
    (g, home, other)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if gene {
        ai.enable_banks_before_projects();
    }
    ai
}

fn plan(g: &Game, threatened_city: Option<u32>) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city,
        desired_cities: 6,
        assessed_turn: g.turn,
    }
}

fn route(origin: u32, dest: u32) -> TradeRoute {
    TradeRoute {
        origin,
        dest,
        owner: 0,
        ends: 200,
    }
}

fn builds(g: &Game, cid: u32, name: &str) -> bool {
    matches!(g.cities[&cid].queue.first(), Some(Item::Building { building }) if building == name)
}

#[test]
fn a_bank_goes_before_a_project_only_with_the_gene_and_in_a_league_game() {
    for (ruleset, gene, built) in [
        (BaseRuleset::Bbg, true, true),
        (BaseRuleset::Bbg, false, false),
        (BaseRuleset::Civ6, true, false),
    ] {
        for project in ["campus_research_grants", "commercial_hub_investment"] {
            let (mut g, home, _) = trading_city(ruleset, project);
            let plan = plan(&g, None);
            seat(gene).build_before_the_projects(&mut g, 0, &plan);
            assert_eq!(
                builds(&g, home, "bank"),
                built,
                "{ruleset:?} {gene}, {:?}, {:?}",
                g.city_yields(home),
                BasicAi::civ_building(&g, 0, home, "bank")
            );
        }
    }
}

/// A Water Mill pays more for its cost than an Exchange without routes, and less than one with.
#[test]
fn the_building_that_pays_most_for_its_cost_goes_first() {
    for (routes, first) in [(0, "water_mill"), (4, "stock_exchange")] {
        let (mut g, home, other) = trading_city(BaseRuleset::Bbg, "campus_research_grants");
        g.players[0]
            .techs
            .extend(["wheel", "economics"].map(Name::new));
        g.cities
            .get_mut(&home)
            .unwrap()
            .buildings
            .push(crate::name!("bank"));
        g.routes = vec![route(home, other); routes];
        g.board_written();
        let plan = plan(&g, None);
        seat(true).build_before_the_projects(&mut g, 0, &plan);
        assert!(builds(&g, home, first), "{:?}", g.cities[&home].queue);
    }
}

#[test]
fn a_city_that_would_take_too_long_keeps_its_project() {
    let (mut g, home, _) = trading_city(BaseRuleset::Bbg, "campus_research_grants");
    g.cities.get_mut(&home).unwrap().pop = 1;
    g.turn = 120;
    g.board_written();
    let plan = plan(&g, None);
    seat(true).build_before_the_projects(&mut g, 0, &plan);
    assert!(!builds(&g, home, "bank"));
}

#[test]
fn festivals_a_city_in_danger_and_the_last_turns_keep_the_project() {
    let (mut g, home, _) = trading_city(BaseRuleset::Bbg, "theater_square_festival");
    let calm = plan(&g, None);
    seat(true).build_before_the_projects(&mut g, 0, &calm);
    assert!(!builds(&g, home, "bank"));

    let (mut g, home, _) = trading_city(BaseRuleset::Bbg, "campus_research_grants");
    let danger = plan(&g, Some(home));
    seat(true).build_before_the_projects(&mut g, 0, &danger);
    assert!(!builds(&g, home, "bank"));

    g.turn = 139;
    g.board_written();
    let late = plan(&g, None);
    seat(true).build_before_the_projects(&mut g, 0, &late);
    assert!(!builds(&g, home, "bank"));
}

#[test]
fn the_gold_of_our_routes_counts() {
    let (mut g, home, other) = trading_city(BaseRuleset::Bbg, "campus_research_grants");
    let bank = g.rules.buildings[&crate::name!("bank")].clone();
    let counted = |g: &Game, gene| seat(gene).counted_route_gold(g, 0, home, &bank);
    assert_eq!(counted(&g, true), 0.0);
    g.routes = vec![route(home, other), route(home, other), route(other, home)];
    g.board_written();
    assert_eq!(counted(&g, true), 5.0);
    assert_eq!(counted(&g, false), 0.0);
}
