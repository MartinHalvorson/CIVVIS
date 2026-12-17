use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Action, AllianceState, Game};
use std::sync::Arc;

/// Three majors, a capital each, every pair met, Civil Service everywhere,
/// no units: military power is the observed figure set per test (ours 100).
fn board() -> Game {
    let mut game = Game::new_full(3, 24, 16, 7_923, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    for pid in 0..3 {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
        for other in pid + 1..3 {
            game.record_contact(pid, other);
        }
    }
    for player in game.players.iter_mut().filter(|p| !p.is_minor) {
        player.civics.insert(crate::name!("civil_service"));
    }
    power(&mut game, 0, 100.0);
    power(&mut game, 1, 100.0);
    power(&mut game, 2, 100.0);
    // Turn 61 is no border turn for seat 0 (61 % 3 != 0).
    game.turn = 61;
    game.current = 0;
    game
}

fn power(game: &mut Game, pid: usize, value: f64) {
    Arc::make_mut(&mut game.observed_military_power).insert(pid, value);
}

fn plan(strategy: GrandStrategy, target: Option<usize>) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: target,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: 0,
        rush: false,
    }
}

fn shield() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_military_alliance_shield_2();
    ai
}

fn asks(game: &Game) -> Vec<(usize, Option<String>, bool)> {
    game.pending_deals
        .iter()
        .filter(|deal| deal.from == 0)
        .map(|deal| (deal.to, deal.alliance.clone(), deal.friendship))
        .collect()
}

fn counter(game: &Game, key: &str) -> Option<i64> {
    game.players[0].counters.get(key).copied()
}

#[test]
fn military_alliance_shield_is_opt_in() {
    opt_in_off_in_both_controllers("military-alliance-shield-2", |ai| {
        ai.military_alliance_shield_2
    });
}

/// A declared friend outranks an equally strong stranger: the host asks it
/// the alliance itself. (Equal power, so only the nearness term differs, and
/// inside the reach it differs by less than [`SHIELD_FRIEND`].)
#[test]
fn a_declared_friend_is_asked_first() {
    for friend in [1, 2] {
        let mut game = board();
        game.turn = 60;
        game.players[0].friends_until.insert(friend, 90);
        game.players[friend].friends_until.insert(0, 90);
        let mut ai = shield();
        assert!(ai.military_alliance_shield_step(
            &mut game,
            0,
            &plan(GrandStrategy::Science, None),
            None
        ));
        assert_eq!(asks(&game)[0].0, friend);
    }
}

/// With `alliance-remembers-the-refusal` on, a partner that did not ally is
/// not asked again inside its bar.
#[test]
fn a_refused_partner_waits_out_the_refusal_memory() {
    let science = plan(GrandStrategy::Science, None);
    let mut game = board();
    game.turn = 60;
    power(&mut game, 1, 30.0);
    power(&mut game, 2, 150.0);
    let mut ai = shield();
    ai.enable_alliance_remembers_the_refusal();
    assert!(ai.military_alliance_shield_step(&mut game, 0, &science, None));
    let id = game.pending_deals.iter().find(|d| d.from == 0).unwrap().id;
    game.current = 2;
    game.apply(2, &Action::RejectDeal { deal: id })
        .expect("refused");
    game.current = 0;
    game.turn = 63;
    assert!(!ai.military_alliance_shield_step(&mut game, 0, &science, None));
    assert!(asks(&game).is_empty());
}

fn shield_2() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_military_alliance_shield_2();
    ai
}

/// A seat aiming at Religion never offers a Religious alliance (allies take
/// no religious pressure from each other); another seat does, once the other
/// kinds are taken. (The plan is Science so the border does not wait for a
/// Religious lane ask of the stock desk's own.)
#[test]
fn a_religion_lane_never_offers_a_religious_alliance() {
    let taken = |kind: &str| AllianceState {
        kind: kind.to_string(),
        points: 0.0,
        level: 1,
        ends: 90,
    };
    let mut game = board();
    game.turn = 60;
    power(&mut game, 2, 30.0);
    // Player 1 already holds Military, Economic and Cultural elsewhere.
    for (slot, kind) in [(5, "military"), (6, "economic"), (7, "cultural")] {
        game.players[1].alliances.insert(slot, taken(kind));
    }
    let mut religion = game.clone();
    let mut religious_seat = shield_2();
    religious_seat.victory_target = Some(VictoryTarget::Religion);
    assert!(!religious_seat.military_alliance_shield_step(
        &mut religion,
        0,
        &plan(GrandStrategy::Science, None),
        None
    ));
    assert!(shield_2().military_alliance_shield_step(
        &mut game,
        0,
        &plan(GrandStrategy::Science, None),
        None
    ));
    assert_eq!(asks(&game), vec![(1, Some("religious".to_string()), true)]);
}
