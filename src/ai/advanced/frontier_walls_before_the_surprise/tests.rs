use super::*;

fn watched_frontier() -> (Game, u32) {
    let mut game = Game::new_full(2, 48, 24, 4063, 650, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.clear_mirror_cities();
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    let capital = game.found_city_for(0, (12, 10), None);
    let frontier = game.found_city_for(0, (24, 10), None);
    game.found_city_for(1, (35, 10), None);
    assert!(game.cities[&capital].is_capital);
    assert!(!game.cities[&frontier].is_capital);
    game.cities.get_mut(&frontier).unwrap().pop = 4;
    game.current = 0;
    game.turn = 30;
    game.record_contact(0, 1);
    game.players[0].techs.insert(crate::name!("mining"));
    Arc::make_mut(&mut game.observed_military_power).insert(0, 100.0);
    Arc::make_mut(&mut game.observed_military_power).insert(1, 250.0);
    let soldier = (31, 10);
    assert_eq!(game.wdist(game.cities[&frontier].pos, soldier), 7);
    assert!(game.wdist(game.cities[&capital].pos, soldier) > 8);
    game.spawn_test_unit("warrior", 1, soldier);
    game.host_observed = Arc::new(game.wdisk((24, 10), 8).into_iter().collect());
    (game, frontier)
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_capital_walls_before_the_surprise();
    ai.enable_frontier_walls_before_the_surprise();
    ai
}

fn walls() -> Item {
    Item::Building {
        building: crate::name!("walls"),
    }
}

#[test]
fn a_watched_frontier_unlocks_masonry_before_a_peaceful_rival_declares() {
    let (game, _) = watched_frontier();
    let mut capital_only = AdvancedAi::new();
    capital_only.enable_capital_walls_before_the_surprise();
    capital_only.observe_turn_start_hostiles(&game, 0);
    assert!(capital_only
        .capital_walls_research_threat(&game, 0)
        .is_none());
    assert!(capital_only
        .frontier_walls_research_goal(&game, 0)
        .is_none());

    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    assert_eq!(
        ai.frontier_walls_research_goal(&game, 0),
        Some(crate::name!("masonry")),
        "the original capital's distant warning cannot prepare this frontier"
    );
}

#[test]
fn the_watched_frontier_claims_legal_walls_before_routine_production() {
    let (mut game, frontier) = watched_frontier();
    game.players[0].techs.insert(crate::name!("masonry"));
    assert!(game.can_produce(0, frontier, &walls()));
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.apply(
        0,
        &Action::Produce {
            city: frontier,
            item: builder.clone(),
        },
    )
    .unwrap();
    let mut off = game.clone();
    AdvancedAi::new().claim_frontier_walls_before_the_surprise(&mut off, 0);
    assert_eq!(off.cities[&frontier].queue.first(), Some(&builder));

    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(
        game.cities[&frontier].queue.first(),
        Some(&walls()),
        "an available first wall is prepared before the surprise declaration"
    );
}

#[test]
fn the_real_research_picker_takes_the_frontier_warning() {
    let (mut game, _) = watched_frontier();
    let mut ai = armed();
    ai.base.journal = crate::reasoning::Journal::recording();
    ai.observe_turn_start_hostiles(&game, 0);
    let plan = ai.assess(&game, 0);
    game.players[0].research = None;
    ai.advanced_research(&mut game, 0, &plan);
    assert_eq!(game.players[0].research.as_deref(), Some("masonry"));
    assert!(ai.journal().since(0).thoughts.iter().any(|thought| {
        thought
            .detail
            .contains("frontier-walls-before-the-surprise")
    }));
}

#[test]
fn the_full_observed_turn_leaves_the_frontier_on_its_wall() {
    let (mut game, frontier) = watched_frontier();
    game.players[0].techs.insert(crate::name!("masonry"));
    let mut ai = armed();
    ai.plan_observed_turn(&mut game, 0);
    assert_eq!(game.cities[&frontier].queue.first(), Some(&walls()));
}

fn replace_soldier(game: &mut Game, kind: &str, at: Pos) {
    for uid in game.player_unit_ids(1) {
        game.remove_unit(uid);
    }
    game.spawn_test_unit(kind, 1, at);
}

#[test]
fn a_weak_distant_or_unseen_major_does_not_arm_construction() {
    let (game, frontier) = watched_frontier();
    let mut weak = game.clone();
    Arc::make_mut(&mut weak.observed_military_power).insert(1, 150.0);
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&weak, 0);
    assert!(ai.frontier_walls_threat(&weak, 0, frontier).is_none());

    let mut distant = game.clone();
    replace_soldier(&mut distant, "warrior", (33, 10));
    distant.host_observed = Arc::new(distant.wdisk((24, 10), 10).into_iter().collect());
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&distant, 0);
    assert!(ai.frontier_watch_sightings.is_empty());

    let mut unseen = game.clone();
    unseen.host_observed = Arc::new(Default::default());
    assert!(!unseen.sees(&unseen.player_vision_frame(0), (31, 10)));
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&unseen, 0);
    assert!(ai.frontier_watch_sightings.is_empty());
}

