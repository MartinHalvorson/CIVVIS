use super::*;
use crate::game::{Action, Game};

/// Seat 0 at war with seat 1, a seat-1 warrior in sight of a seat-0 warrior.
fn board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 5_152, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
    }
    g.record_contact(0, 1);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let positions: Vec<Pos> = g.map.tiles.keys().copied().collect();
    let centre = positions[positions.len() / 2];
    let enemy = g.spawn_test_unit("warrior", 1, centre);
    let near = g.nbrs(centre).into_iter().nth(2).unwrap();
    let ours = g.spawn_test_unit("warrior", 0, g.nbrs(near).into_iter().nth(2).unwrap());
    (g, enemy, ours)
}

/// Two planners may miss the outer key on the same change. The second
/// sees a warmed enemy store and no delta, but may only reuse the table
/// built for that store, never one it read before the first miss.
#[cfg(any())]
fn parallel_planners_reuse_only_the_table_for_their_board() {
    let (war, enemy, _) = board();
    let ai = BasicAi::new();
    let mut peace = war.clone();
    peace.at_war.clear();
    let expected = EnvelopeReach::from_tiles(war.attack_reach(enemy));
    assert!(ai.enemy_attack_envelopes(&peace, 0).is_empty());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let (planner, war, peace) = (ai.clone(), war.clone(), peace.clone());
            let expected = &expected;
            scope.spawn(move || {
                for _ in 0..128 {
                    let table = planner.enemy_attack_envelopes(&war, 0);
                    let (_, reach) = table
                        .iter()
                        .find(|(id, _)| *id == enemy)
                        .expect("the peace table must not leak into a wartime branch");
                    assert_eq!(reach.as_ref(), expected);
                    assert!(planner.enemy_attack_envelopes(&peace, 0).is_empty());
                }
            });
        }
    });
}

