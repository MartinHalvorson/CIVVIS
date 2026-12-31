use super::*;
use serde_json::json;

fn controlled_game(seed: u64) -> (Game, Pos) {
    let mut game = Game::new_full(2, 20, 14, seed, 40, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for player in game.players.iter_mut() {
        player.explored.clear();
        player.remembered_tiles.forget_all();
        player.remembered_cities.clear();
    }
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = None;
        tile.hills = false;
        tile.road = 0;
    }
    let center = *game
        .map
        .tiles
        .keys()
        .find(|position| game.wdisk(**position, 4).len() == 61)
        .expect("controlled map has an interior tile");
    game.current = 0;
    (game, center)
}

fn along(game: &Game, origin: Pos, distance: i32) -> Pos {
    hex::canon((origin.0 + distance, origin.1), game.map.width)
}

/// A visibility ray on a cylindrical world already picks the same shortest
/// path as `Game::wdist`; reuse that winning comparison instead of measuring
/// all three wrapped images a second time. This exhausts one small world so a
/// seam tie cannot quietly make the fast adjacent-ray path differ.
#[test]
fn unwrapped_cylinder_ray_distance_matches_world_distance() {
    let (game, _) = controlled_game(63_097);
    assert!(game.map.sphere().is_none());
    assert!(game.map.topology.wraps_east_west());
    let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for from in &positions {
        for to in &positions {
            let (_, unwrapped_distance) = game.unwrapped_toward(*from, *to);
            assert_eq!(
                unwrapped_distance,
                game.wdist(*from, *to),
                "the cylindrical seam must choose the same distance from {from:?} to {to:?}"
            );
        }
    }
}

#[test]
fn vision_frames_reuse_static_inputs_and_invalidate_on_sight_changes() {
    let (mut game, center) = controlled_game(63_099);
    let scout = game.spawn_unit("scout", 0, center);

    let first = game.vision_frame(0, &mut game.height_field());
    let first_stamp = game.vision_input_stamp(0);
    let again = game.vision_frame(0, &mut game.height_field());
    assert!(
        Arc::ptr_eq(&first, &again),
        "a static frame should be reused"
    );
    assert_eq!(
        game.vision_frames
            .unit_stamps
            .borrow()
            .as_ref()
            .map(|(epoch, _)| *epoch),
        Some(game.units.vision_epoch()),
        "the cached unit fan-out is keyed to the roster that produced it"
    );

    // A speculative branch inherits the same immutable frame. The stamp is
    // still the authority: moving a sight source in that branch must replace
    // the inherited Arc without disturbing the source world's cache.
    let source_unit_cache = Arc::clone(&game.vision.borrow().entries);
    let inherited_worker_cache = game.speculative_clone().vision.into_inner();
    let stamp = game.vision_geometry_stamp();
    game.vision
        .borrow_mut()
        .merge_current(inherited_worker_cache, stamp);
    assert!(
        Arc::ptr_eq(&source_unit_cache, &game.vision.borrow().entries),
        "merging a worker with no ray misses must not fork the source table"
    );
    let mut branch = game.speculative_clone();
    assert!(
        Arc::ptr_eq(&source_unit_cache, &branch.vision.borrow().entries),
        "an unchanged branch should share the validated per-unit ray table"
    );
    let inherited = branch.vision_frame(0, &mut branch.height_field());
    assert!(
        Arc::ptr_eq(&first, &inherited),
        "an unchanged branch should inherit the populated frame"
    );
    branch.relocate(scout, along(&branch, center, 1));
    let branch_moved = branch.vision_frame(0, &mut branch.height_field());
    assert!(
        !Arc::ptr_eq(&first, &branch_moved),
        "a changed branch must reject the inherited frame"
    );
    assert!(
        !Arc::ptr_eq(&source_unit_cache, &branch.vision.borrow().entries),
        "the moved source must fork the ray table before writing its replacement"
    );
    assert!(
        Arc::ptr_eq(&source_unit_cache, &game.vision.borrow().entries),
        "a branch cache write must leave the source world's rays untouched"
    );
    let branch_uncached = branch.player_vision(&mut branch.height_field(), 0);
    assert!(
        branch_moved.as_ref() == &branch_uncached,
        "a changed branch must recompute the exact uncached frame"
    );
    assert!(
        Arc::ptr_eq(&first, &game.vision_frame(0, &mut game.height_field())),
        "branch recomputation must not replace the source world's frame"
    );

    // A turn advances remembered-tile timestamps, not the sight ray.
    game.turn += 1;
    let next_turn = game.vision_frame(0, &mut game.height_field());
    assert!(
        Arc::ptr_eq(&first, &next_turn),
        "turn-only changes should keep the compact sight frame"
    );
    assert_eq!(game.vision_input_stamp(0), first_stamp);

    // Combat state is not a sight input, so changing HP does not evict the
    // frame.  This is the high-frequency action that the input stamp must
    // deliberately ignore.
    game.units.get_mut(&scout).unwrap().hp -= 1;
    let damaged_epoch = game.units.vision_epoch();
    let damaged = game.vision_frame(0, &mut game.height_field());
    assert!(
        Arc::ptr_eq(&first, &damaged),
        "non-vision unit state should not rebuild sight"
    );
    assert_eq!(
        game.vision_frames
            .unit_stamps
            .borrow()
            .as_ref()
            .map(|(epoch, _)| *epoch),
        Some(damaged_epoch),
        "a mutable unit access refreshes the fan-out before the next frame lookup"
    );

    // Tile writes that do not participate in a sight ray still advance
    // the map's general mutation epoch.  The geometry fold must filter
    // those writes so an improvement/road update does not evict every
    // seat's frame.
    let road_tile = along(&game, center, 3);
    game.map.tiles.get_mut(&road_tile).unwrap().road = 1;
    let road_changed = game.vision_frame(0, &mut game.height_field());
    assert!(
        Arc::ptr_eq(&first, &road_changed),
        "unrelated tile writes should preserve the sight frame"
    );

    // Moving the source changes the compact signature and must produce a
    // new frame with exactly the same answer as an uncached derivation.
    let moved_to = along(&game, center, 1);
    game.relocate(scout, moved_to);
    let moved = game.vision_frame(0, &mut game.height_field());
    assert!(!Arc::ptr_eq(&first, &moved));
    let mut heights = game.height_field();
    let uncached = game.player_vision(&mut heights, 0);
    assert!(moved.as_ref() == &uncached, "cached and fresh sight differ");

    // Geometry changes invalidate every source frame even when no unit
    // moved; the epoch is the map's single mutation boundary.
    let tile = along(&game, center, 2);
    game.map.tiles.get_mut(&tile).unwrap().hills = true;
    let changed_map = game.vision_frame(0, &mut game.height_field());
    assert!(!Arc::ptr_eq(&moved, &changed_map));
}

/// The final per-seat signature has a faster memo ahead of it, but that memo
/// must preserve the old direct handling for the two inputs that do not share
/// a mutation epoch: raw spies and host-provided mirrored sight.
#[test]
fn vision_input_stamp_memo_rekeys_spies_and_bypasses_host_observations() {
    let (mut game, center) = controlled_game(63_106);
    let city = game.place_city(0, along(&game, center, 2), None);
    game.spawn_unit("scout", 0, center);

    let first_frame = game.player_vision_frame(0);
    let first_stamp = game.vision_input_stamp(0);
    let before_spy = game
        .vision_frames
        .input_stamps
        .borrow()
        .clone()
        .expect("the first frame lookup installs its input signature");
    assert_eq!(before_spy.1[0], Some(first_stamp));
    assert_eq!(game.vision_input_stamp(0), first_stamp);

    game.spies.insert(
        1,
        Spy {
            id: 1,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(city),
            ready_turn: 0,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    let spy_stamp = game.vision_input_stamp(0);
    let after_spy = game
        .vision_frames
        .input_stamps
        .borrow()
        .clone()
        .expect("a changed spy input reinstalls the signature");
    assert_ne!(spy_stamp, first_stamp, "an established spy is sight");
    assert_ne!(
        after_spy.0.spies, before_spy.0.spies,
        "the memo key must notice direct writes to the public spy map"
    );
    let spy_frame = game.player_vision_frame(0);
    assert!(!Arc::ptr_eq(&first_frame, &spy_frame));

    let host_only = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| !game.sees(&spy_frame, *position))
        .expect("the controlled board has a tile outside the ordinary view");
    let before_host = game.vision_frames.input_stamps.borrow().clone();
    game.host_observed = Arc::new(BTreeSet::from([host_only]));
    let host_stamp = game.vision_input_stamp(0);
    assert_ne!(host_stamp, spy_stamp, "the host observation is sight");
    assert_eq!(
        *game.vision_frames.input_stamps.borrow(),
        before_host,
        "the board signature must stay independent of the host's plots"
    );
    let host_frame = game.player_vision_frame(0);
    assert!(game.sees(&host_frame, host_only));
    let mut heights = game.height_field();
    let uncached = game.player_vision(&mut heights, 0);
    assert!(host_frame.as_ref() == &uncached);

    // First read after a spy changes, with the host still showing a plot.
    // The saved part of the signature must be the board alone.
    game.spies.clear();
    let changed = game.vision_input_stamp(0);
    assert_ne!(changed, host_stamp);
    assert_eq!(
        game.vision_frames.input_stamps.borrow().as_ref().unwrap().1[0],
        Some(first_stamp)
    );
    assert_eq!(game.vision_input_stamp(0), changed);

    // The host can replace a plot without touching a single board epoch.
    let other = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|&p| p != host_only && !game.sees(&first_frame, p))
        .unwrap();
    let plots = Arc::make_mut(&mut game.host_observed);
    assert!(plots.remove(&host_only));
    plots.insert(other);
    assert_ne!(game.vision_input_stamp(0), changed);
    let next = game.player_vision_frame(0);
    assert!(game.sees(&next, other));
    assert!(!game.sees(&next, host_only));
    assert!(!game.sees(&game.player_vision_frame(1), other));
    Arc::make_mut(&mut game.host_observed).clear();
    assert_eq!(game.vision_input_stamp(0), first_stamp);
    assert!(game.player_vision_frame(0).as_ref() == first_frame.as_ref());
}

/// The unit half of the sight signature is cached behind the roster's
/// mutation epoch; this is the city half. Every ask used to rehash every
/// owned tile of every city the seat holds — about 8.6 M tile hashes over a
/// game — so the fold now lives on the roster and the ask reads one number.
///
/// What that trades away is the ability to notice a border move by rehashing
/// it, which is exactly what this test is here to keep honest: the roster
/// must drop the fold on *any* mutable access, the refolded signature must
/// still ignore the city state sight does not read, and every change that
/// does move a sight source must reach the frame.
#[test]
fn vision_frames_reuse_city_border_stamps_and_invalidate_on_a_border_change() {
    let (mut game, center) = controlled_game(63_100);
    let city = game.place_city(0, center, None);
    assert!(
        !game.cities[&city].owned_tiles.is_empty(),
        "a founded city owns its centre and ring"
    );

    let first = game.vision_frame(0, &mut game.height_field());
    let first_stamp = game.vision_input_stamp(0);
    assert!(
        game.cities.vision_stamps_cached(),
        "asking for sight installs the folded roster"
    );
    let again = game.vision_frame(0, &mut game.height_field());
    assert!(
        Arc::ptr_eq(&first, &again),
        "an unchanged roster should be reused"
    );

    // A city write that sight never reads still drops the fold — the
    // accessor hands out `&mut City` before the caller has said what it
    // intends to change — but the refolded signature is identical, so the
    // frame itself survives. This is the city analogue of a hitpoint write.
    game.cities.get_mut(&city).unwrap().food += 1.0;
    assert!(
        !game.cities.vision_stamps_cached(),
        "a mutable city handle evicts the fold on the way out"
    );
    let after_write = game.vision_frame(0, &mut game.height_field());
    assert!(
        Arc::ptr_eq(&first, &after_write),
        "non-sight city state should not rebuild sight"
    );
    assert_eq!(game.vision_input_stamp(0), first_stamp);
    assert!(
        game.cities.vision_stamps_cached(),
        "the next ask reinstalls the fold"
    );

    // Growing the border is the change this cache exists to notice.
    let grown = along(&game, center, 3);
    assert!(
        !game.cities[&city].owned_tiles.contains(&grown),
        "the test tile is outside the founded border"
    );
    game.cities.get_mut(&city).unwrap().owned_tiles.push(grown);
    let moved_border = game.vision_frame(0, &mut game.height_field());
    assert!(
        !Arc::ptr_eq(&first, &moved_border),
        "a border change must reject the cached frame"
    );
    assert_ne!(
        game.vision_input_stamp(0),
        first_stamp,
        "a border change must move the signature"
    );
    let mut heights = game.height_field();
    let uncached = game.player_vision(&mut heights, 0);
    assert!(
        moved_border.as_ref() == &uncached,
        "cached and fresh sight differ after a border change"
    );

    // A branch inherits the fold with the roster it was cloned from, and
    // restamping inside the branch leaves the source world alone.
    let mut branch = game.speculative_clone();
    assert!(
        branch.cities.vision_stamps_cached(),
        "a clone inherits the fold for the roster it copied"
    );
    let inherited = branch.vision_frame(0, &mut branch.height_field());
    assert!(
        Arc::ptr_eq(&moved_border, &inherited),
        "an unchanged branch should inherit the populated frame"
    );
    let branch_growth = along(&branch, center, 4);
    branch
        .cities
        .get_mut(&city)
        .unwrap()
        .owned_tiles
        .push(branch_growth);
    let branch_frame = branch.vision_frame(0, &mut branch.height_field());
    assert!(
        !Arc::ptr_eq(&moved_border, &branch_frame),
        "a branch that moves a border must reject the inherited frame"
    );
    let mut branch_heights = branch.height_field();
    let branch_uncached = branch.player_vision(&mut branch_heights, 0);
    assert!(
        branch_frame.as_ref() == &branch_uncached,
        "a changed branch must recompute the exact uncached frame"
    );
    assert!(
        Arc::ptr_eq(
            &moved_border,
            &game.vision_frame(0, &mut game.height_field())
        ),
        "branch recomputation must not replace the source world's frame"
    );

    // Handing the city to a rival moves the same sight source between seats.
    // The fold is keyed by owner, so both signatures have to move.
    let rival_before = game.vision_input_stamp(1);
    let owner_before = game.vision_input_stamp(0);
    game.cities.get_mut(&city).unwrap().owner = 1;
    assert_ne!(
        game.vision_input_stamp(0),
        owner_before,
        "the losing seat must stop seeing the border it no longer owns"
    );
    assert_ne!(
        game.vision_input_stamp(1),
        rival_before,
        "the gaining seat must start seeing it"
    );
    let captured = game.vision_frame(0, &mut game.height_field());
    let mut captured_heights = game.height_field();
    let captured_uncached = game.player_vision(&mut captured_heights, 0);
    assert!(
        captured.as_ref() == &captured_uncached,
        "a captured city must leave the old owner the sight an uncached walk gives"
    );

    // Razing is a structural change rather than a field write, and the
    // roster is the only thing that can report it.
    let razed_before = game.vision_input_stamp(1);
    game.cities.remove(&city);
    assert!(
        !game.cities.vision_stamps_cached(),
        "removing a city evicts the fold"
    );
    assert_ne!(
        game.vision_input_stamp(1),
        razed_before,
        "a razed city must move its owner's signature"
    );
    let razed = game.vision_frame(1, &mut game.height_field());
    let mut razed_heights = game.height_field();
    let razed_uncached = game.player_vision(&mut razed_heights, 1);
    assert!(
        razed.as_ref() == &razed_uncached,
        "a razed city must leave the exact uncached frame behind"
    );
}