#[test]
fn a_recon_civilian_or_naval_unit_does_not_arm_the_watch() {
    for kind in ["scout", "builder", "galley"] {
        let (mut game, _) = watched_frontier();
        if kind == "galley" {
            game.map.tiles.get_mut(&(31, 10)).unwrap().terrain = crate::name!("coast");
        }
        replace_soldier(&mut game, kind, (31, 10));
        let mut ai = armed();
        ai.observe_turn_start_hostiles(&game, 0);
        assert!(ai.frontier_watch_sightings.is_empty(), "{kind}");
    }
}

#[test]
fn a_friend_minor_or_active_war_is_not_a_peaceful_major_warning() {
    let (game, _) = watched_frontier();
    let mut friend = game.clone();
    friend.players[0].friends_until.insert(1, game.turn + 20);
    let mut minor = game.clone();
    minor.players[1].is_minor = true;
    let mut war = game.clone();
    war.at_war.insert((0, 1));
    for case in [friend, minor, war] {
        let mut ai = armed();
        ai.observe_turn_start_hostiles(&case, 0);
        assert!(ai.frontier_watch_sightings.is_empty());
        assert!(ai.frontier_walls_research_goal(&case, 0).is_none());
    }
}

#[test]
fn a_frontier_sighting_cannot_arm_a_different_city() {
    let (mut game, frontier) = watched_frontier();
    let quiet = game.found_city_for(0, (10, 20), None);
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    assert!(ai.frontier_walls_threat(&game, 0, frontier).is_some());
    assert!(ai.frontier_walls_threat(&game, 0, quiet).is_none());
    assert!(ai.frontier_walls_threat(&game, 0, u32::MAX).is_none());
}

#[test]
fn expired_or_future_sightings_do_not_keep_an_unstarted_wall_armed() {
    let (mut game, frontier) = watched_frontier();
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    assert!(ai.frontier_walls_threat(&game, 0, frontier).is_some());
    for uid in game.player_unit_ids(1) {
        game.remove_unit(uid);
    }
    let mut later = game.clone();
    later.turn += later.standard_duration(FRONTIER_WATCH_STANDARD) + 1;
    assert!(ai.frontier_walls_research_goal(&later, 0).is_none());
    ai.remember_frontier_watch_sightings(&later, 0);
    assert!(ai.frontier_watch_sightings.is_empty());

    ai.frontier_watch_sightings
        .insert((frontier, 1), game.turn + 1);
    assert!(ai.frontier_walls_research_goal(&game, 0).is_none());
    ai.remember_frontier_watch_sightings(&game, 0);
    assert!(ai.frontier_watch_sightings.is_empty());
}

#[test]
fn the_original_capital_still_uses_its_separate_policy() {
    let (mut game, _) = watched_frontier();
    let capital = game
        .player_city_ids(0)
        .into_iter()
        .find(|cid| game.cities[cid].is_capital)
        .unwrap();
    replace_soldier(&mut game, "warrior", (5, 10));
    game.host_observed = Arc::new(game.wdisk((12, 10), 8).into_iter().collect());
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    assert!(ai.capital_walls_research_threat(&game, 0).is_some());
    assert!(ai.frontier_watch_sightings.is_empty());
    assert!(ai.frontier_walls_research_goal(&game, 0).is_none());
    assert!(ai.frontier_walls_threat(&game, 0, capital).is_none());
}

