use super::super::near_rival_deterrence::DETERRENCE_NEAR_TILES;
use super::super::near_rival_deterrence_holds_late_2::BUILDUP_WINDOW_STANDARD;
use super::*;
use crate::ai::advanced::tests::{strategic_wonder_fixture, wonder_plan};

/// The Mahabodhi Temple (a Diplomatic-point wonder) nearly built in a
/// Diplomatic seat's city, and a met major at peace with a city within the
/// deterrent's radius. Returns the game, the city and the wonder.
fn board() -> (Game, u32, Item) {
    let (mut game, city) = strategic_wonder_fixture(6_401, "mahabodhi_temple");
    let item = game
        .producible_items(0, city)
        .into_iter()
        .find(|item| matches!(item, Item::Wonder { wonder, .. } if *wonder == "mahabodhi_temple"))
        .expect("fixture: the Mahabodhi Temple is producible");
    let cost = game.item_cost_for_city(0, city, &item);
    let key = Game::item_progress_key(&item);
    game.cities
        .get_mut(&city)
        .unwrap()
        .production_progress
        .insert(key, cost * 0.95);
    let home = game.cities[&city].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=DETERRENCE_NEAR_TILES).contains(&game.wdist(**pos, home))
                && game.rules.is_passable(tile)
                && !game.rules.is_water(tile)
                && tile.owner_city.is_none()
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.place_city(1, sites[0], None);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    (game, city, item)
}

fn power(game: &mut Game, pid: usize, value: f64) {
    std::sync::Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

/// The neighbour's army quadruples over the buildup window ending at the
/// board's turn while ours holds at 100: the outgrown-army latch.
fn buildup(ai: &mut AdvancedAi, game: &mut Game) {
    let window = game.standard_duration(BUILDUP_WINDOW_STANDARD).max(2);
    let end = game.turn.max(window + 5);
    let start = end + 1 - window;
    for step in 0..window {
        game.turn = start + step;
        let theirs = 100.0 + 300.0 * f64::from(step) / f64::from(window - 1);
        power(game, 0, 100.0);
        power(game, 1, theirs);
        ai.record_deterrence_buildup(game, 0);
    }
}

fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_diplo_seat_wonder_claim();
    ai.enable_outgrown_army_holds_the_claims();
    if gene {
        ai.enable_statue_claim_outlasts_the_army_hold();
    }
    ai
}

fn head_after_claims(ai: &mut AdvancedAi, game: &Game, city: u32) -> Option<Item> {
    let mut after = game.clone();
    let plan = wonder_plan(GrandStrategy::Diplomacy, after.turn);
    ai.run_idle_queue_claims(&mut after, 0, &plan);
    after.cities[&city].queue.first().cloned()
}

/// See the module: under the outgrown-army hold the Diplomatic-point wonder
/// is claimed only with the gene on; without the hold it is claimed either
/// way; under a threatening war's hold it is not.
#[cfg(any())]
fn the_wonder_claim_runs_through_the_outgrown_army_hold() {
    let (game, city, wonder) = board();

    let mut off = seat(false);
    let mut off_game = game.clone();
    buildup(&mut off, &mut off_game);
    assert!(
        off.outgrown_army_holds_the_claims_holds(&off_game, 0),
        "fixture: the hold holds"
    );
    assert_ne!(
        head_after_claims(&mut off, &off_game, city),
        Some(wonder.clone())
    );

    let mut on = seat(true);
    let mut on_game = game.clone();
    buildup(&mut on, &mut on_game);
    assert!(on.outgrown_army_holds_the_claims_holds(&on_game, 0));
    assert_eq!(
        head_after_claims(&mut on, &on_game, city),
        Some(wonder.clone())
    );

    // No hold (no buildup read): claimed with the gene off as well.
    let mut quiet = seat(false);
    let mut quiet_game = game.clone();
    quiet_game.turn = on_game.turn;
    assert!(!quiet.outgrown_army_holds_the_claims_holds(&quiet_game, 0));
    assert_eq!(
        head_after_claims(&mut quiet, &quiet_game, city),
        Some(wonder)
    );
}

/// The gate itself: no hold, always; a hold, only the outgrown-army one with
/// the gene on, the Diplomatic victory on and a seat a Statue claim serves.
#[cfg(any())]
fn only_the_outgrown_army_hold_is_passed() {
    let (game, _, _) = board();
    assert!(game.victory_conditions.diplomatic, "fixture: Diplomatic on");
    let off = seat(false);
    let on = seat(true);
    for ai in [&off, &on] {
        assert!(ai.statue_claims_run(&game, false, false));
    }
    assert!(!off.statue_claims_run(&game, true, true));
    assert!(on.statue_claims_run(&game, true, true));
    // A threatening war's hold (not the outgrown one) holds them either way.
    assert!(!off.statue_claims_run(&game, true, false));
    assert!(!on.statue_claims_run(&game, true, false));

    // Diplomatic victory off: held, as with the gene off.
    let mut no_diplo = game.clone();
    no_diplo.victory_conditions.diplomatic = false;
    assert!(!on.statue_claims_run(&no_diplo, true, true));
    assert!(on.statue_claims_run(&no_diplo, false, false));

    // A seat neither Statue claim serves (a Domination seat): held.
    let mut conquest = AdvancedAi::targeting(VictoryTarget::Domination);
    conquest.enable_diplo_seat_wonder_claim();
    conquest.enable_outgrown_army_holds_the_claims();
    conquest.enable_statue_claim_outlasts_the_army_hold();
    assert!(!conquest.statue_claims_run(&game, true, true));
}
