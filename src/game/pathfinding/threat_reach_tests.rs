//! [`KeptThreatReach`]: a threat flood kept past a unit's write must be the
//! flood a fresh one draws, and is kept exactly while no unit it read moved.

use super::*;

/// Enumerate every one- and two-step walk in coordinates. The saved
/// dependency list is in map order, independent of the order of discovery.
fn check_region(game: &Game, start: Pos, reached: &[Pos]) {
    let mut expected = std::collections::BTreeSet::new();
    for center in std::iter::once(start).chain(reached.iter().copied()) {
        expected.insert(center);
        for adjacent in game.nbrs(center) {
            expected.insert(adjacent);
            expected.extend(game.nbrs(adjacent));
        }
    }
    let ordered: Vec<_> = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| expected.contains(pos))
        .collect();
    let actual = game.flood_region(start, reached.iter().copied());
    assert_eq!(actual.as_ref(), ordered.as_slice(), "{start:?} {reached:?}");
}

#[test]
fn dependency_region_covers_both_rings_across_seams_and_walls() {
    use crate::world::WorldMap;

    let mut game = Game::new_full(2, 20, 14, 91361, 250, 0, false);
    for map in [
        WorldMap::new(15, 13),
        WorldMap::arena(15, 13),
        WorldMap::mobius(15, 13),
        WorldMap::globe(4),
        WorldMap::solid(crate::sphere::Solid::Tetrahedron, 6),
    ] {
        game.map = map;
        let tiles: Vec<_> = game.map.tiles.keys().copied().collect();
        for &center in tiles.iter().step_by(17) {
            let near: Vec<_> = game.nbrs(center).into_iter().collect();
            for mask in 0..(1 << near.len()) {
                let reached: Vec<_> = near
                    .iter()
                    .enumerate()
                    .filter_map(|(i, pos)| (mask & (1 << i) != 0).then_some(*pos))
                    .collect();
                check_region(&game, center, &reached);
            }
            let mut scattered: Vec<_> = tiles.iter().copied().step_by(19).collect();
            scattered.extend([center, center]);
            check_region(&game, center, &scattered);
        }
    }
}

#[test]
fn dependency_region_handles_a_changed_topology_and_an_off_grid_start() {
    let mut game = Game::new_full(2, 20, 14, 91362, 250, 0, false);
    game.map = crate::world::WorldMap::new(15, 13);
    game.map.topology = crate::world::Topology::Rectangle;
    check_region(&game, (0, 0), &[(0, 1), (1, 1)]);
    let outside = (-1, 0);
    assert!(game.map.tiles.index_of(outside).is_none());
    assert!(game.nbrs(outside).into_iter().any(|pos| pos == (0, 0)));
    check_region(&game, outside, &[]);
    check_region(&game, outside, &[(11, 6), (15, 0)]);
}

/// An all-plains map, an interior tile of it, and a tile at least seven
/// steps away (a warrior's flood and its two-tile margin end at four).
fn plains_game(seed: u64) -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 24, 16, seed, 40, 0, false);
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.hills = false;
        tile.road = 0;
        tile.owner_city = None;
    }
    let center = *game
        .map
        .tiles
        .keys()
        .find(|position| game.wdisk(**position, 4).len() == 61)
        .expect("the map has an interior tile");
    let far = *game
        .map
        .tiles
        .keys()
        .find(|position| {
            game.wdist(**position, center) >= 8
                && game
                    .nbrs(**position)
                    .into_iter()
                    .any(|n| game.wdist(n, center) >= 7)
        })
        .expect("the map has a far tile");
    (game, center, far)
}

fn kept_epoch(game: &Game, uid: u32) -> Option<u64> {
    game.query_memo
        .threat_reaches
        .borrow()
        .reaches
        .get(&uid)
        .map(|entry| entry.units_epoch)
}

