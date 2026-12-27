use super::*;
use crate::ai::advanced::{GrandStrategy, VictoryTarget};
use std::sync::Arc;

/// Four majors who have all met, can all trade passage, and hold Gold; the
/// turn is off the Culture objective's six-turn purchase cadence for seat 0.
fn four_traders(tourism: f64) -> Game {
    let mut game = Game::new_full(4, 30, 16, 79_104, 200, 0, false);
    for rival in 1..4 {
        game.record_contact(0, rival);
    }
    game.turn = 7;
    for pid in 0..4 {
        game.players[pid].gold = 1_000.0;
        game.players[pid]
            .civics
            .insert(crate::name!("early_empire"));
    }
    Arc::make_mut(&mut game.observed_tourism_per_turn).insert(0, tourism);
    game
}

fn culture_seat(enabled: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    if enabled {
        ai.enable_culture_keeps_every_border_open();
    }
    ai
}

#[cfg(any())]
fn every_rival_grants_passage_in_one_turn() {
    let mut game = four_traders(60.0);
    culture_seat(true).strategic_bilateral_trade(&mut game, 0, None, GrandStrategy::Expansion);

    for rival in 1..4 {
        assert!(
            game.has_open_borders(0, rival),
            "rival {rival} grants passage"
        );
        assert_eq!(game.international_tourism_multiplier(0, rival, false), 1.25);
    }
    // Paid as a lump: no per-turn remainder for the liquidity proxy to refuse.
    assert!(game
        .active_trade_deals
        .iter()
        .filter(|deal| deal.from == 0)
        .all(|deal| deal.offer.gold_per_turn == 0.0));
}

#[cfg(any())]
fn off_the_six_turn_cadence_buys_nothing() {
    let mut game = four_traders(60.0);
    culture_seat(false).strategic_bilateral_trade(&mut game, 0, None, GrandStrategy::Expansion);

    for rival in 1..4 {
        assert!(!game.has_open_borders(0, rival), "rival {rival}");
    }
}

#[cfg(any())]
fn below_the_tourism_floor_the_cadence_is_unchanged() {
    let mut game = four_traders(OPEN_BORDERS_TOURISM_FLOOR - 1.0);
    culture_seat(true).strategic_bilateral_trade(&mut game, 0, None, GrandStrategy::Expansion);

    for rival in 1..4 {
        assert!(!game.has_open_borders(0, rival), "rival {rival}");
    }
}

#[cfg(any())]
fn a_falling_treasury_keeps_its_reserve() {
    let mut game = four_traders(60.0);
    game.players[0].gold = 30.0;
    game.players[0].gold_per_turn = -4.0;
    let gold = game.players[0].gold;
    let closed = culture_seat(true).keep_every_border_open(
        &mut game,
        0,
        None,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );

    assert_eq!(closed, 0);
    assert_eq!(game.players[0].gold, gold);
}

/// A seat's planning view shows a met rival's border enforcement but not its
/// civics, so the engine's Open Borders rules saw no Early Empire there and
/// never quoted passage. The gene reads enforcement as the civic for the
/// purchase and hands the view back unchanged.
#[cfg(any())]
fn a_view_that_hides_rival_civics_still_buys_passage_and_is_restored() {
    let mut game = four_traders(60.0);
    for rival in 1..4 {
        game.players[rival]
            .civics
            .remove(&crate::name!("early_empire"));
        game.players[rival].borders_enforced = Some(true);
    }
    assert!(
        !game
            .quick_deals(0)
            .iter()
            .any(|deal| deal.item == "open_borders"),
        "the view's rules quote no passage"
    );

    let closed = culture_seat(true).keep_every_border_open(
        &mut game,
        0,
        None,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );

    assert_eq!(closed, 3);
    for rival in 1..4 {
        assert!(game.has_open_borders(0, rival), "rival {rival}");
        assert!(!game.players[rival]
            .civics
            .contains(&crate::name!("early_empire")));
    }
}

#[cfg(any())]
fn version_two_buys_only_from_the_bar_holder() {
    let mut game = four_traders(60.0);
    game.players[2].culture_lifetime = 9_000.0;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_keeps_every_border_open_2();
    let closed = ai.keep_every_border_open(&mut game, 0, None, &BTreeSet::new(), &BTreeSet::new());

    assert_eq!(closed, 1);
    assert!(game.has_open_borders(0, 2), "the bar holder grants passage");
    assert!(!game.has_open_borders(0, 1));
    assert!(!game.has_open_borders(0, 3));
}
