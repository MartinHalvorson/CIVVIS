use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

#[cfg(any())]
fn stalled_expansion_hands_over_the_lane_is_opt_in() {
    opt_in_off_in_both_controllers("stalled-expansion-hands-over-the-lane", |ai| {
        ai.stalled_expansion_hands_over_the_lane
    });
}

/// A two-seat Online game: each seat on its capital, the whole map explored
/// by seat 0, and `extra` more cities founded for seat 0 on open land.
fn fixture(extra: usize) -> (Game, Vec<Pos>) {
    let mut game = Game::new_full(2, 40, 28, 7_931, 250, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    let all: Vec<_> = game.map.tiles.keys().copied().collect();
    game.players[0].explored.extend(all);
    game.game_speed = crate::setup::GameSpeed::Online;
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites = game
        .map
        .tiles
        .iter()
        .filter(|(position, tile)| {
            tile.owner_city.is_none()
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && (4..=8).contains(&game.wdist(home, **position))
        })
        .map(|(position, _)| *position)
        .collect::<Vec<_>>();
    sites.sort();
    for _ in 0..extra {
        found_next(&mut game, &sites);
    }
    game.current = 0;
    (game, sites)
}

fn found_next(game: &mut Game, sites: &[Pos]) {
    let site = sites
        .iter()
        .copied()
        .find(|site| {
            game.cities
                .values()
                .all(|city| game.wdist(city.pos, *site) >= 4)
        })
        .expect("the test map has another city site");
    game.found_city_for(0, site, None);
}

fn seat(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.city_target_floor = 8;
    if on {
        ai.enable_stalled_expansion_hands_over_the_lane();
    }
    ai
}

/// The reviewed stall (142328Z: 4 cities t52-t100 in Expansion, "best lane
/// science at 100% progress"): a Science seat holding its core, short of its
/// city target with sites in reach. The stock seat reads Expansion all the
/// way; the gene follows the lane once the city count has sat still for the
/// stall window, and a new city starts the clock over.
#[cfg(any())]
fn a_stalled_core_follows_the_lane() {
    let (mut game, sites) = fixture(EXPANSION_STALL_CORE_CITIES - 1);
    assert_eq!(game.player_city_ids(0).len(), EXPANSION_STALL_CORE_CITIES);
    let window = game.standard_duration(EXPANSION_STALL_TURNS);
    assert_eq!(window, 20, "20 turns on Online");
    let stock = seat(false);
    let stalled = seat(true);

    game.turn = 40;
    assert!(!stock.phase_specialization_active(&game));
    let stock_plan = stock.assess(&game, 0);
    assert_eq!(
        stock_plan.strategy,
        GrandStrategy::Expansion,
        "the fixture is the reviewed case: a Science seat in its Expansion half"
    );
    assert!(stock_plan.desired_cities > EXPANSION_STALL_CORE_CITIES);
    assert_eq!(stalled.assess(&game, 0).strategy, GrandStrategy::Expansion);
    assert_eq!(
        stock.stalled_expansion_clock.get(),
        None,
        "off: no state is kept"
    );

    // One turn short of the window: still expanding.
    game.turn = 40 + window - 1;
    assert_eq!(stalled.assess(&game, 0).strategy, GrandStrategy::Expansion);

    // The window has passed without a new city.
    game.turn = 40 + window;
    let journal = crate::reasoning::Journal::recording();
    let mut stalled = stalled;
    stalled.attach_journal(journal.handle());
    let held = stalled.assess(&game, 0);
    assert_eq!(
        held.strategy,
        GrandStrategy::Science,
        "on: the stall hands over"
    );
    assert!(journal.since(0).thoughts.iter().any(|thought| thought
        .detail
        .contains("following the assigned victory lane")));
    let stock_plan = stock.assess(&game, 0);
    assert_eq!(stock_plan.strategy, GrandStrategy::Expansion);
    assert_eq!(
        held.desired_cities, stock_plan.desired_cities,
        "the city target the Settlers read is unchanged"
    );

    // A new city restarts the clock: without `lane-once-taken-holds` the
    // plan returns to Expansion until the count sits still again.
    found_next(&mut game, &sites);
    game.turn += 1;
    assert_eq!(stalled.assess(&game, 0).strategy, GrandStrategy::Expansion);
    game.turn += window;
    assert_eq!(stalled.assess(&game, 0).strategy, GrandStrategy::Science);
}

/// Below the core a stall does not hand over, and Domination keeps its own
/// army-checked hand-over.
#[cfg(any())]
fn the_stall_needs_a_core_and_skips_domination() {
    let (mut game, _) = fixture(EXPANSION_STALL_CORE_CITIES - 2);
    let small = seat(true);
    game.turn = 40;
    small.assess(&game, 0);
    game.turn = 40 + game.standard_duration(EXPANSION_STALL_TURNS) + 5;
    assert!(!small.stalled_expansion_hands_over_for(
        &game,
        VictoryTarget::Science,
        EXPANSION_STALL_CORE_CITIES - 1
    ));
    assert!(small.stalled_expansion_hands_over_for(
        &game,
        VictoryTarget::Science,
        EXPANSION_STALL_CORE_CITIES
    ));
    assert!(small.stalled_expansion_hands_over_for(
        &game,
        VictoryTarget::Culture,
        EXPANSION_STALL_CORE_CITIES
    ));
    assert!(!small.stalled_expansion_hands_over_for(
        &game,
        VictoryTarget::Domination,
        EXPANSION_STALL_CORE_CITIES
    ));

    // A lost city does not restart the clock; a new high does.
    let ai = seat(true);
    game.turn = 10;
    ai.note_city_count(&game, 4);
    game.turn = 20;
    ai.note_city_count(&game, 3);
    ai.note_city_count(&game, 4);
    assert_eq!(ai.stalled_expansion_clock.get(), Some((4, 10)));
    ai.note_city_count(&game, 5);
    assert_eq!(ai.stalled_expansion_clock.get(), Some((5, 20)));
}
