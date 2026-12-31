//! `trade_routes/range.rs`: how far a Trade Route reaches, and what a finished
//! one leaves behind.

use super::*;

/// Grassland from edge to edge, two majors who have met and a city-state, all
/// with Foreign Trade.
fn plain() -> Game {
    let mut game = Game::new_full(2, 64, 30, 742_202, 250, 1, false);
    game.units.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        tile.district = None;
    }
    game.record_contact(0, 1);
    for pid in 0..2 {
        game.players[pid]
            .civics
            .insert(crate::name!("foreign_trade"));
        game.players[pid].civ = "Zulu".into();
    }
    game
}

/// Every tile of the columns `from..=to` becomes `terrain`.
fn strip(game: &mut Game, from: i32, to: i32, terrain: &str) {
    let across = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&(q, row)| (from..=to).contains(&crate::hex::axial_to_offset(q, row).0))
        .collect::<Vec<_>>();
    for pos in across {
        game.map.tiles.get_mut(&pos).unwrap().terrain = Name::new(terrain);
    }
}

/// The tile in column `col` of row 14.
fn at(col: i32) -> Pos {
    crate::hex::offset_to_axial(col, 14)
}

fn reaches(game: &Game, from: u32, to: u32) -> bool {
    game.can_establish_trade_route(0, from, to)
}

#[test]
fn a_route_by_land_walks_fifteen_tiles_and_round_the_mountains() {
    let mut game = plain();
    let home = game.place_city(0, at(5), None);
    let near = game.place_city(1, at(20), None);
    let far = game.place_city(1, at(36), None);
    assert_eq!(game.wdist(at(5), at(20)), 15);
    assert!(reaches(&game, home, near));
    assert!(!reaches(&game, home, far));
    // A range across the way, open a long way off, leaves the city as close
    // and the walk too long.
    strip(&mut game, 12, 12, "mountain");
    assert!(!reaches(&game, home, near), "nobody walks over a mountain");
}

#[test]
fn a_post_on_the_way_starts_the_count_again_but_not_an_enemys() {
    let mut game = plain();
    let home = game.place_city(0, at(5), None);
    let midway = game.place_city(0, at(17), None);
    let far = game.place_city(1, at(31), None);
    assert!(
        !reaches(&game, home, far),
        "a city without a post is no help"
    );
    game.establish_trading_post(0, midway);
    assert!(reaches(&game, home, far));
    // It does as well in a city of somebody else's, until we fight them.
    let state = (0..game.players.len())
        .find(|&pid| game.players[pid].is_city_state())
        .unwrap();
    game.cities.get_mut(&midway).unwrap().owner = state;
    assert!(reaches(&game, home, far));
    game.at_war.insert(pair(0, state));
    assert!(!reaches(&game, home, far));
}

#[test]
fn a_route_by_sea_goes_twice_as_far_once_traders_embark() {
    let mut game = plain();
    // Home stands on the shore of a sea 28 tiles wide.
    strip(&mut game, 6, 33, "ocean");
    let home = game.place_city(0, at(5), None);
    let port = game.place_city(1, at(34), None);
    let inland = game.place_city(1, at(51), None);
    assert!(!reaches(&game, home, port), "no Trader embarks yet");
    // Shipbuilding is `EmbarkAll`: Celestial Navigation is not the only way.
    game.players[0].techs.insert(crate::name!("shipbuilding"));
    assert!(reaches(&game, home, port), "29 tiles, and Ocean is no bar");
    assert!(!reaches(&game, home, inland));
    game.players[0].techs.clear();
    game.players[0]
        .techs
        .insert(crate::name!("celestial_navigation"));
    assert!(reaches(&game, home, port));
}

