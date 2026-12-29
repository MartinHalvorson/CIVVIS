use super::*;
use crate::game::install_test_district;
use crate::world::DistrictFoundation;

#[test]
fn launch_pad_holds_its_queue_is_a_native_opt_in_off_in_both_controllers() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "launch-pad-holds-its-queue",
        |ai| ai.launch_pad_holds_its_queue,
    );
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 0,
    }
}

/// A late-game city that placed the empire's first pad, then lent its queue
/// to a Builder: the foundation stays on the tile and the Builder is at the
/// head.
fn board() -> (Game, u32, Item, Item) {
    let mut game = Game::new(2, 32, 24, 5_414, 250, 0);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("starting settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("found city");
    let cid = game.player_city_ids(0)[0];
    game.players[0].techs = game.rules.techs.keys().cloned().collect();
    game.max_turns = 100_000;
    game.turn = game.max_turns / 2;
    game.current = 0;
    install_test_district(&mut game, cid, "industrial_zone");
    game.cities.get_mut(&cid).unwrap().pop = 14;
    let site = *game
        .district_sites(cid, crate::name!("spaceport"))
        .first()
        .expect("the city can place a Spaceport");
    let pad = Item::District {
        district: crate::name!("spaceport"),
        pos: site,
    };
    game.map.tiles.get_mut(&site).unwrap().district_foundation = Some(DistrictFoundation {
        district: crate::name!("spaceport"),
        cost: 900.0,
    });
    let builder = Item::Unit {
        unit: crate::name!("builder"),
    };
    game.cities.get_mut(&cid).unwrap().queue.clear();
    game.apply(
        0,
        &Action::Produce {
            city: cid,
            item: builder.clone(),
        },
    )
    .expect("the Builder borrows the queue");
    assert_eq!(game.cities[&cid].queue.first(), Some(&builder));
    assert_eq!(AdvancedAi::unfinished_launch_pad_site(&game, 0), Some(cid));
    (game, cid, pad, builder)
}

#[test]
fn the_first_pad_goes_back_to_the_head_of_its_city() {
    let (mut game, cid, pad, builder) = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(
        game.cities[&cid].queue.first(),
        Some(&builder),
        "off, the Builder keeps the queue"
    );

    ai.enable_launch_pad_holds_its_queue();
    assert_eq!(ai.launch_pad_hold(&game, 0), Some((cid, pad.clone())));
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&cid].queue.first(), Some(&pad));
}

#[test]
fn a_threatened_pad_city_is_left_to_the_defence() {
    let (mut game, cid, _, builder) = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_launch_pad_holds_its_queue();
    let threatened = StrategicPlan {
        threatened_city: Some(cid),
        ..plan()
    };
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &threatened);
    assert_eq!(game.cities[&cid].queue.first(), Some(&builder));

    game.cities.get_mut(&cid).unwrap().last_attacked = game.turn - 2;
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(
        game.cities[&cid].queue.first(),
        Some(&builder),
        "attacked two turns ago"
    );
}

#[test]
fn the_spy_trainer_skips_the_pad_city_until_a_pad_stands() {
    let (mut game, cid, _, _) = board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!ai.launch_pad_holds_city(&game, 0, cid), "off");
    ai.enable_launch_pad_holds_its_queue();
    assert!(ai.launch_pad_holds_city(&game, 0, cid));

    let site = match ai.launch_pad_hold(&game, 0) {
        Some((_, Item::District { pos, .. })) => pos,
        other => panic!("the pad is held: {other:?}"),
    };
    game.map.tiles.get_mut(&site).unwrap().district_foundation = None;
    install_test_district(&mut game, cid, "spaceport");
    assert!(
        !ai.launch_pad_holds_city(&game, 0, cid),
        "a standing pad ends it"
    );
    assert_eq!(ai.launch_pad_hold(&game, 0), None);
}

