use super::*;

/// Two majors: our founded capital, a Settler of ours beside it, every other
/// unit removed, the whole map explored, Early Empire's one Governor Title
/// earned, and a land site six tiles out that the host measured at
/// `pressure` Loyalty a turn. Returns the game, the Settler and the site.
fn measured_frontier(pressure: f64) -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 32, 20, 936_221, 200, 0, false);
    let founder = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .unwrap();
    game.apply(0, &Action::FoundCity { unit: founder })
        .expect("fixture: the capital founds");
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let settler = game.spawn_unit("settler", 0, home);
    game.players[0].explored = game.map.tiles.keys().copied().collect();
    game.players[0].civics.insert(crate::name!("early_empire"));
    game.turn = 60;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            game.wdist(**pos, home) == 6
                && !game.rules.is_water(tile)
                && game.rules.is_passable(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    let site = sites[0];
    game.observed_settlement_loyalty =
        Some(std::sync::Arc::new(crate::game::NativeSettlementPressure {
            player: 0,
            turn: game.turn,
            plots: vec![(site, pressure)],
        }));
    (game, settler, site)
}

/// The live frontier guard; the gene when `gene`; and a Settler of ours that
/// started walking `walked` turns ago.
fn seat(gene: bool, settler: u32, game: &Game, walked: u32) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.frontier_loyalty = true;
    if gene {
        ai.enable_governor_holds_the_frontier_site();
    }
    ai.settler_walk_started.insert(settler, game.turn - walked);
    ai
}

fn native_refusal(verdict: Option<String>) -> bool {
    verdict.is_some_and(|why| why.contains("native nearby-city pressure"))
}

fn plan(game: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
        rush: false,
    }
}

#[test]
fn governor_holds_the_frontier_site_is_opt_in() {
    assert!(!AdvancedAi::new().governor_holds_the_frontier_site);
}

/// A measured site a Governor covers: refused with the gene off, founded
/// with it on, by both the frontier guard and the Science lane's guard.
#[test]
fn a_stranded_settler_founds_where_a_governor_holds() {
    let (game, settler, site) = measured_frontier(-4.0);
    let (per_turn, _) = AdvancedAi::site_forecast_revolt(&game, 0, site, &SiteForecast::new())
        .expect("fixture: the measured site revolts without a Governor");
    assert!(-per_turn + FRONTIER_GOVERNOR_MARGIN <= AdvancedAi::governor_loyalty_cover(&game, 0));

    let off = seat(false, settler, &game, 30);
    assert!(native_refusal(
        off.settle_site_frontier_loyalty_verdict(&game, 0, site)
    ));
    assert!(off.settle_site_loyalty_verdict(&game, 0, site).is_some());

    let on = seat(true, settler, &game, 30);
    assert_eq!(
        on.settle_site_frontier_loyalty_verdict(&game, 0, site),
        None
    );
    assert_eq!(on.settle_site_loyalty_verdict(&game, 0, site), None);
}

/// A fresh Settler, no Governor to post, or a loss no Governor covers keeps
/// the refusal.
#[test]
fn the_site_waits_for_a_stranded_settler_a_free_governor_and_a_coverable_loss() {
    let (game, settler, site) = measured_frontier(-4.0);
    let fresh = seat(true, settler, &game, 2);
    assert!(native_refusal(
        fresh.settle_site_frontier_loyalty_verdict(&game, 0, site)
    ));

    let (mut untitled, settler, site) = measured_frontier(-4.0);
    untitled.players[0]
        .civics
        .remove(&crate::name!("early_empire"));
    assert_eq!(AdvancedAi::postable_governors(&untitled, 0), 0);
    let on = seat(true, settler, &untitled, 30);
    assert!(native_refusal(
        on.settle_site_frontier_loyalty_verdict(&untitled, 0, site)
    ));

    let (deep, settler, site) = measured_frontier(-12.0);
    let on = seat(true, settler, &deep, 30);
    assert!(native_refusal(
        on.settle_site_frontier_loyalty_verdict(&deep, 0, site)
    ));
}

/// On the live host an unmeasured plot keeps the forecast's refusal; on a
/// native board the forecast, which sees every city, is enough.
#[test]
fn the_live_host_needs_a_measured_plot() {
    let (mut game, settler, site) = measured_frontier(-4.0);
    let on = seat(true, settler, &game, 30);
    assert!(on.governor_holds_the_site(&game, 0, site, &SiteForecast::new()));
    game.observed_settlement_loyalty = None;
    assert!(on.governor_holds_the_site(&game, 0, site, &SiteForecast::new()));
    std::sync::Arc::make_mut(&mut game.host_observed).insert(site);
    assert!(!on.governor_holds_the_site(&game, 0, site, &SiteForecast::new()));
}

