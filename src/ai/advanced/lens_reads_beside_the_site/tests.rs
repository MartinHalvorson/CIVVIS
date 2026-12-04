use super::*;
use crate::game::NativeSettlementPressure;

/// A two-player board with our capital founded, a land `site` four or more
/// tiles from it, and plots one, two and three tiles from the site.
fn fixture() -> (Game, Pos, [Pos; 3]) {
    let mut game = Game::new_full(2, 30, 20, 918, 250, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("the player opens with a settler");
    game.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let land = |game: &Game, pos: &Pos| {
        let tile = &game.map.tiles[pos];
        !game.rules.is_water(tile) && game.rules.is_passable(tile)
    };
    let mut plots: Vec<Pos> = game.map.tiles.keys().copied().collect();
    plots.sort();
    let site = plots
        .iter()
        .copied()
        .find(|pos| land(&game, pos) && game.wdist(*pos, home) == 5)
        .expect("fixture: land five tiles from the capital");
    let at = |distance: i32| {
        plots
            .iter()
            .copied()
            .find(|pos| game.wdist(*pos, site) == distance)
            .expect("fixture: a plot at that distance")
    };
    let ring = [at(1), at(2), at(3)];
    (game, site, ring)
}

fn read(game: &mut Game, turn: u32, plots: Vec<(Pos, f64)>) {
    game.observed_settlement_loyalty = Some(Arc::new(NativeSettlementPressure {
        player: 0,
        turn,
        plots,
    }));
}

fn armed() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.person_units_threaten_civilians = true;
    ai
}

#[test]
fn a_condemning_reading_beside_an_unread_site_refuses_it_only_with_the_gene() {
    let (mut g, site, [beside, _, _]) = fixture();
    let turn = g.turn;
    read(&mut g, turn, vec![(beside, -20.0)]);
    let off = AdvancedAi::new();
    assert!(!off.person_units_threaten_civilians, "off by default");
    assert!(off.lens_beside_the_site_verdict(&g, 0, site).is_none());
    assert!(off.native_settlement_risk_verdict(&g, 0, site).is_none());

    let ai = armed();
    let why = ai
        .lens_beside_the_site_verdict(&g, 0, site)
        .expect("the plot beside it reads the floor");
    assert!(why.contains("-20") && why.contains("1 plot"), "{why}");
    // The ordinary, relaxed and watchdog verdicts all ask it.
    assert!(ai.native_settlement_risk_verdict(&g, 0, site).is_some());
}

#[test]
fn distance_and_depth_bound_the_inference() {
    let (mut g, site, [beside, two_away, three_away]) = fixture();
    let turn = g.turn;
    let ai = armed();
    for (plots, refused, case) in [
        (vec![(beside, -15.0)], true, "beside, at the floor"),
        (vec![(beside, -14.0)], false, "beside, a mild reading"),
        (vec![(two_away, -20.0)], true, "two away, on the lens floor"),
        (
            vec![(two_away, -19.0)],
            false,
            "two away, above the lens floor",
        ),
        (vec![(three_away, -20.0)], false, "three away"),
        (vec![], false, "an empty reading"),
    ] {
        read(&mut g, turn, plots);
        assert_eq!(
            ai.lens_beside_the_site_verdict(&g, 0, site).is_some(),
            refused,
            "{case}"
        );
    }
    // A reading of another turn, or of another seat, says nothing.
    read(&mut g, turn + 1, vec![(beside, -20.0)]);
    assert!(ai.lens_beside_the_site_verdict(&g, 0, site).is_none());
    read(&mut g, turn, vec![(beside, -20.0)]);
    g.observed_settlement_loyalty = g.observed_settlement_loyalty.take().map(|reading| {
        let mut reading = Arc::unwrap_or_clone(reading);
        reading.player = 1;
        Arc::new(reading)
    });
    assert!(ai.lens_beside_the_site_verdict(&g, 0, site).is_none());
}

#[test]
fn a_site_the_lens_reads_itself_is_left_to_its_own_reading() {
    let (mut g, site, [beside, _, _]) = fixture();
    let turn = g.turn;
    read(&mut g, turn, vec![(beside, -20.0), (site, -1.0)]);
    let ai = armed();
    assert_eq!(g.native_settlement_pressure(0, site), Some(-1.0));
    assert!(ai.lens_beside_the_site_verdict(&g, 0, site).is_none());
}

#[test]
fn a_marching_settler_drops_a_target_the_lens_condemns() {
    let (mut g, site, [beside, _, _]) = fixture();
    let turn = g.turn;
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let settler = g.spawn_unit("settler", 0, home);
    let ai = armed();
    // No reading: the march goes on.
    assert!(!ai.lens_refuses_the_march(&g, 0, settler, site));
    // The plot beside the target reads the floor.
    read(&mut g, turn, vec![(beside, -20.0)]);
    assert!(ai.lens_refuses_the_march(&g, 0, settler, site));
    assert!(!AdvancedAi::new().lens_refuses_the_march(&g, 0, settler, site));
    // The target itself reads the floor: the arrival's verdict, a turn early.
    read(&mut g, turn, vec![(site, -20.0)]);
    assert!(
        ai.settle_site_frontier_loyalty_verdict(&g, 0, site)
            .is_some(),
        "fixture: the arrival verdict refuses a site the lens reads -20"
    );
    assert!(ai.lens_refuses_the_march(&g, 0, settler, site));
    // A mild reading on the target passes that verdict, and the march goes on.
    read(&mut g, turn, vec![(site, 5.0)]);
    if ai
        .settle_site_frontier_loyalty_verdict(&g, 0, site)
        .is_none()
    {
        assert!(!ai.lens_refuses_the_march(&g, 0, settler, site));
    }
}
