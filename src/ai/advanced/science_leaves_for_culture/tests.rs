use super::*;
use crate::game::VictoryConditions;
use crate::rules::Yields;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// `players` civilizations on turn 75 of an Online game at `rung`, with rival 1
/// making more science than anyone.
fn trailing(players: usize, rung: &str) -> Game {
    let mut g = Game::new_full(players, 60, 40, 420_075, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g.difficulty = rung.to_string();
    g.victory_conditions =
        VictoryConditions::parse("science,culture,religious,diplomatic,domination,score").unwrap();
    g.turn = 75;
    makes_science(&mut g, 1, 40.0);
    g
}

fn makes_science(g: &mut Game, pid: usize, science: f64) {
    let made = Yields {
        science,
        ..Yields::default()
    };
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(pid, made);
}

fn plays_after(g: &Game, ai: &mut AdvancedAi) -> VictoryTarget {
    ai.enable_adaptive_early_victory();
    ai.choose_early_victory(g, 0);
    ai.victory_target().unwrap()
}

fn after(g: &Game) -> VictoryTarget {
    plays_after(g, &mut AdvancedAi::targeting(VictoryTarget::Science))
}

#[test]
fn with_three_players_or_more_it_stays_whatever_is_closed() {
    let lobbies = [3, 4, 5, 6, 8, 10].map(|players| (players, "prince"));
    for (players, rung) in lobbies.into_iter().chain([(3, "king"), (6, "deity")]) {
        for (religious, diplomatic) in [(true, true), (false, true), (true, false), (false, false)]
        {
            let mut g = trailing(players, rung);
            g.victory_conditions.religious = religious;
            g.victory_conditions.diplomatic = diplomatic;
            // Behind in technologies too, at both ends of the duel's window.
            g.players[1].techs.insert(crate::name!("mining"));
            for turn in [75, 125] {
                g.turn = turn;
                let lobby = format!("{players} players at {rung}, turn {turn}, Religion {religious}, Diplomacy {diplomatic}");
                assert_eq!(after(&g), VictoryTarget::Science, "{lobby}");
            }
        }
    }
}

#[test]
fn a_duel_is_not_left_while_it_leads_outright() {
    let mut g = trailing(2, "prince");
    makes_science(&mut g, 0, 60.0);
    assert_eq!(after(&g), VictoryTarget::Science, "it leads");
    // More science with fewer technologies is no outright lead.
    g.players[1].techs.insert(crate::name!("mining"));
    assert_eq!(after(&g), VictoryTarget::Diplomacy, "a technology behind");
}

#[test]
fn a_trailing_duel_is_left_for_the_congress_or_culture() {
    let mut g = trailing(2, "prince");
    assert_eq!(after(&g), VictoryTarget::Diplomacy, "every victory open");
    g.victory_conditions.culture = false;
    assert_eq!(after(&g), VictoryTarget::Diplomacy, "Culture is closed");
    g.victory_conditions.culture = true;
    g.victory_conditions.religious = false;
    assert_eq!(after(&g), VictoryTarget::Culture, "Religion is closed");
    makes_science(&mut g, 0, 60.0);
    assert_eq!(after(&g), VictoryTarget::Culture, "even in the lead");
    g.victory_conditions.religious = true;
    assert_eq!(after(&g), VictoryTarget::Science, "it leads");
    let mut g = trailing(2, "prince");
    g.victory_conditions.diplomatic = false;
    assert_eq!(after(&g), VictoryTarget::Science, "Diplomacy is closed");
    let mut g = trailing(2, "prince");
    g.host_observed = Arc::new([(0, 0)].into());
    assert_eq!(after(&g), VictoryTarget::Science, "a live duel");
    // Against a bonus only where Religion is closed.
    for rung in ["king", "immortal", "deity"] {
        let mut g = trailing(2, rung);
        assert_eq!(after(&g), VictoryTarget::Science, "every victory at {rung}");
        g.victory_conditions.religious = false;
        assert_eq!(after(&g), VictoryTarget::Culture, "no Religion at {rung}");
        g.victory_conditions.diplomatic = false;
        assert_eq!(after(&g), VictoryTarget::Culture, "nor Diplomacy at {rung}");
        makes_science(&mut g, 0, 60.0);
        assert_eq!(after(&g), VictoryTarget::Culture, "leading at {rung}");
        g.victory_conditions.culture = false;
        makes_science(&mut g, 0, 0.0);
        assert_eq!(after(&g), VictoryTarget::Science, "nor Culture at {rung}");
    }
}

#[test]
fn a_seat_told_to_keep_its_assignment_does() {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.set_keeps_its_assignment();
    let g = trailing(2, "prince");
    assert_eq!(plays_after(&g, &mut ai), VictoryTarget::Science);
}

#[test]
fn it_may_leave_from_turn_75_to_turn_125() {
    let mut g = trailing(2, "prince");
    for (turn, lane) in [
        (74, VictoryTarget::Science),
        (75, VictoryTarget::Diplomacy),
        (125, VictoryTarget::Diplomacy),
        (126, VictoryTarget::Science),
    ] {
        g.turn = turn;
        assert_eq!(after(&g), lane, "turn {turn}");
    }
    g.game_speed = GameSpeed::Standard;
    g.turn = 149;
    assert_eq!(after(&g), VictoryTarget::Science, "the clock of the speed");
    g.turn = 150;
    assert_eq!(
        after(&g),
        VictoryTarget::Diplomacy,
        "the clock of the speed"
    );
}

#[test]
fn a_seat_that_chose_science_itself_and_hammer_time_stay() {
    let g = trailing(2, "prince");
    let mut free = AdvancedAi::targeting(VictoryTarget::Science);
    free.chose_its_lane = true;
    assert_eq!(plays_after(&g, &mut free), VictoryTarget::Science);
    let mut hammer = AdvancedAi::targeting(VictoryTarget::Science);
    hammer.play_industry_first();
    assert_eq!(plays_after(&g, &mut hammer), VictoryTarget::Science);
}