fn egypt_progress(game: &mut Game, cid: u32, pad: &Item) {
    game.cities
        .get_mut(&cid)
        .unwrap()
        .production_progress
        .insert(Game::item_progress_key(pad), 441.0);
}

#[test]
fn the_science_race_holds_paid_work_without_the_wider_gene() {
    let (mut game, cid, pad, _) = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!ai.launch_pad_holds_city(&game, 0, cid), "not paid yet");

    egypt_progress(&mut game, cid, &pad);
    assert!(ai.launch_pad_holds_city(&game, 0, cid));
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&cid].queue.first(), Some(&pad));
    assert_eq!(game.item_invested_production(cid, &pad), 441.0);
    assert!(
        !AdvancedAi::targeting(VictoryTarget::Culture).launch_pad_holds_city(&game, 0, cid),
        "another lane still needs the wider gene"
    );
}

#[test]
fn the_paid_first_pad_still_respects_an_emergency_and_a_one_turn_head() {
    let (mut game, cid, pad, builder) = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    egypt_progress(&mut game, cid, &pad);
    let threatened = StrategicPlan {
        threatened_city: Some(cid),
        ..plan()
    };
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &threatened);
    assert_eq!(game.cities[&cid].queue.first(), Some(&builder));

    let entries = [(&builder, 1.0), (&pad, 6.0)]
        .into_iter()
        .map(|(item, turns)| {
            (
                Game::production_block_key(item),
                crate::game::HostMenuEntry {
                    cost: None,
                    turns: Some(turns),
                },
            )
        })
        .collect();
    std::sync::Arc::make_mut(&mut game.host_buildable).insert(cid, entries);
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&cid].queue.first(), Some(&builder));
}

#[test]
fn a_public_expedition_about_to_win_releases_the_first_pad() {
    let (mut game, cid, pad, builder) = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    egypt_progress(&mut game, cid, &pad);
    game.record_contact(0, 1);
    game.players[1]
        .science_projects
        .insert("exoplanet_expedition".into());
    std::sync::Arc::make_mut(&mut game.observed_public_empire_stats).insert(
        1,
        crate::game::ObservedPublicEmpireStats {
            science_victory_points: Some(48.0),
            science_victory_points_needed: Some(50.0),
            science_victory_points_per_turn: Some(1.0),
            ..Default::default()
        },
    );
    assert_eq!(AdvancedAi::science_expedition_clock(&game, 1), Some(2.0));
    assert!(!ai.launch_pad_holds_city(&game, 0, cid));
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&cid].queue.first(), Some(&builder));

    let mut armed = ai;
    armed.enable_launch_pad_holds_its_queue();
    assert!(
        !armed.launch_pad_holds_city(&game, 0, cid),
        "the Science lane's force-on also respects the deadline"
    );
    armed.claim_launch_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&cid].queue.first(), Some(&builder));
}

#[test]
fn a_paid_first_pad_does_not_claim_a_second_after_the_empire_can_launch() {
    let (mut game, cid, pad, builder) = board();
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    egypt_progress(&mut game, cid, &pad);
    game.players[0]
        .science_projects
        .insert("launch_earth_satellite".into());
    assert!(!ai.launch_pad_holds_city(&game, 0, cid));
    ai.claim_launch_pad_holds_its_queue(&mut game, 0, &plan());
    assert_eq!(game.cities[&cid].queue.first(), Some(&builder));
}