#[test]
fn an_invested_wall_finishes_after_the_sighting_expires() {
    let (mut game, frontier) = watched_frontier();
    game.players[0].techs.insert(crate::name!("masonry"));
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&frontier].queue.first(), Some(&walls()));
    game.cities.get_mut(&frontier).unwrap().production = 5.0;
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.apply(
        0,
        &Action::Produce {
            city: frontier,
            item: builder,
        },
    )
    .unwrap();
    assert!(game.item_invested_production(frontier, &walls()) > 0.0);
    for uid in game.player_unit_ids(1) {
        game.remove_unit(uid);
    }
    game.turn += game.standard_duration(FRONTIER_WATCH_STANDARD) + 1;
    ai.remember_frontier_watch_sightings(&game, 0);
    assert!(ai.frontier_walls_threat(&game, 0, frontier).is_none());
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&frontier].queue.first(), Some(&walls()));
}

#[test]
fn a_nearly_finished_settler_finishes_before_the_first_wall() {
    let (mut game, frontier) = watched_frontier();
    game.players[0].techs.insert(crate::name!("masonry"));
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    game.apply(
        0,
        &Action::Produce {
            city: frontier,
            item: settler.clone(),
        },
    )
    .unwrap();
    let production = game.city_yields(frontier).production.max(0.1);
    let cost = game.item_cost_for_city(0, frontier, &settler);
    game.cities.get_mut(&frontier).unwrap().production = cost - 1.5 * production;
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&frontier].queue.first(), Some(&settler));
    game.cities.get_mut(&frontier).unwrap().production = 0.0;
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&frontier].queue.first(), Some(&walls()));
}

fn quote_native(game: &mut Game, cid: u32, item: &Item, turns: f64) {
    Arc::make_mut(&mut game.host_buildable)
        .entry(cid)
        .or_default()
        .insert(
            Game::production_block_key(item),
            crate::game::HostMenuEntry {
                cost: None,
                turns: Some(turns),
            },
        );
}

#[test]
fn frontier_walls_respect_the_city_quote_when_the_base_rate_disagrees() {
    let (mut game, front) = watched_frontier();
    game.players[0].techs.insert(crate::name!("masonry"));
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.cities.get_mut(&front).unwrap().queue = vec![builder.clone()];
    quote_native(&mut game, front, &walls(), 7.0);
    let cost = game.item_cost_for_city(0, front, &builder);
    let rate = game.city_yields(front).production.max(0.1);
    assert!(cost > 2.0 * rate);
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&game, 0);
    for (paid, quote, expected) in [
        (cost - 2.0 * rate, 1.0, builder.clone()),
        (cost - 0.5 * rate, 2.0, walls()),
        (0.0, 1.0, walls()),
        (cost - 0.5 * rate, -1.0, builder.clone()),
        (cost - 2.0 * rate, 0.0, walls()),
        (cost - 0.5 * rate, f64::NAN, builder.clone()),
        (cost - 2.0 * rate, f64::INFINITY, walls()),
    ] {
        let mut board = game.clone();
        board.cities.get_mut(&front).unwrap().production = paid;
        quote_native(&mut board, front, &builder, quote);
        assert!(board.can_produce(0, front, &walls()));
        ai.claim_frontier_walls_before_the_surprise(&mut board, 0);
        assert_eq!(
            board.cities[&front].queue.first(),
            Some(&expected),
            "paid {paid}, quote {quote}"
        );
    }
    game.cities.get_mut(&front).unwrap().queue.clear();
    game.turn += 1;
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&walls()));
}

fn native_science_front() -> (Game, u32, Item) {
    let (mut game, front) = watched_frontier();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    game.players[0].techs.insert(crate::name!("masonry"));
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    for uid in game.player_unit_ids(1) {
        game.remove_unit(uid);
    }
    game.spawn_test_unit("cavalry", 1, (27, 10));
    game.spawn_test_unit("cuirassier", 1, (28, 10));
    crate::game::install_test_district(&mut game, front, "campus");
    Arc::make_mut(&mut game.observed_city_yield_adjustments).insert(
        front,
        crate::rules::Yields {
            science: 24.0,
            ..Default::default()
        },
    );
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    quote_native(&mut game, front, &builder, 4.0);
    quote_native(&mut game, front, &walls(), 2.0);
    game.cities.get_mut(&front).unwrap().queue = vec![builder.clone()];
    (game, front, builder)
}