#[test]
fn a_kept_threat_reach_outlives_a_step_far_away_and_not_one_beside_it() {
    let (mut game, center, far) = plains_game(64_810);
    let mover = game.spawn_unit("warrior", 1, center);
    let walker = game.spawn_unit("warrior", 0, far);
    game.at_war.insert((0, 1));
    // Already met, so the walker's sight sweeps write nothing but sight.
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let first = game.threat_reach(mover);
    assert_eq!(first, game.threat_reach_flood(mover, center));

    let step = game
        .nbrs(far)
        .into_iter()
        .find(|n| game.wdist(*n, center) >= 7)
        .expect("a step that stays far");
    game.relocate(walker, step);
    let epoch = game.units.vision_epoch();
    assert_eq!(game.threat_reach(mover), first);
    assert_eq!(
        kept_epoch(&game, mover),
        Some(epoch),
        "a step seven tiles off reads as no step to the flood, so it is kept"
    );

    let beside = game
        .nbrs(center)
        .into_iter()
        .flat_map(|n| game.nbrs(n))
        .find(|n| game.wdist(*n, center) == 2)
        .expect("a tile two steps out");
    game.relocate(walker, beside);
    let after = game.threat_reach(mover);
    assert_eq!(after, game.threat_reach_flood(mover, center));
    assert_ne!(
        after, first,
        "an enemy two tiles off throws its zone of control across the flood"
    );
    let kept = game.query_memo.threat_reaches.borrow();
    assert!(
        kept.reaches[&mover]
            .occupants
            .iter()
            .any(|unit| unit.id == walker),
        "the flood taken again keeps the enemy it now reads"
    );
}

/// Two holes in a wall of mountains, five tiles apart. A flood that starts
/// beside one reads who stands at the other, and nobody in between.
#[test]
fn a_kept_flood_beside_a_tunnel_reads_who_stands_at_its_far_end() {
    let (mut game, _, _) = plains_game(64_816);
    for (pos, tile) in &mut game.map.tiles {
        if pos.1 == 6 || pos.1 == 7 {
            tile.terrain = crate::name!("mountain");
        }
        if [(6, 6), (11, 7)].contains(&pos) {
            tile.improvement = Some(crate::name!("mountain_tunnel"));
        }
    }
    let beside = |game: &Game, hole: Pos, row: i32| {
        let near = game.nbrs(hole).into_iter();
        near.filter(|pos| pos.1 == row).min().expect("a tile there")
    };
    let (here, there) = (beside(&game, (6, 6), 5), beside(&game, (11, 7), 8));
    // One way out alone, so no other shows the flood what stands on it.
    for pos in game.nbrs((11, 7)) {
        if pos.1 == 8 && pos != there {
            game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
        }
    }
    let far = (20, 12);
    let mover = game.spawn_unit("horseman", 1, here);
    let walker = game.spawn_unit("warrior", 0, far);
    game.at_war.insert((0, 1));
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.units.get_mut(&mover).unwrap().moves_left = 4.0;
    let fresh = |game: &Game| {
        let best = game.flow(mover, here, 4.0);
        let stops = game.stops_in(mover, here, best.into_iter().map(|(pos, _)| pos));
        (game.threat_reach_flood(mover, here), stops)
    };
    let asked = |game: &Game| (game.threat_reach(mover), game.reachable(mover));
    let next = beside(&game, there, 9);
    // Ground seen for the first time drops every kept flood, so the walker
    // sees all of it first.
    for at in [there, next, (20, 11), far] {
        game.relocate(walker, at);
    }
    let roster = game.players.epoch_beyond_sight();
    let first = asked(&game);
    assert_eq!(first, fresh(&game));
    assert!(first.0.contains(&there) && first.1.contains(&there));

    // Far from both ends: the same answer, and it was kept.
    game.relocate(walker, (20, 11));
    let epoch = game.units.vision_epoch();
    assert_eq!(asked(&game), first);
    assert_eq!(kept_epoch(&game, mover), Some(epoch));
    let held = game.query_memo.threat_reaches.borrow().stops[&mover].units_epoch;
    assert_eq!(held, epoch);

    // On the way out, where the flood is refused, then beside it, where its
    // zone of control ends the trip, then gone again.
    for (at, stands_open) in [(there, false), (next, true), (far, true)] {
        game.relocate(walker, at);
        let now = asked(&game);
        assert_eq!(now, fresh(&game), "somebody at {at:?}");
        assert_eq!(now.1.contains(&there), stands_open, "somebody at {at:?}");
        assert_eq!(now == first, at == far, "somebody at {at:?}");
    }
    assert_eq!(game.players.epoch_beyond_sight(), roster);
}