#[test]
fn post_delegated_science_redirect_replaces_stock_exchange_and_preserves_units() {
    let (mut g, ranked) =
        crate::ai::industrial_zones::tests::producer_empire("SCIWASTE", 94_202, 1);
    let cid = ranked[0];
    g.turn = 115;
    g.players[0].techs.insert(crate::name!("industrialization"));
    g.players[0].techs.insert(crate::name!("education"));
    g.players[0].techs.insert(crate::name!("chemistry"));
    g.players[0].techs.insert(crate::name!("economics"));
    g.players[0].gold = 400.0;
    g.players[0].gold_per_turn = 30.0;
    crate::game::install_test_district(&mut g, cid, "commercial_hub");
    crate::game::install_test_district(&mut g, cid, "industrial_zone");
    g.cities.get_mut(&cid).unwrap().buildings.extend([
        crate::name!("market"),
        crate::name!("bank"),
        crate::name!("university"),
        crate::name!("workshop"),
        crate::name!("factory"),
    ]);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_victory_drive();
    ai.maintain_science_drive(&g, 0);
    let p = plan();

    // Freshly queued Stock Exchange yields immediately to a buildable Research Lab.
    let stock_ex = Item::Building {
        building: crate::name!("stock_exchange"),
    };
    g.cities.get_mut(&cid).unwrap().queue = vec![stock_ex.clone()];
    ai.claim_launch_pad_holds_its_queue(&mut g, 0, &p);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Building {
            building: crate::name!("research_lab")
        }),
        "freshly queued Stock Exchange yields to Research Lab"
    );

    // Once the Lab stands dark with an IZ and no fuel, Stock Exchange yields
    // to Industrial Zone Logistics to power the Lab for 0 Coal.
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("research_lab"));
    g.cities.get_mut(&cid).unwrap().queue = vec![stock_ex.clone()];
    ai.claim_launch_pad_holds_its_queue(&mut g, 0, &p);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Project {
            project: crate::name!("industrial_zone_logistics")
        }),
        "dark Research Lab replaces Stock Exchange with Industrial Zone Logistics"
    );

    // Once powered, Stock Exchange yields to Campus Research Grants.
    g.players[0].city_power.insert(cid, 10.0);
    g.cities.get_mut(&cid).unwrap().queue = vec![stock_ex];
    ai.claim_launch_pad_holds_its_queue(&mut g, 0, &p);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Project {
            project: crate::name!("campus_research_grants")
        }),
        "powered mature Campus city replaces Stock Exchange with Campus Research Grants"
    );

    // Settlers, Builders and military units are NEVER displaced.
    for keep in [
        Item::Unit {
            unit: crate::name!("settler"),
        },
        Item::Unit {
            unit: crate::name!("builder"),
        },
        Item::Unit {
            unit: crate::name!("knight"),
        },
    ] {
        g.cities.get_mut(&cid).unwrap().queue = vec![keep.clone()];
        ai.claim_launch_pad_holds_its_queue(&mut g, 0, &p);
        assert_eq!(
            g.cities[&cid].queue.first(),
            Some(&keep),
            "post-delegated redirect must never displace {keep:?}"
        );
    }
}

#[test]
fn large_no_barbarians_board_arms_launch_pad_holds_its_queue_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 811_001, 250, 0, false);
    assert!(g.barb_pid.is_none());
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    let cid = g.found_city_for(0, (10, 10), None);
    for pid in 1..6 {
        g.found_city_for(pid, (10 + (pid as i32) * 10, 20), None);
    }
    g.current = 0;
    g.players[0].techs.insert(crate::name!("rocketry"));
    let pad_pos = (11, 10);
    g.cities.get_mut(&cid).unwrap().pop = 10;
    g.cities.get_mut(&cid).unwrap().queue = vec![Item::District {
        district: crate::name!("spaceport"),
        pos: pad_pos,
    }];
    g.board_written();

    let ai = AdvancedAi::new();
    assert!(!ai.launch_pad_holds_its_queue);
    assert!(
        ai.launch_pad_hold(&g, 0).is_some(),
        "large No-Barbarians planning seat auto-arms launch-pad-holds-its-queue"
    );

    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert!(
        frozen.launch_pad_hold(&g, 0).is_none(),
        "frozen rival keeps explicit opt-in gating"
    );

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(6);
    assert!(
        ai.launch_pad_hold(&with_barbs, 0).is_none(),
        "Barbarian-active board keeps explicit opt-in gating"
    );
}