#[test]
fn a_native_science_hub_uses_the_following_queue_without_stalling_the_finisher() {
    let (mut game, front, builder) = native_science_front();
    let mut ai = AdvancedAi::new();
    ai.enable_capital_walls_before_the_surprise();

    let consulate = Item::Building {
        building: crate::name!("consulate"),
    };
    quote_native(&mut game, front, &consulate, 1.0);
    game.cities.get_mut(&front).unwrap().queue = vec![consulate.clone()];
    ai.remember_frontier_watch_sightings(&game, 0);
    assert!(
        ai.native_frontier_wall_warning.is_some(),
        "two dangerous troops at the gate"
    );
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&consulate));

    game.turn += 1;
    game.cities.get_mut(&front).unwrap().queue = vec![builder.clone()];
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "NEUTRAL".into());
    ai.remember_frontier_watch_sightings(&game, 0);

    let mut no_quote = game.clone();
    Arc::make_mut(&mut no_quote.host_buildable).remove(&front);
    ai.claim_frontier_walls_before_the_surprise(&mut no_quote, 0);
    assert_eq!(no_quote.cities[&front].queue.first(), Some(&builder));

    let mut slow = game.clone();
    quote_native(&mut slow, front, &walls(), 3.0);
    ai.claim_frontier_walls_before_the_surprise(&mut slow, 0);
    assert_eq!(slow.cities[&front].queue.first(), Some(&builder));

    let mut soon = game.clone();
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    quote_native(&mut soon, front, &settler, 2.0);
    soon.cities.get_mut(&front).unwrap().queue = vec![settler.clone()];
    ai.claim_frontier_walls_before_the_surprise(&mut soon, 0);
    assert_eq!(soon.cities[&front].queue.first(), Some(&settler));

    let mut expired = game.clone();
    expired.turn += SCIENCE_HUB_WARNING_TURNS;
    ai.claim_frontier_walls_before_the_surprise(&mut expired, 0);
    assert_eq!(expired.cities[&front].queue.first(), Some(&builder));

    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&walls()));
}

#[test]
fn no_native_hub_warning_for_neutral_small_or_different_setup_boards() {
    let (game, front, builder) = native_science_front();
    for control in [
        "policy off",
        "no hostility",
        "no key science",
        "religion on",
        "not native",
        "one attacker",
        "not online",
    ] {
        let mut board = game.clone();
        let mut ai = AdvancedAi::new();
        if control != "policy off" {
            ai.enable_capital_walls_before_the_surprise();
        }
        match control {
            "no hostility" => {
                board.players[1]
                    .observed_diplomatic_state
                    .insert(0, "NEUTRAL".into());
            }
            "no key science" => {
                Arc::make_mut(&mut board.observed_city_yield_adjustments)
                    .get_mut(&front)
                    .unwrap()
                    .science = 2.0
            }
            "religion on" => board.victory_conditions.religious = true,
            "not native" => board.host_observed = Arc::default(),
            "one attacker" => board.remove_unit(board.player_unit_ids(1)[0]),
            "not online" => board.game_speed = crate::setup::GameSpeed::Standard,
            _ => {}
        }
        ai.remember_frontier_watch_sightings(&board, 0);
        assert!(ai.native_frontier_wall_warning.is_none(), "{control}");
        ai.claim_native_frontier_hub_walls(&mut board, 0);
        assert_eq!(
            board.cities[&front].queue.first(),
            Some(&builder),
            "{control}"
        );
    }
}

fn native_watched_approach() -> (Game, u32, Item) {
    let (mut game, front, builder) = native_science_front();
    Arc::make_mut(&mut game.observed_city_yield_adjustments).remove(&front);
    replace_soldier(&mut game, "cuirassier", (28, 10));
    game.spawn_test_unit("ranger", 1, (29, 10));
    quote_native(&mut game, front, &walls(), 4.0);
    (game, front, builder)
}

