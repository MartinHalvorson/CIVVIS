use super::*;
use crate::setup::PREMIER_EXCLUSIONS;

const CENTER: Pos = (18, 18);

fn table() -> GameOptions {
    GameOptions {
        base_ruleset: BaseRuleset::CplPractice,
        map_script: MapScript::TiltedAxis,
        map_topology: MapTopology::Flat,
        start_position: StartPosition::Balanced,
        world_age: WorldAge::New,
        excluded_natural_wonders: PREMIER_EXCLUSIONS,
        teams: PREMIER_TEAMS.map(Some).to_vec(),
        randomize_civs: true,
        barbarians: false,
        ..GameOptions::new(8, 84, 54, 20290800, 250, 12)
    }
}

/// Reset just the test site and its neighbors, east first.
fn shoreline(game: &mut Game, mask: usize) {
    for d in 0..=6 {
        let plot = if d == 6 {
            CENTER
        } else {
            game.map.step(CENTER, d).unwrap()
        };
        let tile = game.map.tiles.get_mut(&plot).unwrap();
        tile.terrain = if mask & (1 << d) == 0 {
            crate::name!("grassland")
        } else {
            crate::name!("coast")
        };
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
    }
}

#[cfg(any())]
fn every_coast_needs_an_inland_end_and_a_sea_end() {
    let mut game = Game::new_with(table());
    for mask in 0..64 {
        shoreline(&mut game, mask);
        let edge = river_bank(&game, CENTER);
        let sea = |d: usize| mask & (1 << (d % 6)) != 0;
        // A usable coast has at least two consecutive land neighbors and
        // some water. This also covers islands and one-tile peninsulas.
        let possible = mask != 0 && (0..6).any(|d| !sea(d) && !sea(d + 1));
        assert_eq!(edge.is_some(), possible, "mask {mask:06b}");
        if let Some(bank) = edge {
            let d = game.map.direction_to(CENTER, bank).unwrap();
            assert!(!sea(d));
            assert_ne!(sea(d + 5), sea(d + 1));
        }
    }
}

#[cfg(any())]
fn the_river_is_real_and_stops_once_the_start_has_water() {
    let options = table();
    let mut game = Game::new_with(options.clone());
    game.players[0].civ = "Rome".into();
    shoreline(&mut game, 1 << 1);
    assert!(!game.has_full_opening_water(0, CENTER));
    let bank = game.map.step(CENTER, 2).unwrap();
    balance(&mut game, &options, &mut [CENTER]);
    assert!(game.map.has_river_edge(CENTER, bank));
    assert!(game.map.has_river_edge(bank, CENTER));
    assert!(game.has_full_opening_water(0, CENTER));
    assert_eq!(river_bank(&game, CENTER), None);

    shoreline(&mut game, 1 << 1);
    let lake = game.map.step(CENTER, 4).unwrap();
    game.map.tiles.get_mut(&lake).unwrap().terrain = crate::name!("lake");
    assert!(game.has_full_opening_water(0, CENTER));
    assert_eq!(river_bank(&game, CENTER), None);
}

#[cfg(any())]
fn respect_saltwater_placement_and_leave_other_games_alone() {
    let mut options = table();
    let mut game = Game::new_with(options.clone());
    shoreline(&mut game, 1 << 1);
    game.players[0].civ = "Australia".into();
    assert!(game.has_full_opening_water(0, CENTER));
    balance(&mut game, &options, &mut [CENTER]);
    assert!(!game.map.tiles[&CENTER].has_river());
    game.players[0].civ = "Rome".into();
    options.base_ruleset = BaseRuleset::Bbg;
    balance(&mut game, &options, &mut [CENTER]);
    assert!(!game.map.tiles[&CENTER].has_river());
    options.base_ruleset = BaseRuleset::CplPractice;
    options.teams.clear();
    balance(&mut game, &options, &mut [CENTER]);
    assert!(!game.map.tiles[&CENTER].has_river());
}

#[cfg(any())]
fn a_narrow_coast_does_not_put_a_capital_on_a_resource_or_wonder() {
    let options = table();
    let mut game = Game::new_with(options.clone());
    game.players[0].civ = "Norway".into();
    shoreline(&mut game, 0b110110);
    let east = game.map.step(CENTER, 0).unwrap();
    let west = game.map.step(CENTER, 3).unwrap();
    game.map.tiles.get_mut(&east).unwrap().resource = Some(crate::name!("wine"));
    game.map.tiles.get_mut(&west).unwrap().feature = Some(crate::name!("old_faithful"));
    let mut sites = [CENTER];
    balance(&mut game, &options, &mut sites);
    assert_eq!(sites, [CENTER]);
    assert!(!game.has_full_opening_water(0, CENTER));
}

#[cfg(any())]
fn a_settler_on_old_faithful_or_a_dry_isthmus_uses_a_neighbor() {
    for (seed, seat, civ, original, expected) in [
        (20261230, 5, "Arabia", (3, 12), (2, 13)),
        (20261237, 1, "Norway", (21, 44), (22, 44)),
    ] {
        let game = Game::new_with(GameOptions {
            seed,
            turn_structure: crate::setup::TurnStructure::Simultaneous,
            speed: crate::setup::GameSpeed::Online.id().to_string(),
            disaster_intensity: 0,
            difficulty: "prince".into(),
            seat_cheat_levels: (0..8).map(|i| (i, 0)).collect(),
            ..table()
        });
        let at = game
            .player_unit_ids(seat)
            .into_iter()
            .map(|i| &game.units[&i])
            .find(|u| u.kind == "settler")
            .unwrap()
            .pos;
        assert_eq!(game.players[seat].civ, civ);
        assert_eq!(at, expected);
        let tile = &game.map.tiles[&at];
        assert!(game.has_full_opening_water(seat, at));
        assert!(tile.resource.is_none());
        assert_eq!(tile.continent, game.map.tiles[&original].continent);
        assert_eq!(game.city_site_water(seat, at).1, civ == "Norway");
        if civ == "Arabia" {
            assert_eq!(
                game.map.tiles[&original].feature,
                Some(crate::name!("old_faithful"))
            );
            assert!(!tile.has_river());
        } else {
            assert_eq!(
                game.map.tiles[&original].resource,
                Some(crate::name!("spices"))
            );
            assert!(tile.has_river());
        }
    }
}

#[cfg(any())]
fn tilted_axis_settlers_have_water_before_the_first_turn() {
    // The opening review on 20290800 used to flag seats 1, 3 and 5.
    // Exercise the actual map builder, including when it assigns starts.
    let game = Game::new_with(GameOptions {
        turn_structure: crate::setup::TurnStructure::Simultaneous,
        speed: crate::setup::GameSpeed::Online.id().to_string(),
        disaster_intensity: 0,
        difficulty: "prince".into(),
        seat_cheat_levels: (0..8).map(|seat| (seat, 0)).collect(),
        ..table()
    });
    for seat in 0..8 {
        let settler = game
            .player_unit_ids(seat)
            .into_iter()
            .map(|id| &game.units[&id])
            .find(|unit| unit.kind == "settler")
            .unwrap();
        assert!(
            game.has_full_opening_water(seat, settler.pos),
            "seat {seat}"
        );
        assert_eq!(game.seat_cheat_level(seat), Some(0));
    }
}