/// While a guard lives, a city's ways are worked out once for every destination. Asked
/// under a guard or not, for one city or all of them, a way is the same; and a guard that
/// opens after a war shut a Trading Post finds the way past it gone.
#[test]
fn a_guard_keeps_the_ways_only_while_it_lives() {
    let mut game = plain();
    let homes = [5, 12].map(|col| game.place_city(0, at(col), None));
    let post = game.place_city(1, at(20), None);
    let far = game.place_city(1, at(33), None);
    game.players[0]
        .counters
        .insert(format!("trading_post_city:{post}"), 1);
    let places: Vec<Pos> = game.cities.values().map(|city| city.pos).collect();
    let every_way = |game: &Game| {
        let mut ways = Vec::new();
        for pid in 0..2 {
            for &from in &places {
                for &to in places.iter().filter(|&&to| to != from) {
                    ways.push(game.trade_route_way(pid, from, to));
                }
            }
        }
        ways
    };
    let lists = |game: &Game| {
        homes.map(|home| game.trade_route_destinations(0, home).collect::<Vec<u32>>())
    };
    let (before, listed) = (every_way(&game), lists(&game));
    assert!(listed.iter().all(|dests| dests.contains(&far)));
    {
        let _guard = game.query_memo();
        for _ in 0..2 {
            assert_eq!(every_way(&game), before);
            assert_eq!(lists(&game), listed);
        }
    }
    game.at_war.insert((0, 1));
    let after = every_way(&game);
    let beyond = |ways: &[Option<_>]| ways.iter().filter(|way| way.is_some()).count();
    assert!(
        beyond(&after) < beyond(&before),
        "the post is an enemy's now"
    );
    let _guard = game.query_memo();
    assert_eq!(every_way(&game), after);
}

#[test]
fn a_finished_route_leaves_a_post_at_both_ends() {
    let mut game = plain();
    let home = game.place_city(0, at(5), None);
    let minor = game
        .players
        .iter()
        .position(|player| player.is_city_state())
        .unwrap();
    let state = game.place_city(minor, at(12), None);
    let route = TradeRoute {
        origin: home,
        dest: state,
        owner: 0,
        ends: 1,
    };
    game.note_completed_trade_route_moments(0, &route);
    for city in [home, state] {
        assert!(game.players[0]
            .counters
            .contains_key(&format!("trading_post_city:{city}")));
    }
    // A post in a city-state pays like any other abroad, one at home nothing,
    // and neither is a post in a civilization.
    assert_eq!(game.trading_post_route_gold(0, home, state), 1.0);
    assert!(!game.players[0]
        .counters
        .contains_key(&format!("trading_post_in:{minor}")));
}

#[test]
fn portugal_trades_abroad_from_shore_to_shore() {
    let mut game = plain();
    strip(&mut game, 6, 8, "coast");
    game.players[0].civ = "Portugal".into();
    let home = game.place_city(0, at(5), None);
    let port = game.place_city(1, at(9), None);
    let inland = game.place_city(1, at(14), None);
    let ours = game.place_city(0, at(18), None);
    assert!(reaches(&game, home, port), "its Traders embark at once");
    assert!(!reaches(&game, home, inland));
    assert!(reaches(&game, home, ours), "at home it goes where it likes");
}

#[test]
fn owned_coast_is_no_place_to_embark() {
    let mut game = plain();
    strip(&mut game, 8, 12, "coast");
    game.players[0].techs.insert(crate::name!("shipbuilding"));
    let home = game.place_city(0, at(6), None);
    let port = game.place_city(1, at(13), None);
    for col in 7..=8 {
        game.map.tiles.get_mut(&at(col)).unwrap().owner_city = Some(home);
    }
    assert!(!reaches(&game, home, port), "home stands a tile inland");
    let tile = game.map.tiles.get_mut(&at(8)).unwrap();
    tile.district = Some(crate::name!("harbor"));
    assert!(reaches(&game, home, port), "by land to the Harbor");
}

/// The Gold a route from `from` to `to` is offered for its way.
fn offered(game: &Game, from: u32, to: u32) -> f64 {
    game.offered_way_gold(0, &game.cities[&from], &game.cities[&to])
}