#[test]
fn a_write_to_the_mover_itself_drops_its_kept_reach() {
    let (mut game, center, _) = plains_game(64_811);
    let mover = game.spawn_unit("warrior", 1, center);
    let first = game.threat_reach(mover);
    game.units.get_mut(&mover).unwrap().zoc_stopped = true;
    let after = game.threat_reach(mover);
    assert!(
        after.is_empty(),
        "a unit stopped by a zone of control floods nowhere"
    );
    assert_ne!(after, first);
    assert_eq!(after, game.threat_reach_flood(mover, center));
}

#[test]
fn a_sight_sweep_moves_the_seat_counter_but_not_the_one_beyond_sight() {
    let (mut game, center, _) = plains_game(64_812);
    let mover = game.spawn_unit("warrior", 1, center);
    let first = game.threat_reach(mover);
    let (epoch, beyond) = (game.players.epoch(), game.players.epoch_beyond_sight());

    game.players.sight_mut(0).explored.insert(center);
    assert_ne!(
        game.players.epoch(),
        epoch,
        "every seat write moves the roster counter"
    );
    assert_eq!(
        game.players.epoch_beyond_sight(),
        beyond,
        "a write to sight memory alone leaves the narrower counter"
    );
    let units_epoch = game.units.vision_epoch();
    assert_eq!(game.threat_reach(mover), first);
    assert_eq!(kept_epoch(&game, mover), Some(units_epoch));

    game.players.get_mut(0).unwrap().gold += 1.0;
    assert_ne!(game.players.epoch_beyond_sight(), beyond);
    assert_eq!(game.threat_reach(mover), first);
}

#[test]
fn a_kept_reachable_answer_outlives_a_far_step_and_not_a_move_of_its_own() {
    let (mut game, center, far) = plains_game(64_813);
    let mover = game.spawn_unit("warrior", 1, center);
    let walker = game.spawn_unit("warrior", 0, far);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    game.units.get_mut(&mover).unwrap().moves_left = 2.0;
    let first = game.reachable(mover);
    assert!(!first.is_empty());

    let step = game
        .nbrs(far)
        .into_iter()
        .find(|n| game.wdist(*n, center) >= 7)
        .expect("a step that stays far");
    game.relocate(walker, step);
    let epoch = game.units.vision_epoch();
    assert_eq!(game.reachable(mover), first);
    let kept_at = game.query_memo.threat_reaches.borrow().stops[&mover].units_epoch;
    assert_eq!(kept_at, epoch, "a far step leaves the answer kept");

    let beside = game.nbrs(center).into_iter().next().expect("a neighbour");
    game.spawn_unit("warrior", 1, beside);
    let after = game.reachable(mover);
    assert!(
        !after.contains(&beside),
        "one of its own on the stacking layer is no place to stop"
    );
    assert_ne!(after, first);

    game.units.get_mut(&mover).unwrap().moves_left = 0.0;
    let spent = game.reachable(mover);
    let best = game.flow(mover, center, 0.0);
    let fresh = game.stops_in(mover, center, best.into_iter().map(|(pos, _)| pos));
    assert_eq!(spent, fresh, "a unit with no moves left asks afresh");
}

/// A live deal between the two seats, offering `offer` for nothing.
fn deal(game: &Game, id: u32, offer: DealItems) -> ActiveTradeDeal {
    ActiveTradeDeal {
        id,
        from: 0,
        to: 1,
        offer,
        request: DealItems::default(),
        started: game.turn,
        ends: game.turn + 30,
    }
}

