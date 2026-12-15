use super::super::settler_brake_counts_the_wanderer::WANDERER_TURNS;
use super::*;

/// Our founded capital and a Settler of ours standing five tiles out; every
/// other unit removed.
fn capital_and_settler() -> (Game, u32) {
    let mut game = Game::new_full(2, 32, 20, 936_431, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let site = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| game.wdist(**pos, home) == 5 && !game.rules.is_water(tile))
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: land five tiles out");
    game.turn = 120;
    let uid = game.spawn_unit("settler", 0, site);
    (game, uid)
}

fn seat(v1: bool, v2: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if v1 {
        ai.enable_settler_brake_counts_the_wanderer();
    }
    if v2 {
        ai.enable_settler_brake_counts_the_wanderer_2();
    }
    ai
}

/// The live case: a Settler out ten turns, stamped stranded this turn. Version
/// one waits for its fifteen turns; version two closes the pipeline now, from
/// three cities, and only while the stamp is young.
#[cfg(any())]
fn a_freshly_stranded_settler_closes_the_pipeline_at_once() {
    let (mut game, uid) = capital_and_settler();
    let pos = game.units[&uid].pos;
    for ai in [seat(true, false), seat(false, true)] {
        let mut ai = ai;
        ai.settler_walk_started.insert(uid, game.turn - 10);
        ai.settler_stranded_at.insert(uid, (pos, game.turn));
        let v2 = ai.settler_brake_counts_the_wanderer_2;
        assert_eq!(ai.stranded_settlers_out(&game, 0), usize::from(v2));
        assert_eq!(ai.wanderer_closes_the_pipeline(&game, 0, 3), v2, "v2={v2}");
        // Below the backlog brake's city floor the opening keeps expanding.
        assert!(!ai.wanderer_closes_the_pipeline(&game, 0, 2));
    }

    let mut ai = seat(false, true);
    ai.settler_walk_started.insert(uid, game.turn - 10);
    ai.settler_stranded_at.insert(uid, (pos, game.turn));
    // The stamp holds through the Settler's own recheck interval...
    game.turn += STRANDED_BRAKE_TURNS - 1;
    ai.settler_walk_started.insert(uid, game.turn - 10);
    assert!(
        ai.wanderer_closes_the_pipeline(&game, 0, 3),
        "a young stamp holds"
    );
    // ...and lifts once no search has failed for longer than that.
    game.turn += 1;
    ai.settler_walk_started.insert(uid, game.turn - 10);
    assert_eq!(ai.stranded_settlers_out(&game, 0), 0);
    assert!(
        !ai.wanderer_closes_the_pipeline(&game, 0, 3),
        "an old stamp lifts"
    );
}

/// A stamp left on a unit that is no longer ours or no longer a Settler
/// closes nothing.
#[cfg(any())]
fn a_stamp_without_a_live_settler_of_ours_closes_nothing() {
    let (mut game, uid) = capital_and_settler();
    let pos = game.units[&uid].pos;
    let mut ai = seat(false, true);
    ai.settler_stranded_at.insert(uid, (pos, game.turn));
    assert_eq!(
        ai.stranded_settlers_out(&game, 1),
        0,
        "not the other player's"
    );
    game.remove_unit(uid);
    assert_eq!(
        ai.stranded_settlers_out(&game, 0),
        0,
        "a founded or lost Settler"
    );
    assert!(!ai.wanderer_closes_the_pipeline(&game, 0, 5));
}

