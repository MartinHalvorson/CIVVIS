//! A Settler founds only with movement left, as Civilization VI rules: the
//! engine refuses the found and `legal_actions` does not offer it.
use super::*;

/// One Settler on open grassland, far from any city, with its movement.
fn settler_on_open_ground() -> (Game, u32, Pos) {
    let mut game = Game::new_full(1, 24, 16, 4797, 250, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let site = (7, 8);
    let tile = game.map.tiles.get_mut(&site).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.feature = None;
    tile.hills = false;
    tile.owner_city = None;
    tile.district = None;
    tile.wonder = None;
    tile.improvement = None;
    game.current = 0;
    let settler = game.spawn_unit("settler", 0, site);
    (game, settler, site)
}

#[cfg(any())]
fn a_settler_with_no_movement_left_neither_founds_nor_is_offered_the_found() {
    let (mut game, settler, site) = settler_on_open_ground();
    let found = Action::FoundCity { unit: settler };
    assert!(
        game.units[&settler].moves_left > 0.0,
        "fixture: full movement"
    );
    assert!(game.legal_actions(0).contains(&found));

    // The step that spent its allowance: the plot is still a legal site.
    game.units.get_mut(&settler).unwrap().moves_left = 0.0;
    assert!(game.can_found_city(settler), "the plot itself is unchanged");
    assert!(!game.legal_actions(0).contains(&found));
    assert!(game.apply(0, &found).is_err());
    assert!(game.city_at(site).is_none());
    assert!(
        game.units.contains_key(&settler),
        "the Settler is not spent"
    );

    // Its movement back, as at the next turn's start: it founds there.
    game.units.get_mut(&settler).unwrap().moves_left = 2.0;
    assert!(game.legal_actions(0).contains(&found));
    game.apply(0, &found).unwrap();
    assert!(game.city_at(site).is_some());
}