/// The outer table is handed back whole on a key hit, so its key moves with
/// every input the per-enemy delta and stamp track.
#[cfg(any())]
fn the_outer_key_moves_with_the_lock_the_link_the_patrol_the_seat_and_the_wars() {
    let (g, enemy, ours) = board();
    let key = |g: &Game| BasicAi::attack_envelope_fingerprint(g, None);
    let before = key(&g);
    type Edit = (&'static str, fn(&mut Game, u32, u32));
    let edits: [Edit; 7] = [
        ("started_turn_in_zoc", |g, e, _| {
            let u = g.units.get_mut(&e).unwrap();
            u.started_turn_in_zoc = !u.started_turn_in_zoc;
        }),
        ("acted", |g, e, _| {
            let u = g.units.get_mut(&e).unwrap();
            u.acted = !u.acted;
        }),
        ("moved", |g, e, _| {
            let u = g.units.get_mut(&e).unwrap();
            u.moved = !u.moved;
        }),
        ("linked_to", |g, e, o| {
            g.units.get_mut(&e).unwrap().linked_to = Some(o)
        }),
        ("air_patrol_pos", |g, e, _| {
            let u = g.units.get_mut(&e).unwrap();
            u.air_patrol = true;
            u.air_patrol_pos = Some((0, 0));
        }),
        ("current", |g, _, _| g.current = 1 - g.current),
        ("at_war", |g, _, _| {
            g.at_war.clear();
        }),
    ];
    for (field, edit) in edits {
        let mut board = g.clone();
        edit(&mut board, enemy, ours);
        assert_ne!(key(&board), before, "{field} must move the outer key");
    }
}

/// The per-enemy board lives one seat-turn: an enemy's reach reads its
/// owner's own state, which changes on its owner's turn and nowhere else.
#[cfg(any())]
fn a_new_seat_turn_starts_the_store_over() {
    let (mut g, _, _) = board();
    let ai = BasicAi::new();
    assert!(
        ai.envelope_board_change(&g, Some(0)).touched.is_none(),
        "first ask"
    );
    assert_eq!(
        ai.envelope_board_change(&g, Some(0)).touched,
        Some(Vec::new())
    );
    g.current = 1 - g.current;
    assert!(
        ai.envelope_board_change(&g, Some(0)).touched.is_none(),
        "another seat's turn"
    );
}

/// An entry an ask did not read is dropped by any change that could have
/// reached it, so it cannot come back stale when its enemy is asked about
/// again.
#[cfg(any())]
fn an_unread_entry_does_not_survive_a_change_that_reaches_it() {
    let (mut g, enemy, _) = board();
    let ai = BasicAi::new();
    let first = ai.enemy_attack_envelopes(&g, 0);
    assert!(first.iter().any(|(id, _)| *id == enemy));
    assert!(ai.enemy_envelope_cache.lock().unwrap().contains_key(&enemy));

    // Peace leaves the enemy out of the table (it is not read) and is a
    // whole-board change, so its entry must go.
    let at_war = g.at_war.clone();
    g.at_war.clear();
    let _ = ai.enemy_attack_envelopes(&g, 0);
    assert!(
        !ai.enemy_envelope_cache.lock().unwrap().contains_key(&enemy),
        "an entry nobody read through a whole-board change is dropped"
    );

    // Back at war, the enemy's reach is derived afresh and is what the board says.
    g.at_war = at_war;
    let again = ai.enemy_attack_envelopes(&g, 0);
    let reach = again
        .iter()
        .find(|(id, _)| *id == enemy)
        .map(|(_, reach)| std::sync::Arc::clone(reach))
        .expect("the enemy is back in the table");
    assert_eq!(*reach, EnvelopeReach::from_tiles(g.attack_reach(enemy)));
}

#[cfg(any())]
fn a_new_answer_survives_the_change_that_invalidated_the_old_one() {
    let (mut g, enemy, _) = board();
    let ai = BasicAi::new();
    let cached = || std::sync::Arc::clone(&ai.enemy_envelope_cache.lock().unwrap()[&enemy].reach);
    ai.enemy_attack_envelopes(&g, 0);
    let before = cached();
    g.units.get_mut(&enemy).unwrap().moved = true;
    ai.enemy_attack_envelopes(&g, 0);
    let after = cached();
    assert!(!std::sync::Arc::ptr_eq(&before, &after));
    assert_eq!(*after, EnvelopeReach::from_tiles(g.attack_reach(enemy)));
    // Force the per-enemy cache to answer again with an empty delta.
    ai.enemy_attack_envelopes(&g, 1);
    ai.enemy_attack_envelopes(&g, 0);
    assert!(std::sync::Arc::ptr_eq(&after, &cached()));
}

#[cfg(any())]
fn a_local_change_invalidates_an_unread_entry_before_it_returns() {
    let (mut g, enemy, _) = board();
    let ai = BasicAi::new();
    let centre = g.units[&enemy].pos;
    for change_tile in [false, true] {
        ai.enemy_attack_envelopes(&g, 0);
        assert!(ai.enemy_envelope_cache.lock().unwrap().contains_key(&enemy));
        if change_tile {
            g.map.tiles.get_mut(&centre).unwrap().hills = true;
        } else {
            g.units.get_mut(&enemy).unwrap().formation = 1;
        }
        // This unit belongs to the observer, so it won't be visited.
        ai.enemy_attack_envelopes(&g, 1);
        assert!(!ai.enemy_envelope_cache.lock().unwrap().contains_key(&enemy));
        ai.enemy_attack_envelopes(&g, 0);
        let store = ai.enemy_envelope_cache.lock().unwrap();
        assert_eq!(
            *store[&enemy].reach,
            EnvelopeReach::from_tiles(g.attack_reach(enemy))
        );
    }
    g.remove_unit(enemy);
    ai.enemy_attack_envelopes(&g, 1);
    assert!(!ai.enemy_envelope_cache.lock().unwrap().contains_key(&enemy));
}

/// ★★★ What an envelope keeps itself by must hold every unit that can change
/// it. On a board several turns into a native game, take each hostile unit and
/// every other unit within six tiles that stands outside its sensitive tiles:
/// with that unit gone the hostile's reach must be what it was. One ring past
/// the flood was not enough. A unit two tiles beyond it stopped the hostile with
/// its zone of control on the tile between, and when it walked away the kept
/// envelope stayed short (`CIVVIS_ENVELOPE_AUDIT`, barbarian Scouts and
/// Warriors on 6 Deity games from turn 2).
#[cfg(any())]
fn no_unit_outside_the_sensitive_tiles_changes_a_reach() {
    use crate::ai::run_game;
    use crate::game::GameOptions;
    let mut checked = 0;
    for seed in [
        3_770_101, 3_770_102, 3_770_103, 3_770_104, 3_770_105, 3_770_106,
    ] {
        let mut g = Game::new_with(GameOptions {
            speed: "online".to_string(),
            ..GameOptions::new(4, 44, 28, seed, 40, 3)
        });
        let mut ais: Vec<crate::ai::advanced::AdvancedAi> = (0..g.players.len())
            .map(|_| crate::ai::advanced::AdvancedAi::new())
            .collect();
        run_game(&mut g, &mut ais);
        let hostiles: Vec<u32> = g.units.keys().copied().collect();
        for uid in hostiles {
            let reach = g.attack_reach(uid);
            if reach.is_empty() {
                continue;
            }
            let unit = g.units[&uid].clone();
            let flood = g.cached_attack_reach_from_flood((g.turn, 0), uid);
            let sensitive = BasicAi::envelope_sensitive_tiles(&g, &unit, flood.flood());
            let others: Vec<u32> = g
                .units
                .values()
                .filter(|other| {
                    other.id != uid
                        && g.wdist(other.pos, unit.pos) <= 6
                        && !sensitive.contains(&other.pos)
                })
                .map(|other| other.id)
                .collect();
            for other in others {
                let mut without = g.clone();
                without.remove_unit(other);
                checked += 1;
                assert_eq!(
                    without.attack_reach(uid),
                    reach,
                    "seed {seed}: unit {other} outside the sensitive tiles of {uid} changed its reach"
                );
            }
        }
    }
    assert!(checked > 0, "the boards must hold units to remove");
}

/// ★ An enemy's reach reads what its owner knows: with Cartography a Galley
/// enters the Ocean beside it. A kept envelope must not be handed to a board
/// on which its owner knows something else. A fog-honest decision view shows
/// a rival without the technology the board it came from gives it, over the
/// same tiles and units, so nothing the envelope keeps itself by moves
/// (`CIVVIS_DANGER_FIELD_AUDIT`: a city-state Spearman kept four tiles past
/// the coast on a view that gave its owner no technology, 8-player Deity
/// small continents, turn 126).
#[cfg(any())]
fn an_envelope_is_kept_only_while_its_owner_knows_the_same() {
    let (mut g, enemy, ours) = board();
    let centre = g.units[&enemy].pos;
    let far = g
        .map
        .tiles
        .keys()
        .copied()
        .find(|pos| g.wdist(*pos, centre) >= 8)
        .unwrap();
    g.relocate(ours, far);
    let positions: Vec<Pos> = g.map.tiles.keys().copied().collect();
    for pos in positions {
        let d = g.wdist(pos, centre);
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        if d <= 1 {
            tile.terrain = crate::name!("coast");
        } else if d <= 4 {
            tile.terrain = crate::name!("ocean");
        }
    }
    g.remove_unit(enemy);
    let galley = g.spawn_test_unit("galley", 1, centre);
    let reach_on = |ai: &BasicAi, g: &Game| {
        ai.enemy_attack_envelopes(g, 0)
            .iter()
            .find(|(id, _)| *id == galley)
            .map(|(_, reach)| std::sync::Arc::clone(reach))
            .expect("the galley is in the table")
    };
    let mut sailing = g.clone();
    sailing.players[1].techs.insert(crate::name!("cartography"));
    let coastal = EnvelopeReach::from_tiles(g.attack_reach(galley));
    let oceanic = EnvelopeReach::from_tiles(sailing.attack_reach(galley));
    assert_ne!(
        coastal, oceanic,
        "fixture: Cartography takes the Galley out"
    );

    let ai = BasicAi::new();
    assert_eq!(*reach_on(&ai, &sailing), oceanic);
    assert_eq!(
        *reach_on(&ai, &g),
        coastal,
        "a board whose rival lacks Cartography gets its own reach"
    );
    assert_eq!(*reach_on(&ai, &sailing), oceanic);
}

/// A globe is what civvis.ai plays on, and asked for one tile it is given
/// only the enemies near enough to matter. They are the ones the whole table
/// names for that tile, with the same reach, wherever on the globe it is:
/// beside a corner of five neighbours, along a road, or out of sight.
#[cfg(any())]
fn a_globes_tile_is_given_every_enemy_the_whole_table_names() {
    let (mut g, _, _) = board();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map = crate::world::WorldMap::globe(6);
    let all: Vec<Pos> = g.map.tiles.keys().copied().collect();
    let corners: Vec<Pos> = all
        .iter()
        .copied()
        .filter(|pos| g.nbrs(*pos).into_iter().count() == 5)
        .collect();
    for (at, tile) in g.map.tiles.values_mut().enumerate() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.road = u8::from(at % 3 != 0);
    }
    for (kind, pos) in [
        ("warrior", corners[0]),
        ("horseman", corners[7]),
        ("archer", all[all.len() / 2]),
        ("catapult", all[all.len() / 3]),
        ("bomber", all[all.len() / 5]),
    ] {
        g.spawn_test_unit(kind, 1, pos);
    }
    let whole = BasicAi::new().enemy_attack_envelopes(&g, 0);
    assert!(whole.len() >= 4, "the enemies can strike: {}", whole.len());
    let mut struck = 0;
    for &tile in &all {
        let expected: Vec<_> = whole
            .iter()
            .filter(|(_, reach)| reach.contains(&tile))
            .cloned()
            .collect();
        let ai = BasicAi::new();
        assert_eq!(*ai.enemy_attack_envelopes_for_tile(&g, 0, tile), expected);
        for radius in [0, 2] {
            let mut near = Vec::new();
            BasicAi::hostile_disk_candidates(&g, 0, tile, radius, &mut near)
                .expect("a globe is measured");
            for (uid, reach) in whole.iter() {
                if reach.iter().any(|pos| g.wdist(*pos, tile) <= radius) {
                    assert!(near.iter().any(|candidate| candidate.uid == *uid));
                }
            }
            assert!(near.windows(2).all(|pair| pair[0].uid < pair[1].uid));
        }
        struck += usize::from(!expected.is_empty());
    }
    assert!(
        struck > 0 && struck < all.len(),
        "{struck} of {}",
        all.len()
    );
}