/// The Gold a route on the road from `from` to `to` has for its way.
fn paid(game: &Game, from: u32, to: u32) -> f64 {
    game.route_way_gold(from, &game.cities[&to])
}

#[test]
fn water_doubles_the_gold_of_the_destinations_districts() {
    let mut game = plain();
    strip(&mut game, 6, 9, "coast");
    game.players[0].techs.insert(crate::name!("shipbuilding"));
    let home = game.place_city(0, at(5), None);
    let port = game.place_city(1, at(10), None);
    let inland = game.place_city(1, at(19), None);
    // Four of six tiles are water, more than the half that doubles: the City
    // Center's 3 Gold, and no more with 3 for a Commercial Hub than twice that.
    assert_eq!(offered(&game, home, port), 3.0);
    let hub = at(11);
    let city = game.cities.get_mut(&port).unwrap();
    city.districts.insert(crate::name!("commercial_hub"), hub);
    assert_eq!(offered(&game, home, port), 6.0);
    // Four tiles in fifteen, cut to a 256th: 2 x 4 / 15 is 136 of them.
    assert_eq!(offered(&game, home, inland), 3.0 * 136.0 / 256.0);
    // At home districts pay Food and Production, and the way adds nothing.
    let ours = game.place_city(0, at(14), None);
    assert_eq!(offered(&game, home, ours), 0.0);
}

#[test]
fn railroads_count_like_water_and_roads_do_not() {
    let mut game = plain();
    let home = game.place_city(0, at(5), None);
    let far = game.place_city(1, at(15), None);
    for col in 6..=8 {
        game.map.tiles.get_mut(&at(col)).unwrap().road = 4;
    }
    assert_eq!(offered(&game, home, far), 0.0, "Modern Roads");
    for col in 6..=8 {
        game.map.tiles.get_mut(&at(col)).unwrap().road = 5;
    }
    // Three tiles of eleven: 2 x 3 / 11 is 139 of 256.
    assert_eq!(offered(&game, home, far), 3.0 * 139.0 / 256.0);
    // The way is scored from its second tile on, and to its last.
    game.map.tiles.get_mut(&at(5)).unwrap().road = 5;
    assert_eq!(offered(&game, home, far), 3.0 * 139.0 / 256.0);
    game.map.tiles.get_mut(&at(15)).unwrap().road = 5;
    assert_eq!(offered(&game, home, far), 3.0 * 186.0 / 256.0);
}

#[test]
fn a_canal_on_the_way_is_worth_fifteen_the_wonder_or_the_district() {
    let mut game = plain();
    let home = game.place_city(0, at(2), None);
    let midway = game.place_city(0, at(16), None);
    let far = game.place_city(1, at(30), None);
    game.establish_trading_post(0, midway);
    // Mountains on both sides leave one way through.
    strip(&mut game, 22, 22, "mountain");
    let gap = game.map.tiles.get_mut(&at(22)).unwrap();
    gap.terrain = crate::name!("grassland");
    assert_eq!(offered(&game, home, far), 0.0);
    let gap = game.map.tiles.get_mut(&at(22)).unwrap();
    gap.wonder = Some(crate::name!("panama_canal"));
    // 15 for 29 tiles is 132 of 256.
    assert_eq!(offered(&game, home, far), 3.0 * 132.0 / 256.0);
    let gap = game.map.tiles.get_mut(&at(22)).unwrap();
    gap.wonder = None;
    gap.district = Some(crate::name!("canal"));
    assert_eq!(offered(&game, home, far), 3.0 * 132.0 / 256.0);
}

