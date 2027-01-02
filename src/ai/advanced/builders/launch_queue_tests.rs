//! A launch pad with one way in and a longer way round: who waits, and until when.

use super::*;

/// A city under a launch with the Royal Society, its Spaceport on `pad`. Mountains stand round the
/// pad but for `door` and the hex across from it. `behind` is two hexes away, next to the door.
struct Field {
    game: Game,
    pad: Pos,
    door: Pos,
    behind: Pos,
}

fn field() -> Field {
    let mut game = Game::new_full(1, 30, 20, 61_404, 40, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let pad = (12, 10);
    let center = (pad.0 + 3, pad.1);
    for pos in game.map.disk(pad, 6) {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
    }
    let door = (pad.0 - 1, pad.1);
    let back = (pad.0 + 1, pad.1);
    for pos in game.nbrs(pad) {
        if pos != door && pos != back {
            game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
        }
    }
    for unit in game.player_unit_ids(0) {
        if unit != settler {
            game.remove_unit(unit);
        }
    }
    let city = game.found_city_for(0, center, None);
    game.remove_unit(settler);
    let tile = game.map.tiles.get_mut(&pad).unwrap();
    tile.owner_city = Some(city);
    tile.district = Some(crate::name!("spaceport"));
    let town = game.cities.get_mut(&city).unwrap();
    if !town.owned_tiles.contains(&pad) {
        town.owned_tiles.push(pad);
    }
    town.districts.insert(crate::name!("spaceport"), pad);
    town.districts
        .insert(crate::name!("government_plaza"), center);
    town.buildings.push(crate::name!("royal_society"));
    town.queue = vec![Item::Project {
        project: crate::name!("launch_earth_satellite"),
    }];
    assert_eq!(game.project_contribution_target(0, city), Some(pad));
    Field {
        game,
        pad,
        door,
        behind: (pad.0 - 2, pad.1),
    }
}

fn builder(game: &mut Game, pos: Pos) -> u32 {
    let unit = game.spawn_test_unit("builder", 0, pos);
    game.units.get_mut(&unit).unwrap().charges = 3;
    unit
}

fn step(game: &mut Game, ai: &mut AdvancedAi, unit: u32) -> bool {
    ai.advanced_builder_step(game, 0, unit, GrandStrategy::Science)
}

#[test]
fn a_builder_behind_others_waits_until_the_way_is_free() {
    let Field {
        mut game,
        pad,
        door,
        behind,
    } = field();
    let mut ai = AdvancedAi::new();
    let first = builder(&mut game, pad);
    let second = builder(&mut game, door);
    let third = builder(&mut game, behind);
    let round = game.route_step(third, pad, 0);
    assert!(
        round.is_some_and(|next| next != door && game.wdist(next, pad) >= game.wdist(behind, pad)),
        "the only open road leads round the pad: {round:?}"
    );

    assert!(!step(&mut game, &mut ai, third), "no walk round the pad");
    assert_eq!(game.units[&third].pos, behind);

    // The first one works and is gone. On the next turn the others move up.
    assert!(step(&mut game, &mut ai, first));
    assert!(!game.units.contains_key(&first));
    game.turn += 1;
    assert!(step(&mut game, &mut ai, second));
    assert_eq!(game.units[&second].pos, pad);
    assert!(step(&mut game, &mut ai, third));
    assert_eq!(game.units[&third].pos, door);
}

#[test]
fn whoever_is_first_takes_the_long_way_round() {
    let Field {
        mut game,
        pad,
        door,
        behind,
    } = field();
    // A Settler of ours stands in the door. It is no crew, and nobody else waits for the pad.
    let mut ai = AdvancedAi::new();
    game.spawn_test_unit("settler", 0, door);
    let alone = builder(&mut game, behind);
    assert!(!AdvancedAi::waits_its_turn_at_the_pad(&game, 0, alone, pad));
    assert!(step(&mut game, &mut ai, alone));
    assert_ne!(game.units[&alone].pos, behind);
}
