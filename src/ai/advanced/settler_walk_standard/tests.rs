use super::super::score_seat_founds_early::SCORE_FOUNDS_EARLY_PATIENCE_STANDARD;
use super::super::stalled_settler_site::STALLED_SETTLER_RADIUS;
use super::super::*;
use super::SETTLER_WALK_DEADLINE_VALUE_SHARE;
use crate::name::Name;

/// A peaceful seat with `score-seat-founds-early` on.
fn seat() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Score);
    ai.enable_score_seat_founds_early();
    ai
}

/// The live board of 2026-12-12 in small. Our capital, turn 30, no other
/// unit on the board, and a Settler standing on `here`: poor ground, worth
/// more than nothing and under two fifths of `rich`, the best site on the
/// map, which lies out of the fast founding's reach. The host refuses every
/// other plot in reach, so the tile underfoot is the only one the fast
/// founding can take.
struct PoorStand {
    game: Game,
    settler: u32,
    here: Pos,
    rich: Pos,
}

fn poor_stand() -> PoorStand {
    let mut game = Game::new_full(2, 32, 20, 936_431, 200, 0, false);
    let first = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: first })
        .expect("fixture: the capital founds");
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    game.turn = 30;
    game.current = 0;
    let mut stands: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=7).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    stands.sort();
    let (settler, here) = stands
        .into_iter()
        .find_map(|site| {
            let uid = game.spawn_unit("settler", 0, site);
            if game.can_found_city(uid) {
                return Some((uid, site));
            }
            game.remove_unit(uid);
            None
        })
        .expect("fixture: a foundable tile five to seven tiles out");
    for pos in game.wdisk(here, STALLED_SETTLER_RADIUS + 1) {
        if pos != here {
            std::sync::Arc::make_mut(&mut game.blocked_city_sites).insert(pos);
        }
    }
    let pricer = seat();
    let (rich, rich_worth) = game
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| {
            game.wdist(*pos, here) > STALLED_SETTLER_RADIUS + 3
                && pricer.base.valid_settle_site(&game, 0, *pos)
        })
        .map(|pos| (pos, pricer.settle_value_unthreatened(&game, 0, pos)))
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
        .expect("fixture: a site out of reach");
    // Freeze the ground around the stand, outermost ring first, tundra
    // before snow, until the stand is worth under two fifths of the rich
    // site.
    let mut ground: Vec<Pos> = game
        .wdisk(here, 2)
        .into_iter()
        .filter(|pos| {
            *pos != here
                && game
                    .map
                    .get(*pos)
                    .is_some_and(|tile| !game.rules.is_water(tile))
        })
        .collect();
    ground.sort_by_key(|pos| (std::cmp::Reverse(game.wdist(here, *pos)), *pos));
    'freeze: for terrain in ["tundra", "snow"] {
        for pos in &ground {
            if pricer.settle_value(&game, 0, here) < rich_worth * 0.4 {
                break 'freeze;
            }
            let tile = game.map.tiles.get_mut(pos).unwrap();
            tile.terrain = Name::new(terrain);
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
    }
    let here_worth = pricer.settle_value(&game, 0, here);
    assert!(
        here_worth > 0.0 && here_worth < rich_worth * 0.4,
        "fixture: the stand is worth {here_worth:.1} against the rich site's {rich_worth:.1}"
    );
    assert!(
        game.can_found_city(settler),
        "fixture: the stand takes a city"
    );
    PoorStand {
        game,
        settler,
        here,
        rich,
    }
}

/// The Settler set out long enough ago that its patience has run out.
fn past_its_patience(ai: &mut AdvancedAi, game: &Game, uid: u32) {
    let patience = game.standard_duration(SCORE_FOUNDS_EARLY_PATIENCE_STANDARD);
    ai.settler_walk_started
        .insert(uid, game.turn.saturating_sub(patience + 2));
}

fn our_cities_at(game: &Game, pos: Pos) -> bool {
    game.player_city_ids(0)
        .iter()
        .any(|cid| game.cities[cid].pos == pos)
}

