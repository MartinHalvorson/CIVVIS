//! Which free seats build first, and what they play for in the end.

use super::*;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;
use crate::strategies::{find, line_up};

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

/// The same at a table where the lobby shows who sits where.
fn opened_beside(g: &Game, line: &str, pid: usize) -> AdvancedAi {
    let rows: Vec<_> = line.split(',').map(find).collect();
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.read_the_line_up(&line_up(&rows));
    ai.choose_early_victory(g, pid);
    ai
}

const ALL: &str = "science,culture,religious,diplomatic,domination,score";

#[test]
fn a_big_table_builds_first_and_a_small_one_races_for_culture() {
    for (victories, from) in [(ALL, 10), ("science,culture,domination,score", 8)] {
        for players in [5, 6, 7, 8, 9, 10] {
            let ai = opened(&table(players, victories), 0);
            let builds = players >= from;
            assert_eq!(ai.plays_industry_first, builds, "{players}, {victories}");
            let culture = (!builds).then_some(VictoryTarget::Culture);
            assert_eq!(ai.victory_target(), culture, "{players}, {victories}");
        }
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

    let mut late = table(10, ALL);
    late.world_era = 3;
    assert!(!opened(&late, 0).plays_industry_first);

    let closed = table(10, "culture,religious,diplomatic,domination,score");
    assert!(!opened(&closed, 0).plays_industry_first);
}

#[test]
fn beside_named_players_it_builds_first_only_where_the_line_up_says_science() {
    let line = "jack,siege,jack,moonshot,tourist,jack,holy,tally,foundry,jack";
    let no_congress = "science,culture,religious,domination,score";
    let g = table(10, no_congress);
    for pid in [0, 2, 5] {
        assert!(
            opened_beside(&g, line, pid).plays_industry_first,
            "seat {pid}"
        );
    }
    // The last seat is dealt Religion and keeps it.
    let last = opened_beside(&g, line, 9);
    assert_eq!(last.victory_target(), Some(VictoryTarget::Religion));
    // With a World Congress to win they play for that.
    let g = table(10, ALL);
    for pid in [0, 2, 5, 9] {
        let ai = opened_beside(&g, line, pid);
        let race = ai.victory_target();
        assert_eq!(race, Some(VictoryTarget::Diplomacy), "seat {pid}");
    }
    // At a small table the line-up decides as it did.
    let line = "jack,siege,jack,moonshot,tourist,jack";
    let ai = opened_beside(&table(6, no_congress), line, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
}

#[test]
fn beside_a_person_it_leaves_the_prophets_to_the_religion_seat() {
    let mut g = table(10, ALL);
    g.human_seats = [1].into();
    let ai = opened(&g, 0);
    assert!(ai.plays_industry_first && ai.leaves_the_prophets(&g, 0));
}