#[test]
fn native_approach_starts_quoted_walls_before_war_even_outside_the_science_hub() {
    let (mut game, front, _) = native_watched_approach();
    let mut ai = AdvancedAi::new();
    ai.enable_capital_walls_before_the_surprise();
    ai.remember_frontier_watch_sightings(&game, 0);
    assert!(ai.native_frontier_wall_warning.is_none());
    assert!(!game.is_at_war(0, 1));
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&front].queue.first(), Some(&walls()));
}

#[test]
fn native_approach_needs_an_unfriendly_stronger_visible_column_and_a_short_legal_quote() {
    let (game, front, builder) = native_watched_approach();
    for control in [
        "policy off",
        "neutral",
        "parity",
        "only one",
        "out of sight",
        "no quote",
        "slow",
        "nearly done",
        "religion enabled",
    ] {
        let mut board = game.clone();
        let mut ai = AdvancedAi::new();
        if control != "policy off" {
            ai.enable_capital_walls_before_the_surprise();
        }
        match control {
            "neutral" => {
                board.players[1]
                    .observed_diplomatic_state
                    .insert(0, "NEUTRAL".into());
            }
            "parity" => {
                Arc::make_mut(&mut board.observed_military_power).insert(1, 101.0);
            }
            "only one" => replace_soldier(&mut board, "cuirassier", (28, 10)),
            "out of sight" => {
                board.host_observed = Arc::new(board.wdisk((24, 10), 2).into_iter().collect());
            }
            "no quote" => {
                Arc::make_mut(&mut board.host_buildable).remove(&front);
            }
            "slow" => quote_native(&mut board, front, &walls(), 5.0),
            "nearly done" => quote_native(&mut board, front, &builder, 1.0),
            "religion enabled" => board.victory_conditions.religious = true,
            _ => {}
        }
        ai.claim_frontier_walls_before_the_surprise(&mut board, 0);
        assert_eq!(
            board.cities[&front].queue.first(),
            Some(&builder),
            "{control}"
        );
    }
}

#[test]
fn repeating_the_native_approach_claim_does_not_start_another_frontier_wall() {
    let (mut game, front, builder) = native_watched_approach();
    let second = game.found_city_for(0, (26, 7), None);
    game.cities.get_mut(&second).unwrap().queue = vec![builder.clone()];
    quote_native(&mut game, second, &builder, 4.0);
    quote_native(&mut game, second, &walls(), 4.0);
    let mut ai = AdvancedAi::new();
    ai.enable_capital_walls_before_the_surprise();
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    let queues = [&game.cities[&front].queue, &game.cities[&second].queue];
    assert_eq!(
        queues
            .iter()
            .filter(|q| q.first() == Some(&walls()))
            .count(),
        1
    );
}

fn early_native_two_cities() -> (Game, u32, AdvancedAi) {
    let (mut game, frontier) = watched_frontier();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    game.players[0].techs.insert(crate::name!("masonry"));
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    game.cities.get_mut(&frontier).unwrap().queue.clear();
    let capital = game
        .player_city_ids(0)
        .into_iter()
        .find(|cid| game.cities[cid].is_capital)
        .unwrap();
    game.cities.get_mut(&capital).unwrap().queue = vec![walls()];
    game.spawn_test_unit("cavalry", 1, (26, 10));
    game.spawn_test_unit("warrior", 1, (25, 11));
    game.spawn_test_unit("cuirassier", 1, (28, 10));
    quote_native(&mut game, frontier, &walls(), 9.0);
    let mut ai = AdvancedAi::new();
    ai.enable_capital_walls_before_the_surprise();
    (game, frontier, ai)
}

#[test]
fn the_second_city_uses_an_empty_nine_turn_queue_against_the_visible_early_column() {
    let (mut game, frontier, ai) = early_native_two_cities();
    ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
    assert_eq!(game.cities[&frontier].queue.first(), Some(&walls()));
}

