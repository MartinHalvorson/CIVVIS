//! Which tribe a new camp belongs to.
use super::*;

/// A world of one terrain with nobody in it, and a place in its middle.
fn world(terrain: &str) -> (Game, Pos) {
    let seed = crate::rng::fixture_seed("CAMPTRIBE", 88_140);
    let mut game = Game::new_full(1, 44, 30, seed, 100, 0, true);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for camp in game.barb_camps.keys().copied().collect::<Vec<_>>() {
        game.remove_barbarian_camp(camp);
    }
    for position in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        lay(&mut game, position, terrain);
    }
    (game, crate::hex::offset_to_axial(22, 15))
}

fn lay(game: &mut Game, position: Pos, terrain: &str) {
    let tile = game.map.tiles.get_mut(&position).unwrap();
    tile.terrain = Name::new(terrain);
    tile.hills = false;
    tile.feature = None;
    tile.resource = None;
    tile.improvement = None;
}

fn tribe_of_a_new_camp(game: &mut Game, camp: Pos) -> BarbarianTribe {
    game.seat_barbarian_camp(camp);
    game.barbarian_camp_tribe(camp)
}

#[cfg(any())]
fn a_camp_is_naval_with_more_than_three_waters_round_it() {
    for (shores, lakes, ice, naval) in [
        (4, 0, 0, true),
        (3, 0, 0, false),
        (6, 0, 0, true),
        // Sea Ice carries no ship.
        (4, 0, 1, false),
        (5, 0, 1, true),
        // Lakes count, but not alone.
        (0, 5, 0, false),
        (1, 3, 0, true),
    ] {
        let (mut game, camp) = world("grassland");
        let around = game.nbrs(camp);
        for (at, position) in around.iter().take(shores + lakes).enumerate() {
            lay(
                &mut game,
                *position,
                if at < shores { "coast" } else { "lake" },
            );
        }
        for position in &around[..ice] {
            game.map.tiles.get_mut(position).unwrap().feature = Some(crate::name!("ice"));
        }
        let tribe = tribe_of_a_new_camp(&mut game, camp);
        assert_eq!(
            tribe == BarbarianTribe::Naval,
            naval,
            "{shores} coast, {lakes} lake, {ice} ice: {tribe:?}"
        );
    }
}

/// On a landmass under fifteen tiles every camp is naval, inland too.
#[cfg(any())]
fn a_small_isle_belongs_to_the_ships() {
    for (tiles, naval) in [(14, true), (15, false)] {
        let (mut game, camp) = world("ocean");
        let ground = game.wdisk(camp, 2);
        let mut ground: Vec<Pos> = ground.into_iter().collect();
        ground.sort_by_key_shared(|position| (game.wdist(camp, *position), *position));
        for position in &ground[..tiles] {
            lay(&mut game, *position, "grassland");
        }
        let tribe = tribe_of_a_new_camp(&mut game, camp);
        assert_eq!(tribe == BarbarianTribe::Naval, naval, "{tiles}: {tribe:?}");
    }
}

/// Horses make a camp of riders while one of them has no owner, and what is
/// claimed or freed afterwards changes no camp.
#[cfg(any())]
fn a_camp_rides_when_there_are_horses_nobody_owns() {
    let horses = Some(crate::name!("horses"));
    let (mut game, camp) = world("grassland");
    let city = game.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
    let ring = |game: &Game, reach: i32| {
        let near = game.wdisk(camp, reach).into_iter();
        near.filter(|p| game.wdist(camp, *p) == reach)
            .min()
            .unwrap()
    };
    let (near, far) = (ring(&game, 3), ring(&game, 4));
    game.map.tiles.get_mut(&far).unwrap().resource = horses;
    assert_eq!(game.founding_tribe(camp), BarbarianTribe::Melee);
    game.map.tiles.get_mut(&near).unwrap().resource = horses;
    let tribe = tribe_of_a_new_camp(&mut game, camp);
    assert_eq!(tribe, BarbarianTribe::Cavalry);
    game.map.tiles.get_mut(&near).unwrap().owner_city = Some(city);
    assert_eq!(game.barbarian_camp_tribe(camp), BarbarianTribe::Cavalry);

    // The next camp here finds them taken.
    game.remove_barbarian_camp(camp);
    let tribe = tribe_of_a_new_camp(&mut game, camp);
    assert_eq!(tribe, BarbarianTribe::Melee);
    game.map.tiles.get_mut(&near).unwrap().owner_city = None;
    assert_eq!(game.barbarian_camp_tribe(camp), BarbarianTribe::Melee);
    let saved = serde_json::to_value(&game).unwrap();
    let restored: Game = serde_json::from_value(saved).unwrap();
    assert_eq!(restored.barbarian_camp_tribe(camp), BarbarianTribe::Melee);
}
