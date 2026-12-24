use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;

/// Six majors with founded capitals, our seat on the Domination target, the
/// clock at the hand-over turn.
fn stalled() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(6, 60, 40, 936_511, 650, 0, false);
    for pid in 0..g.players.len() {
        if let Some(settler) = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
        {
            let _ = g.apply(pid, &Action::FoundCity { unit: settler });
        }
    }
    g.turn = g
        .standard_duration(STALLED_CONQUEST_STANDARD)
        .max(g.max_turns.min(g.game_speed.turn_limit()) / 2);
    (g, AdvancedAi::targeting(VictoryTarget::Domination))
}

#[cfg(any())]
fn deity_waits_for_specialization_while_king_with_early_spec_hands_over_at_clock() {
    let (mut g, mut ai) = stalled();
    g.game_speed = crate::setup::GameSpeed::Online;
    g.max_turns = g.game_speed.turn_limit();
    ai.enable_stalled_conquest_takes_science();
    ai.enable_domination_specializes_earlier();
    g.turn = g.standard_duration(STALLED_CONQUEST_STANDARD);
    assert_eq!(g.turn, 119);
    g.difficulty = "deity".to_string();
    assert!(!ai.phase_specialization_active(&g));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Domination),
        "Deity does not retire Domination at t119 before specialization starts at t125"
    );
    g.turn = g.max_turns.min(g.game_speed.turn_limit()) / 2;
    assert_eq!(g.turn, 125);
    assert!(ai.phase_specialization_active(&g));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));

    let (mut king, mut king_ai) = stalled();
    king.game_speed = crate::setup::GameSpeed::Online;
    king.max_turns = king.game_speed.turn_limit();
    king.difficulty = "king".to_string();
    king.turn = king.standard_duration(STALLED_CONQUEST_STANDARD);
    king_ai.enable_stalled_conquest_takes_science();
    king_ai.enable_domination_specializes_earlier();
    assert!(king_ai.phase_specialization_active(&king));
    king_ai.hand_over_a_stalled_conquest(&king, 0);
    assert_eq!(
        king_ai.victory_target,
        Some(VictoryTarget::Science),
        "King with domination-specializes-earlier still hands over at the t119 clock"
    );
}

#[cfg(any())]
fn stalled_conquest_takes_science_is_opt_in() {
    opt_in_off_in_both_controllers("stalled-conquest-takes-science", |ai| {
        ai.stalled_conquest_takes_science
    });
}

fn quiet_duel() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 48, 28, 109_120_501, 250, 0, false);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.victory_conditions = crate::game::VictoryConditions::parse("domination,score").unwrap();
    let unit = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit }).unwrap();
    g.turn = g.game_speed.turn_limit() / 4;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_stalled_conquest_takes_science();
    (g, ai)
}

#[cfg(any())]
fn an_unmet_opponent_never_supplies_the_military_comparison() {
    let (mut g, mut ai) = quiet_duel();
    let mut off = AdvancedAi::targeting(VictoryTarget::Domination);
    off.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(off.victory_target, Some(VictoryTarget::Domination));
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, 550.0), (1, 10.0)]);
    g.players[0].met.remove(&1);
    assert!(ai.stalled_duel_can_score(&g, 0));
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, 1800.0);
    ai.plan_observed_turn(&mut g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Score));
}

#[cfg(any())]
fn peace_without_a_lead_can_switch_but_a_campaign_keeps_its_target() {
    let (mut g, mut ai) = quiet_duel();
    g.record_contact(0, 1);
    std::sync::Arc::make_mut(&mut g.observed_military_power).extend([(0, 350.0), (1, 100.0)]);
    assert!(!ai.stalled_duel_can_score(&g, 0));
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(1, 350.0);
    assert!(ai.stalled_duel_can_score(&g, 0));
    g.at_war.insert((0, 1));
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.at_war.remove(&(0, 1));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Score));
    ai.retarget_against(VictoryTarget::Domination, 1);
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination));
}

#[cfg(any())]
fn a_foothold_even_in_a_noncapital_keeps_the_conquest_plan() {
    let (mut g, ai) = quiet_duel();
    let home = g.player_city_ids(0)[0];
    g.cities.get_mut(&home).unwrap().is_capital = false;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.cities.get_mut(&home).unwrap().is_capital = true;
    let pos = g.cities[&home].pos;
    let other = g
        .map
        .tiles
        .iter()
        .filter(|(at, tile)| {
            g.wdist(pos, **at) >= 6
                && tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .map(|(p, _)| *p)
        .min()
        .unwrap();
    let city = g.place_city(0, other, None);
    assert!(ai.stalled_duel_can_score(&g, 0));
    g.cities.get_mut(&city).unwrap().original_owner = 1;
    assert!(!AdvancedAi::holds_a_rival_capital(&g, 0));
    assert!(!ai.stalled_duel_can_score(&g, 0));
}

#[cfg(any())]
fn only_a_normal_length_two_lane_duel_has_this_decision() {
    let (mut g, ai) = quiet_duel();
    g.turn -= 1;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.turn = g.game_speed.turn_limit() / 3;
    assert!(ai.stalled_duel_can_score(&g, 0));
    g.turn += 1;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.turn -= 1;
    g.max_turns = 100;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.max_turns = 250;
    g.victory_conditions.score = false;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.victory_conditions.score = true;
    g.victory_conditions.science = true;
    assert!(!ai.stalled_duel_can_score(&g, 0));
    g.victory_conditions.science = false;
    g.players[0].team = Some(4);
    g.players[1].team = Some(4);
    assert!(!ai.stalled_duel_can_score(&g, 0));
}

/// No rival capital at the hand-over turn: under the gene the seat retargets
/// to Science; off, it keeps Domination.
#[cfg(any())]
fn a_capital_less_conquest_plays_science() {
    let (g, mut ai) = stalled();
    assert!(!AdvancedAi::holds_a_rival_capital(&g, 0));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination), "off");
    ai.enable_stalled_conquest_takes_science();
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
}

/// Before the turn, holding a rival capital, or on another target, the lane
/// is kept.
#[cfg(any())]
fn an_early_turn_a_held_capital_or_another_lane_keeps_the_target() {
    let (mut g, mut ai) = stalled();
    ai.enable_stalled_conquest_takes_science();
    g.turn -= 1;
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Domination), "early");

    let (mut g, mut ai) = stalled();
    ai.enable_stalled_conquest_takes_science();
    // A rival's original capital, captured: the city keeps `is_capital` and
    // its `original_owner`, as `Game::transfer_city` leaves it.
    let ours = g.player_city_ids(0)[0];
    let home = g.cities[&ours].pos;
    let site = g
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (6..=10).contains(&g.wdist(**pos, home))
                && tile.owner_city.is_none()
                && !g.rules.is_water(tile)
                && g.rules.is_passable(tile)
        })
        .map(|(pos, _)| *pos)
        .min()
        .expect("fixture: a free land tile");
    let rival_capital = g.place_city(1, site, None);
    {
        let city = g.cities.get_mut(&rival_capital).unwrap();
        city.is_capital = true;
        city.original_owner = 1;
        city.owner = 0;
    }
    assert!(AdvancedAi::holds_a_rival_capital(&g, 0));
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(
        ai.victory_target,
        Some(VictoryTarget::Domination),
        "holds a capital"
    );

    let (g, _) = stalled();
    let mut culture = AdvancedAi::targeting(VictoryTarget::Culture);
    culture.enable_stalled_conquest_takes_science();
    culture.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(culture.victory_target, Some(VictoryTarget::Culture));
}