#[test]
fn frontier_opening_preserves_active_production_and_requires_a_real_column() {
    for reason in [
        "finisher",
        "neutral",
        "late",
        "fog",
        "walled",
        "missing_quote",
    ] {
        let (mut game, frontier, ai) = early_native_two_cities();
        match reason {
            "finisher" => {
                game.cities.get_mut(&frontier).unwrap().queue = vec![Item::Unit {
                    unit: crate::name!("slinger"),
                }];
            }
            "neutral" => {
                game.players[1]
                    .observed_diplomatic_state
                    .insert(0, "NEUTRAL".into());
            }
            "late" => game.turn = 46,
            "fog" => game.host_observed = Arc::new(BTreeSet::from([(24, 10)])),
            "walled" => {
                game.cities
                    .get_mut(&frontier)
                    .unwrap()
                    .buildings
                    .push(crate::name!("walls"));
            }
            "missing_quote" => game.host_buildable = Arc::default(),
            _ => unreachable!(),
        }
        ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
        assert_ne!(
            game.cities[&frontier].queue.first(),
            Some(&walls()),
            "{reason}"
        );
    }
}

#[test]
fn early_frontier_walls_replace_only_a_builder_without_invested_production() {
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    for (paid, saved, walls_claimed) in [(0.0, 0.0, true), (4.0, 0.0, false), (0.0, 4.0, false)] {
        let (mut game, frontier, ai) = early_native_two_cities();
        let city = game.cities.get_mut(&frontier).unwrap();
        city.queue = vec![builder.clone()];
        city.production = paid;
        city.production_progress
            .insert(Game::item_progress_key(&builder), saved);
        ai.claim_frontier_walls_before_the_surprise(&mut game, 0);
        let expected = if walls_claimed {
            walls()
        } else {
            builder.clone()
        };
        assert_eq!(
            game.cities[&frontier].queue.first(),
            Some(&expected),
            "{paid}/{saved}"
        );
    }
}

/// A peaceful rival at 1.2 times our power parks `soldiers` Warriors within
/// six tiles of the frontier city.
fn massed_frontier(soldiers: usize) -> (Game, u32) {
    let (mut game, frontier) = watched_frontier();
    Arc::make_mut(&mut game.observed_military_power).insert(1, 120.0);
    game.players[0].techs.insert(crate::name!("masonry"));
    for unit in game.player_unit_ids(1) {
        game.remove_unit(unit);
    }
    for at in [(29, 10), (29, 11), (30, 10)].into_iter().take(soldiers) {
        assert!(game.wdist(at, game.cities[&frontier].pos) <= MASSING_TILES);
        game.spawn_test_unit("warrior", 1, at);
    }
    (game, frontier)
}

fn walls_after_a_turn_of_watching(mut ai: AdvancedAi, game: &mut Game, frontier: u32) -> bool {
    ai.observe_turn_start_hostiles(game, 0);
    ai.claim_frontier_walls_before_the_surprise(game, 0);
    game.cities[&frontier].queue.first() == Some(&walls())
}

fn reading_the_massing() -> AdvancedAi {
    let mut ai = armed();
    ai.enable_frontier_walls_read_the_massing();
    ai
}

#[test]
fn a_column_in_sight_starts_the_walls_at_any_power_ratio() {
    let (mut game, frontier) = massed_frontier(3);
    assert!(
        !walls_after_a_turn_of_watching(armed(), &mut game, frontier),
        "at 1.2 times our power the ratio alone stays silent"
    );
    assert!(walls_after_a_turn_of_watching(
        reading_the_massing(),
        &mut game,
        frontier
    ));
}

#[test]
fn two_soldiers_or_a_friends_column_are_not_a_massing() {
    let (mut game, frontier) = massed_frontier(2);
    assert!(!walls_after_a_turn_of_watching(
        reading_the_massing(),
        &mut game,
        frontier
    ));
    let (mut game, frontier) = massed_frontier(3);
    game.players[0].friends_until.insert(1, game.turn + 20);
    assert!(!walls_after_a_turn_of_watching(
        reading_the_massing(),
        &mut game,
        frontier
    ));
}

#[test]
fn a_column_that_left_stops_arming_after_the_watch_window() {
    let (mut game, _) = massed_frontier(3);
    let mut ai = reading_the_massing();
    ai.observe_turn_start_hostiles(&game, 0);
    assert_eq!(ai.frontier_massings.len(), 1);
    for unit in game.player_unit_ids(1) {
        game.remove_unit(unit);
    }
    game.turn += game.standard_duration(FRONTIER_WATCH_STANDARD) + 1;
    ai.observe_turn_start_hostiles(&game, 0);
    assert!(ai.frontier_massings.is_empty());
}

