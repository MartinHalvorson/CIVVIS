use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[test]
fn sim_seat_reads_the_settler_lens_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers("sim-seat-reads-the-settler-lens", |ai| {
        ai.sim_seat_reads_the_settler_lens_on()
    });
}

/// Two majors on a board cleared of cities: a rival city of ten at `rival`,
/// our capital at least ten tiles from both it and `site`, four tiles from the
/// rival, which is all our seat has explored. Returns the game, the site and
/// the rival's plot.
fn hidden_rival() -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 40, 24, 918, 250, 0, false);
    game.clear_mirror_cities();
    let land: Vec<Pos> = game
        .map
        .tiles
        .values()
        .filter(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
        .map(|tile| tile.pos)
        .collect();
    let (rival, site, home) = land
        .iter()
        .find_map(|rival| {
            let site = land.iter().find(|site| game.wdist(*rival, **site) == 4)?;
            let home = land
                .iter()
                .find(|home| game.wdist(**home, *site) >= 10 && game.wdist(**home, *rival) >= 10)?;
            Some((*rival, *site, *home))
        })
        .expect("fixture: a rival plot, a site four tiles off and a far home");
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    game.found_city_for(0, home, None);
    let city = game.found_city_for(1, rival, None);
    game.cities.get_mut(&city).unwrap().pop = 10;
    game.players[0].explored = game.wdisk(site, 1).into_iter().collect();
    (game, site, rival)
}

/// The rate a city founded at `site` would read on `board`.
fn founded_rate(board: &Game, site: Pos) -> f64 {
    let mut forecast = board.speculative_clone();
    let city = forecast.found_city_for(0, site, None);
    let city = forecast.cities[&city].clone();
    forecast.settlement_loyalty_per_turn(&city)
}

/// The view never saw the rival city four tiles from the site, so its
/// forecast misses the pressure; with the board's lens the same forecast
/// reads the site as losing Loyalty. An unexplored plot gets no reading.
#[test]
fn the_lens_reads_a_rival_city_the_view_never_saw() {
    let (game, site, rival) = hidden_rival();
    let lens = game.board_settler_lens(0);
    let at = |pos: Pos| {
        lens.plots
            .iter()
            .find(|(plot, _)| *plot == pos)
            .map(|(_, p)| *p)
    };
    assert!(
        at(site).is_some_and(|pressure| pressure < 0.0),
        "the lens reads the rival's pressure"
    );
    assert!(at(rival).is_none(), "an unexplored plot gets no reading");

    let mut view = game.player_decision_view(0);
    assert!(
        view.cities.values().all(|city| city.owner == 0),
        "fixture: the view holds no rival city"
    );
    let blind = founded_rate(&view, site);
    view.observed_settlement_loyalty = Some(Arc::new(lens));
    let lensed = founded_rate(&view, site);
    assert!(
        lensed < 0.0,
        "with the lens the view reads the loss: {lensed}"
    );
    assert!(
        blind > lensed + 30.0,
        "blind {blind} against lensed {lensed}"
    );
}

/// The lens is the engine's own rule: on the board, where the rival city is
/// real, a founded city reads the same rate with the lens as without it.
#[test]
fn the_lens_matches_the_engine_on_the_board() {
    let (game, site, _) = hidden_rival();
    let mut board = game.speculative_clone();
    let without = founded_rate(&board, site);
    board.observed_settlement_loyalty = Some(Arc::new(game.board_settler_lens(0)));
    let with = founded_rate(&board, site);
    assert!(
        (with - without).abs() < 1e-9,
        "lens {with} against engine {without}"
    );
}
