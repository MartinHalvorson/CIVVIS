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

/// The lane's own alliance first: a seat whose Research Alliance is legal,
/// unheld and able to reach the host leaves the border alone (the stock desk
/// courts that neighbour for Research); once it holds Research, the Military
/// Alliance goes to another neighbour. The common enemy never waits. The
/// step runs on an adaptive seat, whose lane ask meets no host filter; the
/// Science lane's crossing is read on its own (under `science-seat-allies`
/// the seat-ally bar would also pass over the strongest science rival).
#[test]
fn the_border_waits_for_the_lanes_own_alliance() {
    let science = plan(GrandStrategy::Science, None);
    let mut game = board();
    game.turn = 60;
    for pid in 0..3 {
        game.players[pid]
            .techs
            .insert(crate::name!("scientific_theory"));
    }
    let mut ai = shield();
    assert!(ai.shield_lane_alliance_waits(&game, 0, &science));
    assert!(!ai.military_alliance_shield_step(&mut game, 0, &science, None));
    assert!(asks(&game).is_empty());

    // On the Science lane the Research ask reaches the live host only under
    // `science-seat-allies`; off it the border does not wait for an ask
    // that never crosses.
    let mut armed = shield();
    armed.victory_target = Some(VictoryTarget::Science);
    armed.science_seat_allies = true;
    assert!(armed.shield_lane_alliance_waits(&game, 0, &science));
    let mut unarmed = shield();
    unarmed.victory_target = Some(VictoryTarget::Science);
    assert!(!unarmed.shield_lane_alliance_waits(&game, 0, &science));

    // At war with player 2, which player 1 fights too: asked at once.
    let mut war = game.clone();
    war.at_war.insert((0, 2));
    war.at_war.insert((1, 2));
    assert!(ai.military_alliance_shield_step(&mut war, 0, &science, None));
    assert_eq!(asks(&war), vec![(1, Some("military".to_string()), true)]);

    // Research held with player 2: the Military Alliance goes to player 1.
    let research = AllianceState {
        kind: "research".to_string(),
        points: 0.0,
        level: 1,
        ends: 90,
    };
    game.players[0].alliances.insert(2, research.clone());
    game.players[2].alliances.insert(0, research);
    assert!(!ai.shield_lane_alliance_waits(&game, 0, &science));
    assert!(ai.military_alliance_shield_step(&mut game, 0, &science, None));
    assert_eq!(asks(&game), vec![(1, Some("military".to_string()), true)]);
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

/// No second Military Alliance; never the plan's target, a denounced rival
/// or one we hold an alliance with already.
#[test]
fn the_partner_filters_hold() {
    let science = plan(GrandStrategy::Science, None);
    let military = |ends: u32| AllianceState {
        kind: "military".to_string(),
        points: 0.0,
        level: 1,
        ends,
    };

    // We hold a Military Alliance (with nobody on this board): no ask.
    let mut game = board();
    game.turn = 60;
    game.players[0].alliances.insert(5, military(90));
    assert!(!shield().military_alliance_shield_step(&mut game, 0, &science, None));

    // The plan's target and a denounced rival are passed over.
    let mut game = board();
    game.turn = 60;
    power(&mut game, 2, 150.0);
    game.players[0].denounced_until.insert(1, 90);
    assert!(!shield().military_alliance_shield_step(&mut game, 0, &science, Some(2)));
    assert!(asks(&game).is_empty());

    // Already allied (another kind) with the strongest: the next is asked.
    let mut game = board();
    game.turn = 60;
    power(&mut game, 2, 150.0);
    let research = AllianceState {
        kind: "research".to_string(),
        points: 0.0,
        level: 1,
        ends: 90,
    };
    game.players[0].alliances.insert(2, research.clone());
    game.players[2].alliances.insert(0, research);
    assert!(shield().military_alliance_shield_step(&mut game, 0, &science, None));
    assert_eq!(asks(&game)[0].0, 1);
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

/// Live 155735Z t102/t105: version one asked Neutral and Unfriendly rivals the
/// agent never sent the ask to. Version two passes over a rival the host reads
/// colder than Friendly; version one does not.
#[test]
fn version_two_asks_only_a_friendly_rival() {
    let science = plan(GrandStrategy::Science, None);
    let mut game = board();
    game.turn = 60;
    // Ratio 2 against 0.6: a gap no nearness term (at most 180) closes.
    power(&mut game, 1, 300.0);
    power(&mut game, 2, 60.0);
    game.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".to_string());
    game.players[2]
        .observed_diplomatic_state
        .insert(0, "FRIENDLY".to_string());
    let mut v1 = game.clone();
    assert!(shield().military_alliance_shield_step(&mut v1, 0, &science, None));
    assert_eq!(
        asks(&v1)[0].0,
        1,
        "version one asks the colder, stronger rival"
    );
    let mut ai = shield_2();
    assert!(ai.military_alliance_shield_step(&mut game, 0, &science, None));
    assert_eq!(asks(&game), vec![(2, Some("military".to_string()), true)]);
    assert_eq!(ai.military_alliance_shield_ask(), Some((2, "military")));
}

/// Once our Military Alliance stands, version two binds another neighbour
/// with a free kind; version one asks nothing more.
#[test]
fn version_two_binds_a_second_neighbour() {
    let science = plan(GrandStrategy::Science, None);
    let mut game = board();
    game.turn = 60;
    let military = AllianceState {
        kind: "military".to_string(),
        points: 0.0,
        level: 1,
        ends: 90,
    };
    game.players[0].alliances.insert(2, military.clone());
    game.players[2].alliances.insert(0, military);
    let mut v1 = game.clone();
    assert!(!shield().military_alliance_shield_step(&mut v1, 0, &science, None));
    assert!(shield_2().military_alliance_shield_step(&mut game, 0, &science, None));
    assert_eq!(asks(&game), vec![(1, Some("economic".to_string()), true)]);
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
