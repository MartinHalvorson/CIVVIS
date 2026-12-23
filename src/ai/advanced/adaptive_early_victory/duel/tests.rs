use super::*;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;

fn opening() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(2, 44, 26, 399_000_000, 250, 0, false);
    g.players[0].civ = "Sumeria".into();
    g.game_speed = GameSpeed::Online;
    g.victory_conditions = VictoryConditions::default();
    g.victory_conditions.science = true;
    g.victory_conditions.religious = true;
    g.victory_conditions.diplomatic = true;
    g.at_war.clear();
    g.turn = 1;
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.enable_religion_lane_hands_over();
    ai.unchosen_war_takes_the_first_peace = true;
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    assert!(ai.opened_religion_duel);
    g.players[0].religion = Some("Buddhism".into());
    g.record_contact(0, 1);
    (g, ai)
}

fn see_war(g: &mut Game, ai: &mut AdvancedAi) {
    g.turn = 50;
    ai.observe_unchosen_wars(g, 0);
    g.turn = 51;
    g.at_war.insert((0, 1));
    ai.observe_unchosen_wars(g, 0);
    g.turn = 54;
}

#[test]
fn a_defensive_war_can_close_the_only_campaign() {
    let (mut g, mut ai) = opening();
    see_war(&mut g, &mut ai);
    for t in [51, 51, 52, 53] {
        g.turn = t;
        ai.choose_early_victory(&g, 0);
        ai.observe_unchosen_wars(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    }
    g.turn += 1;
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
    assert!(!ai.opened_religion_duel);
}

#[test]
fn our_declaration_and_an_unknown_aggressor_keep_the_opening() {
    for declared in [false, true] {
        let (mut g, mut ai) = opening();
        g.turn = 55;
        if declared {
            ai.observe_unchosen_wars(&g, 0);
            ai.unchosen_war_declared.insert(1, g.turn);
        }
        g.at_war.insert((0, 1));
        ai.observe_unchosen_wars(&g, 0);
        g.turn = 90;
        ai.observe_unchosen_wars(&g, 0);
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    }
}

#[test]
fn no_handover_for_a_directive_a_converted_rival_or_a_closed_race() {
    let (mut g, mut ai) = opening();
    see_war(&mut g, &mut ai);
    for case in 0..10 {
        let (mut game, mut a) = (g.clone(), ai.clone());
        match case {
            0 => a.retarget(VictoryTarget::Religion),
            1 => a.retarget_against(VictoryTarget::Religion, 1),
            2 => game.victory_conditions.science = false,
            3 => game.at_war.clear(),
            4 => a.adaptive_early_victory = false,
            5 => a.religion_lane_hands_over = false,
            6 => game.players[0].religion = None,
            7 => {
                std::sync::Arc::make_mut(&mut game.observed_majority_religion)
                    .insert(1, "Buddhism".into());
            }
            8 => game.players[1].alive = false,
            _ => game.game_speed = GameSpeed::Standard,
        }
        a.choose_early_victory(&game, 0);
        assert_eq!(
            a.victory_target(),
            Some(VictoryTarget::Religion),
            "case {case}"
        );
    }
}

#[test]
fn a_three_player_opening_stays_in_the_prophet_race() {
    let (_, mut ai) = opening();
    let mut g = Game::new_full(3, 52, 32, 399_000_000, 250, 0, false);
    g.turn = 1;
    g.game_speed = GameSpeed::Online;
    g.victory_conditions.religious = true;
    g.victory_conditions.science = true;
    g.players[0].civ = "Rome".into();
    ai.victory_target = None;
    ai.opened_religion_duel = false;
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    assert!(!ai.opened_religion_duel);
}
