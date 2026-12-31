use super::*;
use crate::game::TradeRoute;

/// Four civilizations that have met, the last with Culture for `made` tourists.
fn four_majors(made: i64) -> Game {
    let mut g = Game::new_full(4, 40, 24, 774_611, 200, 0, false);
    for one in 0..4 {
        for other in (0..4).filter(|other| *other != one) {
            g.players[one].met.insert(other);
        }
    }
    g.players[3].culture_lifetime = made as f64 * 100.0;
    g
}

/// Gives `source` the Tourism that would draw `tourists` from player 3.
fn draws(g: &mut Game, source: usize, tourists: i64) {
    let divisor = g.tourism_per_visitor();
    g.players[source]
        .tourism_pressure
        .insert(3, tourists as f64 * divisor + 1.0);
}

/// In 17 logged duels our home tourists ran out. From then on the rival's
/// visitors grew with our Culture and no longer with its Tourism.
#[test]
fn a_civilization_hands_out_only_the_tourists_it_has() {
    let mut g = four_majors(30);
    draws(&mut g, 0, 12);
    draws(&mut g, 1, 18);
    assert_eq!((g.foreign_tourists(0), g.foreign_tourists(1)), (12, 18));
    assert_eq!(g.domestic_tourists(3), 0);

    // Three times what it has, so a third of what each would draw.
    draws(&mut g, 0, 24);
    draws(&mut g, 1, 36);
    draws(&mut g, 2, 30);
    let visitors: Vec<i64> = (0..3).map(|pid| g.foreign_tourists(pid)).collect();
    assert_eq!(visitors, [8, 12, 10]);
    assert_eq!(g.domestic_tourists(3), 0);
    {
        // The same where one count of all serves each of them.
        let _memo = g.query_memo();
        let together: Vec<i64> = (0..3).map(|pid| g.foreign_tourists(pid)).collect();
        assert_eq!(together, visitors);
        assert_eq!(g.domestic_tourists(3), 0);
    }

    // More Culture, and the same Tourism draws more again.
    g.players[3].culture_lifetime = 6_000.0;
    assert_eq!(g.foreign_tourists(1), 24);
}

#[test]
fn a_fallen_rival_takes_no_share_of_the_tourists() {
    let mut g = four_majors(30);
    draws(&mut g, 0, 30);
    draws(&mut g, 1, 30);
    assert_eq!(g.foreign_tourists(0), 15);
    g.players[1].alive = false;
    assert_eq!(g.foreign_tourists(0), 30);
}

/// With only our own route between us, a rival drew 1,235 visitors in the
/// logged duels where 786 were due without the bonus.
#[test]
fn a_route_from_either_side_brings_both_the_bonus() {
    let mut g = four_majors(0);
    let mut land = g
        .map
        .tiles
        .values()
        .filter(|tile| !g.rules.is_water(tile) && g.rules.is_passable(tile))
        .map(|tile| tile.pos)
        .collect::<Vec<_>>()
        .into_iter();
    let here = land.next().unwrap();
    let there = land.find(|pos| g.wdist(here, *pos) >= 6).unwrap();
    let home = g.found_city_for(0, here, None);
    let abroad = g.found_city_for(1, there, None);
    let plain =
        |g: &Game, source, target| g.international_tourism_multiplier(source, target, false);
    let before = (plain(&g, 0, 1), plain(&g, 1, 0));
    g.routes.push(TradeRoute {
        owner: 0,
        origin: home,
        dest: abroad,
        ends: g.turn + 20,
    });
    assert_eq!(plain(&g, 0, 1), before.0 + 0.25);
    assert_eq!(plain(&g, 1, 0), before.1 + 0.25);
    assert!(!g.has_tourism_trade_route(0, 2));
    assert!(!g.has_tourism_trade_route(2, 1));
    g.turn += 20;
    assert!(!g.has_tourism_trade_route(1, 0));
}
