use crate::ai::BasicAi;
use crate::game::{Game, HostUnitFacts};
use crate::name;
use crate::Pos;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Three majors on open grassland, our band at (9, 6): rival 1's wonder near
/// it, rival 2's a long walk beyond. The band carries the game's own list of
/// stages, as a live one does: without it an enemy's stage is never offered.
fn tour() -> (Game, u32, Pos, Pos) {
    let mut game = Game::new_full(3, 40, 24, 20_261_224, 250, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.owner_city = None;
    }
    game.found_city_for(0, (4, 6), None);
    let near_city = game.found_city_for(1, (15, 6), None);
    let far_city = game.found_city_for(2, (30, 6), None);
    let (near, far) = ((14, 6), (28, 6));
    for (stage, city, wonder) in [
        (near, near_city, name!("pyramids")),
        (far, far_city, name!("colosseum")),
    ] {
        let tile = game.map.tiles.get_mut(&stage).unwrap();
        tile.owner_city = Some(city);
        tile.wonder = Some(wonder);
    }
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.record_contact(0, 1);
    game.record_contact(0, 2);
    let band = game.spawn_test_unit("rock_band", 0, (9, 6));
    let unit = game.units.get_mut(&band).unwrap();
    unit.promotions.insert(name!("album_cover_art"));
    unit.moves_left = 4.0;
    Arc::make_mut(&mut game.host_unit_facts).insert(
        band,
        HostUnitFacts {
            concert_plots: Some(BTreeSet::from([near, far])),
            ..HostUnitFacts::default()
        },
    );
    (game, band, near, far)
}

fn first(game: &Game, band: u32) -> Option<Pos> {
    BasicAi::new()
        .rock_band_ranked_venues(game, 0, band)
        .first()
        .copied()
}

#[test]
fn a_band_tours_the_land_at_peace_before_the_enemys() {
    let (mut game, band, near, far) = tour();
    assert_eq!(first(&game, band), Some(near));
    game.at_war.insert((0, 1));
    assert_eq!(first(&game, band), Some(far));
    // The enemy's stage is still on the tour, behind the others.
    let tour = BasicAi::new().rock_band_ranked_venues(&game, 0, band);
    assert!(tour.contains(&near));
}

#[test]
fn an_enemy_stage_within_this_turns_reach_is_played() {
    let (mut game, band, near, _) = tour();
    game.at_war.insert((0, 1));
    game.relocate(band, (12, 6));
    assert_eq!(first(&game, band), Some(near));
}
