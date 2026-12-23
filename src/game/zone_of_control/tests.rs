//! A positional reference for the indexed movement flood.
use super::*;

fn board(planet: bool) -> Game {
    let mut game = if planet {
        let topology = crate::setup::MapTopology::Planet;
        let (w, h) = crate::setup::MapSize::for_players(2).dimensions(topology);
        Game::new_with(GameOptions {
            map_topology: topology,
            ..GameOptions::new(2, w, h, 7428, 40, 0)
        })
    } else {
        Game::new_full(2, 24, 16, 7428, 40, 0, false)
    };
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.district = None;
    }
    game
}

// On this board there are units and a City Center, no other districts.
// Look up neighbours, occupants and cities by position independently.
fn by_position(g: &Game, pos: Pos, faith: Option<&str>) -> bool {
    let water = g.rules.is_water(&g.map.tiles[&pos]);
    for n in g.nbrs(pos) {
        if g.city_at(n)
            .is_some_and(|c| g.is_at_war(0, g.cities[&c].owner))
        {
            return true;
        }
        for id in g.unit_ids_at(n) {
            let u = &g.units[id];
            if u.owner == 0 || g.crosses_river(n, pos) {
                continue;
            }
            let spec = &g.rules.units[u.kind];
            if u.kind != "giant_death_robot" && (spec.domain.as_deref() == Some("sea")) != water {
                continue;
            }
            if g.is_at_war(0, u.owner) && g.exerts_zoc(u) {
                return true;
            }
            if spec.class == "religious"
                && faith.is_some()
                && u.religion.is_some()
                && u.religion.as_deref() != faith
            {
                return true;
            }
        }
    }
    false
}

#[cfg(any())]
fn indexed_neighbours_match_positions_at_every_edge_and_across_water_and_rivers() {
    for planet in [false, true] {
        let mut g = board(planet);
        let tiles: Vec<_> = g.map.tiles.keys().copied().collect();
        g.found_city_for(1, tiles[tiles.len() / 2], None);
        let leader = g.spawn_unit("warrior", 0, tiles[1]);
        let apostle = g.spawn_unit("apostle", 0, tiles[1]);
        g.units.get_mut(&apostle).unwrap().religion = Some("Buddhism".into());
        for (i, &pos) in tiles.iter().enumerate() {
            if i % 4 == 2 {
                g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
            }
            if i % 19 == 0 {
                let kind = ["warrior", "galley", "apostle", "giant_death_robot"][(i / 19) % 4];
                let unit = g.spawn_unit(kind, 1, pos);
                if kind == "apostle" {
                    g.units.get_mut(&unit).unwrap().religion = Some("Catholicism".into());
                }
                if let Some(n) = g.nbrs(pos).into_iter().find(|n| g.map.get(*n).is_some()) {
                    g.map.set_river_edge(pos, n, true);
                }
            }
        }
        for at_war in [false, true] {
            if at_war {
                g.at_war.insert(pair(0, 1));
            }
            let test = g.formation_zoc_test(leader);
            for (index, &pos) in tiles.iter().enumerate() {
                let ordinary = by_position(&g, pos, None);
                assert_eq!(g.in_enemy_zoc(0, pos), ordinary, "{pos:?}");
                assert_eq!(g.enters_enemy_zoc_index(&test, index), ordinary, "{pos:?}");
                assert_eq!(
                    g.in_enemy_zoc_for(apostle, pos),
                    by_position(&g, pos, Some("Buddhism")),
                    "{pos:?}"
                );
            }
        }
    }
}

#[cfg(any())]
fn a_linked_apostles_faith_can_stop_the_formation_in_peacetime() {
    let mut g = board(false);
    let start = *g.map.tiles.keys().next().unwrap();
    let target = g
        .nbrs(start)
        .into_iter()
        .find(|p| g.map.get(*p).is_some())
        .unwrap();
    let leader = g.spawn_unit("warrior", 0, start);
    let peer = g.spawn_unit("apostle", 0, start);
    g.units.get_mut(&leader).unwrap().linked_to = Some(peer);
    g.units.get_mut(&peer).unwrap().linked_to = Some(leader);
    let rival = g.spawn_unit("apostle", 1, start);
    g.units.get_mut(&rival).unwrap().religion = Some("Catholicism".into());
    assert!(g.formation_zoc_test(leader).peer.is_none());
    assert!(!g.formation_enters_enemy_zoc(leader, target));
    g.units.get_mut(&peer).unwrap().religion = Some("Buddhism".into());
    assert!(g.formation_zoc_test(leader).peer.is_some());
    assert!(!g.in_enemy_zoc_for(leader, target));
    assert!(g.formation_enters_enemy_zoc(leader, target));
    g.units.get_mut(&rival).unwrap().religion = Some("Buddhism".into());
    assert!(!g.formation_enters_enemy_zoc(leader, target));
}
