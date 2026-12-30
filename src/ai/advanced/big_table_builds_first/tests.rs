//! Which free seats build first, and what they play for in the end.

use super::*;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;

fn table(players: usize, victories: &str) -> Game {
    let mut g = Game::new_full(players, 60, 40, 396_818, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    for pid in 0..players {
        g.players[pid].civ = "Rome".to_string();
    }
    g.victory_conditions = VictoryConditions::parse(victories).unwrap();
    g
}

fn opened(g: &Game, pid: usize) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.choose_early_victory(g, pid);
    ai
}

const ALL: &str = "science,culture,religious,diplomatic,domination,score";

#[test]
fn a_big_table_builds_first_and_a_small_one_races_for_culture() {
    for (players, builds) in [(5, false), (6, false), (7, false), (8, true), (10, true)] {
        let ai = opened(&table(players, ALL), 0);
        assert_eq!(ai.plays_industry_first, builds, "{players} players");
        let culture = (!builds).then_some(VictoryTarget::Culture);
        assert_eq!(ai.victory_target(), culture, "{players} players");
    }
}

#[test]
fn it_plays_for_science_once_the_opening_closes() {
    let mut g = table(10, ALL);
    let mut ai = opened(&g, 0);
    g.turn = 119;
    ai.choose_early_victory(&g, 0);
    ai.production_first_names_its_victory(&g, 0);
    assert_eq!(ai.victory_target(), None);
    g.turn = 120;
    ai.choose_early_victory(&g, 0);
    ai.production_first_names_its_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
}

#[test]
fn an_assigned_race_a_bonus_and_a_lobby_without_science_change_nothing() {
    let g = table(10, ALL);
    let mut assigned = AdvancedAi::new();
    assigned.enable_adaptive_early_victory();
    assigned.retarget(VictoryTarget::Culture);
    assigned.choose_early_victory(&g, 0);
    assert_eq!(assigned.victory_target(), Some(VictoryTarget::Culture));
    assert!(!assigned.plays_industry_first);

    let mut deity = table(10, ALL);
    deity.difficulty = "deity".to_string();
    assert!(!opened(&deity, 0).plays_industry_first);

    let closed = table(10, "culture,religious,diplomatic,domination,score");
    assert!(!opened(&closed, 0).plays_industry_first);
}