/// A city of ours a Governor would turn from revolting gets one from the free
/// title; a city no Governor saves, or the gene off, appoints none.
#[test]
fn a_city_losing_loyalty_gets_a_governor() {
    let bleeding = |rate: f64| {
        let (mut game, settler, _) = measured_frontier(-4.0);
        let capital = game.player_city_ids(0)[0];
        game.cities.get_mut(&capital).unwrap().loyalty = 60.0;
        std::sync::Arc::make_mut(
            &mut std::sync::Arc::make_mut(&mut game.host).observed_city_loyalty_per_turn,
        )
        .insert(capital, rate);
        (game, settler, capital)
    };

    let (mut game, settler, capital) = bleeding(-3.0);
    assert_eq!(
        AdvancedAi::frontier_cities_needing_a_governor(&game, 0),
        vec![(capital, 20.0)]
    );
    let p = plan(&game);
    seat(false, settler, &game, 0).post_frontier_governors(&mut game, 0, &p);
    assert!(game.players[0].governor_roster.is_empty());
    let on = seat(true, settler, &game, 0);
    let p = plan(&game);
    on.post_frontier_governors(&mut game, 0, &p);
    // Victor, not the Science plan's Pingala, takes the bleeding city.
    assert_eq!(game.players[0].governor_roster.len(), 1);
    assert_eq!(
        game.players[0].governor_roster["victor"].city,
        Some(capital)
    );

    let (mut game, settler, _) = bleeding(-12.0);
    assert!(AdvancedAi::frontier_cities_needing_a_governor(&game, 0).is_empty());
    let p = plan(&game);
    seat(true, settler, &game, 0).post_frontier_governors(&mut game, 0, &p);
    assert!(game.players[0].governor_roster.is_empty());
}

/// With no title free, a Governor seated in a loyal city that keeps gaining
/// without it moves to the city it would save; one whose city would start
/// losing stays, and so does the plan's first Governor.
#[test]
fn a_governor_moves_from_a_loyal_city_to_the_bleeding_one() {
    let (mut game, settler, site) = measured_frontier(-4.0);
    let capital = game.player_city_ids(0)[0];
    let donor = game.found_city_for(0, site, None);
    game.apply(
        0,
        &Action::AppointGovernor {
            governor: Name::new("magnus"),
            city: donor,
        },
    )
    .expect("fixture: Magnus takes the second city");
    assert_eq!(game.governor_titles_available(0), 0);
    game.cities.get_mut(&donor).unwrap().loyalty = 100.0;
    game.cities.get_mut(&capital).unwrap().loyalty = 60.0;
    let host = std::sync::Arc::make_mut(&mut game.host);
    let rates = std::sync::Arc::make_mut(&mut host.observed_city_loyalty_per_turn);
    rates.insert(capital, -3.0);
    rates.insert(donor, 12.0);

    let p = plan(&game);
    seat(true, settler, &game, 0).post_frontier_governors(&mut game, 0, &p);
    assert_eq!(
        game.players[0].governor_roster["magnus"].city,
        Some(capital)
    );

    // A donor that would start losing without its Governor stays.
    let (mut game, settler, site) = measured_frontier(-4.0);
    let capital = game.player_city_ids(0)[0];
    let donor = game.found_city_for(0, site, None);
    game.apply(
        0,
        &Action::AppointGovernor {
            governor: Name::new("magnus"),
            city: donor,
        },
    )
    .unwrap();
    game.cities.get_mut(&donor).unwrap().loyalty = 100.0;
    game.cities.get_mut(&capital).unwrap().loyalty = 60.0;
    let host = std::sync::Arc::make_mut(&mut game.host);
    let rates = std::sync::Arc::make_mut(&mut host.observed_city_loyalty_per_turn);
    rates.insert(capital, -3.0);
    rates.insert(donor, 6.0);
    let p = plan(&game);
    seat(true, settler, &game, 0).post_frontier_governors(&mut game, 0, &p);
    assert_eq!(game.players[0].governor_roster["magnus"].city, Some(donor));

    // The Science plan's Pingala never leaves its post, however loyal.
    let (mut game, settler, site) = measured_frontier(-4.0);
    let capital = game.player_city_ids(0)[0];
    let donor = game.found_city_for(0, site, None);
    game.apply(
        0,
        &Action::AppointGovernor {
            governor: Name::new("pingala"),
            city: donor,
        },
    )
    .unwrap();
    game.cities.get_mut(&donor).unwrap().loyalty = 100.0;
    game.cities.get_mut(&capital).unwrap().loyalty = 60.0;
    let host = std::sync::Arc::make_mut(&mut game.host);
    let rates = std::sync::Arc::make_mut(&mut host.observed_city_loyalty_per_turn);
    rates.insert(capital, -3.0);
    rates.insert(donor, 12.0);
    let p = plan(&game);
    seat(true, settler, &game, 0).post_frontier_governors(&mut game, 0, &p);
    assert_eq!(game.players[0].governor_roster["pingala"].city, Some(donor));
}