/// With one plan and no hostile on it, the floor is what it was before the
/// standard existed, to the bit.
#[cfg(any())]
fn one_unthreatened_plan_keeps_the_floor_it_had() {
    let PoorStand {
        game,
        settler,
        rich,
        ..
    } = poor_stand();
    let mut ai = seat();
    ai.settler_targets.insert(settler, rich);
    let before = ai.settler_walk_floor(&game, 0, settler);
    assert_eq!(
        before,
        Some(ai.settle_value(&game, 0, rich) * SETTLER_WALK_DEADLINE_VALUE_SHARE)
    );
    ai.note_settler_plan(settler);
    let after = ai.settler_walk_floor(&game, 0, settler);
    assert_eq!(before.map(f64::to_bits), after.map(f64::to_bits));
    assert_eq!(ai.stalled_settler_plan_floor(&game, 0, settler), after);
}

/// The live founding of 2026-12-12: a Settler sent to a rich site, detoured
/// onto poor ground, past its patience. Read from the plan it holds, the
/// floor is half of the poor ground's own worth and the Settler founds on
/// it. Read from the walk standard, the floor is half the rich site and the
/// fast founding leaves the Settler to its ordinary step.
#[cfg(any())]
fn a_detoured_settler_does_not_found_on_ground_under_its_walk_standard() {
    let PoorStand {
        game,
        settler,
        here,
        rich,
    } = poor_stand();

    // Nothing remembered: the plan it holds is the poor tile underfoot.
    let mut forgetful = seat();
    past_its_patience(&mut forgetful, &game, settler);
    forgetful.settler_targets.insert(settler, here);
    let mut board = game.clone();
    assert_eq!(
        forgetful.score_seat_founds_early_step(&mut board, 0, settler),
        Some(true),
        "with only the poor plan to judge by, the Settler founds for the score"
    );
    assert!(our_cities_at(&board, here));

    // The walk remembered: sent to the rich site, then detoured.
    let mut ai = seat();
    past_its_patience(&mut ai, &game, settler);
    ai.settler_targets.insert(settler, rich);
    ai.note_settler_plan(settler);
    ai.settler_targets.insert(settler, here);
    ai.note_settler_plan(settler);
    let mut board = game.clone();
    assert_eq!(
        ai.settler_walk_standard(&board, 0, settler)
            .map(|(site, _)| site),
        Some(rich)
    );
    assert_eq!(
        ai.settler_walk_floor(&board, 0, settler),
        Some(ai.settle_value_unthreatened(&board, 0, rich) * SETTLER_WALK_DEADLINE_VALUE_SHARE)
    );
    assert_eq!(
        ai.score_seat_founds_early_step(&mut board, 0, settler),
        None,
        "the poor tile is under half the site this Settler set out for"
    );
    assert_eq!(
        board.player_city_ids(0).len(),
        1,
        "no city on the poor tile"
    );
    assert_eq!(board.units[&settler].pos, here);
    assert_eq!(ai.settler_targets.get(&settler), Some(&here));
}

/// A site that can no longer take a city leaves the standard: once the host
/// blocks the rich site the poor plan is the best this walk has, and the
/// Settler founds.
#[cfg(any())]
fn a_closed_site_leaves_the_standard() {
    let PoorStand {
        mut game,
        settler,
        here,
        rich,
    } = poor_stand();
    let mut ai = seat();
    past_its_patience(&mut ai, &game, settler);
    ai.settler_targets.insert(settler, rich);
    ai.note_settler_plan(settler);
    ai.settler_targets.insert(settler, here);
    ai.note_settler_plan(settler);
    std::sync::Arc::make_mut(&mut game.blocked_city_sites).insert(rich);
    assert_eq!(
        ai.settler_walk_standard(&game, 0, settler)
            .map(|(site, _)| site),
        Some(here)
    );
    assert_eq!(
        ai.score_seat_founds_early_step(&mut game, 0, settler),
        Some(true)
    );
    assert!(our_cities_at(&game, here));
}

/// A site another Settler of ours is walking to is not this Settler's to
/// hold a standard by.
#[cfg(any())]
fn a_site_another_settler_is_walking_to_leaves_the_standard() {
    let PoorStand {
        mut game,
        settler,
        here,
        rich,
    } = poor_stand();
    let mut ai = seat();
    ai.settler_never_idles = true;
    ai.settler_targets.insert(settler, rich);
    ai.note_settler_plan(settler);
    ai.settler_targets.insert(settler, here);
    ai.note_settler_plan(settler);
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let other = game.spawn_unit("settler", 0, home);
    ai.settler_targets.insert(other, rich);
    assert_eq!(
        ai.settler_walk_standard(&game, 0, settler)
            .map(|(site, _)| site),
        Some(here)
    );
    game.remove_unit(other);
    assert_eq!(
        ai.settler_walk_standard(&game, 0, settler)
            .map(|(site, _)| site),
        Some(rich)
    );
}

