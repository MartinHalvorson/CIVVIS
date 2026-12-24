//! What a Barbarian outpost's scout may take from the tile beside it.
use super::*;

/// The scout after its phase, and who owns the Builder that stood beside it.
fn scout_beside_a_builder(kind: &str) -> (Pos, Pos, bool) {
    let mut game = Game::new_full(1, 26, 16, 88_110, 100, 0, true);
    let barbarian = game.barb_pid.expect("barbarian-enabled fixture");
    let home = *game.barb_camps.keys().next().expect("opening camp");
    game.barb_scout_homes.clear();
    game.barb_scout_targets.clear();
    let (shore, land) = game
        .map
        .tiles
        .keys()
        .copied()
        .find_map(|shore| {
            let free = |pos: Pos| {
                game.unit_ids_at(pos).is_empty()
                    && game.city_at(pos).is_none()
                    && !game.barb_camps.contains_key(&pos)
            };
            let land = game.nbrs(shore).into_iter().find(|pos| free(*pos))?;
            free(shore).then_some((shore, land))
        })
        .expect("two free neighbouring tiles");
    for (pos, terrain) in [
        (shore, if kind == "galley" { "coast" } else { "plains" }),
        (land, "plains"),
    ] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = Name::new(terrain);
        tile.feature = None;
        tile.hills = false;
    }
    let builder = game.spawn_unit("builder", 0, land);
    let scout = game.spawn_unit(kind, barbarian, shore);
    game.barb_scout_homes.insert(scout, home);
    game.barbarian_scout_phase(barbarian);
    let kept = game.units.get(&builder).is_some_and(|unit| unit.owner == 0);
    (game.units[&scout].pos, land, kept)
}

#[test]
fn a_barbarian_galley_does_not_land_to_take_a_builder() {
    let (scout, land, kept) = scout_beside_a_builder("galley");
    assert_ne!(scout, land, "a ship stays on the water");
    assert!(kept, "the Builder is untouched");
}

#[test]
fn a_barbarian_scout_on_foot_still_takes_the_builder() {
    let (_, _, kept) = scout_beside_a_builder("scout");
    assert!(!kept, "the Builder is taken");
}

/// How far a camp's Scout gets in one turn on its way to a city eight tiles
/// off, over open land or over hills.
fn scout_day(hills: bool) -> i32 {
    let mut game = Game::new_full(1, 44, 30, 88_111, 100, 0, true);
    let barbarian = game.barb_pid.expect("barbarian-enabled fixture");
    let home = *game.barb_camps.keys().next().expect("opening camp");
    for tile in game.map.tiles.values_mut() {
        tile.terrain = Name::new("plains");
        tile.feature = None;
        tile.hills = hills;
        tile.river_edges = Default::default();
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let start = (12, 14);
    let scout = game.spawn_unit("scout", barbarian, start);
    game.barb_scout_homes.insert(scout, home);
    game.barb_scout_targets.clear();
    game.barbarian_scout_walks(scout, (24, 14), 1);
    game.wdist(game.units[&scout].pos, start)
}

#[test]
fn a_scout_spends_its_whole_movement() {
    assert_eq!(scout_day(false), 3, "three open tiles");
    assert_eq!(
        scout_day(true),
        1,
        "two for a hill leave one, which is short"
    );
}
