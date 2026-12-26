//! Where a tribal village's free unit stands, and what it does to the price of
//! the next.
use super::*;

/// Player 0 with two cities, and open ground nearer the second.
fn two_cities() -> (Game, Pos, Pos) {
    let mut game = Game::new_full(1, 32, 20, 6_106, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|id| game.units[id].kind == "settler")
        .expect("an opening Settler");
    let capital = game.units[&settler].pos;
    game.found_city_for(0, capital, None);
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    let dry = |game: &Game, pos: Pos| {
        game.map
            .get(pos)
            .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
    };
    let (second, village) = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| dry(&game, *pos) && game.wdist(*pos, capital) >= 6)
        .find_map(|pos| {
            let village = game.wdisk(pos, 3).into_iter().find(|at| {
                dry(&game, *at) && game.wdist(*at, pos) == 3 && game.wdist(*at, capital) > 4
            })?;
            Some((pos, village))
        })
        .expect("land for a second city and a village");
    game.found_city_for(0, second, None);
    (game, second, village)
}

/// The shipped rewards are `MODIFIER_SINGLE_CITY_GRANT_UNIT_IN_NEAREST_CITY`.
/// A Builder stood in a city 25 times of 25 in the logs, and a Scout 24 of 24.
#[cfg(any())]
fn a_village_unit_appears_in_the_nearest_city() {
    for (kind, learned, arrives) in [
        ("builder", None, "builder"),
        ("trader", None, "trader"),
        ("scout", None, "scout"),
        ("scout", Some(crate::name!("machinery")), "skirmisher"),
    ] {
        let (mut game, second, village) = two_cities();
        game.players[0].techs.extend(learned);
        let reward = BTreeMap::from([(format!("unit:{kind}"), 1.0)]);
        game.grant_goody_reward(0, None, village, &reward);
        let arrived = game.player_unit_ids(0);
        assert_eq!(arrived.len(), 1, "{kind}: one unit arrives");
        let unit = &game.units[&arrived[0]];
        assert_eq!((unit.kind.as_str(), unit.pos), (arrives, second));
    }
}

/// The menu price rose 282 times of 282 after a Builder nobody trained had
/// appeared in a city, and never in 127 after one was taken in the field.
#[cfg(any())]
fn a_unit_given_to_a_city_makes_the_next_dearer() {
    let (mut game, second, village) = two_cities();
    let price = |game: &Game, unit: &str| {
        let unit = Name::new(unit);
        game.item_cost_for(0, &Item::Unit { unit })
    };
    assert_eq!(price(&game, "builder"), 50.0);
    assert_eq!(price(&game, "settler"), 80.0);

    game.place_new_unit("builder", 0, village).unwrap();
    assert_eq!(price(&game, "builder"), 50.0, "taken in the field");

    let reward = BTreeMap::from([("unit:builder".to_string(), 1.0)]);
    game.grant_goody_reward(0, None, village, &reward);
    assert_eq!(price(&game, "builder"), 54.0);
    game.place_new_unit("settler", 0, second).unwrap();
    assert_eq!(price(&game, "settler"), 110.0);
}
