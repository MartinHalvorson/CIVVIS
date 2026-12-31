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
fn a_science_seat_leaves_when_it_does_not_lead() {
    for players in [4, 6, 8] {
        let mut g = trailing(players, "prince");
        // With every victory open, up to six stay.
        g.victory_conditions.religious = false;
        assert_eq!(after(&g), VictoryTarget::Culture, "{players} players");
        // Ahead in science and level in technologies, it stays.
        makes_science(&mut g, 0, 60.0);
        assert_eq!(after(&g), VictoryTarget::Science, "it leads");
        // More science with fewer technologies is no outright lead.
        g.players[1].techs.insert(crate::name!("mining"));
        assert_eq!(after(&g), VictoryTarget::Culture, "a technology behind");
    }
}

#[test]
fn with_every_victory_open_three_to_six_players_stay() {
    for players in [3, 4, 5, 6] {
        let mut g = trailing(players, "prince");
        assert_eq!(after(&g), VictoryTarget::Science, "{players} players");
        // Behind in technologies too, and at the end of the window.
        g.players[1].techs.insert(crate::name!("mining"));
        g.turn = 125;
        assert_eq!(after(&g), VictoryTarget::Science, "{players} at turn 125");
    }
    let eight = trailing(8, "prince");
    assert_eq!(after(&eight), VictoryTarget::Culture, "eight players");
    let mut g = trailing(3, "prince");
    g.victory_conditions.religious = false;
    assert_eq!(after(&g), VictoryTarget::Culture, "Religion is closed");
    g.victory_conditions.religious = true;
    g.victory_conditions.diplomatic = false;
    assert_eq!(after(&g), VictoryTarget::Culture, "Diplomacy is closed");
}

#[test]
fn with_six_players_and_no_congress_it_stays() {
    for religion in [true, false] {
        for (players, victory) in [
            (3, VictoryTarget::Culture),
            (4, VictoryTarget::Culture),
            (6, VictoryTarget::Science),
            (8, VictoryTarget::Culture),
        ] {
            let mut g = trailing(players, "prince");
            g.victory_conditions.diplomatic = false;
            g.victory_conditions.religious = religion;
            assert_eq!(after(&g), victory, "{players} players");
        }
    }
}

#[test]
fn among_ten_it_stays_whatever_else_is_open() {
    for closed in ["", "religious", "diplomatic"] {
        let mut g = trailing(10, "prince");
        match closed {
            "religious" => g.victory_conditions.religious = false,
            "diplomatic" => g.victory_conditions.diplomatic = false,
            _ => {}
        }
        assert_eq!(after(&g), VictoryTarget::Science, "{closed} closed");
    }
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
    let g = trailing(8, "prince");
    assert_eq!(plays_after(&g, &mut ai), VictoryTarget::Science);
}

#[test]
fn it_may_leave_from_turn_75_to_turn_125() {
    let mut g = trailing(8, "prince");
    for (turn, lane) in [
        (74, VictoryTarget::Science),
        (75, VictoryTarget::Culture),
        (125, VictoryTarget::Culture),
        (126, VictoryTarget::Science),
    ] {
        g.turn = turn;
        assert_eq!(after(&g), lane, "turn {turn}");
    }
    g.game_speed = GameSpeed::Standard;
    g.turn = 149;
    assert_eq!(after(&g), VictoryTarget::Science, "the clock of the speed");
    g.turn = 150;
    assert_eq!(after(&g), VictoryTarget::Culture, "the clock of the speed");
}

#[test]
fn elsewhere_it_plays_science_to_the_end() {
    let stays = |g: &Game, why: &str| assert_eq!(after(g), VictoryTarget::Science, "{why}");
    for rung in ["king", "immortal", "deity"] {
        stays(&trailing(6, rung), rung);
    }
    stays(&trailing(3, "king"), "three civilizations against a bonus");
    let mut g = trailing(8, "prince");
    g.victory_conditions.culture = false;
    g.victory_conditions.diplomatic = false;
    stays(&g, "Culture and Diplomacy are closed");
    let mut g = trailing(8, "prince");
    g.host_observed = Arc::new([(0, 0)].into());
    stays(&g, "a live board");
    // A seat that opened on Science by its own choice, and ProdMaxxer.
    let g = trailing(8, "prince");
    let mut free = AdvancedAi::targeting(VictoryTarget::Science);
    free.chose_its_lane = true;
    assert_eq!(plays_after(&g, &mut free), VictoryTarget::Science);
    let mut maxxer = AdvancedAi::targeting(VictoryTarget::Science);
    maxxer.play_industry_first();
    assert_eq!(plays_after(&g, &mut maxxer), VictoryTarget::Science);
}