#[test]
fn clearing_a_shared_city_roster_invalidates_only_the_planning_branch() {
    let (mut game, center) = controlled_game(63_105);
    let city = game.place_city(0, center, None);
    let sight = game.vision_input_stamp(0);
    let memory = game.memory_world_stamp();
    let initial = game.cities.generation();
    let mut view = game.clone();

    // First clear a shared map, then clear the view's own rebuilt map.
    for _ in 0..2 {
        let generation = view.cities.generation();
        assert!(view.cities.vision_stamps_cached());
        view.cities.clear();
        assert_eq!(view.cities.generation(), generation.wrapping_add(1));
        assert!(view.cities.is_empty());
        assert!(!view.cities.contains_key(&city));
        assert!(!view.cities.vision_stamps_cached());
        assert_ne!(view.vision_input_stamp(0), sight);
        assert_ne!(view.memory_world_stamp(), memory);

        assert_eq!(game.cities.generation(), initial);
        assert!(game.cities.vision_stamps_cached());
        view.cities.insert(city, game.cities[&city].clone());
        assert_eq!(view.vision_input_stamp(0), sight);
        assert_eq!(view.memory_world_stamp(), memory);
    }
}

/// Whole-roster replacement is the case an epoch counter beside the cache
/// would get wrong: the counter travels with the new cities while the memo
/// stays with the old. The fold is a field of the roster precisely so that
/// `mem::take`, `mem::swap` and plain assignment cannot come apart from it.
#[test]
fn vision_frames_follow_a_wholesale_roster_replacement() {
    let (mut game, center) = controlled_game(63_104);
    let city = game.place_city(0, center, None);
    let populated = game.vision_frame(0, &mut game.height_field());
    let populated_stamp = game.vision_input_stamp(0);
    assert!(game.cities.vision_stamps_cached());

    // A roster taken out and put back unchanged is the same roster, memo and
    // all, so nothing about sight may move.
    let roster = std::mem::take(&mut game.cities);
    assert!(
        !game.cities.vision_stamps_cached(),
        "the emptied field carries no fold"
    );
    assert_ne!(
        game.vision_input_stamp(0),
        populated_stamp,
        "a seat with no cities does not sign like a seat with one"
    );
    game.cities = roster;
    assert_eq!(
        game.vision_input_stamp(0),
        populated_stamp,
        "restoring the roster restores the signature"
    );
    assert!(
        Arc::ptr_eq(&populated, &game.vision_frame(0, &mut game.height_field())),
        "restoring the roster restores the frame"
    );

    // A roster replaced by a *different* one must be signed as that one, even
    // though the field it lands in previously held a fold of its own.
    let mut other = game.clone();
    other
        .cities
        .get_mut(&city)
        .unwrap()
        .owned_tiles
        .push(along(&game, center, 3));
    let other_stamp = other.vision_input_stamp(0);
    assert_ne!(other_stamp, populated_stamp);

    // Give the source roster the same mutation generation through a write
    // sight ignores. The replacement below must still restamp from city
    // content rather than mistaking equal counters for equal rosters.
    game.cities.get_mut(&city).unwrap().food += 1.0;
    assert_eq!(game.cities.generation(), other.cities.generation());
    assert_eq!(game.vision_input_stamp(0), populated_stamp);
    game.cities = other.cities.clone();
    assert_eq!(
        game.vision_input_stamp(0),
        other_stamp,
        "an assigned roster brings its own fold, not the one it displaced"
    );
    let mut heights = game.height_field();
    let uncached = game.player_vision(&mut heights, 0);
    assert!(game.vision_frame(0, &mut game.height_field()).as_ref() == &uncached);
}

/// The suzerain map and shared-vision viewer set are folded once per
/// diplomacy epoch (`Game::diplomacy_epoch`) instead of once per ask -- see
/// `Game::with_suzerain_input_map` and `Game::with_visibility_viewers` -- so
/// an input the epoch fails to notice would leave a stale answer installed
/// silently rather than merely slow. Prove the memoized answer always agrees
/// with a from-scratch derivation across every input the epoch is supposed
/// to track (suzerainty, a raw envoy count that does not flip it, a unit
/// move), and that it correctly ignores a spy establishing -- neither
/// `suzerain_input_map` nor `visibility_viewers` reads a spy, so the
/// diplomacy epoch must hold still even though the overall sight frame moves
/// through the final memo's separate compact spy signature. A unit move gets
/// no such epoch-stability claim: `Game::relocate` reveals ground through
/// `Game::reveal`, which writes the mover's own seat state, so the epoch is
/// allowed to move there too -- only the answer is required to stay exact.
#[test]
fn diplomacy_caches_agree_with_an_uncached_derivation_across_every_input() {
    let (mut game, center) = controlled_game(63_105);
    game.players[1].is_minor = true;
    let minor = 1usize;
    let city = game.found_city_for(minor, center, Some("Sight State".to_string()));

    let assert_caches_agree = |game: &Game, label: &str| {
        let fresh_suzerains = game.suzerain_input_map();
        let memo_suzerains = game.with_suzerain_input_map(|suzerains| suzerains.clone());
        assert_eq!(
            memo_suzerains, fresh_suzerains,
            "{label}: memoized suzerain map must match a fresh derivation"
        );
        let fresh_viewers = game.visibility_viewers(0);
        let memo_viewers = game.with_visibility_viewers(0, |viewers| viewers.clone());
        assert_eq!(
            memo_viewers, fresh_viewers,
            "{label}: memoized viewer set must match a fresh derivation"
        );
        let mut heights = game.height_field();
        let uncached = game.player_vision(&mut heights, 0);
        assert!(
            game.player_vision_frame(0).as_ref() == &uncached,
            "{label}: the full sight frame must match an uncached derivation"
        );
    };

    // Baseline: no envoys placed yet.
    assert_eq!(game.suzerain_of(minor), None);
    assert_caches_agree(&game, "no envoys");

    // Suzerainty change: crossing the three-envoy threshold.
    game.players[0].envoys.push((minor, 3));
    assert_eq!(game.suzerain_of(minor), Some(0));
    assert_caches_agree(&game, "suzerainty gained");

    // An envoy change that does not flip the suzerain still has to move the
    // diplomacy epoch -- a `Players` write happened -- even though the
    // derived map ends up with the same content either way.
    let epoch_before = game.diplomacy_epoch();
    for entry in game.players[0].envoys.iter_mut() {
        if entry.0 == minor {
            entry.1 += 3;
        }
    }
    assert_ne!(
        game.diplomacy_epoch(),
        epoch_before,
        "an envoy write must move the diplomacy epoch even without flipping suzerainty"
    );
    assert_eq!(game.suzerain_of(minor), Some(0));
    assert_caches_agree(&game, "envoy count changed, suzerain unchanged");

    // A unit move reads neither a suzerain nor a viewer set directly, but
    // `Game::relocate` reveals ground through `Game::reveal`, which writes
    // the mover's own `explored`/contact state -- a `Players` write like any
    // other -- so the diplomacy epoch is allowed to move here. What must not
    // move is the *answer*: the memoized map and viewer set still have to
    // match a fresh derivation on the far side of it.
    let scout = game.spawn_unit("scout", 0, along(&game, center, 2));
    assert_caches_agree(&game, "after spawning a unit");
    game.relocate(scout, along(&game, center, 3));
    assert_caches_agree(&game, "after a unit move");

    // A spy is the same story for this cache, but not for the overall
    // stamp: the final input memo has a separate compact live-spy signature,
    // so the full frame must still notice one appearing.
    let epoch_before = game.diplomacy_epoch();
    let overall_before = game.vision_input_stamp(0);
    game.spies.insert(
        1,
        Spy {
            id: 1,
            owner: 0,
            level: 0,
            promotions: BTreeSet::new(),
            city: Some(city),
            ready_turn: 0,
            mission: None,
            sources_city: None,
            sources_until: 0,
            captured_by: None,
        },
    );
    assert_eq!(
        game.diplomacy_epoch(),
        epoch_before,
        "establishing a spy must not move the diplomacy epoch"
    );
    assert_ne!(
        game.vision_input_stamp(0),
        overall_before,
        "a spy is still a live sight source, folded outside this cache"
    );
    assert_caches_agree(&game, "after a spy is established");
}

