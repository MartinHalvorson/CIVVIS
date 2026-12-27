//! Whose units a storm leaves alone, and whom it hurts twice.

use super::*;

const LAND: Pos = (12, 12);
const ABROAD: Pos = (24, 12);

/// Seat 0 as `civ` with a city whose land holds `LAND`, and Egypt far off.
fn board(civ: &str, leader: Option<&str>) -> Game {
    let mut g = Game::new_full(2, 60, 24, 77_310, 200, 0, false);
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *g.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    g.players[0].civ = civ.to_string();
    g.players[1].civ = "Egypt".to_string();
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    if let Some(leader) = leader {
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_leader_types)
            .insert(0, leader.to_string());
    }
    let home = g.place_city(0, (11, 12), None);
    g.place_city(1, (40, 12), None);
    assert_eq!(g.map.tiles[&LAND].owner_city, Some(home));
    assert_eq!(g.map.tiles[&ABROAD].owner_city, None);
    g
}

/// What the worst `kind` takes from a warrior of `pid` standing at `at`.
fn lost(g: &Game, kind: &str, pid: usize, at: Pos) -> i32 {
    let mut g = g.clone();
    let warrior = g.spawn_unit("warrior", pid, at);
    let spec = g.rules.disasters[kind].clone();
    g.strike_disaster_tile(kind, at, &spec, 2, None, &mut Rng::new(5));
    100 - g.units.get(&warrior).map_or(0, |unit| unit.hp)
}

#[cfg(any())]
fn a_blizzard_spares_russias_units_and_a_hurricane_hojos() {
    let hurt = 40..=60;
    for (civ, leader, kind, spared) in [
        ("Russia", None, "blizzard", true),
        ("Russia", None, "hurricane", false),
        ("Japan", None, "hurricane", true),
        ("Japan", None, "blizzard", false),
        ("Japan", Some("LEADER_TOKUGAWA"), "hurricane", false),
        ("Rome", None, "blizzard", false),
        ("Rome", None, "hurricane", false),
    ] {
        let g = board(civ, leader);
        for at in [LAND, ABROAD] {
            let lost = lost(&g, kind, 0, at);
            if spared {
                assert_eq!(lost, 0, "{civ} {leader:?} in a {kind} at {at:?}");
            } else {
                assert!(hurt.contains(&lost), "{civ} {leader:?}, {kind}: {lost}");
            }
        }
    }
}

#[cfg(any())]
fn it_hurts_their_enemies_twice_and_only_on_their_land() {
    for (civ, kind) in [("Russia", "blizzard"), ("Japan", "hurricane")] {
        let mut g = board(civ, None);
        let once = lost(&g, kind, 1, LAND);
        assert!((40..=60).contains(&once), "{civ} at peace: {once}");
        g.start_war(0, 1, casus_belli_profile("surprise_war").unwrap(), None)
            .unwrap();
        // Twice 40 to 60, of the 100 a unit has.
        assert_eq!(lost(&g, kind, 1, LAND), (2 * once).min(100), "{civ}");
        assert_eq!(lost(&g, kind, 1, ABROAD), once, "{civ} abroad");
    }
}
