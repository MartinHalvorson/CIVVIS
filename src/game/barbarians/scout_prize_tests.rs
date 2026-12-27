//! What a Barbarian outpost's scout may take from the tile beside it.
use super::*;

/// The scout after its phase, and who owns the Builder that stood beside it.
fn scout_beside_a_builder(kind: &str) -> (Pos, Pos, bool) {
    let mut game = Game::new_full(1, 26, 16, 88_110, 100, 0, true).with_opening_camps();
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

#[cfg(any())]
fn a_barbarian_galley_does_not_land_to_take_a_builder() {
    let (scout, land, kept) = scout_beside_a_builder("galley");
    assert_ne!(scout, land, "a ship stays on the water");
    assert!(kept, "the Builder is untouched");
}

#[cfg(any())]
fn a_barbarian_scout_on_foot_still_takes_the_builder() {
    let (_, _, kept) = scout_beside_a_builder("scout");
    assert!(!kept, "the Builder is taken");
}

/// 7 of 60 self-play games had a Scout and a Builder on one tile (2026-12-24):
/// the Scout looks beside it before it sets out, and its second step went there.
#[cfg(any())]
fn a_barbarian_scout_takes_a_builder_it_walks_onto() {
    let mut game = Game::new_full(1, 26, 16, 88_110, 100, 0, true);
    let barbarian = game.barb_pid.expect("barbarian-enabled fixture");
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
    }
    // Two steps apart, with one way between them.
    let from = (8, 8);
    let far = |pos: &Pos| game.wdist(from, *pos) == 2;
    let ring: Vec<Pos> = game.wdisk(from, 2).into_iter().filter(far).collect();
    let shared = |pos: &Pos| {
        let between = game.nbrs(from).into_iter();
        between.filter(|near| game.wdist(*near, *pos) == 1).count()
    };
    let there = ring.into_iter().find(|pos| shared(pos) == 1).unwrap();
    let builder = game.spawn_unit("builder", 0, there);
    let scout = game.spawn_unit("scout", barbarian, from);

    game.barbarian_scout_walks(scout, there, 0);

    assert_eq!(game.units[&scout].pos, there);
    assert_eq!(game.units[&builder].owner, barbarian);
}

/// A naval camp's Galley went on its errands still linked to the Settler it had
/// taken (seed 5213, t73: the two stood two tiles apart).
#[cfg(any())]
fn a_barbarian_scout_leaves_its_charge_without_the_link() {
    let mut game = Game::new_full(1, 26, 16, 88_110, 100, 0, true);
    let barbarian = game.barb_pid.expect("barbarian-enabled fixture");
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
    }
    let (from, to) = ((8, 8), (11, 8));
    let scout = game.spawn_unit("scout", barbarian, from);
    let settler = game.spawn_unit("settler", barbarian, from);
    game.do_link_units(barbarian, scout, settler).unwrap();

    // Nowhere to go: they stay a pair.
    game.barbarian_scout_walks(scout, from, 0);
    assert_eq!(game.units[&scout].linked_to, Some(settler));

    game.barbarian_scout_walks(scout, to, 0);
    assert_ne!(game.units[&scout].pos, from);
    assert_eq!(game.units[&settler].pos, from);
    assert_eq!(game.units[&scout].linked_to, None);
    assert_eq!(game.units[&settler].linked_to, None);
}
