use super::*;

/// Seat 0 allied with seat 2, and seat 1 at war with whom `wars` says.
fn allied(ours: &str, ally: &str, wars: &[usize]) -> Game {
    let mut game = Game::new_full(3, 30, 20, 591_106, 250, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    for tile in game.map.tiles.values_mut() {
        let owner = tile.owner_city;
        *tile = crate::world::Tile::new(tile.pos);
        tile.owner_city = owner;
        tile.terrain = crate::name!("grassland");
    }
    for (player, civ) in game.players.iter_mut().zip([ours, "Rome", ally]) {
        player.civ = civ.into();
        player.grievances.clear();
    }
    for one in 0..3 {
        for other in 0..3 {
            if one != other {
                game.players[one].met.insert(other);
            }
        }
    }
    for (one, other) in [(0, 2), (2, 0)] {
        game.players[one].alliances.insert(
            other,
            AllianceState {
                kind: "research".to_string(),
                points: 0.0,
                level: 1,
                ends: game.turn + 30,
            },
        );
    }
    for &seat in wars {
        game.at_war.insert(pair(1, seat));
    }
    game
}

#[cfg(any())]
fn gilgamesh_joins_an_allys_war_without_grievances() {
    let held_against_us = |ours: &str, wars: &[usize]| {
        let mut game = allied(ours, "Phoenicia", wars);
        game.do_declare_war(0, 1).unwrap();
        assert!(game.is_at_war(0, 1));
        game.players[1].grievances.get(&0).copied().unwrap_or(0.0)
    };
    assert_eq!(held_against_us("Sumeria", &[2]), 0.0);
    assert_eq!(held_against_us("Sumeria", &[]), 150.0, "nobody's war");
    assert_eq!(held_against_us("Phoenicia", &[2]), 150.0, "not Gilgamesh");
}

#[cfg(any())]
fn the_nearest_comrade_within_five_tiles_of_the_fight_learns_from_it() {
    let learned = |ours: &str, wars: &[usize], left: i32| {
        let mut game = allied(ours, "Phoenicia", wars);
        let fighter = game.spawn_test_unit("warrior", 0, (10, 10));
        let foe = game.spawn_test_unit("warrior", 1, (11, 10));
        // Neither a Builder nor a unit with a promotion to take is taught.
        game.spawn_test_unit("builder", 2, (9, 10));
        let ready = game.spawn_test_unit("warrior", 2, (8, 10));
        game.units.get_mut(&ready).unwrap().xp = 15;
        let near = game.spawn_test_unit("warrior", 2, (left, 10));
        let next = game.spawn_test_unit("warrior", 2, (left - 1, 10));
        let foe = game.units[&foe].clone();
        game.award_unit_combat_xp(fighter, &foe, false, true, false);
        assert_eq!(game.units[&ready].xp, 15);
        [fighter, near, next].map(|uid| game.units[&uid].xp)
    };
    let [own, near, next] = learned("Sumeria", &[0, 2], 6);
    assert!(own > 0);
    assert_eq!((near, next), (own, 0), "five tiles from the unit attacked");
    assert_eq!(learned("Sumeria", &[0, 2], 5), [own, 0, 0]);
    assert_eq!(learned("Sumeria", &[0], 6), [own, 0, 0], "his war alone");
    assert_eq!(learned("Phoenicia", &[0, 2], 6), [own, 0, 0]);
}

/// The game looks for a Gilgamesh at war with the foe and asks nothing of the one
/// who fights it.
#[cfg(any())]
fn a_strangers_fight_teaches_gilgamesh_too() {
    let mut game = allied("Rome", "Sumeria", &[0, 2]);
    for (one, other) in [(0, 2), (2, 0)] {
        game.players[one].alliances.remove(&other);
    }
    let fighter = game.spawn_test_unit("warrior", 0, (10, 10));
    let foe = game.spawn_test_unit("warrior", 1, (11, 10));
    let pupil = game.spawn_test_unit("warrior", 2, (9, 10));
    let foe = game.units[&foe].clone();
    game.award_unit_combat_xp(fighter, &foe, false, true, false);
    let own = game.units[&fighter].xp;
    assert_eq!(game.units[&pupil].xp, own);
    // A shot at a city and one of a city's are shared, a storm is not.
    game.award_shot_at_district_xp(fighter, 1, (11, 10), 3.0);
    assert_eq!(game.units[&pupil].xp, own + 3);
    game.award_district_fire_xp(fighter, 1);
    assert_eq!(game.units[&pupil].xp, own + 5);
    game.award_initiated_combat_xp(fighter, 1, 3.0);
    assert_eq!(game.units[&pupil].xp, own + 5);
}

#[cfg(any())]
fn comrades_share_what_is_pillaged() {
    let paid = |ours: &str, wars: &[usize]| {
        let mut game = allied(ours, "Phoenicia", wars);
        let city = game.place_city(1, (12, 10), None);
        let mine = game.nbrs((12, 10))[0];
        let tile = game.map.tiles.get_mut(&mine).unwrap();
        tile.improvement = Some(crate::name!("mine"));
        tile.owner_city = Some(city);
        let raider = game.spawn_test_unit("warrior", 0, mine);
        let before = [0, 2].map(|pid| game.players[pid].gold);
        game.pillage_tile(0, raider, mine, false, true).unwrap();
        [0, 2].map(|pid| game.players[pid].gold - before[usize::from(pid == 2)])
    };
    let [own, theirs] = paid("Sumeria", &[0, 2]);
    assert!(own > 0.0);
    assert_eq!(own, theirs);
    assert_eq!(paid("Sumeria", &[0]), [own, 0.0]);
    assert_eq!(paid("Rome", &[0, 2]), [own, 0.0]);
}

/// `REQUIREMENT_ALLIANCE_AT_WAR_WITH_COMBAT_TARGET`: a civilization or a city-state
/// that both allies are at war with. The Free Cities are neither.
#[cfg(any())]
fn allies_have_no_strength_from_a_common_war_on_the_free_cities() {
    let strength = |ours: &str, kind: &str, wars: &[usize], free: bool| {
        let mut game = allied(ours, "Phoenicia", wars);
        for (one, other) in [(0, 2), (2, 0)] {
            game.players[one].alliances.get_mut(&other).unwrap().kind = kind.to_string();
        }
        game.players[1].is_free_city = free;
        let ours = game.spawn_test_unit("warrior", 0, (10, 10));
        let foe = game.spawn_test_unit("warrior", 1, (11, 10));
        let foe = game.units[&foe].clone();
        game.common_vs_bonus(0, 1) + game.matchup_bonus(ours, &foe, true)
    };
    let none = strength("Rome", "research", &[0, 2], false);
    for (ours, kind) in [("Rome", "military"), ("Sumeria", "research")] {
        assert_eq!(strength(ours, kind, &[0, 2], false) - none, 5.0, "{ours}");
        assert_eq!(
            strength(ours, kind, &[0], false) - none,
            0.0,
            "{ours} alone"
        );
        assert_eq!(
            strength(ours, kind, &[2], false) - none,
            0.0,
            "the ally alone"
        );
        let free = strength("Rome", "research", &[0, 2], true);
        assert_eq!(strength(ours, kind, &[0, 2], true) - free, 0.0, "{ours}");
    }
}
