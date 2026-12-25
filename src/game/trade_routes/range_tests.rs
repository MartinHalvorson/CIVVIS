//! `trade_routes/range.rs`: how far a Trade Route reaches, and what a finished
//! one leaves behind.

use super::*;

/// Grassland from edge to edge, two majors who have met and a city-state, all
/// with Foreign Trade.
fn plain() -> Game {
    let mut game = Game::new_full(2, 64, 30, 742_201, 250, 1, false);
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
                    game.trade_route_reaches(owner, from, to),
                    fresh.trade_route_reaches(owner, from, to),
                    "turn {}, {from:?} to {to:?}",
                    game.turn
                );
                asked += 1;
            }
        }
    }
    assert!(asked > 1_000, "{asked}");
}