/// ★ The flood reads trade deals only through `has_open_borders`. A deal
/// that grants no open borders (Gold, luxuries, Great Works) leaves every
/// kept flood standing; one that opens borders drops them all. Either way
/// the answer is the one a fresh flood draws.
#[test]
fn only_a_deal_that_opens_borders_drops_the_kept_floods() {
    let (mut game, center, _) = plains_game(64_815);
    let mover = game.spawn_unit("warrior", 1, center);
    game.threat_reach(mover);
    game.reachable(mover);

    let mut luxuries = DealItems {
        gold_per_turn: 3.0,
        ..DealItems::default()
    };
    luxuries.resources.insert("silk".to_string(), 1);
    luxuries.great_works.insert("great_work_1".to_string(), 1);
    let trade = deal(&game, 90, luxuries);
    game.active_trade_deals.push(trade);
    assert_eq!(
        game.threat_reach(mover),
        game.threat_reach_flood(mover, center)
    );
    assert!(
        game.query_memo
            .threat_reaches
            .borrow()
            .stops
            .contains_key(&mover),
        "a deal that opens no border is no input to the flood"
    );

    let opened = deal(
        &game,
        91,
        DealItems {
            open_borders: true,
            ..DealItems::default()
        },
    );
    game.active_trade_deals.push(opened);
    assert_eq!(
        game.threat_reach(mover),
        game.threat_reach_flood(mover, center)
    );
    assert!(
        game.query_memo.threat_reaches.borrow().stops.is_empty(),
        "open borders granted leave no kept answer standing"
    );

    game.reachable(mover);
    game.active_trade_deals[1].ends += 1;
    game.threat_reach(mover);
    assert!(
        game.query_memo.threat_reaches.borrow().stops.is_empty(),
        "nor does a grant whose end moved"
    );
}

#[test]
fn a_host_fact_the_flood_reads_drops_every_kept_flood() {
    let (mut game, center, _) = plains_game(64_814);
    let mover = game.spawn_unit("warrior", 1, center);
    game.threat_reach(mover);
    game.reachable(mover);
    let beside = game.nbrs(center).into_iter().next().expect("a neighbour");
    game.closed_borders.insert(beside);
    game.threat_reach(mover);
    let kept = game.query_memo.threat_reaches.borrow();
    assert!(
        kept.stops.is_empty(),
        "a closed border the host reports leaves no kept answer standing"
    );
}

/// `pass_through_destination` before it shared one flood: `reachable`'s,
/// then a second flood of its own for the walks back.
fn pass_through_by_two_floods(game: &Game, uid: u32, target: Pos, stop_range: i32) -> Option<Pos> {
    let cur = game.units.get(&uid)?.pos;
    let here = game.wdist(cur, target);
    if here <= stop_range {
        return None;
    }
    if !game
        .nbrs(cur)
        .into_iter()
        .any(|n| game.can_pass_neighbor(uid, cur, n) && !game.can_stop(uid, n))
    {
        return None;
    }
    let mut candidates: Vec<(i32, Pos)> = game
        .reachable(uid)
        .into_iter()
        .map(|pos| (game.wdist(pos, target), pos))
        .filter(|(distance, _)| *distance < here && *distance >= stop_range)
        .collect();
    candidates.sort_unstable();
    let mut flood = None;
    candidates
        .into_iter()
        .find(|(_, pos)| {
            game.path_to_in(uid, *pos, &mut flood)
                .is_some_and(|path| path.iter().any(|step| !game.can_stop(uid, *step)))
        })
        .map(|(_, pos)| pos)
}

