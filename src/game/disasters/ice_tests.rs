//! What warming exposes on a frozen coast and on a polar continent.
use crate::game::combat_scenarios::controlled_game;
use crate::game::*;

fn world(script: MapScript, shape: MapTopology, poles: MapPoles) -> Game {
    let (w, h) = MapSize::for_players(4).dimensions(shape);
    Game::new_with(GameOptions {
        map_topology: shape,
        map_script: script,
        map_poles: poles,
        ..GameOptions::new(4, w, h, 75742, 300, 0)
    })
}

#[test]
fn the_sea_opens_layer_by_layer_until_no_ice_is_left() {
    for (script, shape) in [
        (MapScript::Continents, MapTopology::Flat),
        (MapScript::Continents, MapTopology::Planet),
        (MapScript::TiltedAxis, MapTopology::Flat),
    ] {
        let mut game = world(script, shape, MapPoles::Poles);
        let layers = game.map.polar_thaw.clone();
        assert_eq!(layers.len(), 7);
        let ice: Vec<_> = game
            .map
            .tiles
            .values()
            .filter(|t| t.feature.as_deref() == Some("ice"))
            .map(|t| {
                (
                    t.pos,
                    t.terrain,
                    layers.iter().position(|l| l.contains(&t.pos)),
                )
            })
            .collect();
        assert!(!ice.is_empty() && ice.iter().all(|t| t.2.is_some()));
        // The game lays no melting layer on a tilted world, so all of its ice
        // is the share that waits for the last rise.
        let early = ice.iter().any(|t| t.2.is_some_and(|i| i < 3));
        assert_eq!(early, script != MapScript::TiltedAxis);
        assert!(ice.iter().any(|t| t.2 == Some(6)));
        game.players[0].co2_emissions = 10.0 * game.co2_per_climate_point();
        for phase in 1..=7 {
            game.process_climate();
            assert_eq!(game.climate_phase, phase);
            for &(pos, ground, layer) in &ice {
                let tile = &game.map.tiles[&pos];
                let open = layer.is_some_and(|i| i < usize::from(phase));
                if game.map.polar_land.contains(&pos) {
                    let (terrain, feature) = if open {
                        ("tundra", None)
                    } else {
                        (ground.as_str(), Some("ice"))
                    };
                    assert_eq!(
                        (tile.terrain.as_str(), tile.feature.as_deref()),
                        (terrain, feature)
                    );
                    continue;
                }
                // The sea beside land that has come out of the ice is a coast.
                let shore = game.map.neighbors(pos).iter().any(|n| {
                    game.map.polar_land.contains(n) && !game.rules.is_water(&game.map.tiles[n])
                });
                assert!(tile.terrain == ground || shore && tile.terrain == "coast");
                assert_eq!(
                    tile.feature.is_none(),
                    open,
                    "{script:?} {shape:?} {phase} {pos:?}"
                );
                assert_eq!(game.is_open_sea(tile), open);
            }
            if phase == 3 {
                game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
                assert_eq!(game.map.polar_thaw, layers);
            }
        }
        assert!(game
            .map
            .tiles
            .values()
            .all(|t| t.feature.as_deref() != Some("ice")));
    }
}

#[test]
fn earth_thaws_antarctic_land_and_arctic_sea() {
    let mut game = world(MapScript::Earth, MapTopology::Planet, MapPoles::Poles);
    let start = game.map.clone();
    for phase in 1..=7 {
        game.apply_climate_phase(phase);
    }
    let mut sea = 0;
    let mut land = 0;
    let mut cap = 0;
    for old in start.tiles.values() {
        let lat = start.sphere().unwrap().latitude(old.pos).to_degrees();
        let now = &game.map.tiles[&old.pos];
        if lat > 60.0 && old.feature.as_deref() == Some("ice") && game.is_open_sea(now) {
            sea += 1;
        }
        if lat < -60.0 && old.terrain == "snow" && old.coastal_lowland == 0 && old.feature.is_none()
        {
            assert_eq!(now.hills, old.hills);
            if lat <= -81.0 {
                assert_eq!(now.terrain, "snow");
                cap += 1;
            } else {
                assert_eq!(now.terrain, "tundra");
                land += 1;
            }
        }
    }
    assert!(
        sea > 0 && land > 0 && cap > 0,
        "{sea} sea, {land} land, {cap} cap"
    );
}

#[test]
fn land_comes_out_of_the_ice_with_a_shore_and_can_be_walked_and_settled() {
    let (mut game, port, ring) = controlled_game(71_983);
    let (hidden, beyond) = (ring[0], ring[3]);
    for (pos, terrain) in [(hidden, "ocean"), (beyond, "ocean")] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = Name::new(terrain);
        tile.continent = None;
    }
    let far = game
        .map
        .neighbors(hidden)
        .into_iter()
        .find(|n| *n != port && !ring.contains(n))
        .unwrap();
    game.map.tiles.get_mut(&far).unwrap().terrain = crate::name!("ocean");
    game.map.tiles.get_mut(&hidden).unwrap().feature = Some(crate::name!("ice"));
    game.map.polar_thaw = vec![vec![], vec![hidden]].into();
    game.map.polar_land = vec![hidden].into();
    let scout = game.spawn_unit("scout", 0, port);
    game.apply_climate_phase(1);
    assert!(!game.can_enter(scout, port, hidden));
    assert_eq!(game.map.tiles[&far].terrain, "ocean");
    // It is in the save, or the ice would melt off open sea after a load.
    let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(saved.map.polar_land, game.map.polar_land);
    game.apply_climate_phase(2);
    let tile = &game.map.tiles[&hidden];
    assert_eq!((tile.terrain.as_str(), &tile.feature), ("tundra", &None));
    assert!(game.can_enter(scout, port, hidden));
    assert_eq!(game.map.tiles[&far].terrain, "coast");
    assert_eq!(game.map.tiles[&beyond].terrain, "ocean");
}

#[test]
fn a_ship_can_enter_the_new_shore_only_after_its_thaw() {
    let (mut game, port, ring) = controlled_game(71_983);
    let strait = ring[0];
    for pos in [port, strait] {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    game.map.tiles.get_mut(&strait).unwrap().feature = Some(crate::name!("ice"));
    game.map.polar_thaw = vec![vec![], vec![strait]].into();
    let boat = game.spawn_unit("galley", 0, port);
    game.apply_climate_phase(1);
    assert!(!game.can_enter(boat, port, strait));
    game.apply_climate_phase(2);
    assert!(game.can_enter(boat, port, strait));
}

#[test]
fn no_invented_thaw_on_scattered_climates_old_saves_or_a_host_board() {
    let scattered = world(
        MapScript::Continents,
        MapTopology::Flat,
        MapPoles::Randomized,
    );
    assert!(scattered.map.polar_thaw.is_empty());
    let mut game = world(MapScript::Continents, MapTopology::Flat, MapPoles::Poles);
    let count = |g: &Game| {
        g.map
            .tiles
            .values()
            .filter(|t| t.feature.as_deref() == Some("ice"))
            .count()
    };
    let frozen = count(&game);
    assert!(frozen > 0);
    game.mirror_set_climate_phase(7);
    assert_eq!(count(&game), frozen);
    let mut save = serde_json::to_value(&game.map).unwrap();
    assert!(save.as_object_mut().unwrap().remove("polar_thaw").is_some());
    game.map = serde_json::from_value(save).unwrap();
    for phase in 1..=7 {
        game.apply_climate_phase(phase);
    }
    assert_eq!(count(&game), frozen);
}
