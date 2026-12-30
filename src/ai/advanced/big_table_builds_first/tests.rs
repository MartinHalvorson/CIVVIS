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
fn among_ten_it_races_for_space_and_at_a_small_table_for_culture() {
    for players in [5, 6, 7, 8, 9, 10, 12] {
        let ai = opened(&table(players, ALL), 0);
        assert!(!ai.plays_industry_first, "{players}");
        let race = if players >= 10 {
            VictoryTarget::Science
        } else {
            VictoryTarget::Culture
        };
        assert_eq!(ai.victory_target(), Some(race), "{players}");
    }
}

#[test]
fn it_is_still_on_science_when_it_trails() {
    let mut g = table(10, ALL);
    let mut ai = opened(&g, 0);
    for turn in [75, 100, 125] {
        g.turn = turn;
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Science), "{turn}");
    }
}

#[test]
fn eight_or_nine_without_religion_or_the_congress_build_first() {
    let lobby = "science,culture,domination,score";
    for players in [7, 8, 9, 10] {
        let ai = opened(&table(players, lobby), 0);
        let builds = (8..10).contains(&players);
        assert_eq!(ai.plays_industry_first, builds, "{players}");
    }
    let mut g = table(8, lobby);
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

    let mut deity = table(10, ALL);
    deity.difficulty = "deity".to_string();
    let mut late = table(10, ALL);
    late.world_era = 3;
    let closed = table(10, "culture,religious,diplomatic,domination,score");
    for g in [deity, late, closed] {
        let ai = opened(&g, 0);
        assert!(!ai.plays_industry_first);
        assert_ne!(ai.victory_target(), Some(VictoryTarget::Science));
    }
}

#[test]
fn beside_named_players_the_line_up_decides() {
    let line = "jack,siege,jack,moonshot,tourist,jack,holy,tally,foundry,jack";
    let no_congress = "science,culture,religious,domination,score";
    for (lobby, race) in [
        (no_congress, VictoryTarget::Science),
        (ALL, VictoryTarget::Diplomacy),
    ] {
        let g = table(10, lobby);
        for pid in [0, 2, 5] {
            let ai = opened_beside(&g, line, pid);
            assert_eq!(ai.victory_target(), Some(race), "seat {pid}, {lobby}");
        }
    }
}

#[test]
fn beside_a_person_it_leaves_the_prophets_to_the_religion_seat() {
    let mut g = table(10, ALL);
    g.human_seats = [1].into();
    let ai = opened(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
    assert!(ai.leaves_the_prophets(&g, 0));
}
