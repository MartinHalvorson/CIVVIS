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
    game.turn = 90;
    let uid = game.spawn_unit("settler", 0, site);
    (game, uid)
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if gene {
        ai.enable_settler_brake_counts_the_wanderer();
    }
    ai
}

/// A Settler out fifteen turns closes the pipeline from three cities; inside
/// the fifteen turns, below three cities, or with the gene off it does not.
#[cfg(any())]
fn a_settler_wandering_fifteen_turns_closes_the_pipeline() {
    let (game, uid) = capital_and_settler();
    let mut ai = seat(true);
    ai.settler_walk_started
        .insert(uid, game.turn - WANDERER_TURNS);
    assert_eq!(ai.wandering_settlers(&game, 0), 1);
    assert!(ai.wanderer_closes_the_pipeline(&game, 0, 3));
    // Below the backlog brake's city floor the opening keeps expanding.
    assert!(!ai.wanderer_closes_the_pipeline(&game, 0, 2));

    // A Settler out fewer turns is still on its way.
    ai.settler_walk_started
        .insert(uid, game.turn - WANDERER_TURNS + 1);
    assert_eq!(ai.wandering_settlers(&game, 0), 0);
    assert!(!ai.wanderer_closes_the_pipeline(&game, 0, 3));

    // Off, nothing is counted or closed.
    let mut off = seat(false);
    off.settler_walk_started.insert(uid, 0);
    assert_eq!(off.wandering_settlers(&game, 0), 0);
    assert!(!off.wanderer_closes_the_pipeline(&game, 0, 5));
}

/// The empire clock holds a Settler the per-unit clock never stamped (live
/// Qin `civvis-t7-20261123T080638Z`): fifteen turns with a Settler out and no
/// city founded close the pipeline from three cities; founding a city, or no
/// Settler left, restarts it.
#[cfg(any())]
fn the_empire_clock_holds_a_settler_no_unit_clock_saw() {
    let (mut game, _uid) = capital_and_settler();
    let mut ai = seat(true);
    // No per-unit clock at all.
    assert!(ai.settler_walk_started.is_empty());
    ai.note_settlers_out(&game, 0);
    assert!(!ai.wanderer_closes_the_pipeline(&game, 0, 3), "just out");
    game.turn += WANDERER_TURNS;
    ai.note_settlers_out(&game, 0);
    assert!(
        ai.wanderer_closes_the_pipeline(&game, 0, 3),
        "out fifteen turns, nothing founded"
    );
    assert!(
        !ai.wanderer_closes_the_pipeline(&game, 0, 2),
        "below the city floor"
    );

    // A city founded restarts the clock: the count it compares against grows.
    ai.settlers_out_since = Some((game.turn - WANDERER_TURNS, 0));
    ai.note_settlers_out(&game, 0);
    assert_eq!(ai.settlers_out_since, Some((game.turn, 1)));
    assert!(
        !ai.wanderer_closes_the_pipeline(&game, 0, 3),
        "a new city restarts the clock"
    );

    // No Settler left clears it.
    for unit in game.player_unit_ids(0) {
        game.remove_unit(unit);
    }
    ai.note_settlers_out(&game, 0);
    assert_eq!(ai.settlers_out_since, None);

    // Off, the clock is never kept.
    let mut off = seat(false);
    off.note_settlers_out(&game, 0);
    assert_eq!(off.settlers_out_since, None);
}

/// Open land and an empty capital with a mature three-city settlement clock.
/// The spare Settler stays our known unit as the stock picker considers a new one.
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

fn culture_plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: 110,
        rush: false,
    }
}

fn delegated_stock(g: &Game, enabled: bool, fast: bool, plan_target: bool) -> AdvancedAi {
    let mut ai = seat(enabled);
    ai.plan_city_target = plan_target;
    ai.base.w.city_target = 8.0;
    ai.base.w.settler_min_pop = 2.0;
    ai.base.w.settler_stop_turn = 180.0;
    ai.base.w.mil_per_city = 0.0;
    ai.base.w.builder_per_city = 0.0;
    ai.base.parallel_settlers = true;
    // The ordinary admission case is past the opening book. Leave that
    // book pending only when testing the pre-book fast admission path.
    ai.base.book_pos = if fast { 0 } else { 4 };
    if fast {
        ai.enable_capital_settler_after_completion();
    }
    assert!(ai.base.has_practical_settle_site(g, 0));
    ai
}

fn new_capital_head(g: &Game, capital: u32) -> Option<Item> {
    g.cities[&capital].queue.first().cloned()
}

#[cfg(any())]
fn the_delegate_lends_the_empire_brake_to_both_fast_and_ordinary_admission() {
    let (base, capital, uid) = ready_delegate();
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    for plan_target in [false, true] {
        for fast in [false, true] {
            let run = |enabled| {
                let mut g = base.clone();
                let mut ai = delegated_stock(&g, enabled, fast, plan_target);
                if enabled {
                    ai.settlers_out_since =
                        Some((g.turn - WANDERER_TURNS, g.player_city_ids(0).len()));
                }
                ai.delegated_cities(&mut g, 0, &culture_plan());
                assert!(
                    !ai.base.delegated_wanderer_hold,
                    "call-local hold must restore"
                );
                assert!(g.units.contains_key(&uid), "existing Settler is unchanged");
                new_capital_head(&g, capital)
            };
            assert_eq!(
                run(false),
                Some(settler.clone()),
                "stock starts the extra Settler (fast={fast}, plan_target={plan_target})"
            );
            let replacement = run(true).expect("a useful alternate queue still runs");
            assert_ne!(
                replacement, settler,
                "the delegated branch must respect the backlog (fast={fast}, plan_target={plan_target})"
            );
        }
    }
}

#[cfg(any())]
fn a_delegated_founding_observation_reopens_the_pipeline() {
    let (mut g, capital, _) = ready_delegate();
    let mut ai = delegated_stock(&g, true, true, false);
    ai.settlers_out_since = Some((g.turn - WANDERER_TURNS, g.player_city_ids(0).len() - 1));
    ai.delegated_cities(&mut g, 0, &culture_plan());
    assert_eq!(ai.settlers_out_since, Some((g.turn, 3)));
    assert_eq!(
        new_capital_head(&g, capital),
        Some(Item::Unit {
            unit: crate::name!("settler")
        }),
        "a productive founding still opens the existing fast expansion path"
    );
}

#[cfg(any())]
fn the_delegated_hold_changes_new_admission_not_the_queue_width() {
    let (g, _, _) = ready_delegate();
    let mut ai = delegated_stock(&g, true, false, false);
    let width = ai.base.settler_pipeline_width(&g, 3, 1);
    let eligible = ai.base.settler_gates(&g, 0, 4, 3, 1);
    assert!(eligible.none_in_flight);
    ai.base.delegated_wanderer_hold = true;
    assert_eq!(ai.base.settler_pipeline_width(&g, 3, 1), width);
    assert!(!ai.base.settler_gates(&g, 0, 4, 3, 1).none_in_flight);
}