/// With the three fast foundings and `detour-keeps-the-site-worth` off
/// nothing is remembered, and the memory follows the unit through a rebuilt
/// board and dies with it.
#[cfg(any())]
fn the_memory_is_kept_only_for_a_reader_and_follows_the_unit() {
    let PoorStand {
        game,
        settler,
        rich,
        ..
    } = poor_stand();
    let mut off = AdvancedAi::new();
    off.score_seat_founds_early = false;
    off.stalled_settler_takes_a_safe_site = false;
    off.settler_walk_deadline = false;
    off.detour_keeps_the_site_worth = false;
    assert!(!off.settler_walk_standard_on());
    off.settler_targets.insert(settler, rich);
    off.note_settler_plan(settler);
    assert!(off.settler_walk_plans.is_empty());
    assert_eq!(off.settler_walk_standard(&game, 0, settler), None);

    let mut ai = seat();
    ai.settler_targets.insert(settler, rich);
    ai.note_settler_plan(settler);
    let renamed = settler + 1_000;
    ai.remap_unit_memory(&BTreeMap::from([(settler, renamed)]));
    assert!(!ai.settler_walk_plans.contains_key(&settler));
    assert!(ai.settler_walk_plans[&renamed].contains(&rich));
    ai.remap_unit_memory(&BTreeMap::new());
    assert!(ai.settler_walk_plans.is_empty());
}

