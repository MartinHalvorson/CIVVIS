use super::*;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;
use crate::strategies::{planner_named, sit_at};
use std::sync::Arc;
use VictoryTarget::{Culture, Diplomacy, Religion, Science, Score};

/// A rival's board of a six-player Online game at Deity, every victory open.
fn board(turn: u32) -> Game {
    let mut g = Game::new_full(6, 60, 40, 611_218, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g.turn = turn;
    g.players[0].civ = "Rome".to_string();
    g.difficulty = "deity".to_string();
    g.victory_conditions =
        VictoryConditions::parse("science,culture,religious,diplomatic,domination,score").unwrap();
    g.host_observed = Arc::new([(0, 0)].into());
    g
}

/// The agent at the place marked `:me`, once it has chosen.
fn seated(g: &Game, table: &str) -> AdvancedAi {
    let me = table.split(',').find(|word| word.contains(":me")).unwrap();
    let (mut ai, _) = planner_named(me.split(':').next().unwrap()).unwrap();
    sit_at(&mut ai, table).unwrap();
    ai.choose_early_victory(g, 0);
    ai
}

fn race(g: &Game, table: &str) -> Option<VictoryTarget> {
    seated(g, table).victory_target()
}

#[test]
fn an_adaptive_seat_takes_the_race_fewest_play_for() {
    let g = board(1);
    for (table, expected) in [
        ("tourist,holy,jack:me,swing,siege", Science),
        ("moonshot,holy,jack:me,swing,siege", Culture),
        ("moonshot,holy,jack:me,tourist,siege", Diplomacy),
        ("moonshot,swing,jack:me,tourist,siege", Religion),
        // With all four taken a second one hurts Science least. A seat that can
        // recruit no Prophet leaves Religion alone.
        ("moonshot,holy,jack:me,tourist,swing", Science),
        ("moonshot,swing,jack:me:no-prophet,tourist,siege", Science),
        ("moonshot,swing,forward:me,holy", Culture),
    ] {
        assert_eq!(race(&g, table), Some(expected), "{table}");
    }
}

#[test]
fn several_adaptive_seats_take_one_each() {
    let g = board(1);
    let races = (0..5).map(|me| {
        let mut table = ["jack"; 5].map(String::from);
        table[me].push_str(":me");
        race(&g, &table.join(","))
    });
    let dealt = [Science, Culture, Diplomacy, Religion, Science].map(Some);
    assert!(races.eq(dealt));
}

#[test]
fn an_assigned_victory_stays_and_a_late_choice_stays_open() {
    let g = board(1);
    assert_eq!(race(&g, "tourist:me,tourist,jack"), Some(Culture));
    assert_eq!(race(&g, "foundry:me,tourist,holy,swing"), None);
    // It counts for no race until it has named one.
    assert_eq!(race(&g, "foundry,tourist,jack:me"), Some(Science));
}

#[test]
fn nobody_plays_for_a_closed_race() {
    let mut g = board(1);
    g.victory_conditions.science = false;
    assert_eq!(race(&g, "tourist,holy,jack:me,siege"), Some(Diplomacy));
    // A seat whose own victory is closed takes one like the others.
    assert_eq!(race(&g, "moonshot,tourist,holy,jack:me"), Some(Culture));
    // With all four closed there is nothing to share out: it opens as it does
    // among strangers.
    g.victory_conditions.culture = false;
    g.victory_conditions.religious = false;
    g.victory_conditions.diplomatic = false;
    assert_eq!(race(&g, "tourist,holy,jack:me,siege"), Some(Score));
}

#[test]
fn the_deal_is_the_same_after_a_load() {
    let table = "tourist,holy,jack:me,swing,siege";
    for turn in [1, 25, 26, 120, 240] {
        assert_eq!(race(&board(turn), table), Some(Science), "turn {turn}");
    }
    // Without a table nobody can say what it played for.
    let (mut ai, _) = planner_named("jack").unwrap();
    ai.choose_early_victory(&board(120), 0);
    assert_eq!(ai.victory_target(), None);
    ai.choose_early_victory(&board(1), 0);
    assert_eq!(ai.victory_target(), Some(Religion));
}

#[test]
fn the_table_leaves_the_prophets_to_its_founder() {
    let g = board(1);
    let leaves = |table: &str| seated(&g, table).leaves_the_prophets(&g, 0);
    assert!(leaves("tourist:me,holy,jack"));
    assert!(leaves("tourist,holy,jack:me"));
    assert!(!leaves("tourist,holy:me,jack"));
    // Nobody plays for Religion, so everybody may found one for its beliefs.
    assert!(!leaves("tourist:me,swing,moonshot"));
}

#[test]
fn a_table_it_cannot_read_is_refused() {
    let (mut ai, _) = planner_named("jack").unwrap();
    for table in ["", "jack", "jack:me,jack:me", "nobody:me", "jack:me:late"] {
        assert!(sit_at(&mut ai, table).is_err(), "{table}");
    }
}
