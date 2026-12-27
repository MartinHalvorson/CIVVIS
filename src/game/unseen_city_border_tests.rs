//! A border tile seen before the city behind it: the seat's board names no
//! city there, and the land is taken all the same.

use super::border_growth_tests::claim;
use super::*;

/// Seat 0's city, a rival's city seven tiles off that it has never seen, and
/// the tile between them that the rival's border covers, two from seat 0's.
fn border_of_an_unseen_city() -> (Game, u32, u32, Pos) {
    let mut game = Game::new_full(2, 44, 28, 20_261_226, 120, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = None;
    }
    for seat in 0..2 {
        game.players[seat].explored = Default::default();
        game.players[seat].gold = 1_000.0;
    }
    let home = *game
        .map
        .tiles
        .keys()
        .find(|pos| game.wdisk(**pos, 9).len() == 271)
        .expect("a tile with nine whole rings around it");
    let own = game.found_city_for(0, home, None);
    let across = game
        .wdisk(home, 7)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 7)
        .unwrap();
    let rival = game.found_city_for(1, across, None);
    let border = game
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| game.wdist(*pos, home) == 2 && game.wdist(*pos, across) == 5)
        .unwrap();
    claim(&mut game, rival, border);
    game.current = 0;
    (game, own, rival, border)
}

fn plots(game: &Game, city: u32) -> Vec<Pos> {
    game.legal_purchase_actions(0)
        .into_iter()
        .filter_map(|action| match action {
            Action::BuyPlot { city: at, pos, .. } if at == city => Some(pos),
            _ => None,
        })
        .collect()
}

#[cfg(any())]
fn a_plot_behind_an_unseen_citys_border_is_not_for_sale() {
    for at_war in [false, true] {
        let (mut game, own, rival, border) = border_of_an_unseen_city();
        if at_war {
            game.players[0].met.insert(1);
            game.players[1].met.insert(0);
            game.at_war.insert((0, 1));
        }
        let view = game.player_decision_view(0);
        assert!(!view.cities.contains_key(&rival), "the city is not known");
        assert_eq!(view.map.tiles[&border].owner_city, None);
        assert!(view.players[0].explored.contains(&border));

        assert_eq!(game.plot_purchase_cost(0, own, border), None);
        assert_eq!(
            view.plot_purchase_cost(0, own, border),
            None,
            "at war: {at_war}"
        );
        let offered = plots(&view, own);
        assert!(!offered.contains(&border), "at war: {at_war}");
        // The rest of the ring is as free as it was, and the menu the seat
        // plans on is the one the board honours.
        assert!(!offered.is_empty());
        assert_eq!(offered, plots(&game, own), "at war: {at_war}");
    }
}

#[cfg(any())]
fn a_settler_cannot_plan_a_city_on_an_unseen_citys_land() {
    let (mut game, _, rival, _) = border_of_an_unseen_city();
    let home = game
        .cities
        .values()
        .find(|city| city.owner == 0)
        .unwrap()
        .pos;
    let across = game.cities[&rival].pos;
    let site = game
        .wdisk(across, 5)
        .into_iter()
        .find(|pos| game.wdist(*pos, across) == 5 && game.wdist(*pos, home) >= 6)
        .unwrap();
    let settler = game.spawn_test_unit("settler", 0, site);
    assert!(game.can_found_city(settler), "free land");
    assert!(game.player_decision_view(0).can_found_city(settler));

    claim(&mut game, rival, site);
    let view = game.player_decision_view(0);
    assert!(!view.cities.contains_key(&rival), "the city is not known");
    assert!(!game.can_found_city(settler));
    assert!(!view.can_found_city(settler), "the seat sees the border");
}

/// What one seat sees sealed says nothing of the seat that owns the land.
#[cfg(any())]
fn the_borders_a_seat_sees_bind_that_seat_alone() {
    let (game, _, _, border) = border_of_an_unseen_city();
    let view = game.player_decision_view(0);
    assert!(view.is_seen_to_be_anothers(0, border));
    assert!(!view.is_seen_to_be_anothers(1, border));
    assert!(
        !game.is_seen_to_be_anothers(0, border),
        "the board names the city"
    );
}
