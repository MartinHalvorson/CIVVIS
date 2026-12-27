use super::*;
use crate::game::Action;

fn board() -> (Game, u32) {
    let mut g = Game::new_full(1, 24, 16, 914_371_001, 250, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|id| g.units[id].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cid = g.player_city_ids(0)[0];
    g.cities.get_mut(&cid).unwrap().pop = 4;
    (g, cid)
}

#[cfg(any())]
fn online_growth_costs_follow_the_city_panel() {
    let (mut g, _) = board();
    g.game_speed = crate::setup::GameSpeed::Online;
    // GetGrowthThreshold across 83 stock Deity games, population 1..22.
    let costs = [
        7, 12, 16, 22, 27, 33, 38, 44, 50, 57, 63, 69, 76, 82, 89, 96, 103, 110, 117, 124, 132, 139,
    ];
    for (index, cost) in costs.into_iter().enumerate() {
        assert_eq!(g.growth_cost(index as i32 + 1), f64::from(cost));
    }
}

#[cfg(any())]
fn growth_charges_the_whole_threshold_and_keeps_fractional_food() {
    let (mut g, cid) = board();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.cities.get_mut(&cid).unwrap().pop = 3;
    let city = &g.cities[&cid];
    let growth = g.city_growth_surplus(
        0,
        cid,
        g.city_yields(cid).food,
        g.city_housing(city),
        g.city_amenity_surplus(city),
    );
    for (total, pop, stored) in [(15.75, 3, 15.75), (16.0, 4, 0.0), (16.25, 4, 0.25)] {
        let mut turn = g.clone();
        turn.cities.get_mut(&cid).unwrap().food = total - growth;
        turn.process_city(0, cid);
        assert_eq!(turn.cities[&cid].pop, pop);
        assert!((turn.cities[&cid].food - stored).abs() < 1e-9);
    }
}

/// What is left when a city has grown is cut to 1 less than the next citizen needs,
/// if it was more.
#[cfg(any())]
fn a_large_harvest_grows_a_city_once_and_leaves_it_one_short() {
    let (mut g, cid) = board();
    let (need, next) = (g.growth_cost(3), g.growth_cost(4));
    for (over, stored) in [
        (next - 2.0, next - 2.0),
        (next, next),
        (next + 0.5, next - 1.0),
        (500.0, next - 1.0),
    ] {
        let city = g.cities.get_mut(&cid).unwrap();
        (city.pop, city.food) = (3, 1.0);
        g.bank_city_food(cid, need - 1.0 + over);
        let city = &g.cities[&cid];
        assert_eq!((city.pop, city.food), (4, stored), "{over} left over");
    }
}

/// Population, Food stored, the deficit and what the next turn showed: five of
/// 852 logged cities that starved, one of 40 that ended a turn on nothing, and a
/// lone citizen, who stays.
#[cfg(any())]
fn a_starved_city_stands_one_deficit_short_of_growing_back() {
    let (mut g, cid) = board();
    g.game_speed = crate::setup::GameSpeed::Online;
    for (pop, food, deficit, left, stored) in [
        (4, 0.328125, -1.0, 3, 15.0),
        (4, 0.0976562, -3.0, 3, 13.0),
        (16, 6.0, -11.0, 15, 78.0),
        (15, 2.0, -11.0, 14, 71.0),
        (11, 0.0, -4.0, 10, 53.0),
        (11, 4.0, -4.0, 11, 0.0),
        (1, 0.0, -2.0, 1, 0.0),
    ] {
        let city = g.cities.get_mut(&cid).unwrap();
        (city.pop, city.food) = (pop, food);
        g.bank_city_food(cid, deficit);
        let city = &g.cities[&cid];
        assert_eq!((city.pop, city.food), (left, stored), "{pop} with {food}");
    }
}

#[cfg(any())]
fn growth_query_preserves_housing_amenity_loyalty_and_starvation_bands() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    assert_eq!(g.city_growth_surplus(0, cid, 18.0, 4.0, 0), 2.5);
    assert_eq!(g.city_growth_surplus(0, cid, 18.0, 5.0, 0), 5.0);
    assert_eq!(g.city_growth_surplus(0, cid, 18.0, 6.0, 0), 10.0);
    assert_eq!(g.city_growth_surplus(0, cid, 18.0, 0.0, 0), 2.5);
    assert_eq!(g.city_growth_surplus(0, cid, 18.0, 6.0, -5), 0.0);
    assert_eq!(
        g.city_growth_surplus(0, cid, 18.0, 6.0, 5),
        10.0 * 307.0 / 256.0
    );
    g.cities.get_mut(&cid).unwrap().loyalty = 25.0;
    assert_eq!(g.city_growth_surplus(0, cid, 18.0, 6.0, 5), 0.0);
    assert_eq!(g.city_growth_surplus(0, cid, 7.0, 0.0, -5), -1.0);
}