/// `detour-keeps-the-site-worth` judges a detour by the one site it leaves.
/// The board threatens the approach to a modest site, then retires the
/// alternates one at a time until the safe one the ranking offers clears
/// that link and is still under half the best site behind the same corridor. A walker
/// that remembers only the modest site takes the alternate. One that was
/// sent to the best site first keeps its target, with the deferral rolled
/// back; once that site can no longer take a city, it detours again.
#[cfg(any())]
fn a_detour_alternate_under_the_walk_standard_is_refused() {
    let seed = crate::rng::fixture_seed("THREATDETOUR", 8_142);
    let mut game = Game::new_full(2, 44, 28, seed, 200, 0, false);
    let start = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("a starting settler");
    let home = game.units[&start].pos;
    game.apply(0, &Action::FoundCity { unit: start }).unwrap();
    let settler = game.spawn_test_unit("settler", 0, home);
    let forever = game.turn + 999;

    let walker = |retired: &[Pos]| {
        let mut ai = AdvancedAi::new();
        ai.settler_threat_detour = true;
        ai.detour_keeps_the_site_worth = true;
        ai.settler_dead_sites
            .entry(settler)
            .or_default()
            .extend(retired.iter().map(|pos| (*pos, forever)));
        ai
    };
    let probe = walker(&[]);
    let (seed_target, _) = probe
        .best_settler_target(&game, 0, settler, 8, None)
        .expect("a first settle target");
    let next = game
        .route_step(settler, seed_target, 0)
        .expect("a first route step");
    let band: Vec<Pos> =
        game.wdisk(next, 1)
            .into_iter()
            .filter(|pos| {
                game.wdist(home, *pos) >= 2
                    && game.unit_ids_at(*pos).is_empty()
                    && game.map.get(*pos).is_some_and(|tile| {
                        !game.rules.is_water(tile) && game.rules.is_passable(tile)
                    })
            })
            .collect();
    assert!(!band.is_empty(), "the corridor has room for a threat band");
    for pos in band {
        game.spawn_test_unit("warrior", 1, pos);
    }
    game.at_war.insert((0, 1));

    // Every site behind the corridor: the best is the one the Settler set
    // out for, the most modest positive one the link it now holds.
    let behind: Vec<(Pos, f64, f64)> = game
        .wdisk(home, 9)
        .into_iter()
        .filter(|pos| {
            probe.base.valid_settle_site(&game, 0, *pos)
                && game.route_step(settler, *pos, 0) == Some(next)
                && probe.settler_target_has_visible_route_threat(&game, 0, settler, *pos)
        })
        .map(|pos| {
            (
                pos,
                probe.settle_value(&game, 0, pos),
                probe.settle_value_unthreatened(&game, 0, pos),
            )
        })
        .collect();
    let (best, _, best_worth) = behind
        .iter()
        .copied()
        .max_by(|a, b| a.2.total_cmp(&b.2).then(b.0.cmp(&a.0)))
        .expect("a threatened site behind the corridor");
    let (target, kept, target_worth) = behind
        .iter()
        .copied()
        .filter(|(pos, kept, _)| *pos != best && *kept > 0.0)
        .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)))
        .expect("a modest threatened site behind the corridor");
    let floor = best_worth * SETTLER_WALK_DEADLINE_VALUE_SHARE;
    assert!(
        kept * SETTLER_DETOUR_VALUE_FLOOR < floor
            && target_worth * SETTLER_WALK_DEADLINE_VALUE_SHARE < floor,
        "fixture: the modest site ({kept:.1} with its hostiles, {target_worth:.1} without) \
         asks less of an alternate than the best site's {best_worth:.1} does"
    );

    // What a walker that remembers only the modest site asks of an
    // alternate: the link's share of that site as it is priced today, and
    // half of it priced with no hostile counted (its own walk standard).
    let link =
        (kept * SETTLER_DETOUR_VALUE_FLOOR).max(target_worth * SETTLER_WALK_DEADLINE_VALUE_SHARE);

    // Every other site whose approach a hostile covers is set aside for this
    // Settler, as a dead-site timer sets one aside in play. The detour asks
    // the ranking a bounded number of times, and with the good alternates
    // retired a dozen threatened sites outrank every modest safe one, which
    // ends the search with nothing offered. A set-aside site still counts
    // toward the walk standard.
    let mut retired: Vec<Pos> = game
        .wdisk(home, 12)
        .into_iter()
        .filter(|pos| {
            *pos != target
                && probe.base.valid_settle_site(&game, 0, *pos)
                && probe.settler_target_has_visible_route_threat(&game, 0, settler, *pos)
        })
        .collect();

    // Retire alternates until the one the ranking offers clears the link
    // and not the walk. The search reads the ranking with the gene off, so
    // an alternate under the link is retired too instead of ending it.
    let mut offered: Vec<(Pos, f64)> = Vec::new();
    let mut poor = None;
    for _ in 0..240 {
        let mut ai = walker(&retired);
        ai.detour_keeps_the_site_worth = false;
        let Some(fallback) = ai.detour_settler_around_visible_threat(&game, 0, settler, target)
        else {
            break;
        };
        let worth = ai.settle_value(&game, 0, fallback);
        if worth >= link && worth < floor {
            poor = Some(fallback);
            break;
        }
        offered.push((fallback, worth));
        retired.push(fallback);
    }
    let poor = poor.unwrap_or_else(|| {
        panic!(
            "fixture: no safe alternate is worth {link:.1} or more and under {floor:.1}; \
             target {target:?} kept {kept:.1} worth {target_worth:.1}, best {best:?} worth \
             {best_worth:.1}; the ranking offered {offered:?}"
        )
    });

    // Remembering only the link, the detour takes it.
    let mut link_only = walker(&retired);
    assert_eq!(
        link_only.detour_settler_around_visible_threat(&game, 0, settler, target),
        Some(poor)
    );

    // Sent to the best site first, the Settler keeps its target.
    let mut ai = walker(&retired);
    ai.settler_targets.insert(settler, best);
    ai.note_settler_plan(settler);
    ai.settler_targets.insert(settler, target);
    assert_eq!(
        ai.detour_settler_around_visible_threat(&game, 0, settler, target),
        None
    );
    assert_eq!(ai.settler_targets.get(&settler), Some(&target));
    assert!(
        !ai.settler_threat_deferrals.contains_key(&target),
        "the deferral is rolled back, as when no safe alternate exists"
    );

    // The best site closed: the walk has only the link left to judge by.
    std::sync::Arc::make_mut(&mut game.blocked_city_sites).insert(best);
    assert_eq!(
        ai.detour_settler_around_visible_threat(&game, 0, settler, target),
        Some(poor)
    );
}
