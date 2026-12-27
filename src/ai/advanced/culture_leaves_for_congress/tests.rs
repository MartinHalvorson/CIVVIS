use super::*;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// `players` civilizations on turn 75 of an Online game at `rung`, every victory
/// open, where the rivals make 40 culture a turn that this seat cannot see the
/// cities of.
fn salon(players: usize, rung: &str) -> Game {
    let mut g = Game::new_full(players, 44, 26, 420_075, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g.difficulty = rung.to_string();
    g.turn = 75;
    for rival in 1..players {
        makes_culture(&mut g, rival, 40.0);
    }
    g
}

fn makes_culture(g: &mut Game, pid: usize, culture: f64) {
    let made = Yields {
        culture,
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
    plays_after(g, &mut AdvancedAi::targeting(VictoryTarget::Culture))
}

#[cfg(any())]
fn a_culture_seat_leaves_a_duel_unless_it_makes_more_culture() {
    let mut g = salon(2, "prince");
    assert_eq!(after(&g), VictoryTarget::Diplomacy, "behind");
    makes_culture(&mut g, 0, 41.0);
    assert_eq!(after(&g), VictoryTarget::Culture, "ahead");
    makes_culture(&mut g, 1, 41.0);
    assert_eq!(after(&g), VictoryTarget::Diplomacy, "level");
}

#[cfg(any())]
fn it_may_leave_from_turn_75_to_turn_125() {
    let mut g = salon(2, "prince");
    for (turn, lane) in [
        (74, VictoryTarget::Culture),
        (75, VictoryTarget::Diplomacy),
        (125, VictoryTarget::Diplomacy),
        (126, VictoryTarget::Culture),
    ] {
        g.turn = turn;
        assert_eq!(after(&g), lane, "turn {turn}");
    }
}

#[cfg(any())]
fn elsewhere_it_plays_for_culture_to_the_end() {
    let stays = |g: &Game, why: &str| assert_eq!(after(g), VictoryTarget::Culture, "{why}");
    let mut g = salon(2, "prince");
    g.victory_conditions.religious = false;
    stays(&g, "Religion is closed");
    let mut g = salon(2, "prince");
    g.victory_conditions.diplomatic = false;
    stays(&g, "Diplomacy is closed");
    stays(&salon(2, "king"), "against a bonus");
    for players in [3, 6] {
        stays(&salon(players, "prince"), "a larger table");
    }
    let mut g = salon(2, "prince");
    g.host_observed = Arc::new([(0, 0)].into());
    stays(&g, "a live board");
    // A seat that chose Culture itself, one told to keep it, and ProdMaxxer.
    let g = salon(2, "prince");
    let mut free = AdvancedAi::targeting(VictoryTarget::Culture);
    free.chose_its_lane = true;
    assert_eq!(plays_after(&g, &mut free), VictoryTarget::Culture);
    let mut kept = AdvancedAi::targeting(VictoryTarget::Culture);
    kept.set_keeps_its_assignment();
    assert_eq!(plays_after(&g, &mut kept), VictoryTarget::Culture);
    let mut maxxer = AdvancedAi::targeting(VictoryTarget::Culture);
    maxxer.play_industry_first();
    assert_eq!(plays_after(&g, &mut maxxer), VictoryTarget::Culture);
}
