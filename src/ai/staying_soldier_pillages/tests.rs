//! A soldier that stays on an enemy tile pillages it.
use super::*;
use crate::name::Name;
use crate::Pos;

/// Two empires at war, and a land tile of player 1's beside its capital with
/// a swordsman of ours on it.
fn board() -> (Game, Pos, u32) {
    let mut g = Game::new_full(2, 24, 16, 42_101, 250, 0, false);
    g.turn = 60;
    for pid in 0..2 {
        g.current = pid;
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(pid, &Action::FoundCity { unit: settler }).unwrap();
    }
    g.current = 0;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.at_war.insert((0, 1));
    let city = g.player_city_ids(1)[0];
    let at = g
        .nbrs(g.cities[&city].pos)
        .into_iter()
        .find(|pos| g.map.get(*pos).is_some_and(|tile| !g.rules.is_water(tile)))
        .unwrap();
    let tile = g.map.tiles.get_mut(&at).unwrap();
    tile.terrain = crate::name!("grassland");
    tile.feature = None;
    tile.hills = false;
    tile.resource = None;
    tile.owner_city = Some(city);
    let uid = g.spawn_test_unit("swordsman", 0, at);
    let moves = g.unit_max_moves(uid);
    g.units.get_mut(&uid).unwrap().moves_left = moves;
    (g, at, uid)
}

fn with(improvement: &str) -> (Game, Pos, u32) {
    let (mut g, at, uid) = board();
    g.map.tiles.get_mut(&at).unwrap().improvement = Some(Name::from(improvement));
    (g, at, uid)
}

/// End the soldier's turn where it stands; whether the tile was pillaged.
fn stays(g: &mut Game, at: Pos, uid: u32) -> bool {
    let mut ai = BasicAi::new();
    ai.staying_soldier_pillages = true;
    ai.fortify_or_stop(g, 0, uid);
    g.map.get(at).unwrap().pillaged
}

#[test]
fn a_soldier_that_stays_pillages_first() {
    let (mut g, at, uid) = with("mine");
    assert!(stays(&mut g, at, uid));
    assert!(g.units[&uid].fortified, "and still holds its ground");
}

/// Line Infantry stood fortified on a Farm for turns: an order it already
/// holds must not hide the tile.
#[test]
fn a_soldier_already_fortified_pillages_too() {
    let (mut g, at, uid) = with("mine");
    g.units.get_mut(&uid).unwrap().fortified = true;
    assert!(stays(&mut g, at, uid));
}

#[test]
fn a_tile_that_only_heals_waits_for_the_wounded() {
    let (mut g, at, uid) = with("farm");
    assert!(!stays(&mut g, at, uid));
    let (mut g, at, uid) = with("farm");
    g.units.get_mut(&uid).unwrap().hp = 40;
    assert!(stays(&mut g, at, uid));
    assert!(g.units[&uid].hp > 40);
}

#[test]
fn nothing_is_pillaged_at_peace_or_by_a_frozen_controller() {
    let (mut g, at, uid) = with("mine");
    g.at_war.clear();
    assert!(!stays(&mut g, at, uid));
    let (mut g, at, uid) = with("mine");
    BasicAi::new().fortify_or_stop(&mut g, 0, uid);
    assert!(!g.map.get(at).unwrap().pillaged);
    assert!(g.units[&uid].fortified);
}