#[test]
fn of_two_ways_as_cheap_the_trader_takes_the_less_bare_then_the_one_with_more_cities() {
    let mut game = plain();
    let from = at(5);
    let to = crate::hex::offset_to_axial(12, 18);
    let home = game.place_city(0, from, None);
    let far = game.place_city(1, to, None);
    let way = |game: &Game| game.trade_route_way(0, from, to).unwrap().tiles;
    // Tiles four steps out, each on a way as short as any.
    let halfway: Vec<Pos> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|&pos| {
            game.wdist(from, pos) == 4 && 4 + game.wdist(pos, to) == game.wdist(from, to)
        })
        .collect();
    let (paved, city) = (halfway[0], *halfway.last().unwrap());
    assert!(game.wdist(paved, city) >= 2, "{halfway:?}");
    let pave = |game: &mut Game, pos: Pos| game.map.tiles.get_mut(&pos).unwrap().road = 1;
    pave(&mut game, paved);
    let by_road = way(&game);
    assert!(by_road.contains(&paved), "the road");
    // A city is no more bare than a road, and decides between the two.
    game.place_city(0, city, None);
    assert!(way(&game).contains(&city), "the city");
    pave(&mut game, by_road[0]);
    pave(&mut game, by_road[1]);
    assert!(way(&game).contains(&paved), "less bare land by road");
    assert!(game.can_establish_trade_route(0, home, far));
}

/// Over a hill in two steps or round it in three, for 3 either way.
#[test]
fn of_two_ways_as_cheap_and_as_bare_the_trader_takes_the_shorter() {
    let mut game = plain();
    let (from, hill, to) = (at(5), at(6), at(7));
    game.place_city(0, from, None);
    game.place_city(1, to, None);
    game.map.tiles.get_mut(&hill).unwrap().hills = true;
    let beside = |end: Pos| {
        let mut both = game.map.neighbors(end).to_vec();
        both.retain(|&pos| game.wdist(pos, hill) == 1 && pos != from && pos != to);
        both
    };
    let first = beside(from)[0];
    let second = beside(to)
        .into_iter()
        .find(|&pos| game.wdist(pos, first) == 1)
        .unwrap();
    let way = |game: &Game| game.trade_route_way(0, from, to).unwrap().tiles;
    game.map.tiles.get_mut(&first).unwrap().road = 1;
    assert_eq!(way(&game)[..], [hill, to]);
    game.map.tiles.get_mut(&second).unwrap().road = 1;
    assert_eq!(way(&game)[..], [first, second, to]);
}

#[test]
fn the_bonus_grows_with_the_railroads_laid_under_a_trader() {
    let mut game = plain();
    let home = game.place_city(0, at(5), None);
    let far = game.place_city(1, at(15), None);
    let railroad = |game: &mut Game, cols: std::ops::RangeInclusive<i32>| {
        for col in cols {
            game.map.tiles.get_mut(&at(col)).unwrap().road = 5;
        }
    };
    railroad(&mut game, 6..=8);
    game.current = 0;
    let trader = game.place_new_unit("trader", 0, at(5)).unwrap();
    let before = game.city_yields(home).gold;
    game.do_trade_route(0, trader, far).unwrap();
    // Three tiles of eleven, then seven, which is more than the half that
    // doubles the Gold.
    let left_with = 3.0 * 139.0 / 256.0;
    assert_eq!(paid(&game, home, far), left_with);
    let with_route = game.city_yields(home).gold;
    assert!(
        with_route >= before + 3.0 + left_with - 1e-9,
        "{before} to {with_route}"
    );
    // The page shows what the route pays, not what one that left now would.
    let shown = |game: &Game| game.running_route_yields(&game.routes[0]).gold;
    let quoted = |game: &Game| game.quoted_route_yields(0, home, far).gold;
    assert_eq!(shown(&game), quoted(&game));
    railroad(&mut game, 9..=12);
    assert_eq!(paid(&game, home, far), left_with, "counted as a turn ends");
    assert_eq!(quoted(&game) - shown(&game), 3.0 - left_with);
    game.traders_step(0);
    assert_eq!(paid(&game, home, far), 3.0);
    assert_eq!(shown(&game), quoted(&game));
    let mut unknown = game.clone();
    unknown.route_ways.clear();
    assert_eq!(shown(&unknown), quoted(&unknown), "the way to take now");
    // The way is saved with the game, seen by its owner, and gone with the route.
    let saved = serde_json::to_string(&game).unwrap();
    let loaded: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.route_ways, game.route_ways);
    assert_eq!(game.player_decision_view(0).route_ways.len(), 1);
    assert!(game.player_decision_view(1).route_ways.is_empty());
    game.routes.clear();
    game.forget_ended_ways();
    assert!(game.route_ways.is_empty());
}

