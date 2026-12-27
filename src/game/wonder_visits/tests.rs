use super::*;

const WONDER: Pos = (10, 8);

/// Flat grass with one tile of `feature`, and nobody on it.
fn board(feature: &str) -> Game {
    let mut game = Game::new_full(2, 24, 16, 91_204, 200, 0, false);
    for pid in 0..2 {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    game.map.clear_rivers();
    let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    game.map.tiles.get_mut(&WONDER).unwrap().feature = Some(Name::new(feature));
    game
}

/// Two neighbours far from the wonder.
fn far(game: &Game) -> (Pos, Pos) {
    let from = (18, 8);
    (from, game.nbrs(from)[0])
}

/// A unit of this kind that stood beside the wonder and went away.
fn visitor(game: &mut Game, kind: &str) -> u32 {
    let (away, _) = far(game);
    let unit = game.spawn_unit(kind, 0, away);
    assert_eq!(game.units[&unit].wonder_lore, 0, "{kind}");
    let beside = game.nbrs(WONDER)[0];
    game.relocate(unit, beside);
    game.relocate(unit, away);
    unit
}

#[cfg(any())]
fn the_matterhorn_teaches_soldiers_to_climb_and_fight_on_hills() {
    let mut game = board("matterhorn");
    let (away, hill) = far(&game);
    game.map.tiles.get_mut(&hill).unwrap().hills = true;
    let plain = game.spawn_unit("warrior", 0, away);
    for kind in ["warrior", "archer", "horseman", "scout", "catapult"] {
        let unit = visitor(&mut game, kind);
        let strength = |ground| {
            game.ground_strength(&game.units[&unit], ground)
                - game.ground_strength(&game.units[&plain], ground)
        };
        assert_eq!((strength(hill), strength(away)), (3.0, 0.0), "{kind}");
        assert_eq!(game.unit_step_cost(unit, away, hill), 1.0, "{kind}");
    }
    assert_eq!(game.unit_step_cost(plain, away, hill), 2.0);
    for kind in ["builder", "missionary", "warrior_monk", "battering_ram"] {
        let unit = visitor(&mut game, kind);
        assert_eq!(game.units[&unit].wonder_lore & ALPINE, 0, "{kind}");
        assert_eq!(game.unit_step_cost(unit, away, hill), 2.0, "{kind}");
    }
}

#[cfg(any())]
fn everest_teaches_religious_units_only() {
    let mut game = board("mount_everest");
    let (away, hill) = far(&game);
    game.map.tiles.get_mut(&hill).unwrap().hills = true;
    for (kind, cost) in [
        ("missionary", 1.0),
        ("apostle", 1.0),
        ("inquisitor", 1.0),
        ("warrior", 2.0),
        ("builder", 2.0),
    ] {
        let unit = visitor(&mut game, kind);
        assert_eq!(game.unit_step_cost(unit, away, hill), cost, "{kind}");
        assert_eq!(game.wonder_ground_strength(&game.units[&unit], hill), 0.0);
    }
}

#[cfg(any())]
fn the_giants_causeway_gives_five_strength_for_good() {
    let mut game = board("giants_causeway");
    let (_, hill) = far(&game);
    for (kind, strength) in [
        ("warrior", 5.0),
        ("spearman", 5.0),
        ("warrior_monk", 5.0),
        ("crossbowman", 5.0),
        ("missionary", 0.0),
        ("medic", 0.0),
    ] {
        let unit = visitor(&mut game, kind);
        assert_eq!(game.wonder_strength(&game.units[&unit]), strength, "{kind}");
        assert_eq!(game.wonder_ground_strength(&game.units[&unit], hill), 0.0);
    }
    // A second visit adds nothing.
    let unit = visitor(&mut game, "warrior");
    game.relocate(unit, game.nbrs(WONDER)[1]);
    assert_eq!(game.wonder_strength(&game.units[&unit]), 5.0);
}

#[cfg(any())]
fn the_fountain_heals_those_who_entered_it() {
    let mut game = board("fountain_of_youth");
    let (away, _) = far(&game);
    let beside = visitor(&mut game, "warrior");
    let rate = game.unit_heal_rate(beside);
    assert_eq!(rate, 10, "neutral ground");
    for (kind, more) in [("warrior", 10), ("builder", 0)] {
        let unit = game.spawn_unit(kind, 0, away);
        game.relocate(unit, WONDER);
        game.relocate(unit, away);
        assert_eq!(game.unit_heal_rate(unit), rate + more, "{kind}");
    }
}

#[cfg(any())]
fn lysefjord_fills_a_ships_experience_once() {
    let mut game = board("lysefjord");
    let ship = game.spawn_unit("quadrireme", 0, far(&game).0);
    // The Quadrireme of `civvis-t12-20261222T070017Z`, t118: 30, then 45.
    let unit = game.units.get_mut(&ship).unwrap();
    (unit.level, unit.xp) = (2, 30);
    let shore = game.nbrs(WONDER);
    game.relocate(ship, shore[0]);
    assert_eq!(game.units[&ship].xp, 45);
    game.units.get_mut(&ship).unwrap().level = 3;
    game.relocate(ship, shore[1]);
    assert_eq!(game.units[&ship].xp, 45, "a second visit adds nothing");
    let soldier = visitor(&mut game, "warrior");
    assert_eq!(game.units[&soldier].xp, 0);
}

#[cfg(any())]
fn land_units_heal_fully_beside_the_dead_sea_and_only_there() {
    let mut game = board("dead_sea");
    let (away, _) = far(&game);
    let beside = game.nbrs(WONDER)[0];
    for kind in ["warrior", "apostle"] {
        let unit = game.spawn_unit(kind, 0, away);
        assert!(game.unit_heal_rate(unit) < 100, "{kind}");
        assert_eq!(game.unit_heal_rate_at(unit, beside), 100, "{kind}");
    }
    let ship = game.spawn_unit("quadrireme", 0, away);
    assert!(game.unit_heal_rate_at(ship, beside) < 100);
}

#[cfg(any())]
fn a_unit_made_beside_a_wonder_learns_and_a_save_and_an_upgrade_keep_it() {
    let mut game = board("giants_causeway");
    let unit = game.spawn_unit("warrior", 0, game.nbrs(WONDER)[0]);
    assert_eq!(game.wonder_strength(&game.units[&unit]), 5.0);
    let saved = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.wonder_strength(&restored.units[&unit]), 5.0);
    restored.units.get_mut(&unit).unwrap().kind = crate::name!("swordsman");
    assert_eq!(restored.wonder_strength(&restored.units[&unit]), 5.0);
}