/// A generated map with a knot of ours around a dry tile (one of the ring is
/// a rival's, at peace), every unit's turn begun. Built the same from the
/// same seed, so two copies answer side by side with nothing kept in either.
fn knot_game(seed: u64) -> Option<(Game, Vec<u32>)> {
    let mut game = Game::new_full(2, 24, 16, seed, 40, 0, false);
    let dry = |game: &Game, pos: &Pos| {
        game.map
            .get(*pos)
            .is_some_and(|tile| game.rules.is_passable(tile) && !game.rules.is_water(tile))
    };
    let home = *game.map.tiles.keys().find(|pos| {
        game.wdisk(**pos, 3).len() == 37
            && game.unit_ids_at(**pos).is_empty()
            && game
                .wdisk(**pos, 1)
                .iter()
                .all(|tile| dry(&game, tile) && game.unit_ids_at(*tile).is_empty())
    })?;
    let mut units = vec![game.spawn_unit("horseman", 0, home)];
    for (index, pos) in game.nbrs(home).into_iter().enumerate() {
        let (kind, owner) = match index {
            0 => ("warrior", 1),
            index if index % 2 == 0 => ("builder", 0),
            _ => ("warrior", 0),
        };
        units.push(game.spawn_unit(kind, owner, pos));
    }
    game.begin_turn(0);
    Some((game, units))
}

/// ★ The pass-through's walks back read the parents of the flood
/// `reachable` ran rather than flooding again. Seeded with them,
/// `path_to_in` finds every path it finds on a flood of its own, the stops
/// are `reachable`'s, and the destination is the one two floods gave.
#[test]
fn the_reachable_flood_hands_its_parents_to_every_walk_back() {
    let mut walks = 0;
    let mut crossings = 0;
    for seed in [64_901_u64, 64_902, 64_903, 64_904] {
        let Some((seeded, units)) = knot_game(seed) else {
            continue;
        };
        let (fresh, _) = knot_game(seed).expect("the same seed builds the same game");
        let tiles: Vec<Pos> = seeded.map.tiles.keys().copied().collect();
        for uid in units
            .iter()
            .copied()
            .filter(|uid| seeded.units[uid].owner == 0)
        {
            let (stops, parents) = seeded.reachable_with_parents(uid);
            let parents = parents.expect("nothing was kept for this unit: it flooded");
            assert_eq!(
                stops,
                fresh.reachable(uid),
                "seed {seed} unit {uid}: the stops"
            );
            for to in &tiles {
                assert_eq!(
                    seeded.path_to_in(uid, *to, &mut Some(parents.clone())),
                    fresh.path_to_in(uid, *to, &mut None),
                    "seed {seed} unit {uid}: the walk back from {to:?}"
                );
                walks += 1;
            }
            assert_eq!(
                seeded.reachable_with_parents(uid),
                (stops, Some(parents)),
                "a second ask is answered from what was kept, parents and all, \
                 and floods nothing"
            );
            for target in &tiles {
                for stop_range in [0, 1] {
                    let answer = seeded.pass_through_destination(uid, *target, stop_range);
                    assert_eq!(
                        answer,
                        pass_through_by_two_floods(&fresh, uid, *target, stop_range),
                        "seed {seed} unit {uid}: the way through toward {target:?}"
                    );
                    crossings += usize::from(answer.is_some());
                }
            }
        }
    }
    assert!(walks > 0, "a map had a dry knot to stand the units on");
    assert!(
        crossings > 0,
        "some target is only reached through our own units"
    );
}