/// Woods from edge to edge with a gap: 10 tiles through them cost 19, and the
/// way through the gap 14. The post is on it, off the straight line.
#[test]
fn a_route_is_paid_for_the_posts_on_its_way_and_not_on_the_line() {
    let mut game = plain();
    let home = game.place_city(0, at(5), None);
    let far = game.place_city(1, at(15), None);
    let gap = crate::hex::offset_to_axial(10, 18);
    for tile in game.map.tiles.values_mut() {
        let col = crate::hex::axial_to_offset(tile.pos.0, tile.pos.1).0;
        if (6..=14).contains(&col) && tile.pos.1 != gap.1 {
            tile.feature = Some(crate::name!("forest"));
        }
    }
    let minor = (0..game.players.len())
        .find(|&pid| game.players[pid].is_city_state())
        .unwrap();
    let state = game.place_city(minor, gap, None);
    assert_eq!(game.trading_post_route_gold(0, home, far), 0.0);
    game.establish_trading_post(0, state);
    let way = game.trade_route_way(0, at(5), at(15)).unwrap();
    assert!(way.tiles.contains(&gap), "{:?}", way.tiles);
    assert_eq!(game.trading_post_route_gold(0, home, far), 1.0);
}

/// "+3 from Foreign Routes Passing Through": Cherson, t112 of
/// civvis-t12-20261216T200911Z, had it with no route that ended there.
#[test]
fn reyna_is_paid_for_every_foreign_route_that_crosses_her_city() {
    let mut game = plain();
    let west = game.place_city(1, at(5), None);
    let reynas = game.place_city(0, at(10), None);
    let east = game.place_city(1, at(15), None);
    let ours = game.place_city(0, crate::hex::offset_to_axial(10, 20), None);
    let send = |game: &mut Game, pid: usize, from: u32, to: u32| {
        let trader = game.spawn_unit("trader", pid, game.cities[&from].pos);
        game.do_trade_route(pid, trader, to).unwrap();
    };
    for pid in 0..2 {
        let capacity = game.trade_capacity(pid);
        assert!(capacity > 0);
    }
    let gold = |game: &Game| game.city_yields(reynas).gold;
    let mut without = game.clone();
    send(&mut without, 1, west, east);
    assert!(without.route_ways[0].tiles.contains(&at(10)), "on the way");
    assert_eq!(gold(&without), gold(&game), "nobody is there to collect");

    let reyna = GovernorState {
        city: Some(reynas),
        assigned_turn: 0,
        disabled_until: 0,
        promotions: Default::default(),
    };
    (game.players[0].governor_roster).insert("reyna".to_string(), reyna);
    game.turn = 10;
    game.sync_governor_cities(0);
    let before = gold(&game);
    let mut crossed = game.clone();
    send(&mut crossed, 1, west, east);
    assert_eq!(gold(&crossed), before + 3.0, "it crosses and goes on");
    crossed.routes.clear();
    crossed.forget_ended_ways();
    assert_eq!(gold(&crossed), before, "and it ended");

    let mut ends = game.clone();
    send(&mut ends, 1, west, reynas);
    assert_eq!(gold(&ends), before + 3.0, "one that ends there");

    let mut own = game.clone();
    send(&mut own, 0, ours, reynas);
    assert_eq!(gold(&own), before, "her own empire's are not foreign");
}