#[test]
fn large_nobarb_board_auto_arms_frontier_walls_read_the_massing_with_parity() {
    let make_board = |barb: bool| {
        let mut g = Game::new_full(6, 74, 46, 742_301, 250, 0, barb);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
        }
        g.found_city_for(0, (10, 10), None);
        let frontier = g.found_city_for(0, (24, 10), None);
        g.cities.get_mut(&frontier).unwrap().pop = 4;
        g.cities.get_mut(&frontier).unwrap().queue = vec![Item::Unit {
            unit: crate::name!("builder"),
        }];
        g.found_city_for(1, (38, 10), None);
        for pid in 2..6 {
            g.found_city_for(pid, (10 + pid as i32 * 8, 30), None);
        }
        g.current = 0;
        g.record_contact(0, 1);
        g.players[0].techs.insert(crate::name!("mining"));
        g.players[0].techs.insert(crate::name!("masonry"));
        Arc::make_mut(&mut g.observed_military_power).insert(0, 100.0);
        Arc::make_mut(&mut g.observed_military_power).insert(1, 120.0);
        for at in [(26, 10), (26, 11), (27, 10)] {
            g.spawn_test_unit("warrior", 1, at);
        }
        g.host_observed = Arc::new(g.wdisk((24, 10), 8).into_iter().collect());
        g.turn = 30;
        g.board_written();
        (g, frontier)
    };

    let mut nobarb_ai = armed();
    assert!(!nobarb_ai.frontier_walls_read_the_massing);
    let (mut nobarb, frontier) = make_board(false);
    assert!(
        walls_after_a_turn_of_watching(nobarb_ai.clone(), &mut nobarb, frontier),
        "large No-Barbarians planning board auto-arms frontier-walls-read-the-massing"
    );

    let (mut barb_g, barb_frontier) = make_board(true);
    assert!(
        !walls_after_a_turn_of_watching(nobarb_ai.clone(), &mut barb_g, barb_frontier),
        "Barbarian board keeps frontier-walls-read-the-massing opt-in"
    );

    nobarb_ai.set_rival_rules_frozen();
    let (mut frozen_g, frozen_frontier) = make_board(false);
    assert!(
        !walls_after_a_turn_of_watching(nobarb_ai, &mut frozen_g, frozen_frontier),
        "frozen rival keeps frontier-walls-read-the-massing opt-in"
    );
}

fn exposed_queue(walled: bool) -> (Game, u32, Item) {
    let (mut g, cid) = watched_frontier();
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".into());
    let settler = Item::Unit {
        unit: crate::name!("settler"),
    };
    quote_native(&mut g, cid, &settler, 7.0);
    quote_native(
        &mut g,
        cid,
        &Item::Unit {
            unit: crate::name!("warrior"),
        },
        1.0,
    );
    quote_native(
        &mut g,
        cid,
        &Item::Unit {
            unit: crate::name!("slinger"),
        },
        1.0,
    );
    g.cities.get_mut(&cid).unwrap().queue = vec![settler.clone()];
    if walled {
        Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 75);
        g.cities.get_mut(&cid).unwrap().wall_hp = 75;
        g.players[0].techs.insert(crate::name!("archery"));
        quote_native(
            &mut g,
            cid,
            &Item::Unit {
                unit: crate::name!("archer"),
            },
            5.0,
        );
        g.spawn_test_unit("catapult", 1, (30, 11));
        g.spawn_test_unit("swordsman", 1, (30, 10));
    } else {
        g.spawn_test_unit("warrior", 1, (26, 10));
        g.spawn_test_unit("warrior", 1, (25, 10));
    }
    (g, cid, settler)
}

#[test]
fn a_fast_local_defender_before_masonry_at_coba() {
    let (mut g, cid, _) = exposed_queue(false);
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&g, 0);
    ai.claim_frontier_walls_before_the_surprise(&mut g, 0);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("warrior")
        })
    );
}