fn observed_tile(observation: &serde_json::Value, position: Pos) -> &serde_json::Value {
    observation["map"]["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tile| tile["pos"] == json!([position.0, position.1]))
        .expect("tile is in the observation")
}

/// Civilization VI does not put a rival on your diplomacy screen because
/// the map generator dealt them in. Somebody has to walk far enough to
/// find them, and until they do, that empire is not on the ledger.
#[test]
fn a_civilization_is_met_only_when_something_of_theirs_is_seen() {
    let (mut game, center) = controlled_game(63_101);
    let scout = game.spawn_unit("scout", 0, center);
    let far = along(&game, center, 9);
    game.spawn_unit("warrior", 1, far);
    game.refresh_all_visibility();
    assert!(
        !game.has_met(0, 1),
        "a warrior nine tiles away has not been found"
    );
    assert!(!game.has_met(1, 0), "and has found nobody either");

    // Walk the scout to within sight of it, the long way round: contact is
    // read off the same visibility the observation is.
    let doorstep = along(&game, center, 7);
    game.units.get_mut(&scout).unwrap().pos = doorstep;
    game.refresh_all_visibility();
    assert!(game.has_met(0, 1), "a warrior two tiles away is in sight");
    assert!(
        game.has_met(1, 0),
        "meeting is mutual — a scout that sees is a scout that was seen"
    );

    // And it stays met once the scout walks home again.
    game.units.get_mut(&scout).unwrap().pos = center;
    game.refresh_all_visibility();
    assert!(
        game.has_met(0, 1),
        "an empire once found is never forgotten"
    );
}

/// Land introduces its owner. Live, our own move brought an unmet empire's
/// land into sight 96 times with none of its units there, and each was met by
/// the next frame. Only seat 0 looks here, so nobody is met from the far side.
#[test]
fn an_unmet_empires_land_in_sight_introduces_it() {
    let (mut game, center) = controlled_game(63_101);
    let city = along(&game, center, 6);
    game.found_city_for(1, city, None);
    let scout = game.spawn_unit("scout", 0, center);
    game.refresh_player_visibility(0);
    assert!(!game.has_met(0, 1), "its border is five tiles away");

    // A step while the turn is still being played, then the look after it.
    let mut stepping = game.clone();
    let near = along(&game, center, 3);
    assert!(!game.unit_visible_tiles(scout).contains(&city));
    stepping.units.get_mut(&scout).unwrap().pos = near;
    let sight = stepping.unit_visible_tiles(scout);
    assert!(!sight.contains(&city) && sight.contains(&along(&game, center, 5)));
    let mut walked = stepping.clone();
    stepping.reveal(0, near, 2);
    assert!(
        stepping.has_met(0, 1),
        "the border came into sight mid-move"
    );
    walked.refresh_player_visibility(0);
    assert!(walked.has_met(0, 1), "the border is in sight");

    // A border that grows into ground already looked at is not missed.
    let grown = along(&game, center, 2);
    let id = game.player_city_ids(1)[0];
    game.cities.get_mut(&id).unwrap().owned_tiles.push(grown);
    game.map.tiles.get_mut(&grown).unwrap().owner_city = Some(id);
    game.refresh_player_visibility(0);
    assert!(game.has_met(0, 1), "the new tile is in the scout's sight");
}

/// Diplomacy needs somebody to conduct it with. Every act on the panel is
/// withheld until contact; only belligerents pulled into an existing war
/// by a team or defensive pact are introduced by that war itself.
#[test]
fn diplomacy_waits_for_contact_before_a_declaration() {
    let (mut game, center) = controlled_game(63_102);
    game.spawn_unit("warrior", 0, center);
    game.spawn_unit("warrior", 1, along(&game, center, 9));
    game.refresh_all_visibility();
    assert!(!game.has_met(0, 1));
    assert!(
        !game
            .legal_actions(0)
            .iter()
            .any(|action| matches!(action, Action::DeclareWar { player: 1 })),
        "there is no embassy to declare war on"
    );

    game.record_contact(0, 1);
    assert!(
        game.legal_actions(0)
            .iter()
            .any(|action| matches!(action, Action::DeclareWar { player: 1 })),
        "once met, the whole panel opens"
    );
    assert_eq!(game.apply(0, &Action::DeclareWar { player: 1 }), Ok(()));
    assert!(game.is_at_war(0, 1));
    assert!(game.has_met(1, 0), "the prewar contact remains mutual");
}

/// `legal_actions` is a discovery aid, not the authority boundary: every
/// controller ultimately submits an `Action` directly to `Game::apply`.
/// Hidden civilizations must therefore be rejected by the handlers too,
/// without leaving a grievance, offer, or war behind.
#[test]
fn direct_bilateral_diplomacy_cannot_bypass_contact() {
    let (mut game, center) = controlled_game(63_103);
    game.spawn_unit("warrior", 0, center);
    game.spawn_unit("warrior", 1, along(&game, center, 9));
    game.refresh_all_visibility();
    assert!(!game.has_met(0, 1));

    let actions = [
        Action::DeclareWar { player: 1 },
        Action::DeclareWarWithCasusBelli {
            player: 1,
            casus_belli: "golden_age_war".to_string(),
        },
        Action::Denounce { player: 1 },
        Action::ProposeDeal {
            player: 1,
            give_gold: 0.0,
            give_gpt: 0.0,
            request_gold: 0.0,
            request_gpt: 0.0,
            open_borders: false,
            friendship: true,
            peace: false,
            alliance: None,
        },
    ];
    for action in actions {
        let mut attempt = game.clone();
        assert!(
            attempt.apply(0, &action).is_err(),
            "hidden diplomacy was accepted: {action:?}"
        );
        assert!(!attempt.is_at_war(0, 1));
        assert!(attempt.pending_deals.is_empty());
        assert!(attempt.players[0].denounced_until.is_empty());
        assert!(attempt.players[0].grievances.is_empty());
        assert!(attempt.players[1].grievances.is_empty());
    }

    game.record_contact(0, 1);
    assert!(game.apply(0, &Action::Denounce { player: 1 }).is_ok());
}

#[test]
fn stock_unit_sight_ranges_match_civilization_vi() {
    let rules = Rules::embedded();
    let sight_three: BTreeSet<&str> = [
        "settler",
        "spy",
        "caravel",
        "ironclad",
        "destroyer",
        "missile_cruiser",
        "observation_balloon",
        "rocket_artillery",
        "helicopter",
        "giant_death_robot",
        "naturalist",
        // Two unique units inherit the sight of what they replace: the Nau is
        // a Caravel and the Oromo Cavalry a Courser with a Scout's eye. The Nau
        // reached this list late — `data/units.json` gave it 2, so the anchor
        // agreed with the bug rather than with Civ VI, and the fidelity audit
        // could not see either because `UNIT_PORTUGUESE_NAU` was compared
        // against nothing until its alias landed.
        "nau",
        "oromo_cavalry",
        // The Varu and Voi Chien ship three sight in their own unit rows; the
        // generic heavy-cavalry and crossbowman fallbacks each had only two.
        "varu",
        "voi_chien",
        // The completed roster's shipped rows: the Sabum Kibittum is a
        // scout-eyed raider, the U-Boat a submarine with three.
        "sabum_kibittum",
        "u_boat",
    ]
    .into_iter()
    .collect();
    let sight_four: BTreeSet<&str> = ["biplane", "fighter", "bomber", "mountie", "p51_mustang"]
        .into_iter()
        .collect();
    let sight_five: BTreeSet<&str> = ["drone", "jet_fighter", "jet_bomber"].into_iter().collect();

    for (unit, spec) in &rules.units {
        let expected = if sight_three.contains(unit.as_str()) {
            3
        } else if sight_four.contains(unit.as_str()) {
            4
        } else if sight_five.contains(unit.as_str()) {
            5
        } else {
            2
        };
        assert_eq!(spec.sight, expected, "incorrect stock sight for {unit}");
    }
}

#[test]
fn kongo_shield_bearer_matches_firaxis_identity_movement_sight_and_defense() {
    let (mut game, origin) = controlled_game(91_011);
    let woods = along(&game, origin, 1);
    let beyond = along(&game, origin, 2);
    game.map.tiles.get_mut(&woods).unwrap().feature = Some(crate::name!("forest"));
    let unit = game.spawn_unit("kongo_shield_bearer", 0, origin);
    let spec = &game.rules.units["kongo_shield_bearer"];

    assert_eq!(
        (spec.cost, spec.maintenance, spec.strength),
        (110.0, 2.0, 38.0)
    );
    assert_eq!(spec.resource_cost, 5.0);
    assert_eq!(spec.replaces.as_deref(), Some("swordsman"));
    assert_eq!(spec.upgrade_to.as_deref(), Some("man_at_arms"));
    assert_eq!(game.unit_step_cost(unit, origin, woods), 1.0);
    assert!(game.unit_visible_tiles(unit).contains(&beyond));
    assert_eq!(game.ranged_defense_bonus(&game.units[&unit], false), 10.0);
}

#[test]
fn oromo_cavalry_matches_firaxis_identity_sight_and_hill_movement() {
    let (mut game, origin) = controlled_game(91_012);
    let hill = along(&game, origin, 1);
    game.map.tiles.get_mut(&hill).unwrap().hills = true;
    game.players[0].civ = "Ethiopia".to_string();
    let unit = game.spawn_unit("oromo_cavalry", 0, origin);
    let spec = &game.rules.units["oromo_cavalry"];

    assert_eq!(
        (spec.cost, spec.maintenance, spec.strength),
        (200.0, 3.0, 48.0)
    );
    assert_eq!((spec.moves, spec.sight), (5.0, 3));
    assert_eq!(spec.resource_cost, 10.0);
    assert_eq!(spec.requires_resource.as_deref(), Some("horses"));
    assert_eq!(spec.replaces.as_deref(), Some("courser"));
    assert_eq!(spec.upgrade_to.as_deref(), Some("cavalry"));
    assert_eq!(game.unit_step_cost(unit, origin, hill), 1.0);
}

#[test]
fn bireme_matches_firaxis_identity_and_replaces_the_galley() {
    let (mut game, origin) = controlled_game(91_013);
    game.players[0].civ = "Phoenicia".to_string();
    let spec = &game.rules.units["bireme"];

    assert_eq!(
        (spec.cost, spec.maintenance, spec.moves, spec.strength),
        (65.0, 1.0, 4.0, 35.0)
    );
    assert_eq!(spec.replaces.as_deref(), Some("galley"));
    assert_eq!(spec.upgrade_to.as_deref(), Some("caravel"));
    assert_eq!(
        game.rules.civs["Phoenicia"].unique_unit.as_deref(),
        Some("bireme")
    );
    assert_eq!(
        game.player_unit_replacement(0, crate::name!("galley")),
        "bireme"
    );

    let unit = game.spawn_unit("bireme", 0, origin);
    assert_eq!(game.unit_max_moves(unit), 4.0);
    assert_eq!(game.unit_unembarked_strength(&game.units[&unit]), 35.0);
}

#[test]
fn terrain_elevation_features_and_promotions_control_live_sight() {
    let (mut game, origin) = controlled_game(91_001);
    let blocker = along(&game, origin, 1);
    let target = along(&game, origin, 2);
    let beyond = along(&game, origin, 3);
    let warrior = game.spawn_unit("warrior", 0, origin);

    assert!(game.unit_visible_tiles(warrior).contains(&target));
    assert!(!game.unit_visible_tiles(warrior).contains(&beyond));

    game.map.tiles.get_mut(&blocker).unwrap().feature = Some(crate::name!("forest"));
    let visible = game.unit_visible_tiles(warrior);
    assert!(
        visible.contains(&blocker),
        "adjacent tiles are always visible"
    );
    assert!(!visible.contains(&target), "flat Woods block a flat viewer");
    let hidden_enemy = game.spawn_unit("warrior", 1, target);
    assert!(
        !crate::obs::observation(&game, 0)["units"]
            .as_array()
            .unwrap()
            .iter()
            .any(|unit| unit["id"] == hidden_enemy),
        "an enemy behind blocking terrain must not leak into the player view"
    );

    game.map.tiles.get_mut(&target).unwrap().hills = true;
    game.map.tiles.get_mut(&target).unwrap().feature = Some(crate::name!("forest"));
    assert!(
        game.unit_visible_tiles(warrior).contains(&target),
        "a wooded Hill rises above intervening flat Woods"
    );
    assert!(crate::obs::observation(&game, 0)["units"]
        .as_array()
        .unwrap()
        .iter()
        .any(|unit| unit["id"] == hidden_enemy));

    game.map.tiles.get_mut(&target).unwrap().hills = false;
    game.map.tiles.get_mut(&target).unwrap().feature = None;
    game.map.tiles.get_mut(&origin).unwrap().hills = true;
    assert!(
        game.unit_visible_tiles(warrior).contains(&target),
        "a Hill gives enough elevation to see over flat Woods"
    );
    game.map.tiles.get_mut(&blocker).unwrap().hills = true;
    assert!(
        !game.unit_visible_tiles(warrior).contains(&target),
        "wooded Hills still block a unit standing on a bare Hill"
    );

    game.units
        .get_mut(&warrior)
        .unwrap()
        .promotions
        .insert(crate::name!("sentry"));
    assert!(
        game.unit_visible_tiles(warrior).contains(&target),
        "Sentry sees through Woods and Rainforest"
    );
    game.map.tiles.get_mut(&blocker).unwrap().terrain = crate::name!("mountain");
    assert!(
        !game.unit_visible_tiles(warrior).contains(&target),
        "Sentry cannot see through Mountains"
    );
    let aircraft = game.spawn_unit("biplane", 0, origin);
    assert!(
        game.unit_visible_tiles(aircraft).contains(&target),
        "aircraft sight ignores terrain obstruction"
    );
    game.units
        .get_mut(&warrior)
        .unwrap()
        .promotions
        .insert(crate::name!("spyglass"));
    game.map.tiles.get_mut(&blocker).unwrap().terrain = crate::name!("plains");
    game.map.tiles.get_mut(&blocker).unwrap().feature = None;
    game.map.tiles.get_mut(&blocker).unwrap().hills = false;
    assert!(game.unit_visible_tiles(warrior).contains(&beyond));
}

/// Sight range is a hard cap. Elevation decides what a unit sees *past*,
/// never how far it sees, so a mountain range outside a Settler's three
/// tiles stays dark — the bug that had a turn-one start revealing tiles
/// four away.
#[test]
fn no_terrain_is_ever_visible_beyond_a_unit_s_sight_range() {
    let (mut game, origin) = controlled_game(91_010);
    let settler = game.spawn_unit("settler", 0, origin);
    assert_eq!(game.unit_sight(settler), 3, "a Settler sees three tiles");

    // Open ground the whole way out, then a mountain range starting exactly
    // one tile past the Settler's range: nothing hides these peaks except
    // the range itself.
    for distance in 4..=6 {
        let position = along(&game, origin, distance);
        game.map.tiles.get_mut(&position).unwrap().terrain = crate::name!("mountain");
    }
    let visible = game.unit_visible_tiles(settler);
    assert!(visible.contains(&along(&game, origin, 3)));
    for distance in 4..=6 {
        let position = along(&game, origin, distance);
        assert!(
            !visible.contains(&position),
            "a mountain {distance} tiles away is outside a three-tile Settler's sight"
        );
    }
    assert_eq!(
        visible.iter().map(|at| game.wdist(origin, *at)).max(),
        Some(3),
        "nothing at all is seen past the printed range"
    );

    // The same cap holds for the shorter ranges and for wooded ground.
    let warrior = game.spawn_unit("warrior", 0, origin);
    assert_eq!(game.unit_sight(warrior), 2);
    for distance in 3..=4 {
        let position = along(&game, origin, distance);
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = true;
        tile.feature = Some(crate::name!("forest"));
    }
    assert_eq!(
        game.unit_visible_tiles(warrior)
            .iter()
            .map(|at| game.wdist(origin, *at))
            .max(),
        Some(2)
    );
}

/// The shipped `SightModifier`/`SightThroughModifier` columns: Mountain 2,
/// Hills 1, flat 0, with Woods and Rainforest adding 1 to whatever they
/// stand on. A blocker hides everything no taller than itself, which is why
/// a Mountain shows over Woods and Hills but not over a wooded Hill.
#[test]
fn civilization_vi_sight_levels_decide_what_rises_above_cover() {
    let (mut game, origin) = controlled_game(91_011);
    let blocker = along(&game, origin, 1);
    let target = along(&game, origin, 2);
    let warrior = game.spawn_unit("warrior", 0, origin);

    let shape = |game: &mut Game, at: Pos, terrain: &str, hills: bool, feature: Option<&str>| {
        let tile = game.map.tiles.get_mut(&at).unwrap();
        tile.terrain = Name::new(terrain);
        tile.hills = hills;
        tile.feature = feature.map(Name::new);
    };

    // Level-1 cover: flat Woods, flat Rainforest, and a bare Hill.
    for (cover, hills, feature) in [
        ("plains", false, Some("forest")),
        ("plains", false, Some("jungle")),
        ("plains", true, None),
    ] {
        shape(&mut game, blocker, cover, hills, feature);

        shape(&mut game, target, "mountain", false, None);
        assert!(
            game.unit_visible_tiles(warrior).contains(&target),
            "a Mountain rises over {cover} cover at level 1"
        );

        shape(&mut game, target, "plains", true, Some("forest"));
        assert!(
            game.unit_visible_tiles(warrior).contains(&target),
            "a wooded Hill rises over {cover} cover at level 1"
        );

        shape(&mut game, target, "plains", false, Some("forest"));
        assert!(
            !game.unit_visible_tiles(warrior).contains(&target),
            "flat Woods are no taller than {cover} cover and stay hidden"
        );

        shape(&mut game, target, "plains", true, None);
        assert!(
            !game.unit_visible_tiles(warrior).contains(&target),
            "a bare Hill is level 1 like {cover} cover and stays hidden too"
        );
    }

    // Level-2 cover: a wooded Hill stands exactly as tall as a Mountain, so
    // neither shows past the other.
    shape(&mut game, blocker, "plains", true, Some("forest"));
    shape(&mut game, target, "mountain", false, None);
    assert!(
        !game.unit_visible_tiles(warrior).contains(&target),
        "a Mountain does not rise over a wooded Hill"
    );
    shape(&mut game, blocker, "mountain", false, None);
    shape(&mut game, target, "plains", true, Some("forest"));
    assert!(
        !game.unit_visible_tiles(warrior).contains(&target),
        "and a wooded Hill does not rise over a Mountain"
    );

    // A viewer's own elevation is terrain alone — standing in Woods is not
    // standing higher, but standing on a Mountain is.
    shape(&mut game, blocker, "plains", false, Some("forest"));
    shape(&mut game, target, "plains", false, None);
    shape(&mut game, origin, "plains", false, Some("forest"));
    assert!(
        !game.unit_visible_tiles(warrior).contains(&target),
        "Woods underfoot are not a vantage point"
    );
    shape(&mut game, origin, "mountain", false, None);
    shape(&mut game, blocker, "plains", true, Some("forest"));
    assert!(
        game.unit_visible_tiles(warrior).contains(&target),
        "a Mountain looks out over level-2 cover"
    );
}

/// Natural Wonders carry their own shipped `SightThroughModifier` rather
/// than one blanket height: Everest and Yosemite are cover above anything
/// else on the map, while Crater Lake, the Pantanal, the Dead Sea and the
/// Great Barrier Reef block nothing.
#[test]
fn natural_wonders_block_sight_only_where_civilization_vi_says_they_do() {
    let (mut game, origin) = controlled_game(91_012);
    let blocker = along(&game, origin, 1);
    let target = along(&game, origin, 2);
    let warrior = game.spawn_unit("warrior", 0, origin);

    for wonder in ["crater_lake", "pantanal", "dead_sea", "great_barrier_reef"] {
        game.map.tiles.get_mut(&blocker).unwrap().feature = Some(Name::new(wonder));
        assert!(
            game.unit_visible_tiles(warrior).contains(&target),
            "{wonder} is flat ground for line of sight"
        );
    }
    // Chocolate Hills and Gobustan read as open ground until 2026-12-24: five
    // Archer shots over the first were refused in single-20261224T140811Z.
    for wonder in [
        "mount_everest",
        "yosemite",
        "uluru",
        "pamukkale",
        "chocolate_hills",
        "gobustan",
        "piopiotahi",
    ] {
        game.map.tiles.get_mut(&blocker).unwrap().feature = Some(Name::new(wonder));
        assert!(
            !game.unit_visible_tiles(warrior).contains(&target),
            "{wonder} is cover"
        );
    }

    // Piopiotahi is as tall as Woods, not as a Mountain: a Hill sees over it.
    game.map.tiles.get_mut(&origin).unwrap().hills = true;
    assert!(game.unit_visible_tiles(warrior).contains(&target));
    game.map.tiles.get_mut(&origin).unwrap().hills = false;

    // Everest at level 2 over flat ground is visible past anything a Hill or
    // Woods can offer, and is itself cover a wooded Hill cannot see over.
    game.map.tiles.get_mut(&blocker).unwrap().feature = Some(crate::name!("forest"));
    game.map.tiles.get_mut(&target).unwrap().feature = Some(crate::name!("mount_everest"));
    assert!(game.unit_visible_tiles(warrior).contains(&target));
    game.map.tiles.get_mut(&blocker).unwrap().hills = true;
    assert!(
        !game.unit_visible_tiles(warrior).contains(&target),
        "level-2 Everest does not rise over a level-2 wooded Hill"
    );
}

#[test]
fn owned_borders_and_their_outer_ring_are_always_visible() {
    let (mut game, center) = controlled_game(91_002);
    let city = game.found_city_for(0, center, Some("Border Test".to_string()));
    let owned = game.cities[&city].owned_tiles.clone();
    for position in &owned {
        let tile = game.map.tiles.get_mut(position).unwrap();
        tile.terrain = crate::name!("mountain");
        tile.feature = Some(crate::name!("forest"));
    }

    let visible = game.player_visibility(0);
    for position in &owned {
        assert!(visible.contains(position));
        for neighbor in game.nbrs(*position) {
            assert!(
                visible.contains(&neighbor),
                "the tile immediately outside an empire border is visible"
            );
        }
    }
    let outside = game
        .map
        .tiles
        .keys()
        .copied()
        .find(|position| {
            owned
                .iter()
                .all(|border| game.wdist(*border, *position) > 1)
        })
        .expect("map has a tile beyond the border ring");
    assert!(!visible.contains(&outside));
}

/// The suzerain sees the city-state's land, the ring beyond it and what its
/// units see, near the city or far from it, and nothing else around the city.
/// Every change that moves that sight reaches the suzerain's next frame.
#[test]
fn a_suzerain_sees_what_its_city_state_sees() {
    let (mut game, center) = controlled_game(91_005);
    game.players[1].is_minor = true;
    let city = game.found_city_for(1, center, Some("Sight State".to_string()));
    let far = along(&game, center, 8);
    let galley = game.spawn_unit("scout", 1, far);
    game.players[0].envoys.push((1, 2));
    assert!(
        game.player_visibility(0).is_empty(),
        "two Envoys show nothing"
    );

    game.players[0].envoys[0].1 = 3;
    assert_eq!(game.suzerain_of(1), Some(0));
    assert_eq!(game.player_visibility(0), game.player_visibility(1));
    let owned = game.cities[&city].owned_tiles.clone();
    for position in game.wdisk(center, 3) {
        let ring = owned.iter().any(|land| game.wdist(*land, position) <= 1);
        assert_eq!(
            game.player_can_see(0, position),
            ring,
            "{position:?}: the land and the ring beyond it, not a fixed disk"
        );
    }
    assert!(
        game.player_can_see(0, far),
        "its unit far from home shares too"
    );

    let step = along(&game, center, 9);
    let ahead = along(&game, center, 11);
    assert!(!game.player_can_see(0, ahead));
    game.relocate(galley, step);
    assert!(game.player_can_see(0, ahead), "the unit moved on");
    assert_eq!(game.player_visibility(0), game.player_visibility(1));

    game.players[0].envoys[0].1 = 0;
    assert!(
        game.player_visibility(0).is_empty(),
        "no longer its suzerain"
    );
}

/// A city-state met during a war never shows its Suzerain what it sees, not
/// after the peace either; one met in peace does, whatever wars come later.
#[test]
fn a_city_state_met_at_war_keeps_its_sight_to_itself() {
    for met_at_war in [false, true] {
        let (mut game, center) = controlled_game(91_005);
        game.players[1].is_minor = true;
        game.found_city_for(1, center, Some("Sight State".to_string()));
        for seat in [0, 1] {
            game.players[seat].met.clear();
        }
        if met_at_war {
            game.at_war.insert(pair(0, 1));
        }
        game.record_contact(0, 1);
        game.at_war.insert(pair(0, 1));
        game.at_war.remove(&pair(0, 1));
        game.players[0].envoys = vec![(1, 5)];
        assert_eq!(game.suzerain_of(1), Some(0));
        assert_eq!(game.players[0].met_at_war.contains(&1), met_at_war);
        assert_eq!(game.player_can_see(0, center), !met_at_war);
    }
}

/// A City Center lifts whoever looks out from it to a Hill's height and hides
/// nothing behind it: past one on flat ground a scout sees two tiles, past one
/// on Hills it does not, and from one on Hills no Mountain is seen over.
#[test]
fn a_city_center_is_a_viewpoint_and_not_cover() {
    let (mut game, center) = controlled_game(91_006);
    let scout_at = center;
    let middle = along(&game, center, 1);
    let behind = along(&game, center, 2);
    let scout = game.spawn_unit("scout", 0, scout_at);
    game.found_city_for(1, middle, Some("In The Way".to_string()));
    let sees = |game: &Game| game.unit_visible_tiles(scout).contains(&behind);
    assert!(sees(&game), "a flat City Center is no cover");
    game.map.tiles.get_mut(&middle).unwrap().hills = true;
    assert!(!sees(&game), "the Hill under it still is");

    game.map.tiles.get_mut(&middle).unwrap().hills = false;
    game.relocate(scout, middle);
    let over = along(&game, center, 2);
    let beyond = along(&game, center, 3);
    let past = |game: &Game| game.unit_visible_tiles(scout).contains(&beyond);
    game.map.tiles.get_mut(&over).unwrap().hills = true;
    assert!(past(&game), "from a flat City Center one looks over a Hill");
    game.map.tiles.get_mut(&over).unwrap().feature = Some(crate::name!("forest"));
    assert!(!past(&game), "but not over a wooded one");
    game.map.tiles.get_mut(&middle).unwrap().hills = true;
    assert!(!past(&game), "nor from a City Center on Hills");
}

#[test]
fn active_emergency_members_share_live_sight_not_only_map_memory() {
    let (mut game, center) = controlled_game(91_006);
    let unit = game.spawn_unit("warrior", 1, center);
    game.active_emergencies.push(Emergency {
        id: 1,
        kind: "military".to_string(),
        target: 0,
        city: 0,
        original_owner: 0,
        members: BTreeSet::from([0, 1]),
        contributions: BTreeMap::new(),
        started: game.turn,
        ends: game.turn + 30,
        religion: None,
        turns_held: 0,
    });

    assert!(game.player_visibility(0).contains(&center));
    assert!(crate::obs::observation(&game, 0)["units"]
        .as_array()
        .unwrap()
        .iter()
        .any(|known| known["id"] == unit));

    game.turn += 30;
    assert!(!game.player_visibility(0).contains(&center));
}

#[test]
fn defensible_districts_have_their_stock_visibility_elevation() {
    let (mut game, origin) = controlled_game(91_007);
    let district = along(&game, origin, 1);
    let target = along(&game, origin, 2);
    game.found_city_for(1, district, Some("High Walls".to_string()));
    let warrior = game.spawn_unit("warrior", 0, origin);

    assert!(game.unit_visible_tiles(warrior).contains(&district));
    assert!(
        game.unit_visible_tiles(warrior).contains(&target),
        "a City Center is no taller than the ground it stands on"
    );
    game.map.tiles.get_mut(&district).unwrap().hills = true;
    assert!(
        !game.unit_visible_tiles(warrior).contains(&target),
        "a Hill hides what is behind it, city or not"
    );
    game.map.tiles.get_mut(&origin).unwrap().hills = true;
    assert!(
        game.unit_visible_tiles(warrior).contains(&target),
        "a Hill supplies the matching vantage level"
    );
}

#[test]
fn indirect_fire_still_requires_a_current_friendly_spotter() {
    let (mut game, origin) = controlled_game(91_008);
    let blocker = along(&game, origin, 1);
    let target = along(&game, origin, 3);
    game.map.tiles.get_mut(&blocker).unwrap().terrain = crate::name!("mountain");
    let artillery = game.spawn_unit("rocket_artillery", 0, origin);
    game.spawn_unit("warrior", 1, target);
    game.at_war.insert(pair(0, 1));
    let attack = Action::Ranged {
        unit: artillery,
        target,
    };

    assert!(!game.player_visibility(0).contains(&target));
    assert!(!game.legal_actions(0).contains(&attack));
    assert_eq!(
        game.apply(0, &attack),
        Err("target is not visible".to_string())
    );

    let spotter = game
        .nbrs(target)
        .into_iter()
        .find(|position| *position != along(&game, origin, 2))
        .unwrap();
    game.spawn_unit("warrior", 0, spotter);
    assert!(game.player_visibility(0).contains(&target));
    assert!(game.legal_actions(0).contains(&attack));
}

#[test]
fn fresh_sight_matches_the_ordered_difference_across_words_and_map_shapes() {
    use crate::world::WorldMap;

    for map in [
        WorldMap::new(16, 8),
        WorldMap::arena(25, 11),
        WorldMap::mobius(15, 9),
        WorldMap::globe(5),
    ] {
        let grid = &map.tiles;
        let mut sparse = TileBits::default();
        for index in (0..grid.len()).step_by(5).chain([62, 63, 64, 65, 127, 128]) {
            sparse.insert(index);
        }
        let sets = [
            TileBits::default(),
            TileBits::all(64),
            sparse,
            TileBits::all(grid.len()),
            TileBits::all(grid.len() + 64),
        ];
        for sight in &sets {
            for covered in std::iter::once(None).chain(sets.iter().map(Some)) {
                let reference: BTreeSet<_> = grid
                    .values()
                    .enumerate()
                    .filter(|(index, _)| {
                        sight.contains(*index) && covered.is_none_or(|seen| !seen.contains(*index))
                    })
                    .map(|(_, tile)| tile.pos)
                    .collect();
                assert!(grid.positions_except(sight, covered).eq(reference));
            }
        }
    }
}

#[test]
fn whole_map_sight_marks_only_real_tiles_across_a_rewrite_and_new_turn() {
    let (mut game, center) = controlled_game(63_702);
    game.map_script = MapScript::Battlefield;
    game.tactics.fog = false;
    game.track_fog_memory = true;
    let entire: BTreeSet<_> = game.map.tiles.keys().copied().collect();
    assert!(!entire.len().is_multiple_of(64));
    game.refresh_player_visibility(0);
    assert_eq!(game.players[0].turn_visible, entire);

    game.map.tiles.get_mut(&center).unwrap().road = 1;
    game.turn += 1;
    game.refresh_player_visibility(0);
    let memory = &game.players[0].remembered_tiles;
    assert_eq!(memory[&center].tile.road, 1);
    assert!(entire.iter().all(|pos| memory.seen_turn(pos) == game.turn));
    assert_eq!(game.players[0].turn_visible, entire);
}

/// The turn's sight union adds only the hexes its bits say it lacks. It must
/// still be every sight of the turn, and the bits must follow the set when
/// something else edits it: End Turn's clear, or a hand edit.
#[test]
fn turn_sight_union_holds_every_sight_through_clears_and_edits() {
    let (mut game, origin) = controlled_game(91_005);
    let scout = game.spawn_unit("warrior", 0, origin);
    let bits_say = |game: &Game| -> BTreeSet<Pos> {
        let held = &game.players[0].turn_visible_bits;
        assert_eq!(held.len, game.players[0].turn_visible.len());
        game.map.tiles.positions(&held.bits).collect()
    };
    // The sight the board had when it was set up is in the union already.
    let mut every_sight = game.players[0].turn_visible.clone();
    for step in [0, 2, 4, 6, 3] {
        game.units.get_mut(&scout).unwrap().pos = along(&game, origin, step);
        game.refresh_player_visibility(0);
        every_sight.extend(game.player_visibility(0));
        assert_eq!(game.players[0].turn_visible, every_sight, "step {step}");
        assert_eq!(bits_say(&game), every_sight, "step {step}");
    }

    let in_sight = game.player_visibility(0);
    let taken = *in_sight.iter().next().unwrap();
    game.players[0].turn_visible.remove(&taken);
    game.refresh_player_visibility(0);
    assert!(
        game.players[0].turn_visible.contains(&taken),
        "a hex edited out of the union while in sight comes back"
    );
    assert_eq!(bits_say(&game), game.players[0].turn_visible);

    game.players[0].turn_visible.clear();
    game.refresh_player_visibility(0);
    assert_eq!(
        game.players[0].turn_visible, in_sight,
        "after a clear the union starts again from the current sight"
    );
    assert_eq!(bits_say(&game), in_sight);
}

#[test]
fn shared_exploration_keeps_the_newest_memory_without_copying_units() {
    let (mut game, position) = controlled_game(91_004);
    game.turn = 1;
    game.map.tiles.get_mut(&position).unwrap().improvement = Some(crate::name!("farm"));
    game.reveal(0, position, 0);

    game.turn = 2;
    game.map.tiles.get_mut(&position).unwrap().improvement = Some(crate::name!("mine"));
    game.reveal(1, position, 0);
    let hidden_unit = game.spawn_unit("warrior", 1, position);
    game.remove_unit(hidden_unit);

    game.share_visibility_memories(&[0, 1]);
    let shared = &game.players[0].remembered_tiles[&position];
    assert_eq!(shared.seen_turn, 2);
    assert_eq!(shared.tile.improvement.as_deref(), Some("mine"));
    assert!(
        game.units.is_empty(),
        "map memory never contains unit state"
    );
}

/// Members end up knowing what the plain way gives them: pool everything any
/// of them knows, then hand all of it to each.
#[test]
fn pooled_maps_hold_what_everyone_knows_newest_first() {
    let improvements = ["farm", "mine", "camp"];
    let mut rng = crate::rng::Rng::new(20_261_225);
    let mut pick = |upto: usize| rng.randint(0, upto as i32 - 1) as usize;
    let (mut restamped, mut told) = (0, 0);
    for round in 0..40u64 {
        let mut game = Game::new_full(4, 26, 16, 91_100 + round, 250, 0, false);
        let tiles: Vec<Tile> = game.map.tiles.values().cloned().collect();
        let mut sites = tiles.iter().filter(|tile| {
            let terrain = &game.rules.terrains[&tile.terrain];
            !terrain.water && terrain.passable
        });
        let sites: Vec<Pos> = (0..3)
            .filter_map(|_| sites.nth(25))
            .map(|t| t.pos)
            .collect();
        let cities: Vec<u32> = sites
            .iter()
            .map(|&pos| game.found_city_for(3, pos, None))
            .collect();
        for seat in 0..3 {
            let everything = game.player_visibility(seat);
            for city in &cities {
                if pick(3) > 0 {
                    let mut seen =
                        game.remember_city_for_viewer(&game.cities[city], seat, &everything);
                    seen.seen_turn = pick(4) as u32;
                    seen.pop = pick(9) as i32;
                    game.players[seat].remembered_cities.insert(*city, seen);
                }
            }
            for tile in &tiles {
                if pick(3) == 0 {
                    continue;
                }
                let mut tile = *tile;
                if pick(4) == 0 {
                    tile.improvement = Some(Name::new(improvements[pick(3)]));
                }
                let seen = pick(5) as u32;
                let memory = RememberedTile {
                    tile,
                    owner: (pick(8) == 0).then(|| pick(4)),
                    seen_turn: seen,
                };
                let player = &mut game.players[seat];
                player.explored.insert(tile.pos);
                player.remembered_tiles.remember(tile.pos, memory, seen);
            }
        }
        let members: &[usize] = [&[0, 1][..], &[1, 0], &[0, 1, 2], &[2, 0, 1]][round as usize % 4];
        let mut pooled: BTreeMap<Pos, (RememberedTile, u32)> = BTreeMap::new();
        let mut towns: BTreeMap<u32, RememberedCity> = BTreeMap::new();
        let mut explored: BTreeSet<Pos> = BTreeSet::new();
        for &member in members {
            let seat = &game.players[member];
            explored.extend(seat.explored.iter());
            for (pos, tile) in seat.remembered_tiles.iter() {
                let seen = seat.remembered_tiles.seen_turn(pos);
                if pooled.get(pos).is_none_or(|(_, old)| seen > *old) {
                    pooled.insert(*pos, (*tile, seen));
                }
            }
            for (id, town) in &seat.remembered_cities {
                if towns
                    .get(id)
                    .is_none_or(|old| town.seen_turn > old.seen_turn)
                {
                    towns.insert(*id, town.clone());
                }
            }
        }
        let before = game.clone();
        game.share_visibility_memories(members);
        for (seat, was) in before.players.iter().enumerate() {
            let now = &game.players[seat];
            if !members.contains(&seat) {
                assert!(now.remembered_tiles == was.remembered_tiles);
                assert_eq!(now.explored, was.explored);
                continue;
            }
            assert_eq!(now.explored.to_btree(), explored, "round {round}");
            assert_eq!(now.remembered_tiles.len(), pooled.len());
            for (pos, (tile, seen)) in &pooled {
                // Its own sighting stands against one no newer.
                let own = was.remembered_tiles.get(pos);
                let own_seen = was.remembered_tiles.seen_turn(pos);
                let keeps = own.filter(|_| own_seen >= *seen);
                let (tile, seen) = keeps.map_or((tile, *seen), |own| (own, own_seen));
                let known = &now.remembered_tiles[pos];
                assert_eq!(known.owner, tile.owner, "round {round}, {pos:?}");
                assert!(known.tile == tile.tile, "round {round}, {pos:?}");
                assert_eq!(now.remembered_tiles.seen_turn(pos), seen);
                if keeps.is_none() {
                    let same =
                        own.is_some_and(|own| own.tile == tile.tile && own.owner == tile.owner);
                    restamped += usize::from(same);
                    told += usize::from(!same);
                }
            }
            for (id, town) in &towns {
                let own = was.remembered_cities.get(id);
                let kept = own.filter(|own| own.seen_turn >= town.seen_turn);
                assert!(now.remembered_cities[id] == *kept.unwrap_or(town));
            }
            assert_eq!(now.remembered_cities.len(), towns.len());
        }
    }
    assert!(restamped > 1_000 && told > 1_000, "{restamped} {told}");
}

#[test]
fn fog_uses_last_seen_tiles_and_cities_and_never_remembers_units() {
    let (mut game, origin) = controlled_game(91_003);
    let remembered_position = along(&game, origin, 2);
    let city_position = along(&game, origin, -2);
    game.map
        .tiles
        .get_mut(&remembered_position)
        .unwrap()
        .improvement = Some(crate::name!("farm"));
    let scout = game.spawn_unit("warrior", 0, origin);
    let enemy = game.spawn_unit("warrior", 1, remembered_position);
    let city = game.found_city_for(1, city_position, Some("Last Seen".to_string()));
    game.cities.get_mut(&city).unwrap().pop = 4;
    game.refresh_player_visibility(0);

    let visible = crate::obs::observation(&game, 0);
    assert_eq!(
        observed_tile(&visible, remembered_position)["improvement"],
        "farm"
    );
    // Appeal is read off the tile's *current* neighbours, so it is reported
    // for what a player can see and withheld from what they only remember.
    assert!(observed_tile(&visible, remembered_position)["appeal"].is_i64());
    assert!(visible["units"]
        .as_array()
        .unwrap()
        .iter()
        .any(|unit| unit["id"] == enemy));
    assert_eq!(
        visible["cities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|known| known["id"] == city)
            .unwrap()["pop"],
        4
    );

    game.remove_unit(scout);
    game.map
        .tiles
        .get_mut(&remembered_position)
        .unwrap()
        .improvement = Some(crate::name!("mine"));
    game.units.get_mut(&enemy).unwrap().hp = 41;
    game.cities.get_mut(&city).unwrap().pop = 9;
    game.cities.get_mut(&city).unwrap().name = "Changed Under Fog".to_string();

    let held = crate::obs::observation(&game, 0);
    assert!(!game.player_visibility(0).contains(&remembered_position));
    assert!(!held["visible"]
        .as_array()
        .unwrap()
        .contains(&json!([remembered_position.0, remembered_position.1])));
    assert!(held["turn_visible"]
        .as_array()
        .unwrap()
        .contains(&json!([remembered_position.0, remembered_position.1])));
    assert_eq!(
        observed_tile(&held, remembered_position)["improvement"],
        "farm",
        "turn visibility holds the last frame rather than leaking a change under fog"
    );
    let held_enemy = held["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|unit| unit["id"] == enemy)
        .expect("the last-seen enemy remains on its turn-visible tile");
    assert_eq!(
        held_enemy["hp"], 100,
        "a turn contact is a last-seen snapshot, not its changing hidden state"
    );
    let held_city = held["cities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|known| known["id"] == city)
        .unwrap();
    assert_eq!(held_city["name"], "Last Seen");
    assert_eq!(held_city["pop"], 4);

    game.apply(0, &Action::EndTurn).unwrap();
    let fogged = crate::obs::observation(&game, 0);
    assert!(!game.player_visibility(0).contains(&remembered_position));
    assert!(!fogged["turn_visible"]
        .as_array()
        .unwrap()
        .contains(&json!([remembered_position.0, remembered_position.1])));
    assert_eq!(
        observed_tile(&fogged, remembered_position)["improvement"],
        "farm"
    );
    assert!(observed_tile(&fogged, remembered_position)["appeal"].is_null());
    assert!(!fogged["units"]
        .as_array()
        .unwrap()
        .iter()
        .any(|unit| unit["id"] == enemy));
    let remembered_city = fogged["cities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|known| known["id"] == city)
        .unwrap();
    assert_eq!(remembered_city["name"], "Last Seen");
    assert_eq!(remembered_city["pop"], 4);

    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let restored_fog = crate::obs::observation(&restored, 0);
    assert_eq!(
        observed_tile(&restored_fog, remembered_position)["improvement"],
        "farm",
        "serialized memory must not refresh a fogged tile while loading"
    );

    restored.spawn_unit("warrior", 0, origin);
    let revealed = crate::obs::observation(&restored, 0);
    assert_eq!(
        observed_tile(&revealed, remembered_position)["improvement"],
        "mine"
    );
    assert!(revealed["units"]
        .as_array()
        .unwrap()
        .iter()
        .any(|unit| unit["id"] == enemy));
    let revealed_city = revealed["cities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|known| known["id"] == city)
        .unwrap();
    assert_eq!(revealed_city["name"], "Changed Under Fog");
    assert_eq!(
        revealed_city["pop"], restored.cities[&city].pop,
        "seeing the city again reveals its post-turn live population"
    );
}

#[test]
fn fog_learns_a_city_founded_on_previously_explored_ground() {
    let (mut game, origin) = controlled_game(91_011);
    let explored_position = along(&game, origin, 2);
    let unexplored_position = along(&game, origin, -2);

    // This is historical map knowledge, not current sight.  A later settlement
    // at this plot must reach the map just as it does in Civilization VI, while
    // a settlement where the player has never explored must remain hidden.
    game.reveal(0, explored_position, 0);
    assert!(game.players[0].explored.contains(&explored_position));
    assert!(!game.player_visibility(0).contains(&explored_position));

    let known_city = game.found_city_for(1, explored_position, Some("New Horizon".to_string()));
    let hidden_city = game.found_city_for(1, unexplored_position, Some("Still Hidden".to_string()));
    game.refresh_player_visibility(0);

    let observation = crate::obs::observation(&game, 0);
    let cities = observation["cities"].as_array().expect("a city list");
    assert!(
        cities.iter().any(|city| city["id"] == known_city),
        "a city founded on explored ground must appear through fog"
    );
    assert!(
        !cities.iter().any(|city| city["id"] == hidden_city),
        "a city founded on unexplored ground must stay hidden"
    );
}

#[test]
fn moving_sight_updates_the_live_perimeter_but_holds_contacts_until_player_end_turn() {
    let (mut game, origin) = controlled_game(91_010);
    let trailing = along(&game, origin, -2);
    let step = along(&game, origin, 1);
    let scout = game.spawn_unit("warrior", 0, origin);
    let enemy = game.spawn_unit("warrior", 1, trailing);
    game.refresh_all_visibility();
    assert!(game.player_visibility(0).contains(&trailing));

    game.apply(
        0,
        &Action::Move {
            unit: scout,
            to: step,
        },
    )
    .unwrap();
    assert!(
        !game.player_visibility(0).contains(&trailing),
        "the exact current sight perimeter follows the moving unit"
    );
    let held = crate::obs::observation(&game, 0);
    assert!(!held["visible"]
        .as_array()
        .unwrap()
        .contains(&json!([trailing.0, trailing.1])));
    assert!(held["turn_visible"]
        .as_array()
        .unwrap()
        .contains(&json!([trailing.0, trailing.1])));
    assert!(held["units"]
        .as_array()
        .unwrap()
        .iter()
        .any(|unit| unit["id"] == enemy));

    let world_turn = game.turn;
    game.apply(0, &Action::EndTurn).unwrap();
    assert_eq!(
        game.turn, world_turn,
        "turn memory expires at the player's boundary before the world turn wraps"
    );
    let remembered = crate::obs::observation(&game, 0);
    assert!(!remembered["turn_visible"]
        .as_array()
        .unwrap()
        .contains(&json!([trailing.0, trailing.1])));
    assert!(!remembered["units"]
        .as_array()
        .unwrap()
        .iter()
        .any(|unit| unit["id"] == enemy));
}

#[test]
fn first_major_to_meet_a_city_state_receives_its_automatic_envoy() {
    let mut game = Game::new_full(2, 28, 18, 91_031, 120, 1, false);
    let city_state = game
        .players
        .iter()
        .find(|player| player.is_city_state())
        .map(|player| player.id)
        .expect("the fixture seats one city-state");
    let free_before = game.players[1].envoys_free;

    game.record_contact(1, city_state);
    assert_eq!(game.envoys_at(1, city_state), 1);
    assert_eq!(
        game.players[1].envoys_free, free_before,
        "first discovery places the envoy at the city-state rather than adding a free stock"
    );

    // Discovery remains a world fact after the discoverer is eliminated;
    // a later civilization does not become "first" retroactively.
    game.players[1].alive = false;
    game.record_contact(0, city_state);
    assert_eq!(
        game.envoys_at(0, city_state),
        0,
        "a later visitor must not receive the first-discovery envoy"
    );
    assert_eq!(game.envoys_at(1, city_state), 1);
}

#[test]
fn popping_a_village_counts_in_the_player_counters() {
    let mut game = Game::new_full(2, 28, 18, 91_032, 120, 0, false);
    let unit = game
        .units
        .iter()
        .find(|(_, unit)| unit.owner == 0)
        .map(|(id, _)| *id)
        .expect("player 0 starts with a unit");
    let pos = game.units[&unit].pos;

    game.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("goody_hut"));
    game.maybe_goody_hut(unit);
    assert_eq!(
        game.players[0].counters.get("goody_huts_claimed"),
        Some(&1),
        "a popped tribal village must be tallied even outside the Ancient era"
    );
    assert!(game.map.get(pos).unwrap().improvement.is_none());

    game.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("meteor_goody"));
    game.maybe_goody_hut(unit);
    assert_eq!(
        game.players[0].counters.get("meteor_goodies_claimed"),
        Some(&1)
    );
    assert_eq!(game.players[0].counters.get("goody_huts_claimed"), Some(&1));
}

#[test]
fn browser_lights_turn_memory_but_traces_only_exact_current_sight() {
    const INDEX: &str = include_str!("../../web/assets/app.js");
    assert!(INDEX.contains("function drawFlatVisibilityPerimeter(tiles, visible)"));
    assert!(INDEX.contains("function drawPlanetVisibilityPerimeter(cells, visible)"));
    assert!(INDEX.contains("tileSightVisible = new Set(state.visible.map(key));"));
    assert!(INDEX.contains(
        "tileSightTurn = state.turn_visible ? new Set(state.turn_visible.map(key)) : tileSightVisible;"
    ));
    assert!(INDEX.contains("const {visible, turnVisible: visSet} = tileSight();"));
    assert!(INDEX.contains("drawPlanetVisibilityPerimeter(cells, visible);"));
    assert!(INDEX.contains("drawFlatVisibilityPerimeter(tiles, visible);"));
}

#[test]
fn deferred_ai_visibility_publishes_the_same_seat_boundary_state() {
    let (mut immediate, origin) = controlled_game(91_009);
    let scout = immediate.spawn_unit("scout", 0, origin);
    let first = along(&immediate, origin, 1);
    let second = along(&immediate, origin, 2);
    let enemy = along(&immediate, origin, 4);
    immediate.spawn_unit("warrior", 1, enemy);
    immediate.refresh_all_visibility();
    let mut deferred = immediate.clone();
    let mut parallel = immediate.clone();

    let play = |game: &mut Game| {
        game.apply(
            0,
            &Action::Move {
                unit: scout,
                to: first,
            },
        )
        .unwrap();
        game.apply(
            0,
            &Action::Move {
                unit: scout,
                to: second,
            },
        )
        .unwrap();
        game.apply(0, &Action::EndTurn).unwrap();
    };
    play(&mut immediate);
    deferred.with_deferred_visibility(play);
    let pool = WorkPool::new(4);
    parallel.visibility_batch.depth += 1;
    play(&mut parallel);
    parallel.visibility_batch.depth -= 1;
    assert!(parallel.visibility_batch.refresh_all);
    parallel.visibility_batch.refresh_all = false;
    parallel.visibility_batch.refresh_teams.clear();
    parallel.refresh_all_visibility_parallel(&pool);

    assert_eq!(
        serde_json::to_value(&deferred).unwrap(),
        serde_json::to_value(&immediate).unwrap(),
        "coalescing may change when visibility is derived, never the game or fog memory published at the seat boundary"
    );
    assert_eq!(
        serde_json::to_value(&parallel).unwrap(),
        serde_json::to_value(&immediate).unwrap(),
        "parallel sight computation must publish the same game and fog memory"
    );
    for pid in 0..immediate.players.len() {
        assert_eq!(
            crate::obs::observation(&deferred, pid),
            crate::obs::observation(&immediate, pid),
            "seat {pid} must receive the same observation"
        );
        assert_eq!(
            crate::obs::observation(&parallel, pid),
            crate::obs::observation(&immediate, pid),
            "parallel visibility must publish seat {pid}'s exact observation"
        );
    }
}

#[test]
fn speculative_clones_share_valid_sight_work_and_keep_rules_state() {
    let (mut game, origin) = controlled_game(91_011);
    let scout = game.spawn_unit("scout", 0, origin);
    let _ = game.unit_visible_tiles(scout);
    assert!(
        !game.vision.borrow().entries.by_unit.is_empty(),
        "the control world should have a populated unit-vision cache"
    );
    let _ = game.wonder_built("pyramids");
    assert!(
        game.vision.borrow().built_wonders.is_some(),
        "the control world should also have its independent production catalog"
    );

    let source_explored = game.players[0].explored.len();
    let mut branch = game.speculative_clone();
    assert!(
        Arc::ptr_eq(
            &game.vision.borrow().entries,
            &branch.vision.borrow().entries
        ),
        "a clone should borrow immutable sight rays until a changed source misses its key"
    );
    assert!(
        !branch.vision.borrow().entries.by_unit.is_empty(),
        "the branch should retain the source ray table rather than begin cold"
    );
    assert!(
        branch.vision.borrow().built_wonders.is_none(),
        "only immutable sight rays cross into the speculative branch"
    );
    assert!(!branch.track_fog_memory);
    assert!(!branch.track_war_ledger);
    assert!(branch.visibility_suppressed);
    assert_eq!(branch.units.len(), game.units.len());
    assert_eq!(branch.cities.len(), game.cities.len());

    let explored = branch.players[0].explored.len();
    branch.spawn_unit("warrior", 0, along(&branch, origin, 1));
    assert_eq!(
        branch.players[0].explored.len(),
        explored,
        "a disposable branch does not copy or grow fog exploration"
    );
    assert_eq!(
        game.players[0].explored.len(),
        source_explored,
        "the branch's observer-only work must not leak to its source"
    );
}

/// A seat's turn memory is refreshed behind every action. A contact still in
/// sight that has changed since the last refresh is recorded again, and one
/// that has not changed keeps the record it already has.
#[test]
fn a_contact_that_changes_in_sight_is_recorded_again() {
    let (mut game, origin) = controlled_game(91_005);
    game.set_fog_memory(true);
    let near = along(&game, origin, 1);
    let far = along(&game, origin, 2);
    game.spawn_unit("warrior", 0, origin);
    let steady = game.spawn_unit("warrior", 1, near);
    let wounded = game.spawn_unit("warrior", 1, far);
    game.refresh_player_visibility(0);
    let recorded = |game: &Game, id: u32| game.players[0].turn_units.get(&id).cloned();
    assert!(recorded(&game, steady).as_ref() == Some(&game.units[&steady]));
    assert!(recorded(&game, wounded).as_ref() == Some(&game.units[&wounded]));

    game.units.get_mut(&wounded).unwrap().hp = 37;
    game.refresh_player_visibility(0);
    assert_eq!(recorded(&game, wounded).map(|unit| unit.hp), Some(37));
    assert!(recorded(&game, steady).as_ref() == Some(&game.units[&steady]));
    assert_eq!(game.players[0].turn_units.len(), 2);
}

/// A pass that looks at every unit leaves a stamp, and the passes after it look
/// at new ground alone. They used to do that until a contact changed after the
/// walker had left some ground, and then no pass of the turn did.
#[test]
fn a_walk_records_its_contacts_from_new_ground_alone() {
    let (mut game, origin) = controlled_game(91_005);
    game.set_fog_memory(true);
    game.current = 0;
    let first = along(&game, origin, 1);
    let behind = (game.nbrs(origin).into_iter())
        .find(|&pos| pos != first && game.map.get(pos).is_some())
        .unwrap();
    let ahead = along(&game, origin, 6);
    let walker = game.spawn_unit("warrior", 0, origin);
    let near = game.spawn_unit("warrior", 1, behind);
    let far = game.spawn_unit("warrior", 1, ahead);
    game.refresh_player_visibility(0);
    let (mut lost_the_near_one, mut met_the_far_one) = (false, false);
    for (step, at) in [0, 1, 2, 3, 4, 3, 4, 2, 0, 1].into_iter().enumerate() {
        game.relocate(walker, along(&game, origin, at));
        if step == 5 {
            game.units.update_in_place(&far, |unit| unit.hp = 60);
        }
        game.refresh_player_visibility(0);
        let seen = game.player_visibility(0);
        lost_the_near_one |= !seen.contains(&behind);
        met_the_far_one |= seen.contains(&ahead);

        let mut anew = game.clone();
        anew.forget_last_snapshot_of(0);
        anew.refresh_player_visibility(0);
        let (kept, fresh) = (&game.players[0], &anew.players[0]);
        assert!(kept.turn_units == fresh.turn_units, "step {step}");
        assert_eq!(kept.turn_visible, fresh.turn_visible, "step {step}");
        assert!(kept.turn_units.contains_key(&near), "step {step}");
        let under = &game.remembered_under[0];
        assert_ne!(under.turn_vis_flags, 0, "step {step} left no stamp");
        assert_eq!(under.turn_vis_turn, game.turn);
    }
    assert!(lost_the_near_one && met_the_far_one);
    assert_eq!(game.players[0].turn_units[&far].hp, 60);
}

/// The attacker that dies takes its sight with it. What it did to the unit it
/// struck is still what the seat last saw: the page drew a Warrior at 71 that
/// the blow had left at 49.
#[test]
fn a_fatal_attack_is_remembered_with_the_damage_it_did() {
    let (mut game, origin) = controlled_game(91_007);
    game.set_fog_memory(true);
    let near = along(&game, origin, 1);
    let attacker = game.spawn_unit("warrior", 0, origin);
    let struck = game.spawn_unit("warrior", 1, near);
    game.units.get_mut(&attacker).unwrap().hp = 1;
    game.at_war.insert((0, 1));
    game.current = 0;
    game.refresh_player_visibility(0);
    game.apply(
        0,
        &Action::Attack {
            unit: attacker,
            target: near,
        },
    )
    .expect("the attack is legal");
    assert!(!game.units.contains_key(&attacker));
    let left = game.units[&struck].hp;
    assert!(left < 100, "the blow landed");
    assert!(!game.player_visibility(0).contains(&near));
    assert_eq!(game.players[0].turn_units[&struck].hp, left);
}

/// A City Center's vantage raises what a viewer standing there sees, not how
/// tall the tile stands to anyone else. The host refused every range-2 shot a
/// flat archer took at a Hills city across a Hills tile (`can_start=false`),
/// and in 60 live Deity games it showed no such city to a lone unit on flat
/// ground (0 of 105).
#[test]
fn a_hills_city_behind_a_hill_is_neither_seen_nor_shot_from_flat_ground() {
    let (mut game, origin) = controlled_game(91_013);
    let blocker = along(&game, origin, 1);
    let target = along(&game, origin, 2);
    game.map.tiles.get_mut(&blocker).unwrap().hills = true;
    game.map.tiles.get_mut(&target).unwrap().hills = true;
    game.found_city_for(1, target, None);
    let archer = game.spawn_unit("archer", 0, origin);

    assert!(
        !game.unit_visible_tiles(archer).contains(&target),
        "a City Center on Hills stands no taller than the Hill before it"
    );
    assert!(
        !game.unit_has_line_of_sight(archer, target),
        "a flat shooter has no corridor over the Hill to a Hills city"
    );
    game.map.tiles.get_mut(&origin).unwrap().hills = true;
    assert!(
        game.unit_has_line_of_sight(archer, target),
        "a Hill supplies the matching vantage to shoot from"
    );
}

/// `map_vision_geometry_stamp` refolds only the tiles the grid's write log
/// names (`MapGeometry`). After a write it must answer what a fresh fold of
/// the same map answers; a write to a field no sight ray reads must leave it
/// where it was; and undoing a write must give the first stamp back.
#[test]
fn kept_map_geometry_answers_what_a_fresh_fold_does() {
    let (mut game, center) = controlled_game(63_200);
    let first = game.map_vision_geometry_stamp();
    game.map.tiles.get_mut(&center).unwrap().road = 1;
    assert_eq!(
        game.map_vision_geometry_stamp(),
        first,
        "a road changes no sight ray"
    );
    game.map.tiles.get_mut(&center).unwrap().feature = Some(crate::name!("forest"));
    let wooded = game.map_vision_geometry_stamp();
    assert_ne!(wooded, first, "woods stand in a sight ray's way");
    let fresh = game.clone();
    *fresh.vision_frames.map_geometry.borrow_mut() = None;
    assert_eq!(
        fresh.map_vision_geometry_stamp(),
        wooded,
        "the kept per-tile sum is the fold of the whole map"
    );
    game.map.tiles.get_mut(&center).unwrap().feature = None;
    assert_eq!(
        game.map_vision_geometry_stamp(),
        first,
        "undoing the write gives the first stamp back"
    );
}

/// A board that starts from kept ground has what a sight ray reads of it, and folds
/// its own writes from there.
#[test]
fn a_board_opened_on_kept_ground_has_its_geometry() {
    let (mut ground, center) = controlled_game(63_201);
    ground.close_ground();
    let first = ground.map_vision_geometry_stamp();
    let (mut board, since) = ground.open_ground();
    let folded_at = |game: &Game| {
        let kept = game.vision_frames.map_geometry.borrow();
        kept.as_ref().map(|kept| kept.chain)
    };
    assert_eq!(folded_at(&board), Some(since));
    assert_eq!(board.map_vision_geometry_stamp(), first);
    board.map.tiles.get_mut(&center).unwrap().feature = Some(crate::name!("forest"));
    let wooded = board.map_vision_geometry_stamp();
    assert_ne!(wooded, first);
    ground.map.tiles.get_mut(&center).unwrap().feature = Some(crate::name!("forest"));
    assert_eq!(ground.map_vision_geometry_stamp(), wooded);
}

/// The roster keeps its half of `memory_world_stamp` (`Cities::memory_stamp`)
/// until a city is next exposed mutably. A write to a city fact a remembered
/// city is drawn from must move the stamp, and putting it back must restore
/// it: the kept half is a function of the roster.
#[test]
fn memory_world_stamp_follows_a_city_write() {
    let (mut game, center) = controlled_game(63_300);
    let city = game.place_city(0, center, None);
    let first = game.memory_world_stamp();
    assert_eq!(game.memory_world_stamp(), first, "nothing was written");
    game.cities.get_mut(&city).unwrap().pop += 1;
    let grown = game.memory_world_stamp();
    assert_ne!(
        grown, first,
        "a city's population is part of what is remembered"
    );
    game.cities.get_mut(&city).unwrap().pop -= 1;
    assert_eq!(
        game.memory_world_stamp(),
        first,
        "the same roster gives the same stamp"
    );
}

#[test]
fn a_capture_updates_remembered_ownership_without_a_map_write() {
    let (mut game, center) = controlled_game(63_301);
    game.track_fog_memory = true;
    let city = game.place_city(0, center, None);
    game.reveal(0, center, 0);
    game.reveal(1, center, 0);
    let owners = |g: &Game| [0, 1].map(|p| g.players[p].remembered_tiles[&center].owner);
    assert_eq!(owners(&game), [Some(0), Some(0)]);
    let before = game.cities.location_stamp();
    let mut captured = game.clone();
    captured.cities.get_mut(&city).unwrap().owner = 1;
    captured.reveal(1, center, 0);
    assert_eq!(owners(&captured), [Some(0), Some(1)]);
    assert_ne!(captured.cities.location_stamp(), before);
    captured.reveal(0, center, 0);
    assert_eq!(owners(&captured), [Some(1), Some(1)]);
    assert_eq!(owners(&game), [Some(0), Some(0)]);
    std::mem::swap(&mut captured.cities, &mut game.cities);
    captured.reveal(0, center, 0);
    assert_eq!(owners(&captured), [Some(0), Some(1)]);
    assert_eq!(captured.cities.location_stamp(), before);
}

/// The per-unit ray cache is keyed by sight geometry (`Game::height_field`).
/// A unit that has not moved keeps its ray across a turn and a road anywhere,
/// and a change to what a ray reads still casts it again, to the answer an
/// empty cache gives.
#[test]
fn a_stationary_units_ray_outlives_a_turn_and_a_road() {
    let (mut game, center) = controlled_game(63_400);
    let scout = game.spawn_unit("scout", 0, center);
    let first = game.unit_visible_tiles(scout);
    let rays = Arc::clone(&game.vision.borrow().entries);

    game.turn += 1;
    let road = along(&game, center, 3);
    game.map.tiles.get_mut(&road).unwrap().road = 1;
    assert_eq!(game.unit_visible_tiles(scout), first);
    assert!(
        Arc::ptr_eq(&rays, &game.vision.borrow().entries),
        "neither the turn nor the road is part of a sight line"
    );

    let hill = along(&game, center, 1);
    game.map.tiles.get_mut(&hill).unwrap().hills = true;
    let behind_the_hill = game.unit_visible_tiles(scout);
    assert!(
        !Arc::ptr_eq(&rays, &game.vision.borrow().entries),
        "a hill stands in a sight line"
    );
    let fresh = game.clone();
    *fresh.vision.borrow_mut() = VisionCache::default();
    assert_eq!(behind_the_hill, fresh.unit_visible_tiles(scout));
}

/// A seat's sight from its borders, city-states and spies is kept per seat
/// (`Game::standing_sight`). A unit's move leaves it as it was; a border that
/// grows changes it, and the kept answer is then the one a fresh sweep gives.
#[test]
fn standing_sight_outlives_a_unit_move_and_follows_a_border() {
    let (mut game, center) = controlled_game(63_500);
    let city = game.place_city(0, center, None);
    let scout = game.spawn_unit("scout", 0, along(&game, center, 2));
    let mut heights = game.height_field();
    let first = game.standing_sight(&mut heights, 0);
    assert!(
        *first == game.standing_sight_uncached(&mut heights, 0),
        "the kept standing sight is a fresh sweep's"
    );

    game.relocate(scout, along(&game, center, 3));
    let mut heights = game.height_field();
    assert!(
        Arc::ptr_eq(&first, &game.standing_sight(&mut heights, 0)),
        "a unit's move is no part of a seat's standing sight"
    );

    let outside = along(&game, center, 4);
    game.cities
        .get_mut(&city)
        .unwrap()
        .owned_tiles
        .push(outside);
    let mut heights = game.height_field();
    let grown = game.standing_sight(&mut heights, 0);
    assert!(
        !Arc::ptr_eq(&first, &grown),
        "a border tile is a sight source"
    );
    assert!(
        *grown == game.standing_sight_uncached(&mut heights, 0),
        "the refreshed standing sight is a fresh sweep's"
    );
    let index = game.map.tiles.index_of(outside).unwrap();
    assert!(grown.contains(index), "the new border tile is in sight");
}

/// A unit that moves is revealed from its new tile at once (`Game::relocate`
/// → `Game::reveal`). The seat's sight rebuilt afterwards misses the unit's
/// own entry, because its position moved, and reads the ray the reveal cast
/// (`Game::rays_from`) instead of casting it again; that ray is what a fresh
/// cast gives.
#[test]
fn a_moved_units_sight_reads_the_ray_its_reveal_cast() {
    let (mut game, center) = controlled_game(63_600);
    game.place_city(0, center, None);
    let scout = game.spawn_unit("scout", 0, along(&game, center, 2));
    game.player_visibility(0);
    let to = along(&game, center, 3);
    game.relocate(scout, to);

    let mut heights = game.height_field();
    let at = RayAt {
        origin: to,
        radius: game.unit_sight(scout),
        viewer_height: game.see_from_level(to),
        see_through_woods: false,
        flying: false,
    };
    let revealed = game
        .vision
        .borrow_mut()
        .ray_at(heights.stamp, &at)
        .expect("the move's reveal is kept by where it was cast");
    game.player_visibility(0);
    {
        let cache = game.vision.borrow();
        let (_, seen) = cache.entries.by_unit.get(&scout).unwrap();
        assert!(
            Arc::ptr_eq(seen.bits(), revealed.bits()),
            "the scout's sight is the ray its reveal cast, not a second cast"
        );
    }
    assert!(
        **revealed.bits()
            == game.visible_tiles_from(&mut heights, to, at.radius, at.viewer_height, false, false),
        "the kept ray is a fresh cast's"
    );
}

/// A tile's memory does not age with the turn; only the day it was last seen
/// does (`MemoryUnder::turn`). The first refresh of a new turn marks
/// everything in sight seen on that turn without comparing the tiles nobody
/// wrote, and remembers a tile written since as it now is.
#[test]
fn a_new_turn_marks_sight_seen_and_remembers_only_what_changed() {
    let (mut game, center) = controlled_game(63_700);
    game.track_fog_memory = true;
    game.spawn_unit("warrior", 0, center);
    let near = along(&game, center, 1);
    game.turn = 3;
    game.refresh_player_visibility(0);
    assert_eq!(game.players[0].remembered_tiles.seen_turn(&near), 3);

    game.turn = 4;
    game.map.tiles.get_mut(&center).unwrap().improvement = Some(crate::name!("farm"));
    game.refresh_player_visibility(0);
    let memory = &game.players[0].remembered_tiles;
    assert_eq!(
        memory.seen_turn(&near),
        4,
        "a tile in sight is seen again on the new turn"
    );
    assert_eq!(memory.seen_turn(&center), 4);
    assert_eq!(
        memory[&center].tile.improvement.as_deref(),
        Some("farm"),
        "a tile written since is remembered as it now is"
    );
    assert!(memory[&near].tile == *game.map.get(near).unwrap());
}

/// What a turn's passes reconciled stays reconciled until written, whichever
/// pass covered it: a step's `reveal` covers only its ray, and the whole-sight
/// refresh after it must still see a hex written since an earlier pass.
#[test]
fn a_hex_written_after_an_earlier_pass_is_remembered_anew_after_a_reveal() {
    let (mut game, center) = controlled_game(63_701);
    game.track_fog_memory = true;
    game.spawn_unit("warrior", 0, center);
    let near = along(&game, center, 1);
    let far = along(&game, center, 2);
    game.turn = 3;
    game.refresh_player_visibility(0);
    assert!(game.players[0].remembered_tiles.contains_key(&far));

    // A ray that does not reach `far`, then a write there.
    game.reveal(0, center, 0);
    game.map.tiles.get_mut(&far).unwrap().improvement = Some(crate::name!("farm"));
    game.refresh_player_visibility(0);
    assert_eq!(
        game.players[0].remembered_tiles[&far]
            .tile
            .improvement
            .as_deref(),
        Some("farm"),
        "the write is seen though the last pass covered only the ray"
    );
    assert!(game.players[0].remembered_tiles[&near].tile == *game.map.get(near).unwrap());
    assert_eq!(game.players[0].remembered_tiles.seen_turn(&far), 3);
}

/// A border is read by sight only through the city's own tile list, so a
/// tile changing hands moves the ray geometry only where a district stands on
/// it: there `district_viewpoint_at` asks the owning city.
#[test]
fn a_border_moves_the_ray_geometry_only_under_a_district() {
    let (mut game, center) = controlled_game(63_702);
    let open = along(&game, center, 1);
    let first = game.map_vision_geometry_stamp();
    game.map.tiles.get_mut(&open).unwrap().owner_city = Some(7);
    assert_eq!(
        game.map_vision_geometry_stamp(),
        first,
        "no ray reads who owns an open tile"
    );
    game.map.tiles.get_mut(&open).unwrap().district = Some(crate::name!("encampment"));
    let district = game.map_vision_geometry_stamp();
    assert_ne!(district, first);
    game.map.tiles.get_mut(&open).unwrap().owner_city = Some(8);
    assert_ne!(
        game.map_vision_geometry_stamp(),
        district,
        "a district tile's city decides whether it stands to see from"
    );
}

/// For [`a_sight_geometry_change_keeps_only_the_rays_it_cannot_reach`]: every
/// ray asked again after one change at `changed` equals a fresh cast, the rays
/// beyond reach of it (with the margin) are the very rays kept, and the rays
/// that reach it were cast again. Returns how many of each it saw.
fn compare_kept_rays(
    game: &Game,
    before: &[(Pos, i32, Arc<TileBits>)],
    after: &[(Pos, i32, Arc<TileBits>)],
    changed: Pos,
    globe: bool,
) -> (usize, usize) {
    use super::vision_memo::RAY_KEEP_MARGIN;
    let mut heights = game.height_field();
    let (mut kept, mut recast) = (0, 0);
    for ((origin, radius, was), (_, _, now)) in before.iter().zip(after) {
        let height = game.see_from_level(*origin);
        let fresh = game.visible_tiles_from(&mut heights, *origin, *radius, height, false, false);
        assert!(
            **now == fresh,
            "globe {globe}: the ray from {origin:?} at {radius} differs from a fresh cast"
        );
        let distance = game.wdist(*origin, changed);
        if distance > radius + RAY_KEEP_MARGIN {
            assert!(
                Arc::ptr_eq(was, now),
                "globe {globe}: the ray from {origin:?} at {radius}, {distance} from the \
                 change, was cast again"
            );
            kept += 1;
        } else if distance <= *radius {
            assert!(
                !Arc::ptr_eq(was, now),
                "globe {globe}: the ray from {origin:?} at {radius} reaches the change and \
                 was kept"
            );
            recast += 1;
        }
    }
    (kept, recast)
}

/// ★★ A change of sight geometry keeps the rays it cannot reach.
///
/// Rays are cast over rugged ground, one tile's Hills are toggled, and the
/// same rays are asked for again. Every answer must equal a fresh cast; a ray
/// cast beyond reach of the changed tile (with the margin) must be the very
/// ray kept, and one whose reach covers it must have been cast again. The same
/// holds around a tile cleared for a city. The city itself, a change to the
/// cities' part of the stamp alone, keeps every ray but those of a viewer who
/// stands higher in it. On a cylinder and on a globe. A change to the rest of
/// the stamp (fog here) still drops every ray.
#[test]
fn a_sight_geometry_change_keeps_only_the_rays_it_cannot_reach() {
    for globe in [false, true] {
        let (mut game, _) = controlled_game(51_207);
        if globe {
            game.map = crate::world::WorldMap::globe(8);
        }
        let mut bits = 0x2545_F491_4F6C_DD1D_u64;
        let mut draw = move || {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            bits
        };
        for tile in game.map.tiles.values_mut() {
            match draw() % 6 {
                0 => tile.hills = true,
                1 => tile.feature = Some(crate::name!("forest")),
                2 => tile.terrain = crate::name!("mountain"),
                _ => {}
            }
        }
        let positions: Vec<Pos> = game.map.tiles.keys().copied().collect();
        let origins: Vec<Pos> = positions
            .iter()
            .copied()
            .step_by((positions.len() / 60).max(1))
            .take(60)
            .collect();
        let cast = |game: &Game| -> Vec<(Pos, i32, Arc<TileBits>)> {
            let mut heights = game.height_field();
            origins
                .iter()
                .flat_map(|origin| [2, 3].map(|radius| (*origin, radius)))
                .map(|(origin, radius)| {
                    let height = game.see_from_level(origin);
                    let seen = game.rays_from(&mut heights, origin, radius, height, false, false);
                    (origin, radius, seen)
                })
                .collect()
        };
        let before = cast(&game);
        let changed = origins[7];
        {
            let tile = game.map.tiles.get_mut(&changed).unwrap();
            tile.hills = !tile.hills;
        }
        let after = cast(&game);
        let (kept, recast) = compare_kept_rays(&game, &before, &after, changed, globe);
        assert!(
            kept >= 60 && recast >= 2,
            "globe {globe}: the fixture must keep some rays and cast some again \
             (kept {kept}, cast again {recast})"
        );
        let rugged = |at: &&Pos| {
            let tile = &game.map.tiles[*at];
            tile.hills || tile.feature.is_some() || tile.terrain == crate::name!("mountain")
        };
        let founded = *origins[31..].iter().find(rugged).unwrap();
        {
            let tile = game.map.tiles.get_mut(&founded).unwrap();
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
        }
        let cleared = cast(&game);
        let (kept, recast) = compare_kept_rays(&game, &after, &cleared, founded, globe);
        assert!(
            kept >= 60 && recast >= 2,
            "globe {globe}: a tile cleared must keep the rays far from it \
             (kept {kept}, cast again {recast})"
        );
        let (ground, whole) = (
            game.map_vision_geometry_stamp(),
            game.vision_geometry_stamp(),
        );
        game.found_city_for(0, founded, Some("Sight Spot".to_string()));
        assert_eq!(ground, game.map_vision_geometry_stamp());
        assert_ne!(whole, game.vision_geometry_stamp());
        let settled = cast(&game);
        for ((origin, radius, was), (_, _, now)) in cleared.iter().zip(&settled) {
            assert_eq!(
                Arc::ptr_eq(was, now),
                *origin != founded,
                "globe {globe}: the ray from {origin:?} at {radius}, the city at {founded:?}"
            );
            let (mut heights, height) = (game.height_field(), game.see_from_level(*origin));
            let fresh =
                game.visible_tiles_from(&mut heights, *origin, *radius, height, false, false);
            assert!(**now == fresh, "globe {globe}: {origin:?} at {radius}");
        }
        let after = settled;
        game.tactics.fog = !game.tactics.fog;
        let fogged = cast(&game);
        assert!(
            after
                .iter()
                .zip(&fogged)
                .all(|((_, _, was), (_, _, now))| !Arc::ptr_eq(was, now)),
            "globe {globe}: a change to the rest of the stamp must drop every ray"
        );
    }
}

#[test]
fn explored_only_minor_snapshot_tracks_moves_and_direct_explored_edits() {
    let (mut game, center) = controlled_game(63_811);
    game.players[1].is_minor = true;
    let scout = game.spawn_unit("scout", 1, center);
    game.refresh_all_visibility();
    let seen_after_spawn: BTreeSet<Pos> = game.player_visibility(1);
    assert!(seen_after_spawn
        .iter()
        .all(|pos| game.players[1].explored.contains(pos)));

    // Advancing a turn leaves the minor's explored-only fast path valid.
    game.turn += 1;
    game.refresh_all_visibility();
    assert!(seen_after_spawn
        .iter()
        .all(|pos| game.players[1].explored.contains(pos)));

    // Moving reveals fresh ground into `explored`.
    let dest = along(&game, center, 2);
    game.relocate(scout, dest);
    game.refresh_all_visibility();
    let seen_after_move: BTreeSet<Pos> = game.player_visibility(1);
    assert!(seen_after_move
        .iter()
        .all(|pos| game.players[1].explored.contains(pos)));

    // Directly clearing `explored` changes `ExploredSet::state_id` so the next
    // refresh repopulates `explored` instead of returning early.
    game.players[1].explored.clear();
    game.refresh_all_visibility();
    assert!(seen_after_move
        .iter()
        .all(|pos| game.players[1].explored.contains(pos)));
}

#[test]
fn diplomacy_epoch_and_seat_city_stamp_ignore_unrelated_gold_and_distant_city_ticks() {
    let (mut game, center) = controlled_game(63_812);
    let p0_city = game.found_city_for(0, center, Some("Home".to_string()));
    let far = along(&game, center, 8);
    let p1_city = game.found_city_for(1, far, Some("Far".to_string()));
    game.refresh_all_visibility();

    let diplo_before = game.diplomacy_epoch();
    let p0_mask = game.remembered_under[0].city_owners_mask;
    assert!(
        p0_mask != u64::MAX && (p0_mask & (1u64 << 0)) != 0 && (p0_mask & (1u64 << 1)) == 0,
        "seat 0 sees only its own city, not distant seat 1's city"
    );
    let p0_city_stamp_before = game.seat_city_world_stamp(p0_mask);

    // Unrelated gold/counter writes and distant city production/pop ticks must
    // leave both `diplomacy_epoch` and seat 0's per-seat city stamp invariant.
    game.players[1].gold += 250.0;
    game.players[1].counters.insert("test:noise".into(), 7);
    game.cities.get_mut(&p1_city).unwrap().pop += 2;
    assert_eq!(game.diplomacy_epoch(), diplo_before);
    assert_eq!(game.seat_city_world_stamp(p0_mask), p0_city_stamp_before);

    // Mutating a city owned by an owner in seat 0's sight moves seat 0's stamp
    // and updates seat 0's remembered city on the next refresh.
    game.cities.get_mut(&p0_city).unwrap().pop += 1;
    assert_ne!(game.seat_city_world_stamp(p0_mask), p0_city_stamp_before);
    game.refresh_all_visibility();
    assert_eq!(
        game.players[0].remembered_cities[&p0_city].pop,
        game.cities[&p0_city].pop
    );
}

/// ★ On a map that does not wrap, a unit on the east edge sees past the edge,
/// not past a tile on the far west edge. A distance-2 ray reads the two tiles
/// between: here one is off the map and the other is Woods. The off-map one
/// was folded onto the west edge as if the world were a cylinder, so a
/// Mountain 19 columns away hid the target, and a ray kept from before a
/// change on the west edge outlived it (`CIVVIS_RAY_CACHE_AUDIT`, 6-player
/// Deity Inland Sea, turn 160).
#[test]
fn sight_on_a_map_that_does_not_wrap_never_reads_the_far_edge() {
    let (mut game, _) = controlled_game(63_703);
    game.map.topology = crate::world::Topology::Rectangle;
    assert!(!game.map.topology.wraps_east_west());
    let width = game.map.width;
    let row = 5;
    let k = row >> 1;
    let q = width - 1 - k;
    let origin = (q, row);
    let woods = (q, row - 1);
    let off_map = (q + 1, row - 1);
    let target = (q + 1, row - 2);
    let far_edge = hex::canon(off_map, width);
    assert!(game.map.get(off_map).is_none(), "fixture: east of the edge");
    assert!(game.map.get(far_edge).is_some(), "fixture: the folded tile");
    assert_eq!(game.wdist(origin, target), 2);
    game.map.tiles.get_mut(&woods).unwrap().feature = Some(crate::name!("forest"));
    game.map.tiles.get_mut(&far_edge).unwrap().terrain = crate::name!("mountain");
    let warrior = game.spawn_unit("warrior", 0, origin);
    assert!(
        game.unit_visible_tiles(warrior).contains(&target),
        "nothing on the map stands between the warrior and the target past the edge"
    );
}

/// A City Center gives flat ground hill-like firing vantage (1), never
/// stacking on top of Hills to reach Mountain height (2). Across 40 live
/// Deity games (2026-12), 0 of 54 range-2 strikes from Hills cities over
/// Mountains or wooded Hills ever fired, while 280 of 291 from flat cities
/// over height-1 cover landed.
#[test]
fn a_hills_city_never_shoots_over_mountains_or_wooded_hills() {
    let (mut game, origin) = controlled_game(91_019);
    let blocker = along(&game, origin, 1);
    let target = along(&game, origin, 2);
    game.at_war.insert((0, 1));
    game.found_city_for(0, origin, None);
    let archer = game.spawn_unit("archer", 0, origin);
    let ranger = game.spawn_unit("ranger", 0, origin);
    game.units
        .get_mut(&ranger)
        .unwrap()
        .promotions
        .insert(crate::name!("sentry"));
    game.spawn_unit("warrior", 1, target);

    // Flat city shoots over height-1 cover (Hills or Forest).
    game.map.tiles.get_mut(&blocker).unwrap().hills = true;
    assert!(
        game.has_line_of_sight(origin, target, true),
        "a flat City Center clears a height-1 Hill"
    );
    assert!(game.unit_has_line_of_sight(archer, target));

    // Elevating the City Center onto Hills does NOT stack vantage to 2:
    // wooded Hills (`SightThroughModifier` 2) and Mountains still block.
    game.map.tiles.get_mut(&origin).unwrap().hills = true;
    game.map.tiles.get_mut(&blocker).unwrap().feature = Some(crate::name!("forest"));
    assert!(
        !game.has_line_of_sight(origin, target, true),
        "a Hills City Center cannot fire over wooded Hills"
    );
    assert!(
        !game.unit_has_line_of_sight(archer, target),
        "an Archer garrisoned in a Hills city cannot fire over wooded Hills"
    );
    assert!(
        game.unit_has_line_of_sight(ranger, target),
        "a Ranger with see_through_woods still clears wooded Hills from a Hills city"
    );

    game.map.tiles.get_mut(&blocker).unwrap().hills = false;
    game.map.tiles.get_mut(&blocker).unwrap().feature = None;
    game.map.tiles.get_mut(&blocker).unwrap().terrain = crate::name!("mountain");
    assert!(
        !game.has_line_of_sight(origin, target, true),
        "a Hills City Center cannot fire through a Mountain"
    );
    assert!(
        !game.unit_has_line_of_sight(archer, target),
        "an Archer in a Hills City Center cannot fire through a Mountain"
    );
    assert!(
        !game.unit_has_line_of_sight(ranger, target),
        "even a Ranger in a Hills City Center cannot fire through a Mountain"
    );
}

/// `bee710`: the ground alone stops one, whatever grows on it or is it.
#[test]
fn a_sentry_sees_past_every_feature() {
    let (mut game, origin) = controlled_game(91_020);
    let blocker = along(&game, origin, 1);
    let target = along(&game, origin, 2);
    let scout = game.spawn_unit("scout", 0, origin);
    let sentry = game.spawn_unit("scout", 0, origin);
    let learned = &mut game.units.get_mut(&sentry).unwrap().promotions;
    learned.insert(crate::name!("sentry"));
    for feature in ["forest", "jungle", "yosemite"] {
        game.map.tiles.get_mut(&blocker).unwrap().feature = Some(Name::new(feature));
        let mut game = game.clone();
        game.board_written();
        assert!(
            !game.unit_visible_tiles(scout).contains(&target),
            "{feature}"
        );
        assert!(
            game.unit_visible_tiles(sentry).contains(&target),
            "{feature}"
        );
        game.map.tiles.get_mut(&blocker).unwrap().hills = true;
        game.board_written();
        assert!(
            !game.unit_visible_tiles(sentry).contains(&target),
            "{feature} on a Hill"
        );
    }
}

/// The heights that rays read are the ground's: a city leaves them where they are, and new Hills
/// do not.
#[test]
fn a_city_keeps_the_heights_and_new_hills_do_not() {
    let (mut game, center) = controlled_game(51_301);
    let far = along(&game, center, 6);
    let known = |game: &Game, cast: bool| -> BTreeSet<usize> {
        game.with_tls_height_field(None, |heights| {
            if cast {
                game.visible_tiles_from(heights, center, 3, 1, false, false);
            }
            let slots = heights.wooded.iter().enumerate();
            let known = slots.filter(|(_, &slot)| slot != HeightField::UNKNOWN);
            known.map(|(index, _)| index).collect()
        })
    };
    let before = known(&game, true);
    assert!(!before.is_empty());
    game.place_city(1, far, None);
    assert!(before.is_subset(&known(&game, false)));
    let beside = along(&game, center, 1);
    game.map.tiles.get_mut(&beside).unwrap().hills = true;
    assert!(known(&game, false).is_empty());
}

/// Folding only the cities that joined or changed comes to what folding all of them does, in
/// whatever order they join and whoever takes them.
#[test]
fn cities_that_join_one_by_one_fold_to_the_same_sight_stamps() {
    let (mut game, center) = controlled_game(51_302);
    let mut cities = Vec::new();
    for (steps, owner) in [(0, 0), (3, 1), (6, 0), (9, 1)] {
        let at = along(&game, center, steps);
        let id = game.place_city(owner, at, None);
        cities.push(game.cities[&id].clone());
    }
    let folded = |roster: &Cities| {
        let stamps = roster.vision_stamps();
        let owned = [0, 1, 2].map(|owner| stamps.owned(owner));
        (stamps.geometry, stamps.input, owned)
    };
    for order in [[0, 1, 2, 3], [3, 1, 0, 2], [2, 3, 1, 0]] {
        let mut asked = Cities::default();
        for (joined, &next) in order.iter().enumerate() {
            let mut afresh = Cities::default();
            for &city in &order[..=joined] {
                afresh.insert(cities[city].id, cities[city].clone());
            }
            asked.insert(cities[next].id, cities[next].clone());
            assert_eq!(folded(&asked), folded(&afresh), "{order:?} after {joined}");
        }
        // Two join and one changes hands before anybody asks.
        let (first, taken) = (cities[order[0]].id, cities[order[3]].id);
        asked.remove(&first);
        folded(&asked);
        asked.insert(first, cities[order[0]].clone());
        asked.get_mut(&taken).unwrap().owner = 2;
        let mut afresh = Cities::default();
        for &city in &order {
            afresh.insert(cities[city].id, cities[city].clone());
        }
        afresh.values_mut().for_each(|city| {
            if city.id == taken {
                city.owner = 2;
            }
        });
        assert_eq!(folded(&asked), folded(&afresh), "{order:?}");
    }
}