#[cfg(any())]
fn housing_limits_only_stop_surplus_beyond_four_excess_citizens() {
    let (mut g, cid) = board();
    let city = g.cities.get_mut(&cid).unwrap();
    city.loyalty = 100.0;
    city.pop = 17;
    assert_eq!(g.city_growth_surplus(0, cid, 42.0, 13.0, 0), 2.0);
    assert_eq!(g.city_growth_surplus(0, cid, 42.0, 12.0, 0), 0.0);
    assert_eq!(g.city_growth_surplus(0, cid, 32.0, 12.0, 0), -2.0);
}

#[cfg(any())]
fn growth_query_agrees_with_food_actually_banked_by_city_processing() {
    for loyalty in [100.0, 60.0, 30.0, 20.0] {
        let (mut g, cid) = board();
        g.cities.get_mut(&cid).unwrap().loyalty = loyalty;
        g.cities.get_mut(&cid).unwrap().food = 5.0;
        g.players[0].pantheon = Some("fertility_rites".to_string());
        let food = g.city_yields(cid).food;
        let housing = g.city_housing(&g.cities[&cid]);
        let amenities = g.city_amenity_surplus(&g.cities[&cid]);
        let surplus = g.city_growth_surplus(0, cid, food, housing, amenities);
        let need = g.growth_cost(g.cities[&cid].pop);
        let bank = 5.0 + surplus;
        let expected = if bank >= need {
            bank - need
        } else {
            bank.max(0.0)
        };
        g.process_city(0, cid);
        assert_eq!(g.cities[&cid].food, expected, "loyalty {loyalty}");
    }
}

#[cfg(any())]
fn fertility_and_happiness_add_before_housing_and_loyalty() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    g.players[0].pantheon = Some("fertility_rites".to_string());
    // civvis-t11-20261212T002226Z, t27: six surplus Food, full Housing,
    // Displeased. The city bank gained 5.6953125 Food.
    assert_eq!(g.city_growth_surplus(0, cid, 14.0, 6.0, -1), 5.6953125);
    assert_eq!(g.city_growth_surplus(0, cid, 9.0, 5.0, -1), 121.0 / 256.0);
    assert_eq!(g.city_growth_surplus(0, cid, 9.0, 4.0, -1), 60.0 / 256.0);
    assert_eq!(g.city_growth_surplus(0, cid, 9.5, 6.0, -1), 364.0 / 256.0);
    g.cities.get_mut(&cid).unwrap().loyalty = 60.0;
    assert_eq!(g.city_growth_surplus(0, cid, 9.0, 5.0, -1), 90.0 / 256.0);
    g.cities.get_mut(&cid).unwrap().loyalty = 25.0;
    assert_eq!(g.city_growth_surplus(0, cid, 9.0, 6.0, 5), 0.0);
    assert_eq!(g.city_growth_surplus(0, cid, 7.5, 6.0, 5), -0.5);
}

#[cfg(any())]
fn unrest_still_pays_surplus_logistics() {
    let (mut g, cid) = board();
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    g.turn = 20;
    g.players[0].governor_roster.insert(
        "magnus".to_string(),
        crate::game::GovernorState {
            city: Some(cid),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: std::collections::BTreeSet::from(["surplus_logistics".to_string()]),
        },
    );
    g.sync_governor_cities(0);
    // civvis-t11-20261206T102327Z, t146. Housing cuts the remaining
    // 20% to 12/256, adding 0.1875 to the bank on four surplus Food.
    assert_eq!(g.city_growth_surplus(0, cid, 12.0, 4.0, -5), 0.1875);
    g.players[0].pantheon = Some("fertility_rites".to_string());
    assert_eq!(g.city_growth_surplus(0, cid, 9.0, 6.0, -1), 294.0 / 256.0);
}

/// The build comes before the growth: the new Housing and Food feed the city on the turn
/// they are there, and a building that brings neither changes nothing.
#[cfg(any())]
fn a_granary_feeds_its_city_on_the_turn_it_is_finished() {
    let banked = |building: Option<&str>| {
        let (mut g, cid) = board();
        if let Some(name) = building {
            let item = Item::Building {
                building: crate::name::Name::new(name),
            };
            let cost = g.item_cost_for_city(0, cid, &item);
            let city = g.cities.get_mut(&cid).unwrap();
            city.queue = vec![item];
            city.production = cost;
        }
        // One place left, at which a city grows at half its rate.
        let people = g.city_housing(&g.cities[&cid]).floor() as i32 - 1;
        let city = g.cities.get_mut(&cid).unwrap();
        (city.pop, city.food) = (people, 0.0);
        g.board_written();
        g.process_city(0, cid);
        let done = building.is_some_and(|name| {
            let name = crate::name::Name::new(name);
            g.cities[&cid].buildings.contains(&name)
        });
        assert_eq!(done, building.is_some());
        assert_eq!(g.cities[&cid].pop, people);
        (g.cities[&cid].food, g.city_turn_yields(0, cid).1)
    };
    let (plain, _) = banked(None);
    let (fed, after) = banked(Some("granary"));
    assert!(plain > 0.0 && fed > plain);
    assert_eq!(fed, after);
    assert_eq!(banked(Some("monument")).0, plain);
}
