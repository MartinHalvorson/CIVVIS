//! Whose Traders go to Pingala's city, and by which titles.

use super::*;
use crate::setup::BaseRuleset;

/// `majors` majors on grass: two cities of ours within reach of a third that has two
/// districts, so every route of ours pays most there.
fn table(majors: usize, ruleset: BaseRuleset) -> (Game, u32, u32, u32) {
    let mut options = crate::game::GameOptions::new(majors, 76, 48, 713_019, 250, 0);
    options.barbarians = false;
    options.base_ruleset = ruleset;
    let mut g = Game::new_with(options);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    let home = g.found_city_for(0, (5, 4), None);
    let second = g.found_city_for(0, (5, 9), None);
    let hub = g.found_city_for(0, (10, 6), None);
    for (district, pos) in [("campus", (11, 6)), ("industrial_zone", (9, 6))] {
        let district = Name::new(district);
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.owner_city = Some(hub);
        tile.district = Some(district);
        let city = g.cities.get_mut(&hub).unwrap();
        city.districts.insert(district, pos);
    }
    g.players[0].civ = "Rome".to_string();
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.current = 0;
    g.board_written();
    (g, home, second, hub)
}

fn science() -> AdvancedAi {
    AdvancedAi::targeting(VictoryTarget::Science)
}

#[test]
fn the_second_trader_moves_to_a_city_that_sends_the_hub_nothing() {
    let (mut g, home, second, hub) = table(10, BaseRuleset::Bbg);
    let trader = g.spawn_unit("trader", 0, (5, 4));
    let ai = science();
    let moves = |ai: &AdvancedAi, g: &Game| {
        ai.trader_transfers_to_a_better_start(g, 0, trader, home, GrandStrategy::Science)
    };
    let goes = |g: &Game, from: u32| {
        (ai.best_trade_route_destination(g, 0, from, GrandStrategy::Science)).map(|(_, dest)| dest)
    };
    assert_eq!(goes(&g, home), Some(hub));
    assert_eq!(moves(&ai, &g), None, "its own city can serve the hub");
    g.routes.push(crate::game::TradeRoute {
        origin: home,
        dest: hub,
        owner: 0,
        ends: g.turn + 30,
    });
    assert_eq!(goes(&g, home), Some(second));
    assert_eq!(moves(&ai, &g), Some(second));
    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(moves(&culture, &g), None, "a seat on Science alone");
}

#[test]
fn only_a_science_seat_among_ten_under_the_leagues_rules_takes_the_title_for_routes() {
    let offered = ["campus_buildings", "domestic_trade", "grants"].map(Name::new);
    let title = |ai: &AdvancedAi, g: &Game, who: &str| ai.hub_title(g, 0, who, &offered);
    let (mut league, ..) = table(10, BaseRuleset::Bbg);
    let routes = Some("domestic_trade".to_string());
    assert_eq!(title(&science(), &league, "pingala"), routes);
    assert_eq!(title(&science(), &league, "magnus"), None);
    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(title(&culture, &league, "pingala"), None);
    let (stock, ..) = table(10, BaseRuleset::Civ6);
    assert_eq!(title(&science(), &stock, "pingala"), None);
    let (small, ..) = table(6, BaseRuleset::Bbg);
    assert_eq!(title(&science(), &small, "pingala"), None);
    league.difficulty = "deity".to_string();
    assert_eq!(title(&science(), &league, "pingala"), None);
}

#[test]
fn the_launches_come_right_after_the_routes_once_rocketry_is_known() {
    let (mut g, ..) = table(10, BaseRuleset::Bbg);
    let offered = ["grants", "space_initiative"].map(Name::new);
    let title = |g: &Game| science().hub_title(g, 0, "pingala", &offered);
    assert_eq!(title(&g).as_deref(), Some("grants"));
    g.players[0].techs.insert(crate::name!("rocketry"));
    assert_eq!(title(&g).as_deref(), Some("space_initiative"));
}

#[test]
fn a_live_trader_is_sent_to_the_better_start_before_its_route() {
    let (mut g, home, second, hub) = table(10, BaseRuleset::Bbg);
    let trader = g.spawn_unit("trader", 0, (5, 4));
    g.units.get_mut(&trader).unwrap().moves_left = 0.0;
    g.routes.push(crate::game::TradeRoute {
        origin: home,
        dest: hub,
        owner: 0,
        ends: g.turn + 30,
    });
    let none = BTreeSet::new();
    let sent = |ai: &AdvancedAi, g: &Game, kept: &BTreeSet<u32>| {
        ai.native_hub_trade_origin(g, 0, trader, kept)
    };
    assert_eq!(sent(&science(), &g, &none), None, "not a live Trader");
    let facts = crate::game::HostUnitFacts {
        civ6_id: Some(1000),
        ..Default::default()
    };
    std::sync::Arc::make_mut(&mut g.host_unit_facts).insert(trader, facts);
    assert_eq!(sent(&science(), &g, &none), Some(second));
    let kept = BTreeSet::from([second, hub]);
    assert_eq!(sent(&science(), &g, &kept), None, "each city starts one");
    g.difficulty = "emperor".to_string();
    assert_eq!(sent(&science(), &g, &none), None, "rivals with a bonus");
    let mut opened = science();
    opened.enable_big_table_routes_meet_at_pingala();
    assert_eq!(sent(&opened, &g, &none), Some(second));
}
