use super::*;
use crate::hex::offset_to_axial as at;

fn two_cities() -> (Snapshot, StateSnapshot, crate::game::Game) {
    let state = state_from_json(
        r#"{"turn":155,"seat":{"local_player":1,"players":3,"speed":"GAMESPEED_ONLINE"},
            "cities":[{"id":77,"name":"Home","x":2,"y":2,"pop":8,"capital":true}],
            "rivals":[{"player":0,"civ":"CIVILIZATION_ROME",
                "cities":[{"id":77,"name":"Other","x":17,"y":8,"pop":4}]}]}"#,
    )
    .unwrap();
    let mut plots = Vec::new();
    for y in 0..12 {
        for x in 0..20 {
            let owner = match (x, y) {
                (2, 2) => 1,
                (17, 8) => 0,
                _ => -1,
            };
            plots.push(
                serde_json::from_value(serde_json::json!({
                    "x":x,"y":y,"t":"TERRAIN_GRASS","o":owner,"vis":true
                }))
                .unwrap(),
            );
        }
    }
    let seen = Snapshot::from_chunks(&[TilesChunk {
        turn: 155,
        width: 20,
        height: 12,
        chunk: 1,
        plots,
    }]);
    let game = LiveMirror::new(&seen, &state, 3, 1, 250, 0).game;
    (seen, state, game)
}

#[test]
fn adjacent_plots_can_name_the_same_city_number_for_different_players() {
    let (mut seen, state, mut game) = two_cities();
    let home = game.city_at(at(2, 2)).unwrap();
    let other = game.city_at(at(17, 8)).unwrap();
    assert_ne!(home, other);
    // The export arrives in a different order from the rows on the map.
    for (x, y, player) in [(8, 4, 1), (7, 4, 1), (10, 3, 0), (9, 3, 1)] {
        let plot = seen.revealed.get_mut(&(x, y)).unwrap();
        plot.o = player;
        plot.oc = Some(77);
    }
    let mut owned = game.cities[&home].owned_tiles.clone();
    owned.extend([at(9, 3), at(7, 4), at(8, 4)]);
    for _ in 0..2 {
        apply_territory(&mut game, &seen, &state);
        assert_eq!(game.cities[&home].owned_tiles, owned);
        assert_eq!(game.map.tiles[&at(9, 3)].owner_city, Some(home));
        assert_eq!(game.map.tiles[&at(10, 3)].owner_city, Some(other));
    }
    seen.revealed.get_mut(&(9, 3)).unwrap().o = 0;
    seen.revealed.get_mut(&(7, 4)).unwrap().o = -1;
    // A named parent we cannot resolve must not fall back to a nearby city.
    seen.revealed.get_mut(&(8, 4)).unwrap().oc = Some(78);
    apply_territory(&mut game, &seen, &state);
    assert_eq!(game.map.tiles[&at(9, 3)].owner_city, Some(other));
    assert!(game.cities[&other].owned_tiles.contains(&at(9, 3)));
    for pos in [at(9, 3), at(7, 4), at(8, 4)] {
        assert!(!game.cities[&home].owned_tiles.contains(&pos));
    }
    for pos in [at(7, 4), at(8, 4)] {
        assert_eq!(game.map.tiles[&pos].owner_city, None);
    }
}

#[test]
fn a_border_grant_expires_for_both_known_and_unknown_parents() {
    let (mut seen, state, mut game) = two_cities();
    let cid = game.city_at(at(17, 8)).unwrap();
    let rival = game.cities[&cid].owner;
    game.players[rival].borders_enforced = Some(true);
    for (x, id) in [(9, 77), (10, 78), (11, 77)] {
        let plot = seen.revealed.get_mut(&(x, 3)).unwrap();
        plot.o = 0;
        plot.oc = Some(id);
    }
    for open in [false, true, false] {
        let until = game.turn + u32::from(open);
        game.players[rival].open_borders_until.insert(0, until);
        apply_territory(&mut game, &seen, &state);
        // The rival's city, two named tiles and one unresolved parent.
        assert_eq!(
            game.sealed_border_owners.get(&rival).copied(),
            (!open).then_some(4)
        );
        assert_eq!(game.closed_borders.contains(&at(10, 3)), !open);
        for x in [9, 11] {
            assert_eq!(game.map.tiles[&at(x, 3)].owner_city, Some(cid));
            assert!(!game.closed_borders.contains(&at(x, 3)));
        }
    }
}
