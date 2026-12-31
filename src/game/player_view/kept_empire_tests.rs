//! What is kept of an empire's cities outlives a change to the empire that pays none of
//! them, and one that pays a single city changes that city alone.

use super::kept_regions_tests::{stamps, three_cities};
use super::*;

/// Runs `change` on seat 1's empire and says whether what its cities share changed, and
/// which of them did. Every number kept is compared with a fresh one on both sides.
fn changed(g: &mut Game, change: impl FnOnce(&mut Game)) -> (bool, Vec<usize>) {
    let (shared, before) = stamps(g);
    change(g);
    let (now_shared, after) = stamps(g);
    let cities = (0..before.len()).filter(|&at| before[at] != after[at]);
    (shared != now_shared, cities.collect())
}

const NOTHING: (bool, Vec<usize>) = (false, Vec::new());

/// A route from seat 1's first city to seat 0's only one, which it returns.
fn route_abroad(g: &mut Game, cities: [u32; 3]) -> u32 {
    let abroad = g.player_city_ids(0)[0];
    g.routes.push(TradeRoute {
        origin: cities[0],
        dest: abroad,
        owner: 1,
        ends: g.turn + 30,
    });
    abroad
}

#[test]
fn an_alliance_reaches_the_cities_along_its_routes_and_from_its_third_level_all() {
    let (mut g, cities) = three_cities(0);
    route_abroad(&mut g, cities);
    let alliance = AllianceState {
        kind: "military".into(),
        points: 0.0,
        level: 1,
        ends: g.turn + 30,
    };
    for (one, other) in [(0, 1), (1, 0)] {
        g.players[one].alliances.insert(other, alliance.clone());
    }
    let becomes = |kind: &'static str, level: i32| {
        move |g: &mut Game| {
            for (one, other) in [(0, 1), (1, 0)] {
                let alliance = g.players[one].alliances.get_mut(&other).unwrap();
                (alliance.kind, alliance.level) = (kind.into(), level);
            }
        }
    };
    let science = |g: &Game| g.clone().city_yields(cities[0]).science;
    let before = science(&g);
    assert_eq!(changed(&mut g, becomes("research", 1)), (false, vec![0]));
    assert!(science(&g) > before, "fixture: a route that pays");
    assert_eq!(changed(&mut g, becomes("research", 2)), NOTHING);
    assert!(changed(&mut g, becomes("research", 3)).0);
    assert!(changed(&mut g, becomes("religious", 3)).0);

    let ends = g.players[1].alliances[&0].ends;
    let (shared, cities) = changed(&mut g, |g| g.turn = ends);
    assert!(shared && cities.contains(&0), "it is over");
}

#[test]
fn an_envoy_counts_when_it_is_the_first_the_third_or_the_sixth() {
    let (mut g, _) = three_cities(1);
    let minor = g.players.iter().find(|player| player.is_city_state());
    let minor = minor.unwrap().id;
    g.place_city(minor, (32, 20), None);
    g.players[1].envoys.clear();
    g.players[1].envoys.push((minor, 0));
    for envoys in 1..=8 {
        let sends = |g: &mut Game| g.players[1].envoys[0].1 = envoys;
        let paid = g.clone();
        let moved = changed(&mut g, sends);
        let tier = [1, 3, 6].contains(&envoys);
        assert_eq!(moved.0, tier, "{envoys}");
        assert!(tier || moved == NOTHING, "{envoys}");
        if envoys == 1 {
            let capital = g.player_city_ids(1)[0];
            assert_ne!(
                g.clone().city_yields(capital),
                paid.clone().city_yields(capital),
                "fixture: a city-state that pays"
            );
        }
    }
}

#[test]
fn a_trading_post_pays_the_city_whose_route_passes_it() {
    let (mut g, cities) = three_cities(0);
    let post = |city: u32| move |g: &mut Game| g.establish_trading_post(1, city);
    let abroad = g.player_city_ids(0)[0];
    let mut without = g.clone();
    assert_eq!(changed(&mut without, post(abroad)), NOTHING, "no route");

    route_abroad(&mut g, cities);
    let gold = |g: &Game| g.clone().city_yields(cities[0]).gold;
    let before = gold(&g);
    assert_eq!(changed(&mut g, post(abroad)), (false, vec![0]));
    assert!(gold(&g) > before, "fixture: a post that pays");
}

#[test]
fn a_great_person_pays_nobody_but_the_suzerain_of_antananarivo() {
    let (mut g, _) = three_cities(1);
    let minor = g.players.iter().find(|player| player.is_city_state());
    let minor = minor.unwrap().id;
    g.players[minor].civ = "Antananarivo".into();
    g.place_city(minor, (32, 20), None);
    g.players[1].gp_claimed.insert("engineer".into(), 1);
    g.players[1].great_people.push("great_person".into());
    let claims = |g: &mut Game| {
        *g.players[1].gp_claimed.get_mut("engineer").unwrap() += 1;
        g.players[1].great_people.push("great_person".into());
    };
    assert_eq!(changed(&mut g, claims), NOTHING);

    g.players[1].envoys.clear();
    g.players[1].envoys.push((minor, 4));
    assert_eq!(g.suzerain_of(minor), Some(1), "fixture");
    assert!(changed(&mut g, claims).0);
}

#[test]
fn weariness_changes_the_cities_that_pay_for_it() {
    let (mut g, cities) = three_cities(0);
    let grows = |g: &mut Game, at: usize, pop: i32| {
        g.cities.get_mut(&cities[at]).unwrap().pop = pop;
    };
    let tires = |g: &mut Game| {
        g.players[1].war_weariness_by_enemy.insert(1, 400.0);
    };
    // As many citizens as make one Amenity less tell.
    let tells = |pop: i32| {
        let mut g = g.clone();
        grows(&mut g, 0, pop);
        let before = g.clone().city_yields(cities[0]);
        tires(&mut g);
        g.clone().city_yields(cities[0]) != before
    };
    let pop = (4..20).find(|&pop| tells(pop));
    let pop = pop.expect("fixture: a city that feels it");
    grows(&mut g, 0, pop);
    assert_eq!(changed(&mut g, tires), (false, vec![0]));

    // The most populous city pays. Another one grows past it.
    let grown = |g: &mut Game| grows(g, 1, pop + 1);
    assert_eq!(changed(&mut g, grown), (false, vec![0, 1]));
}