#[test]
fn an_escorted_siege_gun_calls_a_shooter_behind_the_finished_walls() {
    let (mut g, cid, _) = exposed_queue(true);
    let mut ai = armed();
    ai.observe_turn_start_hostiles(&g, 0);
    ai.claim_frontier_walls_before_the_surprise(&mut g, 0);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("archer")
        })
    );
}

#[test]
fn local_defense_keeps_the_wall_the_paid_settler_and_the_prophet() {
    let (g, cid, settler) = exposed_queue(false);
    let check = |mut g: Game, expected: &Item| {
        let mut ai = armed();
        ai.observe_turn_start_hostiles(&g, 0);
        ai.claim_frontier_walls_before_the_surprise(&mut g, 0);
        assert_eq!(g.cities[&cid].queue.first(), Some(expected));
    };
    let mut paid = g.clone();
    paid.cities.get_mut(&cid).unwrap().production = 10.0;
    check(paid, &settler);
    let mut site = g.clone();
    let shrine = Item::Building {
        building: crate::name!("shrine"),
    };
    site.cities.get_mut(&cid).unwrap().queue = vec![shrine.clone()];
    check(site, &shrine);
    let mut ready = g.clone();
    ready.players[0].techs.insert(crate::name!("masonry"));
    quote_native(&mut ready, cid, &walls(), 4.0);
    check(ready, &walls());
    let mut slow = g.clone();
    Arc::make_mut(&mut slow.host_buildable).remove(&cid);
    check(slow, &settler);
    let mut guarded = g.clone();
    guarded.spawn_test_unit("warrior", 0, (23, 10));
    check(guarded, &settler);
    let mut peace = g.clone();
    peace.peace_treaties.insert((0, 1), g.turn + 1);
    check(peace, &settler);
    let mut off = g.clone();
    AdvancedAi::new().claim_frontier_walls_before_the_surprise(&mut off, 0);
    assert_eq!(off.cities[&cid].queue.first(), Some(&settler));

    let (walled, _, _) = exposed_queue(true);
    let mut hidden = walled.clone();
    Arc::make_mut(&mut hidden.host_observed).remove(&(30, 11));
    check(hidden, &settler);
    let mut equipped = walled.clone();
    equipped.spawn_test_unit("archer", 0, (12, 10));
    check(equipped, &settler);
    let mut slow = walled;
    quote_native(
        &mut slow,
        cid,
        &Item::Unit {
            unit: crate::name!("archer"),
        },
        6.0,
    );
    check(slow, &settler);
}

#[test]
fn paid_shooter_can_resume_when_the_gun_moves_out_of_view_but_both_escorts_remain() {
    let (mut g, cid, settler) = exposed_queue(true);
    let archer = Item::Unit {
        unit: crate::name!("archer"),
    };
    Arc::make_mut(&mut g.host_observed).remove(&(30, 11));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&archer), 7.0);
    let mut one = g.clone();
    Arc::make_mut(&mut one.host_observed).remove(&(30, 10));
    armed().claim_frontier_walls_before_the_surprise(&mut one, 0);
    assert_eq!(one.cities[&cid].queue.first(), Some(&settler));
    armed().claim_frontier_walls_before_the_surprise(&mut g, 0);
    assert_eq!(g.cities[&cid].queue.first(), Some(&archer));
}

#[test]
fn only_a_faster_guard_can_displace_a_fresh_short_build() {
    let (mut g, cid, settler) = exposed_queue(false);
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    quote_native(&mut g, cid, &builder, 2.0);
    g.cities.get_mut(&cid).unwrap().queue = vec![builder.clone()];
    let check = |mut game: Game, expected: &Item| {
        armed().claim_frontier_walls_before_the_surprise(&mut game, 0);
        assert_eq!(game.cities[&cid].queue.first(), Some(expected));
    };
    check(
        g.clone(),
        &Item::Unit {
            unit: crate::name!("warrior"),
        },
    );
    let mut paid = g.clone();
    paid.cities.get_mut(&cid).unwrap().production = 7.0;
    check(paid, &builder);
    let mut saved = g.clone();
    saved
        .cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(&settler), 56.0);
    check(saved, &builder);
    quote_native(&mut g, cid, &builder, 1.0);
    check(g, &builder);
}
