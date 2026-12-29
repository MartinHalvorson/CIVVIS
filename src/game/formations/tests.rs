use super::*;
use crate::game::combat_scenarios::controlled_game;

fn link(game: &mut Game, unit: u32, with: u32) -> bool {
    let order = Action::LinkUnits { unit, with };
    game.apply(0, &order).is_ok()
}

/// A Warrior, a Settler and a Battering Ram on one tile, all together.
fn column() -> (Game, [u32; 3], Pos, Pos) {
    let (mut game, center, ring) = controlled_game(41_021);
    let units = ["warrior", "settler", "battering_ram"];
    let [soldier, settler, ram] = units.map(|kind| game.spawn_test_unit(kind, 0, center));
    assert!(!link(&mut game, settler, ram), "nobody to lead them");
    assert!(link(&mut game, soldier, settler));
    let order = Action::LinkUnits {
        unit: soldier,
        with: ram,
    };
    assert!(game.legal_actions(0).contains(&order));
    game.apply(0, &order).unwrap();
    (game, [soldier, settler, ram], center, ring[0])
}

#[cfg(any())]
fn a_soldier_leads_a_civilian_and_a_support_unit_together() {
    let (mut game, [soldier, settler, ram], from, to) = column();
    assert_eq!(game.formation_of(ram), [soldier, settler, ram]);
    assert_eq!(game.units[&settler].linked_to, Some(soldier));
    assert_eq!(game.units[&ram].linked_to, Some(soldier));
    // One of a rank, and nobody walks off alone.
    let second = game.spawn_test_unit("builder", 0, from);
    assert!(!link(&mut game, soldier, second));
    assert!(!link(&mut game, second, ram));
    let walk = |unit| Action::Move { unit, to };
    assert!(!game.legal_actions(0).contains(&walk(ram)));
    let left = |game: &Game| [soldier, settler, ram].map(|unit| game.units[&unit].moves_left);
    let before = left(&game);
    game.apply(0, &walk(soldier)).unwrap();
    for unit in [soldier, settler, ram] {
        assert_eq!(game.units[&unit].pos, to);
    }
    assert!((0..3).all(|unit| left(&game)[unit] < before[unit]));
    assert_eq!(game.units[&second].pos, from);
}

#[cfg(any())]
fn they_go_as_fast_as_the_slowest() {
    let (mut game, [soldier, settler, ram], _, _) = column();
    game.units.get_mut(&soldier).unwrap().bonus_moves = 3.0;
    let slowest = |game: &Game| game.unit_max_moves(soldier);
    assert_eq!(slowest(&game), 2.0);
    game.units.get_mut(&settler).unwrap().bonus_moves = 2.0;
    assert_eq!(slowest(&game), 2.0);
    game.units.get_mut(&ram).unwrap().bonus_moves = 1.0;
    assert_eq!(slowest(&game), 3.0);
}

#[cfg(any())]
fn whoever_leaves_the_others_stay_together() {
    let (game, [soldier, settler, ram], _, _) = column();
    for gone in [settler, ram] {
        let stays = if gone == ram { settler } else { ram };
        let mut left = game.clone();
        left.apply(0, &Action::UnlinkUnits { unit: gone }).unwrap();
        assert_eq!(left.units[&gone].linked_to, None);
        assert_eq!(left.formation_of(stays), [soldier, stays]);
        let mut lost = game.clone();
        lost.remove_unit(gone);
        assert_eq!(lost.formation_of(stays), [soldier, stays]);
    }
    let mut game = game;
    game.remove_unit(soldier);
    assert_eq!(game.units[&settler].linked_to, None);
    assert_eq!(game.units[&ram].linked_to, None);
}

#[cfg(any())]
fn a_ship_takes_a_soldier_and_the_one_it_leads_along() {
    let (mut game, center, ring) = controlled_game(41_022);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("coast");
    }
    game.players[0].techs.insert(crate::name!("shipbuilding"));
    let units = ["warrior", "settler", "galley"];
    let [soldier, settler, ship] = units.map(|kind| game.spawn_test_unit(kind, 0, center));
    assert!(link(&mut game, soldier, settler));
    assert!(link(&mut game, ship, soldier));
    assert_eq!(game.formation_of(settler), [ship, soldier, settler]);
    let walk = Action::Move {
        unit: ship,
        to: ring[0],
    };
    game.apply(0, &walk).unwrap();
    for unit in [soldier, settler, ship] {
        assert_eq!(game.units[&unit].pos, ring[0]);
    }
    // Without the ship the soldier leads again.
    game.remove_unit(ship);
    assert_eq!(game.formation_of(settler), [soldier, settler]);
}