/// Version two keeps version one's whole brake: the per-unit walk clock and
/// the empire clock both close the pipeline with version two alone on.
#[cfg(any())]
fn version_two_keeps_version_one() {
    let (mut game, uid) = capital_and_settler();
    let mut ai = seat(false, true);
    ai.settler_walk_started
        .insert(uid, game.turn - WANDERER_TURNS);
    assert_eq!(ai.wandering_settlers(&game, 0), 1);
    assert!(ai.wanderer_closes_the_pipeline(&game, 0, 3));

    let mut clock = seat(false, true);
    clock.note_settlers_out(&game, 0);
    assert!(!clock.wanderer_closes_the_pipeline(&game, 0, 3), "just out");
    game.turn += WANDERER_TURNS;
    clock.note_settlers_out(&game, 0);
    assert!(
        clock.wanderer_closes_the_pipeline(&game, 0, 3),
        "fifteen turns out"
    );

    // Both versions off: nothing is counted, kept or closed.
    let mut off = seat(false, false);
    off.settler_stranded_at
        .insert(uid, (game.units[&uid].pos, game.turn));
    off.note_settlers_out(&game, 0);
    assert_eq!(off.settlers_out_since, None);
    assert_eq!(off.stranded_settlers_out(&game, 0), 0);
    assert!(!off.wanderer_closes_the_pipeline(&game, 0, 5));
}

/// Open land, three cities, an empty capital and one spare Settler out: the
/// delegated governor's ordinary admission case.
fn ready_delegate() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 32, 20, 127_023, 250, 0, false);
    g.turn = 110;
    for pid in 0..2 {
        for unit in g.player_unit_ids(pid) {
            g.remove_unit(unit);
        }
    }
    let grass = crate::name!("grassland");
    for tile in g.map.tiles.values_mut() {
        tile.terrain = grass;
        tile.feature = None;
        tile.hills = false;
    }
    let mut centres: Vec<Pos> = Vec::new();
    while centres.len() < 3 {
        let pos = g
            .map
            .tiles
            .keys()
            .copied()
            .filter(|&p| centres.iter().all(|&c| g.wdist(c, p) >= 6))
            .min()
            .unwrap();
        centres.push(pos);
    }
    let capital = g.found_city_for(0, centres[0], None);
    for &pos in &centres[1..] {
        g.found_city_for(0, pos, None);
    }
    for cid in g.player_city_ids(0) {
        g.cities.get_mut(&cid).unwrap().pop = 4;
    }
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let walk = g.spawn_unit("settler", 0, centres[0]);
    (g, capital, walk)
}

fn science_plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: 110,
        rush: false,
    }
}

fn delegated_stock(g: &Game, v2: bool) -> AdvancedAi {
    let mut ai = seat(false, v2);
    ai.base.w.city_target = 8.0;
    ai.base.w.settler_min_pop = 2.0;
    ai.base.w.settler_stop_turn = 180.0;
    ai.base.w.mil_per_city = 0.0;
    ai.base.w.builder_per_city = 0.0;
    ai.base.parallel_settlers = true;
    ai.base.book_pos = 4;
    assert!(ai.base.has_practical_settle_site(g, 0));
    ai
}

/// The delegated governor, which trained the live game's extra Settlers,
/// starts one with no stamp and holds it while a stamped Settler is out:
/// "a practical site exists" to the city, "nothing reachable" to the Settler.
#[cfg(any())]
fn the_delegate_holds_while_a_settler_is_stranded() {
    let (base, capital, uid) = ready_delegate();
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    let run = |v2: bool, stamped: bool| {
        let mut g = base.clone();
        let mut ai = delegated_stock(&g, v2);
        if stamped {
            ai.settler_stranded_at
                .insert(uid, (g.units[&uid].pos, g.turn - 1));
        }
        ai.delegated_cities(&mut g, 0, &science_plan());
        assert!(
            !ai.base.delegated_wanderer_hold,
            "call-local hold must restore"
        );
        assert!(g.units.contains_key(&uid), "the Settler out is unchanged");
        g.cities[&capital].queue.first().cloned()
    };
    assert_eq!(
        run(false, true),
        Some(settler.clone()),
        "off: the extra Settler starts"
    );
    assert_eq!(
        run(true, false),
        Some(settler.clone()),
        "no stamp: the pipeline is open"
    );
    assert_ne!(
        run(true, true),
        Some(settler),
        "a stranded Settler holds the pipeline"
    );
}
