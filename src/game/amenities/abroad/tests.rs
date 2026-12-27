//! A Mound on a city-state's land, and what the Temple of Artemis leaves:
//! `docs/FIDELITY.md`, "A Mound on a city-state's land" and "A Wonder razed or
//! drowned".
use super::*;
use crate::game::combat_scenarios::controlled_game;

/// Player 0's Capital, and a city-state's city far from it.
fn capital_and_city_state() -> (Game, u32, u32) {
    let (mut game, center, _) = controlled_game(727_831);
    let capital = game.found_city_for(0, center, None);
    game.players[1].is_minor = true;
    let far = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|at| {
            let tile = &game.map.tiles[at];
            game.rules.is_passable(tile) && !game.rules.is_water(tile)
        })
        .max_by_key(|at| (game.wdist(*at, center), *at))
        .unwrap();
    let theirs = game.found_city_for(1, far, None);
    (game, capital, theirs)
}

/// `improvement` made by player 0 on a plot of `city`, clear of what stands there.
fn build(game: &mut Game, city: u32, improvement: &str) -> Pos {
    let at = game.cities[&city]
        .owned_tiles
        .iter()
        .copied()
        .find(|at| game.city_at(*at).is_none() && game.map.tiles[at].improvement_owner != Some(0))
        .unwrap();
    let tile = game.map.tiles.get_mut(&at).unwrap();
    tile.improvement = Some(Name::new(improvement));
    tile.improvement_owner = Some(0);
    tile.pillaged = false;
    game.note_improved_abroad(0, at);
    at
}

fn amenities(game: &mut Game, city: u32) -> i64 {
    game.board_written();
    game.city_local_amenities(&game.cities[&city])
}

fn saved(game: &Game) -> Game {
    serde_json::from_str(&serde_json::to_string(game).unwrap()).unwrap()
}

/// `civvis-20261223T050729Z`: Buda had an Amenity of improvements from the turn
/// after a Mound was made at (21, 27), in Granada, and had no Mound itself.
#[cfg(any())]
fn a_mound_in_a_city_state_pays_the_builders_capital() {
    let (mut game, capital, theirs) = capital_and_city_state();
    let (ours, minor) = (amenities(&mut game, capital), amenities(&mut game, theirs));
    let first = build(&mut game, theirs, "mound");
    assert_eq!(game.players[0].improved_abroad, vec![first]);
    assert_eq!(amenities(&mut game, capital), ours + 1);
    assert_eq!(
        amenities(&mut game, theirs),
        minor,
        "not whoever has the plot"
    );

    // It counts with the Capital's own, one in all and two with Natural History.
    build(&mut game, theirs, "mound");
    build(&mut game, capital, "mound");
    assert_eq!(game.players[0].improved_abroad.len(), 2);
    assert_eq!(amenities(&mut game, capital), ours + 1);
    game.players[0]
        .civics
        .insert(crate::name!("natural_history"));
    assert_eq!(amenities(&mut game, capital), ours + 2);

    // Pillaged, one is gone. Another Suzerain takes nothing away.
    for at in game.players[0].improved_abroad.clone() {
        game.map.tiles.get_mut(&at).unwrap().pillaged = true;
    }
    assert_eq!(amenities(&mut game, capital), ours + 1);
    game.map.tiles.get_mut(&first).unwrap().pillaged = false;
    game.players[0].envoys.clear();
    assert_eq!(amenities(&mut game, capital), ours + 2);

    let kept = saved(&game);
    assert_eq!(kept.players[0].improved_abroad.len(), 2);
}

#[cfg(any())]
fn a_ski_resort_in_a_city_state_pays_the_builders_capital() {
    let (mut game, capital, theirs) = capital_and_city_state();
    let (ours, minor) = (amenities(&mut game, capital), amenities(&mut game, theirs));
    build(&mut game, theirs, "ski_resort");
    build(&mut game, theirs, "ski_resort");
    assert_eq!(amenities(&mut game, capital), ours + 2);
    assert_eq!(amenities(&mut game, theirs), minor);
}

/// `civvis-t12-20261215T115437Z`: Mikisiw-Wacîhk had 1 Housing more on the turns
/// after a Mekewap was made at (62, 16) and at (65, 16) in a city-state, and 1
/// less when each was pillaged or gone.
#[cfg(any())]
fn what_an_improvement_houses_later_goes_to_the_builders_capital() {
    let (mut game, capital, theirs) = capital_and_city_state();
    let housing = |game: &mut Game, city: u32| {
        game.board_written();
        let city = &game.cities[&city];
        game.city_housing_sources(city).improvements
    };
    let (ours, minor) = (housing(&mut game, capital), housing(&mut game, theirs));
    let at = build(&mut game, theirs, "mekewap");
    assert_eq!(housing(&mut game, capital), ours);
    assert_eq!(housing(&mut game, theirs), minor + 1.0);
    for player in [0, 1] {
        let civics = &mut game.players[player].civics;
        civics.insert(crate::name!("civil_service"));
    }
    assert_eq!(housing(&mut game, capital), ours + 1.0);
    assert_eq!(housing(&mut game, theirs), minor + 1.0);

    // A Maya Farm there as well, and nobody else's.
    build(&mut game, theirs, "farm");
    assert_eq!(housing(&mut game, capital), ours + 1.0);
    assert_eq!(housing(&mut game, theirs), minor + 1.5);
    game.players[0].civ = "Maya".to_string();
    assert_eq!(housing(&mut game, capital), ours + 2.0);
    game.map.tiles.get_mut(&at).unwrap().pillaged = true;
    assert_eq!(housing(&mut game, capital), ours + 1.0);
    assert_eq!(housing(&mut game, theirs), minor + 0.5);
}

/// `civvis-t12-20261211T181948Z`: Kraków went on having the Amenity of its
/// Plantation after Bydgoszcz was razed with the Temple of Artemis, and had none
/// of a Pasture made two plots from there twelve turns later.
#[cfg(any())]
fn a_plot_outlives_the_temple_of_artemis_and_a_later_one_has_nothing() {
    let (mut game, capital, _) = capital_and_city_state();
    let temple = crate::name!("temple_artemis");
    let plain = amenities(&mut game, capital);
    let at = game.cities[&capital].pos;
    game.cities
        .get_mut(&capital)
        .unwrap()
        .wonders
        .insert(temple, at);
    let with_the_temple = amenities(&mut game, capital);
    let pasture = build(&mut game, capital, "pasture");
    assert_eq!(amenities(&mut game, capital), with_the_temple + 1);

    game.lose_wonder(temple);
    game.cities
        .get_mut(&capital)
        .unwrap()
        .wonders
        .remove(&temple);
    assert!(
        game.wonder_built("temple_artemis"),
        "nobody builds it again"
    );
    assert_eq!(amenities(&mut game, capital), plain + 1);
    build(&mut game, capital, "pasture");
    assert_eq!(amenities(&mut game, capital), plain + 1);

    let mut kept = saved(&game);
    assert!(kept.wonder_built("temple_artemis"));
    assert_eq!(amenities(&mut kept, capital), plain + 1);

    // Évora's Camp, `civvis-t12-20261215T174136Z`: pillaged on turn 189 and
    // repaired on 195, it paid nothing on the 57 turns after.
    kept.map.tiles.get_mut(&pasture).unwrap().pillaged = true;
    assert_eq!(amenities(&mut kept, capital), plain);
    let builder = kept.spawn_test_unit("builder", 0, pasture);
    kept.do_repair_improvement(0, builder).unwrap();
    assert!(!kept.map.tiles[&pasture].pillaged);
    assert_eq!(amenities(&mut kept, capital), plain);
}