/// A trip through the mountains is one step however long it is, so the bound
/// on a reach has to cover it, and a kept reach has to hear of a tunnel dug at
/// the far end of the range and of a unit that comes to stand there.
#[cfg(any())]
fn a_reach_through_a_tunnel_is_bounded_and_kept_exactly() {
    let (mut g, warrior, ours) = board();
    g.remove_unit(warrior);
    for (pos, tile) in &mut g.map.tiles {
        if pos.1 == 6 || pos.1 == 7 {
            tile.terrain = crate::name!("mountain");
        }
    }
    let (north, south) = ((4, 6), (12, 7));
    let below = |g: &Game| g.nbrs(south).into_iter().find(|pos| pos.1 == 8).unwrap();
    let above = g.nbrs(north).into_iter().find(|pos| pos.1 == 5).unwrap();
    let out = below(&g);
    let horse = g.spawn_test_unit("horseman", 1, above);
    g.relocate(ours, (12, 14));
    let ai = BasicAi::new();
    let check = |g: &Game, through: bool, what: &str| {
        let fresh = EnvelopeReach::from_tiles(g.attack_reach(horse));
        let table = ai.enemy_attack_envelopes(g, 0);
        let (_, kept) = table.iter().find(|(id, _)| *id == horse).unwrap();
        assert_eq!(**kept, fresh, "{what}");
        let reach = g.attack_reach(horse);
        assert_eq!(reach.contains(&out), through, "{what}");
        let (origin, bound) = BasicAi::single_unit_reach_bound(g, &g.units[&horse]).unwrap();
        for tile in reach {
            assert!(g.wdist(origin, tile) <= bound, "{what}: {tile:?}");
        }
    };
    check(&g, false, "a wall");
    for (hole, through) in [(north, false), (south, true)] {
        let tile = g.map.tiles.get_mut(&hole).unwrap();
        tile.improvement = Some(crate::name!("mountain_tunnel"));
        check(&g, through, "a tunnel");
    }
    g.map.tiles.get_mut(&above).unwrap().road = 5;
    check(&g, true, "a road in");
    for tile in g.nbrs(south).into_iter().filter(|pos| pos.1 == 8) {
        g.spawn_test_unit("warrior", 0, tile);
    }
    // A reach reads through whoever stands in the way.
    check(&g, true, "the way out held");
}