/// ★ A unit asked again on a board nothing has moved on walks back on the
/// parents kept with its stops. When `reachable` kept the stops without them,
/// the first pass-through ask floods for them and keeps them; they are the
/// parents a fresh flood records, every later ask answers as two fresh floods
/// do, and a write to the unit lets them go with the stops.
#[test]
fn a_second_ask_walks_back_on_the_parents_the_first_kept() {
    let mut asks = 0;
    let mut crossings = 0;
    let mut kept = 0;
    for seed in [64_901_u64, 64_902, 64_903, 64_904] {
        let Some((mut seeded, units)) = knot_game(seed) else {
            continue;
        };
        let (fresh, _) = knot_game(seed).expect("the same seed builds the same game");
        let tiles: Vec<Pos> = seeded.map.tiles.keys().copied().collect();
        let ours: Vec<u32> = units
            .iter()
            .copied()
            .filter(|uid| seeded.units[uid].owner == 0)
            .collect();
        for &uid in &ours {
            let (start, moves) = (seeded.units[&uid].pos, seeded.units[&uid].moves_left);
            seeded.reachable(uid);
            assert_eq!(
                seeded.reachable_with_parents(uid).1,
                None,
                "seed {seed} unit {uid}: `reachable` keeps its stops alone"
            );
            let mut kept_any = false;
            for target in &tiles {
                for stop_range in [0, 1] {
                    let answer = seeded.pass_through_destination(uid, *target, stop_range);
                    assert_eq!(
                        answer,
                        pass_through_by_two_floods(&fresh, uid, *target, stop_range),
                        "seed {seed} unit {uid}: the way through toward {target:?}"
                    );
                    asks += 1;
                    crossings += usize::from(answer.is_some());
                    if let (_, Some(parents)) = seeded.reachable_with_parents(uid) {
                        let (flooded, _) = fresh.flood_with_parents(uid, start, moves);
                        assert!(
                            *parents == flooded,
                            "seed {seed} unit {uid}: the kept parents are a fresh flood's"
                        );
                        kept_any = true;
                    }
                }
            }
            if !kept_any {
                continue;
            }
            kept += 1;
            // A write to the unit: what was kept for it is let go, parents too.
            seeded.units.get_mut(&uid).expect("ours").moves_left = 0.0;
            let mut written = fresh.clone();
            written.units.get_mut(&uid).expect("ours").moves_left = 0.0;
            let (stops, parents) = seeded.reachable_with_parents(uid);
            assert_eq!(
                stops,
                written.reachable(uid),
                "seed {seed} unit {uid}: the stops of a unit written to"
            );
            assert_eq!(
                parents.map(|parents| (*parents).clone()),
                Some(written.flood_with_parents(uid, start, 0.0).0),
                "seed {seed} unit {uid}: a unit written to floods again"
            );
            seeded.units.get_mut(&uid).expect("ours").moves_left = moves;
        }
    }
    assert!(asks > 0, "a map had a dry knot to stand the units on");
    assert!(
        crossings > 0,
        "some target is only reached through our own units"
    );
    assert!(kept > 0, "some unit walked back and kept its parents");
}

/// A unit with all its movement may take one step, whatever it costs. A Great General two
/// tiles off gives it one Movement more than it has left, so it may no longer: also when he
/// comes up behind a mountain, where the flood tries nothing. In 2 of 260 whole games a
/// kept answer still offered the step (2026-12-27).
#[test]
fn a_kept_reachable_answer_ends_when_a_general_comes_up_behind_a_mountain() {
    let (mut game, center, far) = plains_game(91_370);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    let around = game.nbrs(center);
    let way_out = around[0];
    for &pos in &around {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        if pos == way_out {
            tile.hills = true;
            tile.feature = Some(crate::name!("forest"));
        } else {
            tile.terrain = crate::name!("mountain");
        }
    }
    let behind = *(game.wdisk(center, 2).iter())
        .find(|&&pos| game.wdist(pos, center) == 2 && game.wdist(pos, way_out) == 3)
        .expect("a tile behind a mountain");
    let swordsman = game.spawn_test_unit("swordsman", 0, center);
    let general = game.spawn_test_unit("great_general", 0, far);
    Arc::make_mut(&mut game.great_commanders).push(GreatCommander {
        owner: 0,
        pos: far,
        leads: Leads::Land(1),
        unit: Some(general),
        person: None,
    });
    let moves = game.unit_max_moves(swordsman);
    game.units.get_mut(&swordsman).unwrap().moves_left = moves;
    game.board_written();

    assert_eq!(game.reachable(swordsman), [way_out], "the one step it has");
    let threat = game.threat_reach(swordsman);
    for (at, reachable) in [(behind, vec![]), (far, vec![way_out])] {
        game.relocate(general, at);
        assert_eq!(
            game.reachable(swordsman),
            reachable,
            "the General at {at:?}"
        );
        // A copy has nothing kept.
        let fresh = game.clone();
        assert_eq!(game.threat_reach(swordsman), fresh.threat_reach(swordsman));
    }
    assert_eq!(game.threat_reach(swordsman), threat);
}