/// Mountains from edge to edge in the columns 10 to 12, home in column 5 and a
/// city abroad in column `far`.
fn parted_by_mountains(far: i32) -> (Game, u32, u32) {
    let mut game = plain();
    strip(&mut game, 10, 12, "mountain");
    let home = game.place_city(0, at(5), None);
    let far = game.place_city(1, at(far), None);
    (game, home, far)
}

/// A tunnel on each face of those mountains.
fn dig(game: &mut Game) {
    for col in [10, 12] {
        let tile = game.map.tiles.get_mut(&at(col)).unwrap();
        tile.improvement = Some(crate::name!("mountain_tunnel"));
    }
}

#[test]
fn a_trader_goes_through_a_mountain_range_in_one_step() {
    let (mut game, home, far) = parted_by_mountains(17);
    assert!(!reaches(&game, home, far), "no way round");
    dig(&mut game);
    assert!(reaches(&game, home, far), "a tunnel dug since is found");
    let way = game.trade_route_way(0, at(5), at(17)).unwrap().tiles;
    // Four tiles to the mountains, one trip, four tiles on.
    assert_eq!(way.len(), 9, "{way:?}");
    let peaks = |pos: &&Pos| game.map.tiles[*pos].terrain == crate::name!("mountain");
    assert_eq!(way.iter().find(peaks), None, "no Trader stands on one");
    let trips = way.windows(2).filter(|two| game.wdist(two[0], two[1]) > 1);
    assert_eq!(trips.count(), 1, "{way:?}");
    let hole = game.map.tiles.get_mut(&at(12)).unwrap();
    hole.improvement = None;
    assert!(!reaches(&game, home, far), "one tunnel leads nowhere else");
}

#[test]
fn a_trip_through_the_mountains_is_one_tile_of_the_range() {
    for (col, within) in [(23, true), (24, false)] {
        let (mut game, home, far) = parted_by_mountains(col);
        dig(&mut game);
        assert!(game.wdist(at(5), at(col)) > 15);
        assert_eq!(reaches(&game, home, far), within, "column {col}");
    }
}

#[test]
fn a_trip_through_the_mountains_is_worth_fifteen() {
    let (mut game, home, far) = parted_by_mountains(23);
    dig(&mut game);
    // 15 for 15 tiles and the one it leaves from is 240 of 256.
    let share = 3.0 * 240.0 / 256.0;
    assert_eq!(offered(&game, home, far), share);
    game.current = 0;
    let trader = game.place_new_unit("trader", 0, at(5)).unwrap();
    game.do_trade_route(0, trader, far).unwrap();
    assert_eq!(paid(&game, home, far), share);
    game.traders_step(0);
    assert_eq!(paid(&game, home, far), share, "counted again on the road");
}

/// What is kept between two questions is what a board that kept nothing finds,
/// through a game's cities, borders, Harbors and floods.
#[test]
fn a_kept_reach_is_the_one_a_fresh_board_finds() {
    use crate::ai::Ai;
    let mut game = Game::new_full(4, 44, 26, 95_565, 250, 3, false);
    let mut ais: Vec<_> = (0..game.players.len())
        .map(|_| crate::ai::BasicAi::new())
        .collect();
    let mut asked = 0;
    while game.turn < 90 && !game.is_finished() {
        let pid = game.current;
        ais[pid].take_turn(&mut game, pid);
        let _ = game.apply(pid, &Action::EndTurn);
        let fresh = game.clone();
        let cities: Vec<(usize, Pos)> = game.cities.values().map(|c| (c.owner, c.pos)).collect();
        for &(owner, from) in cities.iter().filter(|city| city.0 == pid) {
            for &(_, to) in &cities {
                assert_eq!(
                    game.trade_route_way(owner, from, to),
                    fresh.trade_route_way(owner, from, to),
                    "turn {}, {from:?} to {to:?}",
                    game.turn
                );
                asked += 1;
            }
        }
    }
    assert!(asked > 1_000, "{asked}");
}
